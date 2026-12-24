//! The settings exchange file (ADR-0100; spec API-026, API-029, AUTO-049): settings as XML,
//! for the ExportSettings and ImportSettings actions and the script API. The settings stores
//! themselves stay TOML (ADR-0005).
//!
//! ```xml
//! <Settings version="1" product="Seized Schematic">
//!   <user>
//!     <module name="gui">
//!       <setting name="language" type="string"><value>de</value></setting>
//!     </module>
//!   </user>
//! </Settings>
//! ```
//!
//! A setting's path is its category (the layer), the module, up to ten levels and its name:
//! `user.graphics.input_box.transparency` is category `user`, module `graphics`, level
//! `input_box`, setting `transparency`; a setting with no module sits in its category. Each value of an indexed setting is one `value`
//! element, in index order. See `docs/settings-exchange.md`.

use seized_core::settings::{
    AddMode, Declaration, DeclaredKind, Layer, SettingDef, SettingType, Settings, value_text,
};
use seized_core::value::Value;

use crate::management::xml_escape;

/// The format version written and the newest read.
pub const FORMAT_VERSION: u32 = 1;
/// The deepest path below the module (API-026: up to ten levels, then the setting).
const MAX_LEVELS: usize = 10;

/// How an import treats the settings the file holds (AUTO-049).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportOption {
    /// Only settings without a value of their own take the file's.
    Insert,
    /// The file's values replace the settings' values.
    Update,
    /// The file's settings replace the settings entirely: values beyond the file's for an
    /// indexed setting go too.
    Overwrite,
}

impl ImportOption {
    pub fn from_key(key: &str) -> Option<ImportOption> {
        match key.to_ascii_uppercase().as_str() {
            "INSERT" => Some(ImportOption::Insert),
            "UPDATE" => Some(ImportOption::Update),
            "OVERWRITE" => Some(ImportOption::Overwrite),
            _ => None,
        }
    }
}

/// The category element of a layer; `install` is read as the station.
fn category(layer: Layer) -> &'static str {
    match layer {
        Layer::Company => "company",
        Layer::Station => "station",
        Layer::User => "user",
        Layer::Project => "project",
    }
}

fn layer_of(category: &str) -> Option<Layer> {
    Some(match category {
        "company" => Layer::Company,
        "station" | "install" => Layer::Station,
        "user" => Layer::User,
        "project" => Layer::Project,
        _ => return None,
    })
}

/// The exchange type of a setting.
fn type_name(d: &SettingDef) -> &'static str {
    match d.kind {
        SettingType::Bool => "bool",
        SettingType::Int { .. } | SettingType::ProjectGroup => "int",
        SettingType::Dec | SettingType::Length => "double",
        _ => "string",
    }
}

/// The `range` of a setting (API-026): a choice's keys `a/b`, an integer's `from/to`.
fn range(d: &SettingDef) -> Option<String> {
    match d.kind {
        SettingType::Choice(keys) => Some(keys.join("/")),
        SettingType::Int { min, max } => Some(format!("{min}/{max}")),
        _ => None,
    }
}

/// Whether setting path `path` lies in node `node`: the node itself or below it.
fn in_node(path: &str, node: &str) -> bool {
    node.is_empty() || path == node || path.starts_with(&format!("{node}."))
}

