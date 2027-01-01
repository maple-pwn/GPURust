// Layout and encoding share the same device-resident row stream. No byte
// positions are supplied by the host.
#include <cstdint>
#include <cub/device/device_scan.cuh>
#include <cuda_runtime.h>

namespace {
using U = uint32_t;
using Byte = uint8_t;
struct Row {
  U op, arg;
};
static_assert(sizeof(Row) == 8);

__device__ void put32(Byte *out, U word) {
  // Instructions can start at unaligned addresses.
  for (U i = 0; i < 4; ++i)
    out[i] = Byte(word >> (8 * i));
}

// Match the CPU reference independently. The last zero-width sentinel
// becomes the total text size after the exclusive scan.
__global__ void measure(const Row *rows, U count, U *offsets) {
  const U i = blockIdx.x * blockDim.x + threadIdx.x;
  if (i == count) {
    offsets[i] = 0;
    return;
  }
  if (i > count)
    return;
  const Row r = rows[i];
  constexpr U widths[] = {11, 4, 3, 5, 1, 1, 5, 3, 6, 6, 6,
                          6,  6, 6, 5, 2, 3, 3, 5, 4, 2};
  U width = widths[r.op];
  if (r.op == 5 && r.arg >= 4)
    ++width;
  if ((r.op == 2 || r.op == 16) && r.arg >= 32)
    width += 3;
  offsets[i] = width;
}

__global__ void encode(const Row *rows, U count, const U *offsets, U *bounds,
                       U nb, Byte *text) {
  const U i = blockIdx.x * blockDim.x + threadIdx.x;
  // Each thread reads and updates one disjoint boundary. The number
  // of functions plus the sentinel never exceeds the number of rows.
  if (i < nb)
    bounds[i] = offsets[bounds[i]];
  if (i >= count)
    return;
  const Row r = rows[i];
  const U a = r.arg;
  Byte *dst = text + offsets[i];
  constexpr Byte regs[] = {7, 6, 2, 1, 0, 1};
  constexpr Byte inverse[] = {0x85, 0x84, 0x8d, 0x8f, 0x8e, 0x8c};
  switch (r.op) {
  case 0: { // stack reservation is a multiple of 16
    constexpr Byte bytes[] = {0x55, 0x48, 0x89, 0xe5, 0x48, 0x81, 0xec};
    for (U j = 0; j < 7; ++j)
      dst[j] = bytes[j];
    put32(dst + 7, a);
    break;
  }
  case 1: // save incoming argument
    dst[0] = a < 4 ? 0x40 : 0x44;
    dst[1] = 0x89;
    dst[2] = 0x45 | (regs[a] << 3);
    dst[3] = Byte(0 - 4 * (a + 1));
    break;
  case 2:
  case 16: {
    dst[0] = r.op == 2 ? 0x8b : 0x89;
    const U disp = 0 - 4 * (a + 1);
    if (a < 32) {
      dst[1] = 0x45;
      dst[2] = Byte(disp);
    } else {
      dst[1] = 0x85;
      put32(dst + 2, disp);
    }
    break;
  }
  case 17: // add eax,ecx
    dst[0] = 0x59;
    dst[1] = 0x01;
    dst[2] = 0xc8;
    break;
  case 18: // sub ecx,eax then mov eax,ecx
    dst[0] = 0x59;
    dst[1] = 0x29;
    dst[2] = 0xc1;
    dst[3] = 0x89;
    dst[4] = 0xc8;
    break;
  case 19: // imul eax,ecx
    dst[0] = 0x59;
    dst[1] = 0x0f;
    dst[2] = 0xaf;
    dst[3] = 0xc1;
    break;
  case 20: // neg eax
    dst[0] = 0xf7;
    dst[1] = 0xd8;
    break;
  case 3:
    dst[0] = 0xb8;
    put32(dst + 1, a);
    break;
  case 4:
    dst[0] = 0x50;
    break;
  case 5:
    if (a >= 4)
      *dst++ = 0x41;
    *dst = 0x58 + regs[a];
    break;
  case 6:
  case 14: // call or unconditional jump, rel32
    dst[0] = r.op == 6 ? 0xe8 : 0xe9;
    put32(dst + 1, offsets[a] - offsets[i + 1]);
    break;
  case 7:
    dst[0] = 0x59;
    dst[1] = 0x39;
    dst[2] = 0xc1;
    break;
  case 8:
  case 9:
  case 10:
  case 11:
  case 12:
  case 13:
    dst[0] = 0x0f;
    dst[1] = inverse[r.op - 8];
    put32(dst + 2, offsets[a] - offsets[i + 1]);
    break;
  case 15:
    dst[0] = 0xc9;
    dst[1] = 0xc3;
    break;
  }
}

template <class T> struct DeviceBuffer {
  T *ptr = nullptr;
  ~DeviceBuffer() {
    if (ptr)
      cudaFree(ptr);
  }
  DeviceBuffer() = default;
  DeviceBuffer(const DeviceBuffer &) = delete;
  DeviceBuffer &operator=(const DeviceBuffer &) = delete;
};
struct Events {
  cudaEvent_t marks[4] = {};
  ~Events() {
    for (auto mark : marks)
      if (mark)
        cudaEventDestroy(mark);
  }
};
} // namespace

