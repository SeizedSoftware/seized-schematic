//! The device list as XML (T5.26; spec FUN-023 Export and Import by file extension):
//! `<device_list><entry part_number="…" number_allowed="…" device_description="…"/>…`.

use seized_core::device_list::{ALLOWED_KEY, DESCRIPTION_KEY, NUMBER_KEY};

use crate::management::xml_escape;

/// The exported fields of the entries ([`seized_core::device_list::exported`]).
pub fn to_xml(rows: &[[String; 3]]) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<device_list>\n");
    for [number, allowed, description] in rows {
        out.push_str(&format!(
            "  <entry {NUMBER_KEY}=\"{}\" {ALLOWED_KEY}=\"{}\" {DESCRIPTION_KEY}=\"{}\"/>\n",
            xml_escape(number),
            xml_escape(allowed),
            xml_escape(description)
        ));
    }
    out.push_str("</device_list>\n");
    out
}

/// The rows of an XML document written by [`to_xml`], as
/// [`seized_core::device_list::import`] takes them.
pub fn from_xml(text: &str) -> Result<Vec<Vec<String>>, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if root.tag_name().name() != "device_list" {
        return Err("not a device list file".into());
    }
    Ok(root
        .children()
        .filter(|n| n.has_tag_name("entry"))
        .map(|n| {
            [NUMBER_KEY, ALLOWED_KEY, DESCRIPTION_KEY]
                .iter()
                .map(|k| n.attribute(*k).unwrap_or_default().to_string())
                .collect()
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_list_round_trips_through_xml() {
        let rows = vec![
            [
                "0815".to_string(),
                "2".to_string(),
                "Motor <M1> & co".to_string(),
            ],
            ["0915".to_string(), "1".to_string(), String::new()],
        ];
        let back = from_xml(&to_xml(&rows)).unwrap();
        assert_eq!(back, rows.iter().map(|r| r.to_vec()).collect::<Vec<_>>());
        assert!(from_xml("<favorites/>").is_err());
    }
}
