//! Templates generating pages of model views, 2D drilling views and copper unfolds (P3D-054):
//! which items get a page, where the pages go, and how the views on them look.

use serde::{Deserialize, Serialize};

use crate::filter::Filter;
use crate::form::{DescriptionElement, DescriptionInput, Form};
use crate::identifier::Block;
use crate::model_view::{self as mv, Kind, Settings, Style};
use crate::object::{Document, Object, ObjectId};
use crate::page::NaturalKey;
use crate::placement3d as p3;
use crate::report::Sorting;
use crate::trade::Trade;
use crate::value::DisplayFormat;
use seized_geom::view3d::Viewpoint;
use seized_geom::{Rect, pt};

pub const SETTING: &str = "project.model_view.templates";
/// On a view: the template that generated it.
pub const TEMPLATE_KEY: &str = "model_view_template";

/// A page description or a view's: typed, or put together from elements.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Description {
    pub text: String,
    pub automatic: bool,
    pub format: Vec<DescriptionElement>,
}

/// What an automatic description starts out as: the kind of view and the item's name.
pub fn standard_format() -> Vec<DescriptionElement> {
    vec![
        DescriptionElement::PageType,
        DescriptionElement::Separator {
            text: " ".into(),
            length: 0,
        },
        DescriptionElement::HeaderName { length: 0 },
    ]
}

/// The elements an automatic description is put together from.
pub fn description_kinds() -> Vec<DescriptionElement> {
    DescriptionElement::kinds()
        .into_iter()
        .filter(|e| {
            matches!(
                e,
                DescriptionElement::PageType
                    | DescriptionElement::HeaderName { .. }
                    | DescriptionElement::HeaderProperty { .. }
                    | DescriptionElement::Separator { .. }
            )
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Template {
    pub kind: Kind,
    /// The number of the first page generated, and that page's structure identifiers by
    /// block key.
    pub start_page: u32,
    pub structure: Vec<(String, String)>,
    /// A page for each basic item that passes; without a filter one for each layout space.
    pub filter: Option<Filter>,
    /// The properties the basic items are sorted by, the first the primary key.
    pub sorting: Vec<String>,
    /// Of the items on a basic item, a model view shows those that pass.
    pub functions: Option<Filter>,
    /// The trade of the pages.
    pub trade: Option<Trade>,
    pub view_description: Description,
    pub description: Description,
    /// The structure identifiers a page takes from its basic item.
    pub page_sorting: Sorting,
    /// A window, symbol or page macro with the page's contents and a view, whose format the
    /// generated views take; empty: the format below.
    pub macro_file: String,
    /// The viewpoint's code (top, front, …).
    pub viewpoint: String,
    /// The style code (AUTO-045).
    pub style: i64,
    /// The view's frame on the page: lower left corner and size, mm.
    pub frame: (f64, f64, f64, f64),
    pub labeling: String,
    pub dimensioning: String,
}

impl Default for Template {
    fn default() -> Self {
        Template {
            kind: Kind::ModelView,
            start_page: 1,
            structure: Vec::new(),
            filter: None,
            sorting: Vec::new(),
            functions: None,
            trade: None,
            view_description: Description::default(),
            description: Description::default(),
            page_sorting: Sorting::default(),
            macro_file: String::new(),
            viewpoint: "front".into(),
            style: Style::HiddenLines.code(),
            // Above the title block of an A3 page.
            frame: (20.0, 55.0, 380.0, 225.0),
            labeling: String::new(),
            dimensioning: String::new(),
        }
    }
}

/// What one page is generated for: a basic item, or a layout space as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub space: ObjectId,
    pub item: Option<ObjectId>,
}

impl Match {
    pub fn object<'d>(&self, doc: &'d Document) -> Option<&'d Object> {
        doc.get(self.item.unwrap_or(self.space))
    }

    /// Its name in the layout space navigator.
    fn name(&self, doc: &Document) -> String {
        match self.object(doc) {
            Some(o) if self.item.is_some() => crate::devices3d::label(doc, o),
            Some(o) => o.text(crate::layout_space::NAME_KEY).to_string(),
            None => String::new(),
        }
    }
}

/// `o` as filters test it.
fn tested(o: &Object) -> Object {
    if o.class == crate::function::CLASS {
        crate::filter::function_object(o)
    } else {
        o.clone()
    }
}

