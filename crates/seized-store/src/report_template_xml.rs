//! Report templates as XML (T5.25; spec RPT-031), to carry them to other projects:
//! `<report_templates><template name=… type=… active=…><start>…</start>
//! <structure block=…>…</structure><form>…</form><settings>…</settings><project_filter>…</project_filter><source_project>…</source_project></template>…`.
//! The report settings are their JSON form, as report blocks keep them.

use seized_core::report_template::Template;

use crate::management::xml_escape;

/// Templates as an XML document.
pub fn to_xml(templates: &[Template]) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<report_templates>\n");
    for t in templates {
        out.push_str(&format!(
            "  <template name=\"{}\" type=\"{}\" active=\"{}\">\n",
            xml_escape(&t.name),
            xml_escape(&t.report_type),
            t.active
        ));
        out.push_str(&format!("    <start>{}</start>\n", xml_escape(&t.start)));
        for (block, value) in &t.structure {
            out.push_str(&format!(
                "    <structure block=\"{}\">{}</structure>\n",
                xml_escape(block),
                xml_escape(value)
            ));
        }
        out.push_str(&format!("    <form>{}</form>\n", xml_escape(&t.form)));
        let settings = serde_json::to_string(&t.settings).expect("report settings serialize");
        out.push_str(&format!(
            "    <settings>{}</settings>\n",
            xml_escape(&settings)
        ));
        // RPT-030: the project filter, as JSON.
        if let Some(f) = &t.project_filter {
            let f = serde_json::to_string(f).expect("filters serialize");
            out.push_str(&format!(
                "    <project_filter>{}</project_filter>\n",
                xml_escape(&f)
            ));
        }
        // RPT-034: the source project's path.
        if !t.source_project.is_empty() {
            out.push_str(&format!(
                "    <source_project>{}</source_project>\n",
                xml_escape(&t.source_project)
            ));
        }
        out.push_str("  </template>\n");
    }
    out.push_str("</report_templates>\n");
    out
}

/// The templates of an XML document written by [`to_xml`].
pub fn from_xml(text: &str) -> Result<Vec<Template>, String> {
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if root.tag_name().name() != "report_templates" {
        return Err("not a report templates file".into());
    }
    let child = |n: roxmltree::Node, tag: &str| {
        n.children()
            .find(|c| c.has_tag_name(tag))
            .and_then(|c| c.text())
            .unwrap_or("")
            .to_string()
    };
    root.children()
        .filter(|n| n.has_tag_name("template"))
        .map(|n| {
            let report_type = n.attribute("type").unwrap_or("").to_string();
            if report_type.is_empty() {
                return Err("a template without a report type".to_string());
            }
            let settings = child(n, "settings");
            let filter = child(n, "project_filter");
            Ok(Template {
                project_filter: if filter.is_empty() {
                    None
                } else {
                    Some(serde_json::from_str(&filter).map_err(|e| e.to_string())?)
                },
                name: n.attribute("name").unwrap_or("").to_string(),
                report_type,
                active: n.attribute("active") != Some("false"),
                start: child(n, "start"),
                structure: n
                    .children()
                    .filter(|c| c.has_tag_name("structure"))
                    .map(|c| {
                        (
                            c.attribute("block").unwrap_or("").to_string(),
                            c.text().unwrap_or("").to_string(),
                        )
                    })
                    .collect(),
                form: child(n, "form"),
                source_project: child(n, "source_project"),
                settings: if settings.is_empty() {
                    Default::default()
                } else {
                    serde_json::from_str(&settings).map_err(|e| e.to_string())?
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_round_trip_through_xml() {
        // RPT-031 acceptance: exported and imported, the same settings.
        let mut t = Template {
            name: "0001 <main>".into(),
            report_type: "parts_list".into(),
            start: "=A1/10".into(),
            form: "Parts & more".into(),
            active: false,
            // RPT-034: the source project travels with the template.
            source_project: "/projects/Plant <A>.ssch".into(),
            ..Default::default()
        };
        t.structure = vec![("functional_assignment".into(), "A1".into())];
        t.settings.description = Some("Parts \"quoted\"".into());
        t.settings.page_break = vec!["functional_assignment".into()];
        let other = Template {
            name: "0002".into(),
            report_type: "device_tag_list".into(),
            ..Default::default()
        };
        let all = vec![t, other];
        assert_eq!(from_xml(&to_xml(&all)).unwrap(), all);
        assert!(from_xml("<favorites/>").is_err());
    }
}
