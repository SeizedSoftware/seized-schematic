//! The parts exchange file (T5.6; spec FDEF-056, FDEF-057; ADR-0072): the core's element
//! tree as XML, every attribute on its element, children nested.

use seized_core::parts_exchange::Element;

use crate::management::xml_escape;

/// `root` as an XML document.
pub fn to_xml(root: &Element) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    write(&mut out, root, 0);
    out
}

fn write(out: &mut String, e: &Element, depth: usize) {
    let pad = "  ".repeat(depth);
    out.push_str(&pad);
    out.push('<');
    out.push_str(&e.name);
    for (k, v) in &e.attrs {
        out.push_str(&format!(" {k}=\"{}\"", xml_escape(v)));
    }
    if e.children.is_empty() {
        out.push_str("/>\n");
        return;
    }
    out.push_str(">\n");
    for c in &e.children {
        write(out, c, depth + 1);
    }
    out.push_str(&format!("{pad}</{}>\n", e.name));
}

/// The element tree of XML `text`.
pub fn from_xml(text: &str) -> Result<Element, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    read(doc.root_element(), 0)
}

fn read(n: roxmltree::Node, depth: usize) -> Result<Element, String> {
    seized_core::nesting::check_depth(depth)?;
    Ok(Element {
        name: n.tag_name().name().to_string(),
        attrs: n
            .attributes()
            .map(|a| (a.name().to_string(), a.value().to_string()))
            .collect(),
        children: n
            .children()
            .filter(|c| c.is_element())
            .map(|c| read(c, depth + 1))
            .collect::<Result<_, _>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_round_trip_with_escaped_values() {
        let mut root = Element::new("parts-package");
        root.attrs.push(("length_unit".into(), "mm".into()));
        let mut part = Element::new("part");
        part.attrs
            .push(("description".into(), "en=A \"big\" <one> & more;;".into()));
        part.attrs
            .push(("note".into(), "line 1\nline 2\ttab".into()));
        part.children.push(Element::new("free-property"));
        root.children.push(part);
        assert_eq!(from_xml(&to_xml(&root)).unwrap(), root);
        assert!(from_xml("<broken").is_err());
        let nested = "<a>".repeat(100_000) + &"</a>".repeat(100_000);
        assert!(from_xml(&nested).unwrap_err().contains("Nested"));
    }
}
