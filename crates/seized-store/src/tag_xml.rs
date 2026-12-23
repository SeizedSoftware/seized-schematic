//! Tags as XML (T3.16; spec DEV-008): exported with their assignments, creation date and
//! creator; importing overwrites tags of the same name.
//!
//! ```xml
//! <tags>
//!   <tag name="Motor" created="1700000000" creator="me">
//!     <symbol>IEC_Symbol:19</symbol>
//!   </tag>
//! </tags>
//! ```

use crate::management::xml_escape;
use seized_core::tags::{Tag, Tags};

/// The tags as an XML document.
pub fn to_xml(tags: &Tags) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tags>\n");
    for t in tags.all() {
        out.push_str(&format!(
            "  <tag name=\"{}\" created=\"{}\" creator=\"{}\">\n",
            xml_escape(&t.name),
            t.created,
            xml_escape(&t.creator)
        ));
        for s in &t.symbols {
            out.push_str(&format!("    <symbol>{}</symbol>\n", xml_escape(s)));
        }
        out.push_str("  </tag>\n");
    }
    out.push_str("</tags>\n");
    out
}

/// Tags from an XML document written by [`to_xml`].
pub fn from_xml(text: &str) -> Result<Tags, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if root.tag_name().name() != "tags" {
        return Err("not a tags file".into());
    }
    let mut list = Vec::new();
    for t in root.children().filter(|n| n.has_tag_name("tag")) {
        let name = t.attribute("name").ok_or("a tag without a name")?;
        let mut tag = Tag::new(
            name,
            t.attribute("created")
                .and_then(|c| c.parse().ok())
                .unwrap_or(0),
            t.attribute("creator").unwrap_or(""),
        );
        tag.symbols = t
            .children()
            .filter(|n| n.has_tag_name("symbol"))
            .filter_map(|n| n.text())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        list.push(tag);
    }
    Ok(Tags::from_tags(list))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_round_trip_through_xml() {
        // DEV-008: XML with assignments, date and creator; awkward names survive.
        let mut t = Tags::default();
        t.assign("Motor & <drive>", "IEC_Symbol:19", 1_700_000_000, "M\"e")
            .unwrap();
        t.assign("Motor & <drive>", "IEC_Symbol:20", 1_700_000_000, "M\"e")
            .unwrap();
        t.create("Empty", 5, "you").unwrap();
        let xml = to_xml(&t);
        assert_eq!(from_xml(&xml).unwrap(), t);
        assert!(from_xml("<projects/>").is_err());
        assert!(from_xml("not xml").is_err());
    }
}
