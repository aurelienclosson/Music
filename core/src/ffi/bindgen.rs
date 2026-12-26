//! CLI entrypoint for generating native Kotlin / Swift UniFFI bindings from `engine`.
//!
//! Invoked via `cargo run -p engine --features bindgen --bin engine_bindgen -- generate ...`.

fn main() {
    uniffi::uniffi_bindgen_main();
}
