//! A deliberately slower twin of fast.rs for visual/functional checks.
fn main() {
    let mut value = 0x1234_5678_9abc_def0_u64;
    for index in 0..96_000_000_u64 {
        value = value
            .wrapping_mul(6364136223846793005)
            .wrapping_add(index ^ 0x9e37_79b9_7f4a_7c15);
    }
    std::hint::black_box(value);
}
