//! The production-assistance package (MFG-020, ADR-0295): what of a project guides the
//! assembly of its rails, ducts and wiring in another application. The archive holds
//! `package.json` (the layout spaces and pages with their properties, and the files of each
//! layout space) and `connections.json` (every routed connection); beside them per layout
//! space the placements as AutomationML and a 3D graphics file.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::device_tag::Completion;
use crate::layout_space as ls;
use crate::object::{Document, Object, ObjectId};
use crate::page::{PageRef, PageStructure};
use crate::placement3d as p3;
use crate::prod_order::Wire;
use crate::props::class;
use crate::value::Value;
use seized_geom::model3d::Rigid;

/// What `package.json` starts with, so that a reader knows the file.
pub const FORMAT: &str = "seized-production-package";
pub const VERSION: u32 = 1;

/// The properties of an object by their keys, `key[2]` for the further values of a property.
pub type Properties = BTreeMap<String, String>;

/// `package.json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Package {
    pub format: &'static str,
    pub version: u32,
    pub project: String,
    /// When it was written, seconds since 1970.
    pub written: i64,
    pub layout_spaces: Vec<Space>,
    pub pages: Vec<Page>,
}

/// A layout space of the package.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Space {
    pub name: String,
    pub properties: Properties,
    /// Its files in the archive.
    pub placements_file: String,
    pub graphics_file: String,
}

/// A schematic page of the package.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page {
    /// With its structure identifiers.
    pub name: String,
    pub properties: Properties,
}

/// A placed item of a layout space, for its AutomationML file.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// Its id in the project, the same in every package.
    pub id: ObjectId,
    pub name: String,
    pub device_tag: String,
    pub part: String,
    pub definition: String,
    /// The length of a rail or duct, mm; 0 for the others.
    pub length: f64,
    /// Where it stands in the layout space.
    pub at: Rigid,
}

/// The values of `o` a person can read: no geometry, no empty text.
fn properties(o: &Object) -> Properties {
    o.props
        .iter()
        .filter(|(_, _, v)| !matches!(v, Value::Shape(_)))
        .map(|(key, slot, _)| {
            let name = if slot == 0 {
                key.to_string()
            } else {
                format!("{key}[{slot}]")
            };
            (name, crate::route3d::property_text(o, key, slot))
        })
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

/// The folder of layout space `k` named `name` in the archive: numbered, because names may
/// differ only in characters a file name cannot have.
fn folder(k: usize, name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    format!("layout_spaces/{}_{safe}", k + 1)
}

/// `package.json` of project `doc` named `project` for the layout spaces `spaces` and the
/// pages `pages`, written at `written`.
pub fn package(
    doc: &Document,
    project: &str,
    spaces: &[ObjectId],
    pages: &[ObjectId],
    st: &PageStructure,
    written: i64,
) -> Package {
    Package {
        format: FORMAT,
        version: VERSION,
        project: project.to_string(),
        written,
        layout_spaces: spaces
            .iter()
            .filter_map(|id| doc.get(*id))
            .enumerate()
            .map(|(k, o)| {
                let name = o.text(ls::NAME_KEY).to_string();
                let folder = folder(k, &name);
                Space {
                    name,
                    properties: properties(o),
                    placements_file: format!("{folder}/placements.aml"),
                    graphics_file: format!("{folder}/graphics.gltf"),
                }
            })
            .collect(),
        pages: pages
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|o| o.class == class::PAGE)
            .map(|o| Page {
                name: PageRef(o).full_name(st),
                properties: properties(o),
            })
            .collect(),
    }
}

/// The connections of `doc` routed in `spaces`, with their ways and ends.
pub fn connections(doc: &Document, c: &Completion, spaces: &[ObjectId]) -> Vec<Wire> {
    let names: Vec<&str> = spaces
        .iter()
        .filter_map(|id| doc.get(*id))
        .map(|o| o.text(ls::NAME_KEY))
        .collect();
    crate::prod_project::from_project(doc, c, "")
        .connections
        .into_iter()
        .filter(|w| {
            w.route
                .as_ref()
                .is_some_and(|r| names.contains(&r.space.as_str()))
        })
        .collect()
}

/// Every item placed in layout space `space`.
pub fn placements(doc: &Document, space: ObjectId, c: &Completion) -> Vec<Placement> {
    p3::items_in(doc, space)
        .into_iter()
        .map(|o| Placement {
            id: o.id,
            name: crate::devices3d::label(doc, o),
            device_tag: if o.text(crate::identifier::Block::Device.key()).is_empty() {
                String::new()
            } else {
                crate::prod_project::full_tag(doc, o, c)
            },
            part: p3::part_of(doc, o)
                .map(|p| p.text(crate::parts::NUMBER_KEY).to_string())
                .unwrap_or_default(),
            definition: o.text(crate::function::DEFINITION_KEY).to_string(),
            length: crate::format::number(o, crate::mechanics3d::LENGTH_KEY).unwrap_or(0.0),
            at: p3::world(doc, o),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_tell_names_apart_that_no_file_can() {
        assert_eq!(folder(0, "S1"), "layout_spaces/1_S1");
        assert_eq!(folder(1, "A/1"), "layout_spaces/2_A_1");
        assert_eq!(folder(2, "../A:1"), "layout_spaces/3____A_1");
    }
}
