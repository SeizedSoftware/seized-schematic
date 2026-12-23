//! BMEcat catalogs (T9.6; spec PART-039): BMEcat 2005 (PRODUCT) and 1.2 (ARTICLE) files read
//! into [`seized_core::bmecat::Catalog`]: each article's data fields, its ECLASS class and its
//! features. Multilingual fields keep the language of their `lang` attribute, else the
//! catalog's first language.

use std::collections::BTreeMap;

use seized_core::bmecat::{Article, Catalog, FIELDS, Feature};

/// The fields that carry a language (the others are language-neutral).
const TEXTS: [&str; 4] = [
    "DESCRIPTION_SHORT",
    "DESCRIPTION_LONG",
    "MANUFACTURER_TYPE_DESCR",
    "KEYWORD",
];

/// The program's code of language `code`: BMEcat writes ISO 639-2 (`deu`), the program
/// ISO 639-1 (`de`). An unknown one stays.
fn language(code: &str) -> String {
    const CODES: [(&str, &str); 38] = [
        ("deu", "de"),
        ("ger", "de"),
        ("eng", "en"),
        ("fra", "fr"),
        ("fre", "fr"),
        ("ita", "it"),
        ("spa", "es"),
        ("por", "pt"),
        ("nld", "nl"),
        ("dut", "nl"),
        ("dan", "da"),
        ("swe", "sv"),
        ("nor", "no"),
        ("nob", "nb"),
        ("fin", "fi"),
        ("isl", "is"),
        ("est", "et"),
        ("lav", "lv"),
        ("lit", "lt"),
        ("pol", "pl"),
        ("ces", "cs"),
        ("cze", "cs"),
        ("slk", "sk"),
        ("slo", "sk"),
        ("slv", "sl"),
        ("hun", "hu"),
        ("hrv", "hr"),
        ("srp", "sr"),
        ("bul", "bg"),
        ("ron", "ro"),
        ("rum", "ro"),
        ("ell", "el"),
        ("rus", "ru"),
        ("ukr", "uk"),
        ("tur", "tr"),
        ("zho", "zh"),
        ("jpn", "ja"),
        ("kor", "ko"),
    ];
    let code = code.trim().to_lowercase();
    CODES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, c)| c.to_string())
}

fn text(n: &roxmltree::Node<'_, '_>) -> String {
    n.text().unwrap_or("").trim().to_string()
}

