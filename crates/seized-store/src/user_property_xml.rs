//! User-defined properties as XML (T3.20; spec EDT-057 Import/Export), to carry them to
//! another project. Properties marked "do not use anymore" are not exported.
//!
//! ```xml
//! <user_properties>
//!   <property name="Acme.Rating" field="3" display="0" category="0">
//!     <displayed lang="en">Rating</displayed>
//!     <assignment>function</assignment>
//!     <value>Red</value>
//!   </property>
//! </user_properties>
//! ```

use seized_core::block_format::BlockFormat;
use seized_core::user_properties::{DisplayType, FieldType, UserProperty};
use seized_core::value::{Lang, MlText};

use crate::management::xml_escape;

/// `props` as an XML document, leaving out the ones marked "do not use anymore".
pub fn to_xml(props: &[UserProperty]) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<user_properties>\n");
    for p in props.iter().filter(|p| !p.do_not_use) {
        let flag = |b: bool| if b { "1" } else { "0" };
        out.push_str(&format!(
            "  <property name=\"{}\" field=\"{}\" display=\"{}\" category=\"{}\" translate=\"{}\" \
             write_protected=\"{}\" local_format=\"{}\" part_references=\"{}\" \
             unit_group=\"{}\">\n",
            xml_escape(&p.name),
            p.field.code(),
            p.display.code(),
            p.category,
            flag(p.translate),
            flag(p.write_protected),
            flag(p.local_format),
            flag(p.part_references),
            xml_escape(&p.unit_group),
        ));
        for (tag, m) in [("displayed", &p.displayed), ("description", &p.description)] {
            for (lang, text) in &m.0 {
                out.push_str(&format!(
                    "    <{tag} lang=\"{}\">{}</{tag}>\n",
                    xml_escape(&lang.0),
                    xml_escape(text)
                ));
            }
        }
        for a in &p.assignments {
            out.push_str(&format!("    <assignment>{}</assignment>\n", xml_escape(a)));
        }
        for v in &p.list {
            out.push_str(&format!("    <value>{}</value>\n", xml_escape(v)));
        }
        if let Some(f) = &p.format {
            out.push_str(&format!(
                "    <format>{}</format>\n",
                xml_escape(&f.to_text())
            ));
        }
        out.push_str("  </property>\n");
    }
    out.push_str("</user_properties>\n");
    out
}

/// The properties of an XML document written by [`to_xml`].
pub fn from_xml(text: &str) -> Result<Vec<UserProperty>, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if root.tag_name().name() != "user_properties" {
        return Err("not a user-defined properties file".into());
    }
    let mut out = Vec::new();
    for n in root.children().filter(|n| n.has_tag_name("property")) {
        let attr = |k: &str| n.attribute(k).unwrap_or("");
        let int = |k: &str| attr(k).parse::<i64>().unwrap_or(0);
        let mut p = UserProperty::new(attr("name"));
        p.field = FieldType::from_code(int("field"));
        p.display = DisplayType::from_code(int("display"));
        p.category = usize::try_from(int("category")).unwrap_or(0);
        p.translate = attr("translate") == "1";
        p.write_protected = attr("write_protected") == "1";
        p.local_format = attr("local_format") == "1";
        p.part_references = attr("part_references") == "1";
        p.unit_group = attr("unit_group").to_string();
        p.assignments.clear();
        let mut displayed = MlText::default();
        let mut description = MlText::default();
        for c in n.children().filter(|c| c.is_element()) {
            let text = c.text().unwrap_or("").to_string();
            let lang = Lang::new(c.attribute("lang").unwrap_or(""));
            match c.tag_name().name() {
                "displayed" => displayed.set(lang, text),
                "description" => description.set(lang, text),
                "assignment" => p.assignments.push(text.trim().to_string()),
                "value" => p.list.push(text),
                "format" => {
                    p.format = Some(BlockFormat::from_text(&text).map_err(|e| {
                        format!("the block format of {} does not read: {e}", p.name)
                    })?);
                }
                _ => {}
            }
        }
        p.displayed = displayed;
        p.description = description;
        out.push(p);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_round_trip_through_xml_without_the_unused() {
        let mut a = UserProperty::new("Acme.Colour & Size");
        a.displayed = MlText::single(Lang::new("de"), "Farbe <und> Größe");
        a.description = MlText::single(Lang::new("en"), "What \"it\" is");
        a.assignments = vec!["function".into(), "page".into()];
        a.field = FieldType::Text;
        a.display = DisplayType::List;
        a.list = vec!["Red".into(), "Blue".into()];
        a.category = 2;
        a.write_protected = true;
        let mut b = UserProperty::new("Acme.Label");
        b.display = DisplayType::BlockProperty;
        b.format = Some(BlockFormat {
            elements: vec![seized_core::block_format::Element::Separator { text: "x\n".into() }],
            ..BlockFormat::default()
        });
        b.local_format = true;
        let mut gone = UserProperty::new("Acme.Gone");
        gone.do_not_use = true;
        let mut part = UserProperty::for_parts("Acme.Color");
        part.part_references = true;
        let mut back = from_xml(&to_xml(&[a.clone(), b.clone(), gone, part.clone()])).unwrap();
        // Imported properties have no object yet: their ids are new.
        back[0].id = a.id;
        back[1].id = b.id;
        back[2].id = part.id;
        assert_eq!(back, [a, b, part]);
        assert!(from_xml("<favorites/>").is_err());
    }
}
