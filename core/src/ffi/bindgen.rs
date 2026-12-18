//! CLI entrypoint for generating native Kotlin / Swift UniFFI bindings from `seaowcore`.
//!
//! Invoked via `cargo run -p seaowcore --features bindgen --bin seaowcore_bindgen -- generate ...`.

fn main() {
    uniffi::uniffi_bindgen_main();
}
