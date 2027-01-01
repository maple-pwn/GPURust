# GPURust

[English](README.md) · [编译器结构](docs/architecture.md) · [查看目标文件](docs/object-inspection.md) · [开发任务](https://github.com/maple-pwn/GPURust/issues)

GPURust 是一个面向 Linux x86-64 的实验性 Rust 子集编译器。你可以用 CPU 或 NVIDIA GPU 生成 CPU 执行的机器指令。输入一份源码，得到系统链接器可以使用的 ELF 目标文件。

Cargo 用于构建编译器本身。处理输入文件时，GPURust 自己完成解析、检查、指令生成和 ELF 封装。CPU 将检查后的表达式转成每条 8 字节的记录。GPU 计算宽度、通过并行前缀和确定偏移、解析跳转并写出指令。CPU 最后封装 ELF。

在 RTX 5070 上测试了四组自动生成的输入，CUDA 路径在四组中都没有更快。最大一组有 16,384 个函数，同一进程内重复编译的中位数为 CPU **44.22 毫秒**、CUDA **46.24 毫秒**。纯 CPU 路径约 83% 的时间花在前端。详见[实测数据与复现步骤](research/pipeline.md)。没有显卡也可以用 `python3 scripts/bench.py --report research/rtx5070-release.csv` 复核数据。

## 无显卡也能运行

在 Linux x86-64 上准备 Git、Rust 1.85 及以上版本、Cargo、C 编译器与系统链接器。默认构建不依赖第三方 Rust 库。

```sh
git clone https://github.com/maple-pwn/GPURust.git
cd GPURust
cargo build --locked --release
target/release/gpurust --check examples/max.rs
target/release/gpurust examples/max.rs -o max.o
cc examples/main.c max.o -o demo
./demo
```

[示例程序](examples/max.rs) 调用 `max(42, 17)`，再通过 C 接口将结果返回给主程序。运行后应打印 `42`。可用 `objdump -dr -Mintel max.o` 查看机器指令。

执行 `target/release/gpurust --dump-plan examples/score.rs` 可直接查看函数边界、栈槽、每行宽度和跳转距离，不生成文件。详见[指令布局格式](docs/plan.md)。

## 用 GPU 编码

安装匹配显卡的 CUDA Toolkit。下列步骤接在上面的 CPU 示例之后。实测环境为 WSL2、RTX 5070 和 CUDA 12.9。默认由 nvcc 识别架构，也可设置 `GPU_ARCH`。

```sh
export CUDA_HOME="${CUDA_HOME:-/usr/local/cuda}"
export LD_LIBRARY_PATH="$CUDA_HOME/lib64:${LD_LIBRARY_PATH:-}"
cargo test --features cuda
cargo build --release --locked --features cuda
target/release/gpurust --cuda examples/max.rs -o gpu.o
cmp max.o gpu.o
cc examples/main.c gpu.o -o gpu-demo
./gpu-demo
```

`cmp` 成功时没有输出。运行生成的程序无需 GPU。CUDA 不可用时会报错，纯 CPU 用户按第一节构建即可。

## 语言范围与测试

支持 0 至 6 个 i32 参数、i32 返回值、支持下划线分隔的十进制整数字面量、六种有符号比较、if/else、直接调用、前向引用、嵌套注释和显式 C 导出。表达式嵌套上限为 64。支持不可变 `let`、可选 `: i32` 标注、变量遮蔽、块作用域、加减乘和一元取负。每个函数最多为参数和绑定分配 512 个槽。运算按 32 位回绕，差分测试使用 `rustc -C overflow-checks=off`，不复刻常量溢出的编译期诊断。将上例中的输入换成 [score.rs](examples/score.rs) 也应得到 `42`。暂不支持递归、可变变量、除法、泛型、宏、借用检查或一般 Cargo 项目。请仅用可信输入做实验。

运行 `bash scripts/check.sh` 检查格式、Clippy、单元测试、实验数据和示例链接。需要 rustfmt、Clippy、Python 3.9 以上。运行 `python3 research/replay.py` 可单独复核来自 100 个库的 7,194 次集合相交查询。

运行 `bash scripts/check.sh --cuda` 可对 65 个导出函数执行 5,301 组差分测试，比较 CPU 与 CUDA 的完整目标文件，并逐项核对 rustc 和独立 Python 参考值。默认检查脚本也会执行纯 CPU 差分测试。

欢迎从[贡献指南](CONTRIBUTING.md)选择一个可复现的问题。项目按 [MIT 许可证](LICENSE) 发布。
