//! Recompile a deterministic source in-process. Timed builds include parsing,
//! lowering, layout, emission and ELF assembly. Disk I/O is timed separately
//! in the cold CLI measurements collected by scripts/bench.py.
use crate::{cuda, elf, frontend, lower};
use std::time::Instant;

#[derive(Debug)]
struct Sample {
    object: Vec<u8>,
    rows: usize,
    text_bytes: usize,
    parse: u128,
    pack: u128,
    backend: u128,
    wall: u128,
    device: [f32; 3],
}

fn trial(src: &str, gpu: bool, profile: bool) -> Sample {
    let start = Instant::now();
    let mut device = [0.0; 3];
    let functions = frontend::parse(src).unwrap();
    let parse = start.elapsed().as_nanos();
    let p = lower::lower(&functions).unwrap();
    let rows = p.rows.len();
    let pack = start.elapsed().as_nanos() - parse;
    let (text, symbols) = if gpu {
        let (text, bounds) = cuda::emit(&p, profile.then_some(&mut device)).unwrap();
        (text, p.symbols(&bounds))
    } else {
        let plan = p.layout();
        (plan.encode(), plan.symbols)
    };
    let backend = start.elapsed().as_nanos() - pack - parse;
    let object = elf::object(&text, &symbols).unwrap();
    let text_bytes = text.len();
    drop(text);
    drop(symbols);
    drop(p);
    drop(functions);
    let wall = start.elapsed().as_nanos();
    Sample {
        object,
        rows,
        text_bytes,
        parse,
        pack,
        backend,
        wall,
        device,
    }
}

#[test]
#[ignore = "run scripts/bench.py on a CUDA machine"]
fn pipeline() {
    let src = std::fs::read_to_string(std::env::var_os("GP_BENCH_SRC").unwrap()).unwrap();
    let expected = std::fs::read(std::env::var_os("GP_BENCH_ELF").unwrap()).unwrap();
    let mut csv = String::new();
    for round in 0..14 {
        let profile = round >= 11;
        for gpu in [round % 2 == 0, round % 2 == 1] {
            if profile && !gpu {
                continue;
            }
            let x = trial(&src, gpu, profile);
            assert!(
                x.object == expected,
                "object mismatch at round {round}, cuda={gpu}"
            );
            if round < 2 {
                continue;
            }
            let mode = if profile { "profile" } else { "warm" };
            let backend = if gpu { "cuda" } else { "cpu" };
            let rep = if profile { round - 11 } else { round - 2 };
            let [upload, kernel, download] = x.device.map(|ms| (ms as f64 * 1e6).round() as u64);
            use std::fmt::Write;
            writeln!(
                csv,
                "{mode},{backend},{rep},{},{},{},{},{},{},{upload},{kernel},{download}",
                x.rows, x.text_bytes, x.wall, x.parse, x.pack, x.backend
            )
            .unwrap();
        }
    }
    std::fs::write(std::env::var_os("GP_BENCH_CSV").unwrap(), csv).unwrap();
}