#define CHECK(call)                                                            \
  do {                                                                         \
    auto e = (call);                                                           \
    if (e != cudaSuccess)                                                      \
      return cudaGetErrorString(e);                                            \
  } while (0)
extern "C" const char *gp_emit(const Row *rows, U count, U *bounds, U nb,
                               Byte *out, U capacity, float *profile_ms) {
  if (count == 0 || nb < 2 || nb > count || uint64_t(count) * 11 > capacity ||
      capacity > INT32_MAX)
    return "invalid instruction stream bounds";
  DeviceBuffer<Row> input;
  DeviceBuffer<Byte> result, scratch;
  DeviceBuffer<U> offsets, functions;
  const size_t bytes = sizeof(Row) * count;
  const size_t fb = sizeof(U) * nb;
  CHECK(cudaMalloc(&input.ptr, bytes));
  CHECK(cudaMalloc(&result.ptr, capacity));
  CHECK(cudaMalloc(&functions.ptr, fb));
  CHECK(cudaMalloc(&offsets.ptr, sizeof(U) * (count + 1)));
  size_t temp = 0;
  CHECK(cub::DeviceScan::ExclusiveSum(nullptr, temp, offsets.ptr, offsets.ptr,
                                      int(count + 1)));
  CHECK(cudaMalloc(&scratch.ptr, temp));
  Events events;
  if (profile_ms) {
    for (auto &mark : events.marks)
      CHECK(cudaEventCreate(&mark));
    CHECK(cudaEventRecord(events.marks[0]));
  }
  CHECK(cudaMemcpy(input.ptr, rows, bytes, cudaMemcpyHostToDevice));
  CHECK(cudaMemcpy(functions.ptr, bounds, fb, cudaMemcpyHostToDevice));
  if (profile_ms)
    CHECK(cudaEventRecord(events.marks[1]));
  measure<<<(count + 128) / 128, 128>>>(input.ptr, count, offsets.ptr);
  CHECK(cudaGetLastError());
  CHECK(cub::DeviceScan::ExclusiveSum(scratch.ptr, temp, offsets.ptr,
                                      offsets.ptr, int(count + 1)));
  encode<<<(count + 127) / 128, 128>>>(input.ptr, count, offsets.ptr,
                                       functions.ptr, nb, result.ptr);
  CHECK(cudaGetLastError());
  if (profile_ms)
    CHECK(cudaEventRecord(events.marks[2]));
  CHECK(cudaMemcpy(bounds, functions.ptr, fb, cudaMemcpyDeviceToHost));
  if (bounds[nb - 1] > capacity)
    return "text exceeds output capacity";
  CHECK(cudaMemcpy(out, result.ptr, bounds[nb - 1], cudaMemcpyDeviceToHost));
  if (profile_ms) {
    CHECK(cudaEventRecord(events.marks[3]));
    CHECK(cudaEventSynchronize(events.marks[3]));
    for (int i = 0; i < 3; ++i)
      CHECK(cudaEventElapsedTime(profile_ms + i, events.marks[i],
                                 events.marks[i + 1]));
  }
  return nullptr;
}
