//! The project exchange file (PRJ-010, PRJ-011, AUTO-027, AUTO-030): a whole project as
//! XML a text editor can change. It holds the objects with their properties (values as
//! the JSON the database stores), the project settings and the files of the data folder
//! (hexadecimal). Importing makes a new project from it, with fresh object ids.

use std::fmt::Write as _;
use std::path::Path;

use seized_core::object::{Document, Object, ObjectId, PropertyBag};
use seized_core::value::Value;

use crate::basic_project::{CopyScope, CreateOptions, Source, create_from, source_of};
use crate::project_file::{Environment, OpenProject, ProjectError, Result};

/// The file extension of project exchange files.
pub const EXT: &str = "sschx";
/// The format version written.
const VERSION: &str = "1";

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

fn bad(e: impl std::fmt::Display) -> ProjectError {
    ProjectError::BadProjectFile(e.to_string())
}

/// The project at `project` as exchange XML (PRJ-010).
pub fn export(project: &Path) -> Result<String> {
    let src = source_of(project, true)?;
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<project-exchange version=\"{VERSION}\">\n  <settings>\n"
    );
    for (k, v) in &src.settings {
        let _ = writeln!(
            out,
            "    <setting key=\"{}\">{}</setting>",
            escape(k),
            escape(v)
        );
    }
    out.push_str("  </settings>\n  <objects>\n");
    for o in src.doc.iter() {
        let parent = o
            .parent
            .map(|p| format!(" parent=\"{p}\""))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "    <object id=\"{}\" class=\"{}\"{parent}>",
            o.id,
            escape(&o.class)
        );
        for (key, slot, value) in o.props.iter() {
            let json = serde_json::to_string(value).map_err(bad)?;
            let _ = writeln!(
                out,
                "      <property key=\"{}\" slot=\"{slot}\">{}</property>",
                escape(key),
                escape(&json)
            );
        }
        out.push_str("    </object>\n");
    }
    out.push_str("  </objects>\n  <files>\n");
    for (path, data) in &src.files {
        let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
        let _ = writeln!(out, "    <file path=\"{}\">{hex}</file>", escape(path));
    }
    out.push_str("  </files>\n</project-exchange>\n");
    Ok(out)
}

fn id(text: &str) -> Result<ObjectId> {
    text.parse()
        .map(ObjectId)
        .map_err(|_| bad(format!("'{text}' is not an object id")))
}

/// The source a project exchange `xml` describes.
fn parse(xml: &str) -> Result<Source> {
    let doc = roxmltree::Document::parse(xml).map_err(bad)?;
    let root = doc.root_element();
    if !root.has_tag_name("project-exchange") {
        return Err(bad("not a project exchange file"));
    }
    let mut out = Document::new();
    let mut settings = Vec::new();
    let mut files = Vec::new();
    for n in root.descendants().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "setting" => settings.push((
                n.attribute("key").unwrap_or_default().to_string(),
                n.text().unwrap_or_default().to_string(),
            )),
            "object" => {
                let mut props = PropertyBag::default();
                for p in n.children().filter(|c| c.has_tag_name("property")) {
                    let key = p.attribute("key").unwrap_or_default();
                    let slot: u16 = p.attribute("slot").unwrap_or("0").parse().map_err(bad)?;
                    let value: Value = serde_json::from_str(p.text().unwrap_or_default())
                        .map_err(|e| bad(format!("property {key}: {e}")))?;
                    props.insert_raw(key, slot, value);
                }
                out.insert(Object {
                    id: id(n.attribute("id").unwrap_or_default())?,
                    class: n.attribute("class").unwrap_or_default().to_string(),
                    parent: n.attribute("parent").map(id).transpose()?,
                    props,
                });
            }
            "file" => {
                let hex = n.text().unwrap_or_default().trim();
                let data = (0..hex.len())
                    .step_by(2)
                    .map(|i| {
                        hex.get(i..i + 2)
                            .and_then(|b| u8::from_str_radix(b, 16).ok())
                    })
                    .collect::<Option<Vec<u8>>>()
                    .ok_or_else(|| bad("a file is not hexadecimal"))?;
                files.push((n.attribute("path").unwrap_or_default().to_string(), data));
            }
            _ => {}
        }
    }
    Ok(Source {
        doc: out,
        settings,
        files,
        template: None,
        // A new project, not the exported one again: fresh ids, as a copy gets.
        keep_ids: false,
    })
}

/// A new project `<dir>/<name>` from project exchange `xml` (PRJ-011).
pub fn import(xml: &str, dir: &Path, name: &str, env: &dyn Environment) -> Result<OpenProject> {
    let source = parse(xml)?;
    create_from(
        dir,
        name,
        &source,
        &CreateOptions::default(),
        CopyScope::Entire,
        env,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_file::FixedEnv;
    use seized_core::command::Change;

    #[test]
    fn a_project_goes_out_and_comes_back_with_an_edited_description() {
        // PRJ-010 acceptance: export, change the description in the XML, import.
        let tmp = tempfile::tempdir().unwrap();
        let env = FixedEnv {
            user: "u".into(),
            host: "h".into(),
        };
        let mut p = crate::project_file::create(tmp.path(), "P", &env).unwrap();
        let root = p.root;
        p.session
            .commit(
                "d",
                vec![Change::set(root, "job_number", Value::Text("Old".into()))],
            )
            .unwrap();
        let path = p.path.clone();
        drop(p);
        let xml = export(&path).unwrap();
        assert!(xml.contains("Old"));
        let edited = xml.replace("Old", "New");
        let q = import(&edited, &tmp.path().join("b"), "B", &env).unwrap();
        assert_eq!(q.session.doc.get(q.root).unwrap().text("job_number"), "New");
        assert_ne!(q.root, root, "a project of its own");
    }
}
