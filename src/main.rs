//! Compile a single source file to one ELF relocatable object.
#[cfg(feature = "cuda")]
mod cuda;
mod elf;
mod frontend;
mod inspect;
mod lower;
#[cfg(all(test, feature = "cuda"))]
mod measurement;

use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE:&str="Usage: gpurust [--cuda] -o <output.o> [--] <input.rs>\n       gpurust --check [--] <input.rs>\n       gpurust --dump-plan [--] <input.rs>";

fn run() -> Result<(), String> {
    let mut input = None;
    let mut output = None;
    let mut check = false;
    let mut use_cuda = false;
    let mut dump = false;
    let mut positional = false;
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if positional {
            if input.is_some() {
                return Err(USAGE.into());
            }
            input = Some(PathBuf::from(arg));
            continue;
        }
        match arg.to_str() {
            Some("--") => positional = true,
            Some("--help" | "-h") => {
                println!("{USAGE}");
                return Ok(());
            }
            Some("--version" | "-V") => {
                println!("gpurust {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Some("--check") if !check => check = true,
            Some("--dump-plan") if !dump => dump = true,
            Some("--cuda") if !use_cuda => use_cuda = true,
            Some("-o") if output.is_none() => {
                output = Some(PathBuf::from(args.next().ok_or(USAGE)?))
            }
            Some(x) if x.starts_with('-') => {
                return Err(format!("unknown or duplicate option {x}\n{USAGE}"))
            }
            _ if input.is_none() => input = Some(PathBuf::from(arg)),
            _ => return Err(USAGE.into()),
        }
    }
    let input = input.ok_or(USAGE)?;
    if usize::from(check) + usize::from(dump) + usize::from(output.is_some()) != 1
        || (use_cuda && output.is_none())
    {
        return Err(USAGE.into());
    }
    let src = fs::read_to_string(&input).map_err(|e| format!("{}: {e}", input.display()))?;
    let functions = frontend::parse(&src).map_err(|e| format!("{}:{e}", input.display()))?;
    if check {
        println!("checked {} functions", functions.len());
        return Ok(());
    }
    let program = lower::lower(&functions)?;
    if dump {
        let view = inspect::dump(&program.layout());
        return match std::io::stdout().lock().write_all(view.as_bytes()) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    let path = output.ok_or(USAGE)?;
    let bytes = if use_cuda {
        #[cfg(feature = "cuda")]
        {
            let (text, bounds) = cuda::encode(&program)?;
            elf::object(&text, &program.symbols(&bounds))?
        }
        #[cfg(not(feature = "cuda"))]
        {
            return Err("rebuild with cargo build --release --features cuda".into());
        }
    } else {
        let plan = program.layout();
        elf::object(&plan.encode(), &plan.symbols)?
    };
    // Create a fresh sibling file. Atomic replacement also avoids writing
    // through hard links or leaving a half-written object after a failure.
    if path == input || (path.exists() && path.canonicalize().ok() == input.canonicalize().ok()) {
        return Err("input and output must differ".into());
    }
    let tmp = path.with_file_name(format!(".gpurust-{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    if let Err(err) = file.write_all(&bytes).and_then(|_| fs::rename(&tmp, &path)) {
        let _ = fs::remove_file(tmp);
        return Err(format!("{}: {err}", path.display()));
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("gpurust: {msg}");
            ExitCode::FAILURE
        }
    }
}
