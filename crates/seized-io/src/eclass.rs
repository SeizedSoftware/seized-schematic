//! ECLASS dictionary files (ADR-0273; spec PART-039) read into
//! [`seized_core::eclass::Dictionary`]: ECLASS XML, Basic and Advanced (ISO 13584-32 OntoML),
//! and the class, property and relation tables of a Basic CSV release. A segment's XML file
//! has hundreds of megabytes, so it is read as a stream.

use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use seized_core::eclass::{Class, Dictionary, Property, RawClass, class_digits, code};
use seized_core::value::{Lang, MlText};

/// Reads dictionary file `path`, XML or CSV by its extension.
pub fn read_file(path: &Path) -> Result<Dictionary, String> {
    let named = |e: String| format!("{}: {e}", path.display());
    let csv = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"));
    let d = if csv {
        read_csv(&std::fs::read_to_string(path).map_err(|e| named(e.to_string()))?)
    } else {
        let file = std::fs::File::open(path).map_err(|e| named(e.to_string()))?;
        read_xml(std::io::BufReader::new(file))
    };
    d.map_err(named)
}

/// Attribute `name` of `e`, whatever its prefix.
fn attribute(e: &BytesStart<'_>, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == name.as_bytes())
        .map(|a| String::from_utf8_lossy(&a.value).into_owned())
}

/// A text of one language being read.
#[derive(Default)]
struct Reading {
    lang: String,
    text: String,
}

/// Reads an ECLASS XML dictionary.
pub fn read_xml(input: impl BufRead) -> Result<Dictionary, String> {
    let mut reader = Reader::from_reader(input);
    let mut buf = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut classes: Vec<RawClass> = Vec::new();
    let mut properties: BTreeMap<String, Property> = BTreeMap::new();
    let mut class: Option<RawClass> = None;
    let mut property: Option<(String, Property)> = None;
    let mut reading = Reading::default();
    let mut dictionary = false;
    loop {
        buf.clear();
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| format!("Not an XML file: {e}"))?;
        let closed = matches!(event, Event::Empty(_));
        match event {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let above = path.last().map_or("", String::as_str);
                match (name.as_str(), above) {
                    ("class", "contained_classes") => {
                        dictionary = true;
                        class = attribute(&e, "id").map(|id| RawClass {
                            code: code(&id).to_string(),
                            ..Default::default()
                        });
                    }
                    ("property", "contained_properties") => {
                        dictionary = true;
                        property = attribute(&e, "id")
                            .map(|id| (code(&id).to_string(), Property::default()));
                    }
                    ("property", "described_by") => {
                        if let (Some(c), Some(p)) = (&mut class, attribute(&e, "property_ref")) {
                            c.properties.push(code(&p).to_string());
                        }
                    }
                    ("its_superclass", "class") => {
                        if let (Some(c), Some(p)) = (&mut class, attribute(&e, "class_ref")) {
                            c.parent = Some(code(&p).to_string());
                        }
                    }
                    ("class", "is_case_of") => {
                        if let (Some(c), Some(p)) = (&mut class, attribute(&e, "class_ref")) {
                            c.case_of.push(code(&p).to_string());
                        }
                    }
                    ("label" | "text", "preferred_name" | "definition") => {
                        reading = Reading {
                            lang: attribute(&e, "language_code").unwrap_or_default(),
                            text: String::new(),
                        };
                    }
                    ("hierarchical_position", _) => reading = Reading::default(),
                    // A reference property's domain names the block, on itself or deeper.
                    _ if property.is_some()
                        && (name == "domain" || path.iter().any(|p| p == "domain")) =>
                    {
                        if let (Some((_, p)), Some(b)) = (&mut property, attribute(&e, "class_ref"))
                        {
                            p.block = Some(code(&b).to_string());
                        }
                    }
                    _ => {}
                }
                if closed {
                    finish(
                        &name,
                        &path,
                        &mut class,
                        &mut property,
                        &mut classes,
                        &mut properties,
                    );
                } else {
                    path.push(name);
                }
            }
            Event::Text(t) => {
                reading
                    .text
                    .push_str(&t.decode().map_err(|e| e.to_string())?);
            }
            Event::CData(t) => {
                reading
                    .text
                    .push_str(&t.decode().map_err(|e| e.to_string())?);
            }
            Event::GeneralRef(r) => {
                let name = r.decode().map_err(|e| e.to_string())?;
                let known = r
                    .resolve_char_ref()
                    .map_err(|e| e.to_string())?
                    .map(String::from)
                    .or_else(|| {
                        quick_xml::escape::resolve_predefined_entity(&name).map(str::to_string)
                    });
                reading.text.push_str(&known.unwrap_or_default());
            }
            Event::End(_) => {
                let name = path.pop().unwrap_or_default();
                let above = path.last().map_or("", String::as_str);
                let owner = path.iter().rev().nth(1).map_or("", String::as_str);
                let text = reading.text.trim();
                match (name.as_str(), above) {
                    ("label" | "text", "preferred_name" | "definition") if !text.is_empty() => {
                        let lang = Lang::new(reading.lang.as_str());
                        let is_name = above == "preferred_name";
                        match (&mut class, &mut property) {
                            (Some(c), None) if is_name && owner == "class" => {
                                c.name.set(lang, text);
                            }
                            (None, Some((_, p))) if owner == "property" => {
                                let to = if is_name {
                                    &mut p.name
                                } else {
                                    &mut p.definition
                                };
                                to.set(lang, text);
                            }
                            _ => {}
                        }
                    }
                    ("hierarchical_position", _) => {
                        if let Some(c) = &mut class {
                            c.number = text.to_string();
                        }
                    }
                    _ => {}
                }
                finish(
                    &name,
                    &path,
                    &mut class,
                    &mut property,
                    &mut classes,
                    &mut properties,
                );
            }
            _ => {}
        }
    }
    if !dictionary {
        return Err("Not an ECLASS dictionary: it holds no classes and no properties".into());
    }
    Ok(Dictionary::from_elements(classes, properties))
}

