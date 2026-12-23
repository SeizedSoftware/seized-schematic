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
        .map(|n| text(&n))
        .filter(|l| !l.is_empty())
        .collect();
    let default_lang = languages.first().cloned().unwrap_or_default();
    let mut catalog = Catalog {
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
                n.attribute("lang").unwrap_or(&default_lang).to_string()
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
            if system.to_uppercase().contains("ECLASS")
                && let Some(c) = f
                    .children()
                    .find(|c| c.has_tag_name("REFERENCE_FEATURE_GROUP_ID"))
            {
                a.class = text(&c);
            }
            for feature in f.children().filter(|c| c.has_tag_name("FEATURE")) {
                let child = |tag: &str| {
                    feature
                        .children()
                        .find(|c| c.has_tag_name(tag))
                        .map(|c| text(&c))
                        .unwrap_or_default()
                };
                a.features.push(Feature {
                    name: child("FNAME"),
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
        assert_eq!(c.languages, ["deu", "eng"]);
        assert_eq!(c.articles.len(), 2);
        let a = &c.articles[0];
        assert_eq!(a.class, "27371001");
        assert_eq!(a.fields["SUPPLIER_PID"][""], "4711");
        assert_eq!(a.fields["DESCRIPTION_SHORT"]["eng"], "Contactor");
        assert_eq!(a.fields["MANUFACTURER_NAME"][""], "ACME");
        assert_eq!(a.features[0].values, ["400", "690"]);
        assert_eq!(a.features[0].unit, "V");
        // BMEcat 1.2: the AID is the part number; a text without lang is the first language.
        let b = &c.articles[1];
        assert_eq!(b.fields["SUPPLIER_PID"][""], "4712");
        assert_eq!(b.fields["DESCRIPTION_SHORT"]["deu"], "Relais");
        assert!(read("<x/>").is_err());
    }
}
