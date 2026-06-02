mod component;

fn main() {
    // two_plus_two() was written as `2 + 3`.
    // #[component] replaced '+' with '*' at compile time, so Rust compiled `2 * 3`.
    // Expected: 6
    println!("result: {}", component::two_plus_two());
}
