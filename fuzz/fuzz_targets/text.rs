#![no_main]
//! The text files and typed expressions taken in from outside; the first byte chooses the
//! reader.
use seized_core as core;

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let Some((kind, data)) = data.split_first() else {
        return;
    };
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    match kind % 18 {
        0 => drop(core::csv::parse(text)),
        1 => drop(core::config_formula::parse(text)),
        2 => drop(core::bld_formula::parse(text)),
        3 => drop(core::labeling::Expr::parse(text)),
        4 => drop(core::placeholder::parse(text)),
        5 => drop(core::table_filter::parse(text)),
        6 => drop(core::harness_import::parse(text)),
        7 => drop(core::harness_exchange::File::read(text)),
        8 => drop(core::harness_library_exchange::ExportFile::read(text)),
        9 => drop(core::config_exchange::Exchange::parse(text)),
        10 => drop(core::config_project_change::ChangeFile::parse(text)),
        11 => drop(core::startup::parse(text)),
        12 => drop(core::action::parse_command_line(text)),
        13 => drop(core::segment_import::read_text(text, ';')),
        14 => drop(core::parts_data::parse(text)),
        15 => drop(core::prod_order::DeepLink::parse(text)),
        16 => drop(st_dictionary(text)),
        _ => drop(seized_io::nc_import::parse(text)),
    }
});

fn st_dictionary(text: &str) -> Result<seized_store::dictionary_exchange::Exchange, String> {
    seized_store::dictionary_exchange::from_text(text)
}