/// The settings of `layers` under node `node` (a path prefix such as `user.gui`; empty: all of
/// them) as an exchange file, with their current values, defaults included.
pub fn export(settings: &Settings, layers: &[Layer], node: &str) -> Result<String, String> {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Settings version=\"{FORMAT_VERSION}\" product=\"Seized Schematic {}\">\n",
        env!("CARGO_PKG_VERSION")
    );
    for layer in layers {
        let defs: Vec<&SettingDef> = settings
            .registry
            .layer(*layer)
            .filter(|d| in_node(d.path, node))
            .collect();
        if defs.is_empty() {
            continue;
        }
        out.push_str(&format!("  <{}>\n", category(*layer)));
        // Settings sorted by path keep each module and level together; the open elements are
        // closed when the next path leaves them.
        let mut open: Vec<&str> = Vec::new();
        for d in defs {
            let parts: Vec<&str> = d.path.split('.').skip(1).collect();
            let Some((name, nodes)) = parts.split_last() else {
                continue;
            };
            // A setting directly under its category (`user.templates_dir`) has no module.
            if nodes.len() > MAX_LEVELS + 1 {
                return Err(format!("'{}' is deeper than {MAX_LEVELS} levels", d.path));
            }
            let common = open
                .iter()
                .zip(nodes.iter())
                .take_while(|(a, b)| a == b)
                .count();
            while open.len() > common {
                let depth = open.len();
                open.pop();
                out.push_str(&format!(
                    "{}</{}>\n",
                    "  ".repeat(depth + 1),
                    if depth == 1 { "module" } else { "level" }
                ));
            }
            for n in &nodes[common..] {
                open.push(n);
                out.push_str(&format!(
                    "{}<{} name=\"{}\">\n",
                    "  ".repeat(open.len() + 1),
                    if open.len() == 1 { "module" } else { "level" },
                    xml_escape(n)
                ));
            }
            let indent = "  ".repeat(open.len() + 2);
            out.push_str(&format!(
                "{indent}<setting name=\"{}\" type=\"{}\"",
                xml_escape(name),
                type_name(d)
            ));
            if let Some(r) = range(d) {
                out.push_str(&format!(" range=\"{}\"", xml_escape(&r)));
            }
            if !d.description.is_empty() {
                out.push_str(&format!(" info=\"{}\"", xml_escape(d.description)));
            }
            out.push('>');
            let count = settings.count(d.path).map_err(|e| e.to_string())?;
            for i in 0..count {
                let v = settings.get_at(d.path, i).map_err(|e| e.to_string())?;
                out.push_str(&format!("<value>{}</value>", xml_escape(&value_text(v))));
            }
            out.push_str("</setting>\n");
        }
        while open.pop().is_some() {
            let depth = open.len() + 1;
            out.push_str(&format!(
                "{}</{}>\n",
                "  ".repeat(depth + 1),
                if depth == 1 { "module" } else { "level" }
            ));
        }
        out.push_str(&format!("  </{}>\n", category(*layer)));
    }
    out.push_str("</Settings>\n");
    Ok(out)
}

/// One setting of an exchange file: its path and its values as text, in index order.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub layer: Layer,
    pub path: String,
    pub values: Vec<String>,
    /// The setting as the file declares it (its type and range), for settings declared by
    /// code that the importing side does not know yet (ADR-0100).
    pub declaration: Option<Declaration>,
}

/// The declaration a `setting` element's `type` and `range` describe.
fn declaration(kind: Option<&str>, range: Option<&str>, values: usize) -> Option<Declaration> {
    let mut d = Declaration::new(DeclaredKind::from_key(kind?)?);
    if let Some(r) = range.filter(|r| !r.is_empty()) {
        match d.kind {
            DeclaredKind::Int => {
                let (min, max) = r.split_once('/')?;
                d.range = Some((min.trim().parse().ok()?, max.trim().parse().ok()?));
            }
            DeclaredKind::String => d.allowed = r.split('/').map(str::to_string).collect(),
            _ => {}
        }
    }
    d.indexed = values > 1;
    Some(d)
}

/// The settings an exchange file holds. A newer format version is refused.
pub fn read(xml: &str) -> Result<Vec<Entry>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("not a settings file: {e}"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "Settings" {
        return Err("not a settings file".into());
    }
    let version: u32 = root
        .attribute("version")
        .and_then(|v| v.parse().ok())
        .ok_or("the settings file has no format version")?;
    if version > FORMAT_VERSION {
        return Err(format!(
            "the settings file was written by a newer version (format {version})"
        ));
    }
    let mut out = Vec::new();
    for cat in root.children().filter(roxmltree::Node::is_element) {
        let Some(layer) = layer_of(cat.tag_name().name()) else {
            return Err(format!("unknown category '{}'", cat.tag_name().name()));
        };
        collect(cat, layer, category(layer).to_string(), 0, &mut out)?;
    }
    Ok(out)
}

