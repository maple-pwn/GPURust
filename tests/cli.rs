//! End-to-end diagnostics and filesystem behavior of the public CLI.
use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(test: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("gpurust-{}-{test}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    Scratch(dir)
}

#[test]
fn errors_keep_existing_outputs() {
    let work = scratch("error");
    let src = work.0.join("bad.rs");
    let out = work.0.join("old.o");
    fs::write(&src, "fn f() -> i32 {\n  absent(1)\n}").unwrap();
    fs::write(&out, b"keep").unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains(":2:3: unknown name"));
    assert_eq!(fs::read(&out).unwrap(), b"keep");
}

#[test]
fn check_is_read_only_and_source_cannot_be_output() {
    let work = scratch("check");
    let src = work.0.join("good.rs");
    let original = "fn answer() -> i32 {42}";
    fs::write(&src, original).unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
        .arg("--check")
        .arg(&src)
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(fs::read_dir(&work.0).unwrap().count(), 1);
    let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
        .arg(&src)
        .arg("-o")
        .arg(&src)
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert_eq!(fs::read_to_string(&src).unwrap(), original);
}

#[cfg(not(feature = "cuda"))]
#[test]
fn a_cpu_only_build_does_not_silently_emulate_cuda() {
    let work = scratch("device");
    let out = work.0.join("must-not-exist.o");
    let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
        .args(["--cuda", "examples/max.rs", "-o"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(!out.exists());
    assert!(String::from_utf8_lossy(&run.stderr).contains("--features cuda"));
}
