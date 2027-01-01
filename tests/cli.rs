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

#[test]
fn unknown_name_reports_excerpt_and_caret_without_output() {
    let work = scratch("excerpt");
    let src = work.0.join("bad.rs");
    let out = work.0.join("bad.o");
    fs::write(&src, "fn f() -> i32 {\n\tmissing()\n}\n").unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(!out.exists());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains(":2:2: unknown name `missing`"), "{stderr}");
    assert!(stderr.contains("  |\n2 | \tmissing()\n  | \t^"), "{stderr}");
}

#[test]
fn missing_closing_brace_reports_excerpt_and_caret() {
    let work = scratch("unclosed");
    let src = work.0.join("unclosed.rs");
    let out = work.0.join("unclosed.o");
    fs::write(&src, "fn f() -> i32 {\n").unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(!out.exists());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr.contains(":2:1: expected `}` to close function"),
        "{stderr}"
    );
    assert!(stderr.contains("  |\n2 |\n  | ^"), "{stderr}");

    fs::write(&src, "fn f() -> i32 {").unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(!out.exists());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr.contains(":1:16: expected `}` to close function"),
        "{stderr}"
    );
    let expected = format!("1 | fn f() -> i32 {{\n  | {}^", " ".repeat(15));
    assert!(stderr.contains(&expected), "{stderr}");
}

#[test]
fn excerpt_aligns_non_ascii_comment() {
    let work = scratch("unicode");
    let src = work.0.join("comment.rs");
    let out = work.0.join("comment.o");
    fs::write(&src, "fn f() -> i32 {\n  /* 注 */ missing()\n}\n").unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(!out.exists());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains(":2:11: unknown name `missing`"), "{stderr}");
    let expected = format!("2 |   /* 注 */ missing()\n  | {}^", " ".repeat(11));
    assert!(stderr.contains(&expected), "{stderr}");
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

#[test]
fn crlf_diagnostic_matches_lf() {
    let work = scratch("crlf");
    let src = work.0.join("bad.rs");
    let mut stderr = Vec::new();
    for source in [
        "fn f() -> i32 { missing }\n",
        "fn f() -> i32 { missing }\r\n",
    ] {
        fs::write(&src, source).unwrap();
        let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
            .arg("--check")
            .arg(&src)
            .output()
            .unwrap();
        assert!(!run.status.success());
        assert!(!run.stderr.contains(&b'\r'), "{:?}", run.stderr);
        stderr.push(run.stderr);
    }
    assert_eq!(stderr[0], stderr[1]);
}

#[test]
fn end_of_options_marker_allows_dash_input() {
    let work = scratch("dash");
    fs::write(work.0.join("-demo.rs"), "fn f() -> i32 { 42 }\n").unwrap();
    for args in [
        vec!["--check", "--", "-demo.rs"],
        vec!["--dump-plan", "--", "-demo.rs"],
        vec!["-o", "demo.o", "--", "-demo.rs"],
    ] {
        let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
            .current_dir(&work.0)
            .args(&args)
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
    }
    assert!(work.0.join("demo.o").exists());
    let unknown = Command::new(env!("CARGO_BIN_EXE_gpurust"))
        .current_dir(&work.0)
        .args(["--check", "--unknown", "--", "-demo.rs"])
        .output()
        .unwrap();
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("--unknown"));
    let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
        .current_dir(&work.0)
        .args(["--check", "--", "-demo.rs", "extra.rs"])
        .output()
        .unwrap();
    assert!(!run.status.success());
}
