#![no_main]
//! truck's tessellation panics on odd geometry, on threads of its own too, and the program
//! catches that. libFuzzer's hook would end the run at the panic itself, so this target
//! replaces it: only a panic that leaves the reader uncaught still ends the run.
use std::sync::Once;

static HOOK: Once = Once::new();

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    HOOK.call_once(|| std::panic::set_hook(Box::new(|info| eprintln!("{info}"))));
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = seized_io::step::import(text, &seized_io::step::Settings::default());
    }
});
