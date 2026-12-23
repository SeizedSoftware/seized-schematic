#![no_main]
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = seized_io::dxf::import(data);
});
