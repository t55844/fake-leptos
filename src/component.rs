use fake_leptos_macros::component;

pub type View = String;

// The macro will receive this function's token stream and replace every '+' with '*'.
// 2 + 3 = 5 without the transform.
// 2 * 3 = 6 after the transform.
// If the output prints 6, the token substitution worked.
#[component]
pub fn two_plus_two() -> i32 {
    2 + 3
}
