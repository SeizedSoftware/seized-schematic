//! The insert center's favorites as XML (T3.16; spec DEV-015), to carry them to another
//! workstation: `<favorites><symbol>library:number</symbol>…</favorites>`.

use crate::management::xml_escape;

/// Favorites, as `library:number` keys, in their order.
pub fn to_xml(keys: &[String]) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<favorites>\n");
    for k in keys {
        out.push_str(&format!("  <symbol>{}</symbol>\n", xml_escape(k)));
    }
    out.push_str("</favorites>\n");
    out
}

/// The favorites of an XML document written by [`to_xml`].
pub fn from_xml(text: &str) -> Result<Vec<String>, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if root.tag_name().name() != "favorites" {
        return Err("not a favorites file".into());
    }
    Ok(root
        .children()
        .filter(|n| n.has_tag_name("symbol"))
        .filter_map(|n| n.text())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_round_trip_through_xml() {
        let keys = vec!["IEC_Symbol:1".to_string(), "A & B:<7>".to_string()];
        assert_eq!(from_xml(&to_xml(&keys)).unwrap(), keys);
        assert!(from_xml("<tags/>").is_err());
    }
}
