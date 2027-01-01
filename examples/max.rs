fn max(a: i32, b: i32) -> i32 {
    if a > b { a } else { b }
}

#[unsafe(no_mangle)]
pub extern "C" fn compute() -> i32 {
    max(42, 17)
}