impl Template {
    /// What the template generates pages for, in their order.
    pub fn matches(&self, doc: &Document, fmt: &DisplayFormat) -> Vec<Match> {
        let mut out = Vec::new();
        for space in crate::layout_space::layout_spaces(doc) {
            let space = space.id;
            let items = match self.kind {
                Kind::CopperUnfold => crate::copper_unfold::selectable(doc, space),
                _ => p3::items_in(doc, space),
            };
            let Some(filter) = &self.filter else {
                // Without copper there is nothing to unfold.
                if self.kind != Kind::CopperUnfold || !items.is_empty() {
                    out.push(Match { space, item: None });
                }
                continue;
            };
            let passing = items
                .into_iter()
                .filter(|o| filter.matches(&tested(o), fmt));
            out.extend(passing.map(|o| Match {
                space,
                item: Some(o.id),
            }));
        }
        if !self.sorting.is_empty() {
            let keys: std::collections::HashMap<_, Vec<String>> = out
                .iter()
                .map(|m| {
                    let o = m.object(doc).map(tested);
                    let value = |k: &String| {
                        let v = o.as_ref().and_then(|o| o.get(k.trim()));
                        v.map(|v| v.display(fmt)).unwrap_or_default()
                    };
                    let id = m.item.unwrap_or(m.space);
                    (id, self.sorting.iter().map(value).collect())
                })
                .collect();
            out.sort_by_cached_key(|m| {
                let values = &keys[&m.item.unwrap_or(m.space)];
                values
                    .iter()
                    .map(|v| NaturalKey::new(v))
                    .collect::<Vec<_>>()
            });
        }
        out
    }

    /// The view settings for the page of `m`, `base` those of the macro's view.
    pub fn settings(
        &self,
        doc: &Document,
        m: Match,
        base: Option<Settings>,
        fmt: &DisplayFormat,
    ) -> Settings {
        let mut s = base.unwrap_or_else(|| {
            let mut s = Settings::new(m.space);
            s.viewpoint = Viewpoint::from_code(&self.viewpoint).unwrap_or(Viewpoint::Front);
            s.style = Style::from_code(self.style).unwrap_or(Style::HiddenLines);
            s.labeling = self.labeling.clone();
            s.dimensioning = self.dimensioning.clone();
            s.set_kind(self.kind);
            s
        });
        s.space = m.space;
        s.items = match (m.item, self.kind) {
            (Some(item), _) => vec![item],
            // An unfold names what it unfolds.
            (None, Kind::CopperUnfold) => {
                let all = crate::copper_unfold::selectable(doc, m.space);
                let rails = all.into_iter().filter(|o| crate::copper::is(o));
                rails.map(|o| o.id).collect()
            }
            (None, _) => Vec::new(),
        };
        s.moved.clear();
        s.name.clear();
        s.description = self.describe(&self.view_description, doc, m, fmt);
        if let (Kind::ModelView, Some(filter)) = (self.kind, &self.functions) {
            s.selection.clear();
            s.hidden = mv::selectable(doc, &s)
                .into_iter()
                .filter(|o| Some(o.id) != m.item && !filter.matches(&tested(o), fmt))
                .map(|o| o.id)
                .collect();
        }
        s
    }

    /// Description `d` of the page or view of `m`.
    pub fn describe(
        &self,
        d: &Description,
        doc: &Document,
        m: Match,
        fmt: &DisplayFormat,
    ) -> String {
        if !d.automatic {
            return d.text.clone();
        }
        let mut form = Form::new("", self.kind.label());
        form.page_description = d.format.clone();
        let input = DescriptionInput {
            headers: vec![(m.name(doc), m.object(doc))],
            first: String::new(),
            last: String::new(),
        };
        form.page_description(&input, fmt)
    }

    /// The structure identifiers of the page of `m`: the start page's, with those the page
    /// sorting takes from the item.
    pub fn structure_of(&self, doc: &Document, m: Match) -> Vec<(Block, String)> {
        let mut out: Vec<(Block, String)> = self
            .structure
            .iter()
            .filter_map(|(k, v)| Some((Block::from_key(k)?, v.clone())))
            .collect();
        let Some(o) = m.object(doc) else { return out };
        for key in &self.page_sorting.blocks {
            let Some(block) = Block::from_key(key) else {
                continue;
            };
            let depth = self.page_sorting.depths.get(key).copied();
            let value = depth.unwrap_or_default().cut(o.text(block.key()));
            out.retain(|(b, _)| *b != block);
            if !value.is_empty() {
                out.push((block, value));
            }
        }
        out
    }

