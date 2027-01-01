// Link with examples/main.c just like max.rs.
fn clamp(x: i32, lo: i32, hi: i32) -> i32 {
    if x < lo { lo } else { if x > hi { hi } else { x } }
}

#[unsafe(no_mangle)]
pub extern "C" fn score(x: i32, bias: i32) -> i32 {
    let x: i32 = x * 3 + bias;
    let distance = if x < 0 { -x } else { x };
    clamp(distance - 1, 0, 100)
}

#[unsafe(no_mangle)]
pub extern "C" fn compute() -> i32 {
    score(-15, 2)
}
