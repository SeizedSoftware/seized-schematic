//! The schemes of model views (P3D-057): which items a view selects by itself, and which
//! properties label them. They are project settings; a view names the schemes it uses.

use serde::{Deserialize, Serialize};

use crate::arrangement::{Arrangement, PlacedProperty};
use crate::devices3d::Entry;
use crate::format::Choice;
use crate::numbering::{Schemes, read_schemes};
use crate::object::{Document, Object};
use crate::settings::Settings;
use crate::view_dimensions::Dimensioning;

pub const LABELING_SETTING: &str = "project.model_view.labeling_schemes";
pub const SELECTION_SETTING: &str = "project.model_view.selection_schemes";

/// The scheme that shows every item, and the one that labels every item as the view's Display
/// tab says. Every project has them.
pub const DEFAULT: &str = "Default";
/// The labeling scheme every project has that takes each item's properties from the layout
/// space.
pub const FROM_SPACE: &str = "From layout space";

/// Which items a row of a scheme is for: all that meet what is given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Items {
    /// The English label of an [`Entry`]; empty: of every kind.
    pub kind: String,
    /// The function definition, or the category it lies in; empty: any.
    pub definition: String,
}

/// The kinds of item a view can draw.
pub const KINDS: [Entry; 8] = [
    Entry::Enclosure,
    Entry::FrameProfile,
    Entry::WallPanel,
    Entry::Door,
    Entry::MountingPanel,
    Entry::Rail,
    Entry::WireDuct,
    Entry::PartPlacement,
];

impl Items {
    pub fn of_kind(e: Entry) -> Items {
        Items {
            kind: e.label().into(),
            definition: String::new(),
        }
    }

    pub fn matches(&self, o: &Object) -> bool {
        let definition = o.text(crate::function::DEFINITION_KEY);
        let below = definition
            .strip_prefix(self.definition.as_str())
            .is_some_and(|r| r.is_empty() || r.starts_with('/') || self.definition.is_empty());
        (self.kind.is_empty() || self.kind == Entry::of(o).label()) && below
    }
}

/// Item selection scheme (P3D-057): a view shows the items any row is for; every item without
/// rows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Selection {
    pub rows: Vec<Items>,
}

impl Selection {
    pub fn shows(&self, o: &Object) -> bool {
        self.rows.is_empty() || self.rows.iter().any(|r| r.matches(o))
    }
}

/// How the items of a labeling row are labelled.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LabelRow {
    #[serde(flatten)]
    pub items: Items,
    /// A property arrangement of the project; empty: the view's own (its Display tab).
    pub arrangement: String,
    /// The arrangement set in the layout space instead.
    pub from_space: bool,
}

/// Item labeling scheme (P3D-057): an item takes its first matching row, and has no label
/// without one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Labeling {
    pub rows: Vec<LabelRow>,
}

/// The project's schemes, the predefined ones included.
#[derive(Debug, Clone, Default)]
pub struct ViewSchemes {
    pub labeling: Schemes<Labeling>,
    pub selection: Schemes<Selection>,
    pub dimensioning: Schemes<Dimensioning>,
}

pub(crate) fn predefine<T>(all: &mut Schemes<T>, name: &str, value: T) {
    all.entry(name.into())
        .or_insert_with(|| crate::numbering::Scheme {
            description: String::new(),
            value,
        });
}

pub fn labeling_schemes(settings: &Settings) -> Schemes<Labeling> {
    let mut all = read_schemes(&settings.text(LABELING_SETTING));
    for (name, from_space) in [(DEFAULT, false), (FROM_SPACE, true)] {
        let row = LabelRow {
            from_space,
            ..LabelRow::default()
        };
        predefine(&mut all, name, Labeling { rows: vec![row] });
    }
    all
}

pub fn selection_schemes(settings: &Settings) -> Schemes<Selection> {
    let mut all = read_schemes(&settings.text(SELECTION_SETTING));
    predefine(&mut all, DEFAULT, Selection::default());
    all
}

impl ViewSchemes {
    pub fn of(settings: &Settings) -> ViewSchemes {
        ViewSchemes {
            labeling: labeling_schemes(settings),
            selection: selection_schemes(settings),
            dimensioning: crate::view_dimensions::schemes(settings),
        }
    }

    /// The dimensioning scheme `name`; none for no dimensions.
    pub fn dimensions(&self, name: &str) -> Option<&Dimensioning> {
        self.dimensioning.get(name).map(|s| &s.value)
    }

    /// Whether scheme `scheme` labels item `o` from its layout space.
    pub fn takes_space(&self, scheme: &str, o: &Object) -> bool {
        self.labeling
            .get(scheme)
            .and_then(|s| s.value.rows.iter().find(|r| r.items.matches(o)))
            .is_some_and(|r| r.from_space)
    }

    /// The arrangement labelling item `o` in a view with labeling scheme `scheme` (empty: no
    /// labels) and arrangement `own`. "From layout space" takes the one set at the item
    /// there, else the layout space's list of properties (P3D-057).
    pub fn arrangement(
        &self,
        doc: &Document,
        scheme: &str,
        own: &Arrangement,
        o: &Object,
    ) -> Option<Arrangement> {
        let rows = &self.labeling.get(scheme)?.value.rows;
        let row = rows.iter().find(|r| r.items.matches(o))?;
        if row.from_space {
            return crate::component::arrangements(doc, o).map(|a| a.shown);
        }
        if row.arrangement.is_empty() {
            return Some(own.clone());
        }
        crate::project_arrangements::for_symbol(doc, &crate::model_view::arrangement_subject())
            .into_iter()
            .find(|n| n.name == row.arrangement)
            .map(|n| n.arrangement())
    }
}

/// `keys` as one centred block, one below the other.
pub fn block(keys: &[&str]) -> Arrangement {
    let properties = keys
        .iter()
        .enumerate()
        .map(|(k, key)| {
            let mut p = PlacedProperty::of(&crate::symbol::Placeholder {
                property: key.to_string(),
                slot: 0,
                at: seized_geom::pt(0.0, 0.0),
                align: crate::text::Alignment::MiddleCentre.code(),
                angle: 0.0,
                rotated: None,
            });
            p.size = Some(2.5);
            p.docked = k > 0;
            p.centering = crate::arrangement::Centering::All.code();
            p.paragraph_spacing = 1.0;
            p
        })
        .collect();
    Arrangement {
        variant: crate::symbol::VariantName::A,
        properties,
    }
}

/// The arrangement layout space `space` labels its items with: its list of properties, one
/// below the other.
pub fn space_arrangement(space: &Object) -> Arrangement {
    let keys: Vec<&str> = space
        .text(crate::layout_space::LABELS_KEY)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    block(&keys)
}
