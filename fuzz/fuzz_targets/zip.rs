#![no_main]
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = seized_io::list_file::read_xlsx_sheets(data);
    let _ = seized_io::folder_archive::read_manifest(data);
});