/// Reads BMEcat text `xml`. Only articles classified by an ECLASS system keep their class.
pub fn read(xml: &str) -> Result<Catalog, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("Not an XML file: {e}"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "BMECAT" {
        return Err("Not a BMEcat file".into());
    }
    let languages: Vec<String> = root
        .descendants()
        .filter(|n| n.has_tag_name("LANGUAGE") && n.ancestors().any(|a| a.has_tag_name("HEADER")))
        .map(|n| language(&text(&n)))
        .filter(|l| !l.is_empty())
        .collect();
    let default_lang = languages.first().cloned().unwrap_or_default();
    let mut catalog = Catalog {
        release: String::new(),
        languages,
        articles: Vec::new(),
    };
    for item in root
        .descendants()
        .filter(|n| n.has_tag_name("PRODUCT") || n.has_tag_name("ARTICLE"))
    {
        let mut a = Article::default();
        for n in item.descendants().filter(|n| n.is_element()) {
            let name = match n.tag_name().name() {
                // BMEcat 1.2 names the supplier's number SUPPLIER_AID.
                "SUPPLIER_AID" => "SUPPLIER_PID",
                other => other,
            };
            if !FIELDS.contains(&name) {
                continue;
            }
            let lang = if TEXTS.contains(&name) {
                n.attributes()
                    .find(|a| a.name() == "lang")
                    .map_or_else(|| default_lang.clone(), |a| language(a.value()))
            } else {
                String::new()
            };
            a.fields
                .entry(name.to_string())
                .or_insert_with(BTreeMap::new)
                .entry(lang)
                .or_insert_with(|| text(&n));
        }
        for f in item
            .descendants()
            .filter(|n| n.has_tag_name("PRODUCT_FEATURES") || n.has_tag_name("ARTICLE_FEATURES"))
        {
            let system = f
                .children()
                .find(|c| c.has_tag_name("REFERENCE_FEATURE_SYSTEM_NAME"))
                .map(|c| text(&c))
                .unwrap_or_default();
            // An aspect is a feature group of its own: its identifier is no class number.
            if system.to_uppercase().contains("ECLASS") {
                let class = f
                    .children()
                    .find(|c| c.has_tag_name("REFERENCE_FEATURE_GROUP_ID"))
                    .and_then(|c| seized_core::eclass::class_digits(&text(&c)));
                if let Some(c) = class {
                    a.class = c;
                }
                if catalog.release.is_empty() {
                    catalog.release = system
                        .trim_start_matches(|c: char| !c.is_ascii_digit())
                        .to_string();
                }
            }
            // The features' own numbers are unique within their group only.
            let group = a.features.len();
            for feature in f.descendants().filter(|c| c.has_tag_name("FEATURE")) {
                let child = |tag: &str| {
                    feature
                        .children()
                        .find(|c| c.has_tag_name(tag))
                        .map(|c| text(&c))
                        .unwrap_or_default()
                };
                // Advanced names a property by a template, Basic by FNAME alone.
                let template = feature
                    .children()
                    .find(|c| c.has_tag_name("FTEMPLATE"))
                    .unwrap_or(feature);
                let of_template = |tag: &str| {
                    template
                        .children()
                        .find(|c| c.has_tag_name(tag))
                        .map(|c| text(&c))
                        .unwrap_or_default()
                };
                let (id, label) = (of_template("FT_ID"), of_template("FT_NAME"));
                let own = child("FNAME");
                let number = |tag: &str| match child(tag).as_str() {
                    "" | "-1" => String::new(),
                    n => format!("{group}.{n}"),
                };
                a.features.push(Feature {
                    id: number("FID"),
                    parent: number("FPARENT_ID"),
                    order: child("FORDER").parse().unwrap_or(0),
                    label: if label.is_empty() { own.clone() } else { label },
                    name: if id.is_empty() { own } else { id },
                    values: feature
                        .children()
                        .filter(|c| c.has_tag_name("FVALUE"))
                        .map(|c| text(&c))
                        .collect(),
                    unit: child("FUNIT"),
                });
            }
        }
        catalog.articles.push(a);
    }
    Ok(catalog)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<BMECAT version="2005">
  <HEADER><CATALOG><LANGUAGE>deu</LANGUAGE><LANGUAGE>eng</LANGUAGE></CATALOG></HEADER>
  <T_NEW_CATALOG>
    <PRODUCT>
      <SUPPLIER_PID>4711</SUPPLIER_PID>
      <PRODUCT_DETAILS>
        <DESCRIPTION_SHORT lang="deu">Schütz</DESCRIPTION_SHORT>
        <DESCRIPTION_SHORT lang="eng">Contactor</DESCRIPTION_SHORT>
        <MANUFACTURER_NAME>ACME</MANUFACTURER_NAME>
        <MANUFACTURER_PID>AC-4711</MANUFACTURER_PID>
      </PRODUCT_DETAILS>
      <PRODUCT_FEATURES>
        <REFERENCE_FEATURE_SYSTEM_NAME>ECLASS-13.0</REFERENCE_FEATURE_SYSTEM_NAME>
        <REFERENCE_FEATURE_GROUP_ID>27371001</REFERENCE_FEATURE_GROUP_ID>
        <FEATURE><FNAME>0173-1#02-AAB123#005</FNAME><FVALUE>400</FVALUE><FVALUE>690</FVALUE><FUNIT>V</FUNIT></FEATURE>
      </PRODUCT_FEATURES>
    </PRODUCT>
    <ARTICLE><SUPPLIER_AID>4712</SUPPLIER_AID><ARTICLE_DETAILS><DESCRIPTION_SHORT>Relais</DESCRIPTION_SHORT></ARTICLE_DETAILS></ARTICLE>
  </T_NEW_CATALOG>
</BMECAT>"#;

    #[test]
    fn products_articles_languages_and_features_are_read() {
        let c = read(CATALOG).unwrap();
        assert_eq!(c.languages, ["de", "en"]);
        assert_eq!(c.release, "13.0");
        assert_eq!(c.articles.len(), 2);
        let a = &c.articles[0];
        assert_eq!(a.class, "27371001");
        assert_eq!(a.fields["SUPPLIER_PID"][""], "4711");
        assert_eq!(a.fields["DESCRIPTION_SHORT"]["en"], "Contactor");
        assert_eq!(a.fields["MANUFACTURER_NAME"][""], "ACME");
        assert_eq!(a.features[0].values, ["400", "690"]);
        assert_eq!(a.features[0].unit, "V");
        // BMEcat 1.2: the AID is the part number; a text without lang is the first language.
        let b = &c.articles[1];
        assert_eq!(b.fields["SUPPLIER_PID"][""], "4712");
        assert_eq!(b.fields["DESCRIPTION_SHORT"]["de"], "Relais");
        assert!(read("<x/>").is_err());
    }

    #[test]
    fn advanced_features_keep_their_blocks() {
        let c = read(
            r#"<BMECAT><T_NEW_CATALOG><PRODUCT><SUPPLIER_PID>1</SUPPLIER_PID>
<PRODUCT_FEATURES><REFERENCE_FEATURE_SYSTEM_NAME>ECLASS-12.0</REFERENCE_FEATURE_SYSTEM_NAME>
<REFERENCE_FEATURE_GROUP_ID>27-14-11-20</REFERENCE_FEATURE_GROUP_ID></PRODUCT_FEATURES>
<PRODUCT_FEATURES><REFERENCE_FEATURE_SYSTEM_NAME>ECLASS-12.0</REFERENCE_FEATURE_SYSTEM_NAME>
<REFERENCE_FEATURE_GROUP_ID>0173-1#01-ADN228#012</REFERENCE_FEATURE_GROUP_ID>
<FEATURE><FTEMPLATE><FT_ID>0173-1#02-AAZ558#001</FT_ID><FT_NAME>Connection</FT_NAME></FTEMPLATE>
<VALUE_IDREF>0173-1#01-AGG393#001</VALUE_IDREF><FORDER>2</FORDER><FID>4321</FID><FPARENT_ID>-1</FPARENT_ID></FEATURE>
<FEATURE><FTEMPLATE><FT_ID>0173-1#02-AAZ559#001</FT_ID><FT_NAME>Connection identifier</FT_NAME></FTEMPLATE>
<FVALUE>A1</FVALUE><FPARENT_ID>4321</FPARENT_ID></FEATURE></PRODUCT_FEATURES>
</PRODUCT></T_NEW_CATALOG></BMECAT>"#,
        )
        .unwrap();
        let a = &c.articles[0];
        assert_eq!(a.class, "27141120", "the aspect is no class");
        let [block, name] = &a.features[..] else {
            panic!("{:?}", a.features)
        };
        assert_eq!((block.order, block.parent.as_str()), (2, ""));
        assert_eq!(name.parent, block.id);
        assert_eq!(name.label, "Connection identifier");
        assert_eq!(name.values, ["A1"]);
    }
}
