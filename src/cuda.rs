//! Only row IDs enter the device. The returned offsets are ELF symbol
//! boundaries, including the end of the last function.
use crate::lower::{Program, Row, MAX_ROW_BYTES};
use std::ffi::{c_char, CStr};

unsafe extern "C" {
    fn gp_emit(
        rows: *const Row,
        n: u32,
        bounds: *mut u32,
        count: u32,
        out: *mut u8,
        capacity: u32,
    ) -> *const c_char;
}

pub fn encode(p: &Program<'_>) -> Result<(Vec<u8>, Vec<u32>), String> {
    let n = u32::try_from(p.rows.len()).map_err(|_| "too many rows")?;
    let count = u32::try_from(p.starts.len()).map_err(|_| "too many function boundaries")?;
    let capacity = n
        .checked_mul(MAX_ROW_BYTES as u32)
        .ok_or("text allocation overflow")?;
    let mut bounds = p.starts.clone();
    let mut text = vec![0; capacity as usize];
    // SAFETY: lower::lower supplies an array of repr(C) records, valid
    // target indices and a sentinel equal to n. The synchronous call copies
    // no more than capacity bytes and updates exactly count boundaries.
    let error = unsafe {
        gp_emit(
            p.rows.as_ptr(),
            n,
            bounds.as_mut_ptr(),
            count,
            text.as_mut_ptr(),
            capacity,
        )
    };
    if !error.is_null() {
        // SAFETY: error strings have static storage and are NUL terminated.
        let msg = unsafe { CStr::from_ptr(error) }.to_string_lossy();
        return Err(format!("CUDA layout or emission failed: {msg}"));
    }
    let size = *bounds.last().ok_or("missing CUDA symbol boundaries")?;
    if bounds[0] != 0 || size > capacity || bounds.windows(2).any(|w| w[0] >= w[1]) {
        return Err("invalid CUDA symbol boundaries".into());
    }
    text.truncate(size as usize);
    Ok((text, bounds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parity(source: &str) {
        let f = crate::frontend::parse(source).unwrap();
        let program = crate::lower::lower(&f).unwrap();
        let (text, bounds) = encode(&program).unwrap();
        let host = program.layout();
        assert_eq!(text, host.encode());
        assert_eq!(program.symbols(&bounds), host.symbols);
    }

    #[test]
    fn device_matches_host() {
        parity(include_str!("../examples/max.rs"));
        parity(include_str!("../examples/score.rs"));
    }

    #[test]
    fn layout_crosses_many_blocks() {
        let mut source = String::from("fn entry(x:i32)->i32{f1023(x)}\n");
        for i in 0..1024 {
            source.push_str(&format!(
                "fn f{i}(x:i32)->i32{{let y=x*{i}-7; if y<0{{-y}}else{{y}}}}\n"
            ));
        }
        parity(&source);
    }
}