fn collect(
    node: roxmltree::Node<'_, '_>,
    layer: Layer,
    path: String,
    depth: usize,
    out: &mut Vec<Entry>,
) -> Result<(), String> {
    for c in node.children().filter(roxmltree::Node::is_element) {
        let name = c
            .attribute("name")
            .ok_or_else(|| format!("a {} without a name", c.tag_name().name()))?;
        let here = format!("{path}.{name}");
        match c.tag_name().name() {
            "module" | "level" => {
                if depth > MAX_LEVELS {
                    return Err(format!("'{here}' is deeper than {MAX_LEVELS} levels"));
                }
                collect(c, layer, here, depth + 1, out)?;
            }
            "setting" => {
                let values: Vec<String> = c
                    .children()
                    .filter(|v| v.has_tag_name("value"))
                    .map(|v| v.text().unwrap_or("").to_string())
                    .collect();
                out.push(Entry {
                    layer,
                    path: here,
                    declaration: declaration(
                        c.attribute("type"),
                        c.attribute("range"),
                        values.len(),
                    ),
                    values,
                })
            }
            other => return Err(format!("unexpected element '{other}'")),
        }
    }
    Ok(())
}

/// What an import did: how many settings it applied, and why it left out the others.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Imported {
    pub applied: usize,
    pub rejected: Vec<String>,
}

