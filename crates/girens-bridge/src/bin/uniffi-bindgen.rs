//! Writes the Swift (or Kotlin, Python) side of the bridge; see the `cli`
//! feature in `Cargo.toml`.

fn main() {
    uniffi::uniffi_bindgen_main()
}
