//! Keep the ABI boundary narrow. A single call owns the CUDA round trip.
use crate::lower::{Plan, Row};
use std::ffi::{c_char, CStr};

unsafe extern "C" {
    fn gp_emit(rows: *const Row, n: u32, out: *mut u8, size: u32) -> *const c_char;
}

pub fn encode(p: &Plan<'_>) -> Result<Vec<u8>, String> {
    let n = u32::try_from(p.rows.len()).map_err(|_| "too many rows")?;
    let size = u32::try_from(p.size).map_err(|_| "text too large")?;
    if n == 0 || size == 0 {
        return Err("empty instruction plan".into());
    }
    let mut text = vec![0; p.size];
    // SAFETY: lower::plan creates a nonempty repr(C) row array with checked
    // text offsets and valid targets. gp_emit copies the buffer synchronously
    // and never retains a pointer. A non-null error is a static CUDA string.
    let error = unsafe { gp_emit(p.rows.as_ptr(), n, text.as_mut_ptr(), size) };
    if error.is_null() {
        Ok(text)
    } else {
        // SAFETY: cudaGetErrorString returns a NUL-terminated library string.
        let msg = unsafe { CStr::from_ptr(error) }.to_string_lossy();
        Err(format!("CUDA emission failed: {msg}"))
    }
}

#[test]
fn device_matches_host() {
    let parsed = crate::frontend::parse(include_str!("../examples/max.rs")).unwrap();
    let p = crate::lower::plan(&parsed).unwrap();
    assert_eq!(encode(&p).unwrap(), p.encode());
}