/// Keeps the class or property that ends with element `name` below `path`.
fn finish(
    name: &str,
    path: &[String],
    class: &mut Option<RawClass>,
    property: &mut Option<(String, Property)>,
    classes: &mut Vec<RawClass>,
    properties: &mut BTreeMap<String, Property>,
) {
    match (name, path.last().map_or("", String::as_str)) {
        ("class", "contained_classes") => classes.extend(class.take()),
        ("property", "contained_properties") => properties.extend(property.take()),
        _ => {}
    }
}

/// Reads one table of a Basic CSV release: classes (`…_CC_…`), properties (`…_PR_…`) or their
/// relations (`…_CC_PR_…`), told apart by their columns.
pub fn read_csv(text: &str) -> Result<Dictionary, String> {
    let rows = seized_core::csv::parse(text);
    let (head, rows) = rows.split_first().ok_or("The file is empty")?;
    let column = |name: &str| {
        head.iter()
            .position(|h| h.trim_start_matches('\u{feff}').trim() == name)
    };
    let cell = |r: &[String], c: Option<usize>| -> String {
        c.and_then(|c| r.get(c))
            .map(|t| t.trim().to_string())
            .unwrap_or_default()
    };
    let lang = column("ISOLanguageCode");
    let named = |r: &[String], c: Option<usize>| {
        MlText::single(Lang::new(cell(r, lang).to_lowercase()), cell(r, c))
    };
    let (name, definition) = (column("PreferredName"), column("Definition"));
    let property = column("IrdiPR");
    let mut d = Dictionary::default();
    if let (Some(class), Some(_)) = (column("ClassCodedName"), property) {
        for r in rows {
            let p = cell(r, property);
            if let Some(n) = class_digits(&cell(r, Some(class))).filter(|_| !p.is_empty()) {
                let c = d.classes.entry(n).or_default();
                c.properties.push(code(&p).to_string());
            }
        }
    } else if let (Some(class), Some(_)) = (column("CodedName"), name) {
        for r in rows {
            if let Some(n) = class_digits(&cell(r, Some(class))) {
                d.classes.insert(
                    n,
                    Class {
                        name: named(r, name),
                        properties: Vec::new(),
                    },
                );
            }
        }
    } else if let (Some(_), Some(_)) = (property, name) {
        for r in rows {
            let p = cell(r, property);
            if !p.is_empty() {
                d.properties.insert(
                    code(&p).to_string(),
                    Property {
                        name: named(r, name),
                        definition: named(r, definition),
                        block: None,
                    },
                );
            }
        }
    } else {
        return Err("Not a class, property or relation table of an ECLASS release".into());
    }
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<dic:eclass_dictionary xmlns:dic="urn:eclass:xml-schema:dictionary:3.0" xmlns:ontoml="urn:iso:std:iso:is:13584:-32:ed-1:tech:xml-schema:ontoml" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<ontoml:ontoml><dictionary>
 <contained_classes>
  <ontoml:class xsi:type="ontoml:CATEGORIZATION_CLASS_Type" id="0173-1#01-AFZ769#012">
   <preferred_name><label country_code="US" language_code="en">Contactor &amp; relay</label><label country_code="DE" language_code="de">Schütz</label></preferred_name>
   <definition/>
   <its_superclass class_ref="0173-1#01-AFZ000#012"/>
   <hierarchical_position>27-37-10-01</hierarchical_position>
  </ontoml:class>
  <ontoml:class xsi:type="ontoml:ITEM_CLASS_CASE_OF_Type" id="0173-1#01-BAA100#012">
   <preferred_name><label language_code="en">Contactor</label></preferred_name>
   <described_by><property property_ref="0173-1#02-AAB123#005"/><property property_ref="0173-1#02-AAC001#002"/></described_by>
   <is_case_of><class class_ref="0173-1#01-AFZ769#012"/></is_case_of>
  </ontoml:class>
  <ontoml:class xsi:type="ontoml:ITEM_CLASS_Type" id="0173-1#01-BBB200#001">
   <preferred_name><label language_code="en">Connection</label></preferred_name>
   <described_by><property property_ref="0173-1#02-AAD002#001"/></described_by>
  </ontoml:class>
 </contained_classes>
 <contained_properties>
  <ontoml:property xsi:type="ontoml:NON_DEPENDENT_P_DET_Type" id="0173-1#02-AAB123#005">
   <name_scope class_ref="0173-1#01-RAA001#001"/>
   <preferred_name><label language_code="en">Rated voltage</label></preferred_name>
   <definition><text language_code="en">Voltage it is made for</text></definition>
   <domain xsi:type="ontoml:REAL_TYPE_Type"><value_format>NR2..3.3</value_format></domain>
  </ontoml:property>
  <ontoml:property xsi:type="ontoml:NON_DEPENDENT_P_DET_Type" id="0173-1#02-AAC001#002">
   <preferred_name><label language_code="en">Connection</label></preferred_name>
   <domain xsi:type="ontoml:CLASS_REFERENCE_TYPE_Type"><domain class_ref="0173-1#01-BBB200#001"/></domain>
  </ontoml:property>
 </contained_properties>
</dictionary></ontoml:ontoml></dic:eclass_dictionary>"##;

    #[test]
    fn an_xml_dictionary_gives_classes_blocks_and_properties() {
        let d = read_xml(XML.as_bytes()).unwrap();
        assert_eq!(d.classes.len(), 1);
        let c = &d.classes["27371001"];
        assert_eq!(
            c.name.get_exact(&Lang::new("en")),
            Some("Contactor & relay")
        );
        assert_eq!(c.name.get_exact(&Lang::new("de")), Some("Schütz"));
        assert_eq!(c.properties, ["AAB123", "AAC001"]);
        assert_eq!(d.inside("AAC001"), ["AAD002"]);
        let p = &d.properties["AAB123"];
        assert_eq!(p.block, None, "a name scope is no block");
        assert!(d.matches("AAB123", "made for"));
        assert!(read_xml("<x/>".as_bytes()).is_err());
        assert!(read_xml("<x".as_bytes()).is_err());
    }

    #[test]
    fn the_tables_of_a_csv_release_add_up_to_the_same() {
        let mut d = read_csv(
            "Supplier;IdCC;Identifier;VersionNumber;CodedName;PreferredName;Definition;ISOLanguageCode;IrdiCC\n\
             0173-1;AFZ769012;AFZ769;012;27371001;Contactor;;en;0173-1#01-AFZ769#012\n",
        )
        .unwrap();
        d.merge(
            read_csv(
                "Supplier;IdPR;PreferredName;Definition;ISOLanguageCode;IrdiPR\n\
                 0173-1;AAB123005;Rated voltage;\"Voltage; made for\";en;0173-1#02-AAB123#005\n",
            )
            .unwrap(),
        );
        d.merge(
            read_csv(
                "SupplierIdCC;IdCC;ClassCodedName;SupplierIdPR;IdPR;IrdiCC;IrdiPR\n\
                 0173-1;AFZ769012;27371001;0173-1;AAB123005;0173-1#01-AFZ769#012;0173-1#02-AAB123#005\n",
            )
            .unwrap(),
        );
        assert_eq!(d.classes["27371001"].properties, ["AAB123"]);
        assert!(d.matches("AAB123", "voltage; made"));
        assert!(read_csv("a;b\n1;2\n").is_err());
    }
}
