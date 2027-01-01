use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("gpurust-plan-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join("input.rs"),
            r#"
fn first() -> i32 { second() }
fn second() -> i32 { -17 }
#[unsafe(no_mangle)] pub extern "C" fn last() -> i32 { first() }
"#,
        )
        .unwrap();
        Self(dir)
    }

    fn run(&self, extra: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_gpurust"))
            .current_dir(&self.0)
            .args(["--dump-plan", "input.rs"])
            .args(extra)
            .output()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn dump_is_deterministic_and_resolves_calls_in_both_directions() {
    let source = Fixture::new("calls");
    let first = source.run(&[]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(first.stdout, source.run(&[]).stdout);
    assert_eq!(fs::read_dir(&source.0).unwrap().count(), 1);

    let text = String::from_utf8(first.stdout).unwrap();
    assert!(text.starts_with("gpurust-plan-v1 bytes="));
    assert!(text.contains("fn first local offset=0 "));
    assert!(text.contains("fn last global "));
    assert!(text.contains("op=IMM arg=-17\n"));
    let rows: Vec<_> = text.lines().filter(|s| s.starts_with("row ")).collect();
    let number = |s: &str, key: &str| {
        s.split_whitespace()
            .find_map(|token| token.strip_prefix(key))
            .unwrap()
            .parse::<i64>()
            .unwrap()
    };
    let mut directions = Vec::new();
    for (id, row) in rows.iter().enumerate() {
        assert!(row.starts_with(&format!("row {id} ")));
        if !row.contains("op=CALL ") {
            continue;
        }
        let target = number(row, "target=");
        let delta = number(row, "rel32=");
        assert_eq!(
            target,
            number(rows[number(row, "arg=") as usize], "offset=")
        );
        assert_eq!(
            target,
            number(row, "offset=") + number(row, "width=") + delta
        );
        directions.push(delta.signum());
    }
    assert_eq!(directions, [1, -1]);
}

#[test]
fn dump_rejects_conflicting_modes_and_duplicate_flags() {
    let source = Fixture::new("modes");
    for args in [
        &["--check"][..],
        &["--cuda"],
        &["-o", "out.o"],
        &["--dump-plan"],
    ] {
        let run = source.run(args);
        assert!(!run.status.success(), "{args:?}");
        assert!(run.stdout.is_empty());
        assert!(!run.stderr.is_empty());
    }
    assert_eq!(fs::read_dir(&source.0).unwrap().count(), 1);
}

#[test]
fn conditional_branches_show_the_inverse_signed_jump() {
    let run = Command::new(env!("CARGO_BIN_EXE_gpurust"))
        .args(["--dump-plan", "examples/max.rs"])
        .output()
        .unwrap();
    assert!(run.status.success());
    let text = String::from_utf8(run.stdout).unwrap();
    for op in ["JLE", "JMP"] {
        let needle = format!("op={op} ");
        let row = text.lines().find(|s| s.contains(&needle)).unwrap();
        assert!(row.contains(" target=") && row.contains(" rel32=+"));
    }
}
