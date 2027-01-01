// One thread emits one complete instruction record. Host layout fixes
// byte ranges, but the device resolves branches and encodes operands.
#include <cstdint>
#include <cuda_runtime.h>

namespace {
using U = uint32_t;
using Byte = uint8_t;
struct Row {
  U op, arg, offset;
};
static_assert(sizeof(Row) == 12);

__device__ void put32(Byte *out, U word) {
  // Instructions can start at unaligned addresses.
  for (U i = 0; i < 4; ++i)
    out[i] = Byte(word >> (8 * i));
}

__global__ void encode(const Row *rows, U count, Byte *text) {
  const U i = blockIdx.x * blockDim.x + threadIdx.x;
  if (i >= count)
    return;
  const Row r = rows[i];
  const U a = r.arg;
  Byte *dst = text + r.offset;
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
    put32(dst + 1, rows[a].offset - (r.offset + 5));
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
    put32(dst + 2, rows[a].offset - (r.offset + 6));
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
} // namespace

#define CHECK(call)                                                            \
  do {                                                                         \
    auto e = (call);                                                           \
    if (e != cudaSuccess)                                                      \
      return cudaGetErrorString(e);                                            \
  } while (0)
extern "C" const char *gp_emit(const Row *rows, U count, Byte *out, U size) {
  DeviceBuffer<Row> input;
  DeviceBuffer<Byte> result;
  const size_t bytes = sizeof(Row) * count;
  CHECK(cudaMalloc(&input.ptr, bytes));
  CHECK(cudaMalloc(&result.ptr, size));
  CHECK(cudaMemcpy(input.ptr, rows, bytes, cudaMemcpyHostToDevice));
  encode<<<(count + 127) / 128, 128>>>(input.ptr, count, result.ptr);
  CHECK(cudaGetLastError());
  CHECK(cudaMemcpy(out, result.ptr, size, cudaMemcpyDeviceToHost));
  return nullptr;
}