/// Applies the `entries` under `node` (empty: all of them) with `option` (AUTO-049). Project
/// settings are applied only with `project`, and only they then.
pub fn apply(
    settings: &mut Settings,
    entries: &[Entry],
    node: &str,
    option: ImportOption,
    project: bool,
) -> Imported {
    let mut out = Imported::default();
    for e in entries.iter().filter(|e| in_node(&e.path, node)) {
        if (e.layer == Layer::Project) != project {
            continue;
        }
        // Settings declared by code come with the file: an unknown one is declared, and
        // OVERWRITE replaces the definition of a known one (ADR-0100).
        let known = settings.registry.get(&e.path).is_some();
        if let Some(decl) = &e.declaration
            && (!known
                || (option == ImportOption::Overwrite && settings.registry.is_declared(&e.path)))
            && let Err(x) = settings.add(&e.path, decl, AddMode::Overwrite)
        {
            out.rejected.push(x.to_string());
            continue;
        }
        let Some(d) = settings.registry.get(&e.path).cloned() else {
            out.rejected.push(format!("{}: unknown setting", e.path));
            continue;
        };
        if d.layer != e.layer {
            out.rejected
                .push(format!("{}: belongs to another category", e.path));
            continue;
        }
        let values: Result<Vec<Value>, String> = e
            .values
            .iter()
            .map(|t| d.parse_text(t).map_err(|x| x.to_string()))
            .collect();
        let values = match values {
            Ok(v) if !v.is_empty() => v,
            Ok(_) => {
                out.rejected.push(format!("{}: no value", e.path));
                continue;
            }
            Err(x) => {
                out.rejected.push(x);
                continue;
            }
        };
        if option == ImportOption::Insert && settings.stored(&e.path, 0) {
            continue;
        }
        // The setting becomes exactly the file's values (UPDATE and OVERWRITE alike).
        let result = settings
            .set_values(&e.path, values)
            .map_err(|x| x.to_string());
        match result {
            Ok(()) => out.applied += 1,
            Err(x) => out.rejected.push(x),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::settings::SettingsRegistry;

    #[test]
    fn an_export_reads_back_into_identical_settings() {
        // API-026 acceptance: re-importing an export reproduces identical settings.
        let mut s = Settings::new(SettingsRegistry::standard());
        s.set("user.gui.language", Value::Text("de".into()))
            .unwrap();
        s.set("user.graphics.input_box_transparency", Value::Int(40))
            .unwrap();
        let xml = export(&s, &[Layer::User, Layer::Station, Layer::Company], "").unwrap();
        assert!(xml.contains(r#"<module name="gui">"#), "{}", &xml[..400]);
        assert!(xml.contains(r#"<setting name="language" type="string""#));
        let entries = read(&xml).unwrap();
        let mut fresh = Settings::new(SettingsRegistry::standard());
        let done = apply(&mut fresh, &entries, "", ImportOption::Update, false);
        assert!(done.rejected.is_empty(), "{:?}", done.rejected);
        for layer in [Layer::User, Layer::Station, Layer::Company] {
            for d in s.registry.layer(layer) {
                assert_eq!(s.get(d.path), fresh.get(d.path), "{}", d.path);
            }
        }
    }

    #[test]
    fn settings_declared_by_code_travel_with_the_file() {
        // ADR-0100: the importing side declares the settings it does not know from their
        // type and range; OVERWRITE replaces a declaration, UPDATE keeps it.
        use seized_core::settings::{AddMode, Declaration, DeclaredKind};
        let mut s = Settings::new(SettingsRegistry::standard());
        let mut colour = Declaration::new(DeclaredKind::String);
        colour.allowed = vec!["red".into(), "green".into()];
        s.add("user.demo.colour", &colour, AddMode::Insert).unwrap();
        s.set("user.demo.colour", Value::Text("red".into()))
            .unwrap();
        let mut n = Declaration::new(DeclaredKind::Int);
        n.range = Some((0, 9));
        n.indexed = true;
        s.add("user.demo.n", &n, AddMode::Insert).unwrap();
        s.set_at("user.demo.n", 0, Value::Int(4)).unwrap();
        s.set_at("user.demo.n", 1, Value::Int(5)).unwrap();
        let xml = export(&s, &[Layer::User], "user.demo").unwrap();
        let entries = read(&xml).unwrap();

        let mut fresh = Settings::new(SettingsRegistry::standard());
        let done = apply(&mut fresh, &entries, "", ImportOption::Update, false);
        assert!(done.rejected.is_empty(), "{:?}", done.rejected);
        assert_eq!(fresh.text("user.demo.colour"), "red");
        assert!(
            fresh
                .set("user.demo.colour", Value::Text("blue".into()))
                .is_err()
        );
        assert_eq!(fresh.get_at("user.demo.n", 1).unwrap(), &Value::Int(5));
        assert!(fresh.set("user.demo.n", Value::Int(10)).is_err());

        // A narrower declaration on this side: UPDATE keeps it, OVERWRITE takes the file's.
        let mut narrow = Declaration::new(DeclaredKind::String);
        narrow.allowed = vec!["red".into()];
        fresh
            .add("user.demo.colour", &narrow, AddMode::Overwrite)
            .unwrap();
        apply(&mut fresh, &entries, "", ImportOption::Update, false);
        assert!(
            fresh
                .set("user.demo.colour", Value::Text("green".into()))
                .is_err()
        );
        apply(&mut fresh, &entries, "", ImportOption::Overwrite, false);
        fresh
            .set("user.demo.colour", Value::Text("green".into()))
            .unwrap();
    }

    #[test]
    fn insert_keeps_what_is_set_and_update_replaces_it() {
        // AUTO-049 acceptance: an export imported with INSERT adds what is missing and keeps
        // what exists; API-029: imported with UPDATE it restores a changed value.
        let mut s = Settings::new(SettingsRegistry::standard());
        s.set("user.gui.language", Value::Text("de".into()))
            .unwrap();
        s.set("user.gui.command_bar", Value::Text("menu".into()))
            .unwrap();
        let entries = read(&export(&s, &[Layer::User], "user").unwrap()).unwrap();
        let mut other = Settings::new(SettingsRegistry::standard());
        other
            .set("user.gui.language", Value::Text("fr".into()))
            .unwrap();
        apply(&mut other, &entries, "user", ImportOption::Insert, false);
        assert_eq!(other.text("user.gui.language"), "fr", "kept");
        assert_eq!(other.text("user.gui.command_bar"), "menu", "added");
        apply(
            &mut other,
            &entries,
            "user.gui",
            ImportOption::Update,
            false,
        );
        assert_eq!(other.text("user.gui.language"), "de", "restored");
        // A newer format and a foreign root are refused.
        assert!(read(r#"<Settings version="99"></Settings>"#).is_err());
        assert!(read("<Other/>").is_err());
    }
}
