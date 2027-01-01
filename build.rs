//! CUDA stays optional. The default build only needs the Rust toolchain.
use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=cuda/encode.cu");
    println!("cargo:rerun-if-env-changed=CUDA_HOME");
    println!("cargo:rerun-if-env-changed=GPU_ARCH");
    if env::var_os("CARGO_FEATURE_CUDA").is_none() {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let root = PathBuf::from(env::var_os("CUDA_HOME").unwrap_or_else(|| "/usr/local/cuda".into()));
    let arch = env::var("GPU_ARCH").unwrap_or_else(|_| "native".into());
    let status = Command::new(root.join("bin/nvcc"))
        .args([
            "-O3",
            "-std=c++17",
            "-Xcompiler=-fPIC",
            "--lib",
            "cuda/encode.cu",
        ])
        .arg(format!("-arch={arch}"))
        .arg("-o")
        .arg(out.join("libgpemit.a"))
        .status()
        .expect("cannot start nvcc, set CUDA_HOME to your CUDA toolkit");
    assert!(
        status.success(),
        "nvcc failed, check GPU_ARCH and your toolkit"
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!(
        "cargo:rustc-link-search=native={}",
        root.join("lib64").display()
    );
    println!("cargo:rustc-link-lib=static=gpemit");
    println!("cargo:rustc-link-lib=dylib=cudart");
    println!("cargo:rustc-link-lib=dylib=stdc++");
}
