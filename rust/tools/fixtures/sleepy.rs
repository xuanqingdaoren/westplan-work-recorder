//! Slow but well-behaved helper for capturing the live-progress UI.
use std::time::Duration;

fn main() {
    std::thread::sleep(Duration::from_millis(1800));
    let mut value = 0u64;
    for index in 0..2_000_000_u64 {
        value = value.wrapping_add(index);
    }
    std::hint::black_box(value);
}
