//! The macros and the template of the tutorial's schematic chapter (ECT-022, ECT-023), drawn
//! like the delivered content from the data in `tutorial/ecad/macros.toml`: a page with eight
//! sockets and a window macro per sensor kind, what is variable in them bound to a
//! placeholder object.

use std::collections::BTreeMap;
use std::path::Path;

use seized_core::PageType;
use seized_core::command::Change;
use seized_core::config_examples::disciplines as ex;
use seized_core::delivered_circuits::{Circuit, Drawing};
use seized_core::macros::{Kind, Variant};
use seized_core::object::{Document, ObjectId};
use seized_core::placeholder as ph;
use seized_core::value::Value;
use seized_geom::pt;

use crate::delivered_content::{draw, need_library, representation, state_in};
use crate::state::AppState;
use crate::template_conversion::WorkFolder;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Macros {
    circuit: Vec<Circuit>,
}

/// The folder of the macros that are whole pages (ECT-023).
const PAGES: &str = "Page";

/// Writes the template and the macros into model folder `models`, where the classes of
/// `T_Schematic` name them.
pub(crate) fn write(models: &Path) -> Result<(), String> {
    let macros: Macros = toml::from_str(include_str!("../tutorial/ecad/macros.toml"))
        .map_err(|e| format!("tutorial/ecad/macros.toml: {e}"))?;
    let work = WorkFolder::new()?;
    let mut s = state_in(&work.0);
    s.create_project(&work.0, "Feeder macros")?;
    for c in &macros.circuit {
        need_library(&mut s, &c.library)?;
    }
    // The template brings the libraries the macros draw with.
    s.save_basic_project(&models.join(ex::TEMPLATE))?;
    for (n, c) in macros.circuit.iter().enumerate() {
        let dir = models.join(ex::MACROS).join(&c.folder);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        write_macro(&mut s, c, n, &dir).map_err(|e| format!("{}: {e}", c.name))?;
    }
    Ok(())
}

fn write_macro(s: &mut AppState, c: &Circuit, n: usize, dir: &Path) -> Result<(), String> {
    let page_type =
        PageType::from_key(&c.page).ok_or_else(|| format!("no page type {}", c.page))?;
    let whole_page = c.folder == PAGES;
    // Each window macro is drawn under a function of its own, so equal DTs are different
    // devices; the page macro keeps its structure and has none.
    let function = if whole_page {
        String::new()
    } else {
        format!("F{n}")
    };
    let page = s.create_page("1", page_type, &c.description, &function, "")?;
    let none = BTreeMap::new();
    let d = Drawing {
        circuit: c,
        library: &c.library,
        offset: pt(0.0, 0.0),
        names: &none,
        letters: &none,
    };
    draw(s, page, &d)?;
    {
        let p = s.project.as_mut().ok_or("no project is open")?;
        let data = variables(&p.session.doc, page, whole_page)?;
        let at = d.handle();
        let (id, change) = ph::new(page, pt(at.x - 20.0, at.y - 20.0), &c.name, &data);
        let removed = Change::set(id, ph::REMOVE_AFTER_GENERATION_KEY, Value::Bool(true));
        p.session
            .commit("Placeholder", vec![change, removed])
            .map_err(|e| e.to_string())?;
    }
    let mut variant = Variant::new(c.letter);
    variant.representation = Some(representation(page_type).code());
    if whole_page {
        let file = dir.join(format!("{}.{}", c.name, Kind::Page.extension()));
        return s
            .write_page_macro(&[page], &file, &c.name, variant, true)
            .map_err(|e| e.to_string());
    }
    variant.description = c.description.clone();
    let elements: Vec<_> = {
        let doc = &s.session().ok_or("no project is open")?.doc;
        seized_core::graphics::elements(doc, page)
            .into_iter()
            .cloned()
            .collect()
    };
    let kind = Kind::Window;
    let file = dir.join(format!("{}.{}", c.name, kind.extension()));
    s.write_macro(
        page,
        &elements,
        &file,
        &c.name,
        kind,
        variant,
        d.handle(),
        true,
    )
    .map_err(|e| e.to_string())
}

/// The properties on page `page` (and, `with_page`, its own) whose value is a variable in
/// angle brackets, each bound to it (MAC-018).
fn variables(doc: &Document, page: ObjectId, with_page: bool) -> Result<ph::Data, String> {
    let own = doc.get(page).filter(|_| with_page);
    let mut data = ph::Data::default();
    for o in own.into_iter().chain(doc.children(page)) {
        for (key, slot, value) in o.props.iter() {
            let text = match value {
                Value::Text(t) => t.as_str(),
                Value::MlText(m) => m.0.values().next().map_or("", String::as_str),
                _ => continue,
            };
            if text.starts_with('<') && text.ends_with('>') {
                data.bind(o.id, key, slot, text)?;
            }
        }
    }
    Ok(data)
}
