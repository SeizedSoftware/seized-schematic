#![no_main]
//! The XML files taken in from outside; the first byte chooses the reader.
use seized_store as st;

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let Some((kind, data)) = data.split_first() else {
        return;
    };
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    match kind % 16 {
        0 => drop(seized_io::plc_aml::read(text, "en")),
        1 => drop(seized_io::bmecat::read(text)),
        2 => drop(seized_io::config_form_ui::parse(text)),
        3 => drop(seized_io::config_imx::parse(text, std::path::Path::new("/nowhere"))),
        4 => drop(seized_io::job_definition::parse(text)),
        5 => drop(seized_io::bld_files::read_xml(text)),
        6 => drop(seized_io::workbook_template::report_data(text)),
        7 => drop(st::parts_xml::from_xml(text)),
        8 => drop(st::dictionary_exchange::from_xml(text)),
        9 => drop(st::settings_xml::read(text)),
        10 => drop(st::device_list_xml::from_xml(text)),
        11 => drop(st::tag_xml::from_xml(text)),
        12 => drop(st::user_property_xml::from_xml(text)),
        13 => drop(st::favorites_xml::from_xml(text)),
        14 => drop(st::report_template_xml::from_xml(text)),
        _ => drop(seized_io::config_table::parse_schema(text)),
    }
});