    /// The views the project already has for `m` (AUTO-038: REPLACEEXISTING): those template
    /// `name` generated, and those that show the same in the same way. A frozen view is left
    /// out: it must not change.
    pub fn existing<'a>(
        &self,
        doc: &'a Document,
        name: &str,
        m: Match,
        fmt: &DisplayFormat,
    ) -> Vec<&'a Object> {
        let wanted = self.settings(doc, m, None, fmt);
        mv::views(doc)
            .into_iter()
            .filter(|o| !mv::frozen(o))
            .filter(|o| {
                let made = !name.is_empty() && o.text(TEMPLATE_KEY) == name;
                Settings::of(o).is_some_and(|s| {
                    Kind::of(&s) == self.kind
                        && s.space == m.space
                        && s.items == wanted.items
                        && (made
                            || o.text(TEMPLATE_KEY).is_empty() && s.viewpoint == wanted.viewpoint)
                })
            })
            .collect()
    }

    pub fn frame(&self) -> Rect {
        let (x, y, dx, dy) = self.frame;
        Rect {
            min: pt(x, y),
            max: pt(x + dx.max(1.0), y + dy.max(1.0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::filter::{Criterion, Operator, Row};
    use crate::value::Value;
    use seized_geom::model3d::{Model, Quat, Rigid};
    use seized_geom::view3d::v3;

    fn filter(key: &str, value: &str) -> Option<Filter> {
        Some(Filter {
            rows: vec![Row::Criterion(Criterion::new(key, Operator::Equal, value))],
        })
    }

    fn fmt() -> DisplayFormat {
        let settings = crate::settings::Settings::default();
        DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"))
    }

    /// A layout space with three mounting panels, named C, A and B.
    fn project() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let mut space = Object::new(crate::layout_space::CLASS);
        let name = crate::layout_space::NAME_KEY;
        space
            .props
            .insert_raw(name, 0, Value::Text("Cabinet".into()));
        let id = space.id;
        s.commit("space", vec![Change::Insert(space)]).unwrap();
        let mut store = |_m: &Model| Ok("0".repeat(64));
        for (n, name) in ["C", "A", "B"].into_iter().enumerate() {
            let at = Rigid {
                translation: v3(1000.0 * n as f64, 0.0, 0.0),
                rotation: Quat::IDENTITY,
            };
            let size = (600.0, 800.0, 3.0);
            let (panel, c) =
                crate::mechanics3d::mounting_panel(&s.doc, &[], id, &at, size, &mut store).unwrap();
            s.commit("panel", c).unwrap();
            let named = Change::set(panel, p3::NAME_KEY, Value::Text(name.into()));
            s.commit("name", vec![named]).unwrap();
        }
        (s, id)
    }

    #[test]
    fn a_template_makes_a_sorted_page_per_panel_and_describes_it() {
        // P3D-054 AC (the core part): three panels, three pages.
        let (s, space) = project();
        let fmt = fmt();
        let t = Template {
            filter: filter(crate::function::DEFINITION_KEY, "Mounting panel"),
            sorting: vec![p3::NAME_KEY.into()],
            description: Description {
                automatic: true,
                format: vec![
                    DescriptionElement::PageType,
                    DescriptionElement::Separator {
                        text: " ".into(),
                        length: 0,
                    },
                    DescriptionElement::HeaderProperty {
                        key: p3::NAME_KEY.into(),
                    },
                ],
                ..Description::default()
            },
            ..Template::default()
        };
        let m = t.matches(&s.doc, &fmt);
        let described: Vec<String> = m
            .iter()
            .map(|m| t.describe(&t.description, &s.doc, *m, &fmt))
            .collect();
        assert_eq!(described, ["Model view A", "Model view B", "Model view C"]);
        let settings = t.settings(&s.doc, m[0], None, &fmt);
        assert_eq!(settings.items, [m[0].item.unwrap()]);
        // No filter: the layout space as a whole; one that nothing passes: nothing.
        let whole = Template::default().matches(&s.doc, &fmt);
        assert_eq!(whole, [Match { space, item: None }]);
        let none = Template {
            filter: filter(p3::NAME_KEY, "Z"),
            ..Template::default()
        };
        assert!(none.matches(&s.doc, &fmt).is_empty());
        // Of the space as a whole, only the functions asked for.
        let only = Template {
            functions: filter(p3::NAME_KEY, "B"),
            ..Template::default()
        };
        assert_eq!(only.settings(&s.doc, whole[0], None, &fmt).hidden.len(), 2);
        // Templates round-trip through the schemes' TOML.
        let mut all: crate::numbering::Schemes<Template> = Default::default();
        let scheme = crate::numbering::Scheme {
            description: String::new(),
            value: t.clone(),
        };
        all.insert("Panels".into(), scheme);
        let back: crate::numbering::Schemes<Template> =
            crate::numbering::read_schemes(&crate::numbering::write_schemes(&all));
        assert_eq!(back["Panels"].value, t);
    }

    #[test]
    fn a_page_takes_the_identifiers_its_sorting_names_from_the_item() {
        let (mut s, _) = project();
        let fmt = fmt();
        let mut t = Template {
            filter: filter(p3::NAME_KEY, "A"),
            structure: vec![(Block::DocumentType.key().into(), "MV".into())],
            ..Template::default()
        };
        t.page_sorting.blocks = vec![Block::LocationDesignation.key().into()];
        let depth = crate::report::Depth::Main;
        let key = Block::LocationDesignation.key().to_string();
        t.page_sorting.depths.insert(key.clone(), depth);
        let m = t.matches(&s.doc, &fmt)[0];
        let place = Change::set(m.item.unwrap(), &key, Value::Text("S1.2".into()));
        s.commit("place", vec![place]).unwrap();
        assert_eq!(
            t.structure_of(&s.doc, m),
            [
                (Block::DocumentType, "MV".to_string()),
                (Block::LocationDesignation, "S1".to_string())
            ]
        );
    }
}
