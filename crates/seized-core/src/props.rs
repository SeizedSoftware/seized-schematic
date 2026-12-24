//! Property definitions and the property registry (ADR-0002).

use std::collections::BTreeMap;

use crate::units::UnitGroup;
use crate::value::{Value, ValueType};

/// How many numbered slots a property has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slots {
    /// A single value (stored in slot 0).
    Single,
    /// Slots `1..=n`.
    Fixed(u16),
    /// Slots `1..`, unbounded.
    Open,
}

impl Slots {
    pub fn accepts(self, slot: u16) -> bool {
        match self {
            Slots::Single => slot == 0,
            Slots::Fixed(n) => (1..=n).contains(&slot),
            Slots::Open => slot >= 1,
        }
    }
}

/// How property dialogs offer a value beyond its type.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Editor {
    /// Typed as its value type.
    #[default]
    Plain,
    /// One of these values, shown by name (stored values stay as they are).
    Choice(Vec<(Value, String)>),
    /// A colour number of the palette (UI-039).
    Color,
    /// A layer number, chosen by layer (PDAT-021).
    Layer,
    /// Typed freely, or picked from these values (EDT-057: free input with a list).
    Suggest(Vec<String>),
    /// A calendar date typed as `YYYY-MM-DD`, stored as a date-time (EDT-057).
    Date,
    /// A structure segment of the project, stored by its id (PRE-043).
    Segment,
}

/// Definition of one property of an object class.
#[derive(Debug, Clone, PartialEq)]
pub struct PropertyDef {
    /// `lower_snake_case`, unique within the class.
    pub key: String,
    /// Default English display name.
    pub name: String,
    pub value_type: ValueType,
    pub slots: Slots,
    /// Produced by the system; users, scripts and imports may not write it.
    pub read_only: bool,
    /// Grouping for property dialogs (tab / section).
    pub category: String,
    /// Short meaning (from the spec catalog).
    pub description: String,
    pub editor: Editor,
    /// Bookkeeping that means nothing to users (object ids, fingerprints): stored and
    /// validated like any property, but never listed for choosing or showing.
    pub internal: bool,
}

impl PropertyDef {
    pub fn new(key: &str, name: &str, value_type: ValueType) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            value_type,
            slots: Slots::Single,
            read_only: false,
            category: "General".into(),
            description: String::new(),
            editor: Editor::Plain,
            internal: false,
        }
    }

    /// Bookkeeping, not listed (see [`Self::internal`]).
    pub fn internal(mut self) -> Self {
        self.internal = true;
        self
    }

    pub fn editor(mut self, editor: Editor) -> Self {
        self.editor = editor;
        self
    }

    /// Offered as the choices of `C` (integer codes, shown by name).
    pub fn choices<C: crate::format::Choice>(self) -> Self {
        let list = C::choices()
            .into_iter()
            .map(|(code, name)| (Value::Int(code), name))
            .collect();
        self.editor(Editor::Choice(list))
    }

    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    pub fn slots(mut self, slots: Slots) -> Self {
        self.slots = slots;
        self
    }

    pub fn category(mut self, category: &str) -> Self {
        self.category = category.into();
        self
    }
}

/// All property definitions, per object class.
#[derive(Debug, Clone, Default)]
pub struct PropertyRegistry {
    classes: BTreeMap<String, BTreeMap<String, PropertyDef>>,
}

impl PropertyRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds or replaces a definition.
    pub fn define(&mut self, class: &str, def: PropertyDef) -> &mut Self {
        self.classes
            .entry(class.to_string())
            .or_default()
            .insert(def.key.clone(), def);
        self
    }

    /// Looks up a property of `class`, falling back to the shared base class `object`.
    pub fn get(&self, class: &str, key: &str) -> Option<&PropertyDef> {
        self.classes
            .get(class)
            .and_then(|m| m.get(key))
            .or_else(|| self.classes.get(class::OBJECT)?.get(key))
    }

    pub fn class(&self, class: &str) -> impl Iterator<Item = &PropertyDef> {
        self.classes.get(class).into_iter().flat_map(|m| m.values())
    }

    /// The definitions of `class` users see and choose from: [`Self::class`] without the
    /// internal ones.
    pub fn listed(&self, class: &str) -> impl Iterator<Item = &PropertyDef> {
        self.class(class).filter(|d| !d.internal)
    }

    pub fn classes(&self) -> impl Iterator<Item = &str> {
        self.classes.keys().map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.classes.values().map(BTreeMap::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The full catalog generated from the spec (T1.2) with the hand-written definitions
    /// layered on top, as an owned copy (a session keeps its own). Readers use
    /// [`PropertyRegistry::shared`].
    pub fn standard() -> Self {
        Self::shared().clone()
    }

    /// The standard registry, parsed once and borrowed: cloning it costs thousands of
    /// definitions, too much for every frame.
    pub fn shared() -> &'static Self {
        static CACHE: std::sync::OnceLock<PropertyRegistry> = std::sync::OnceLock::new();
        CACHE.get_or_init(|| {
            let mut r = Self::catalog().expect("bundled property catalog is valid");
            for (class, defs) in Self::builtin().classes {
                for (_, d) in defs {
                    r.define(&class, d);
                }
            }
            r.define_dimensions();
            r.mirror_deleted_page();
            r.mirror_definition_point();
            r.mirror_free_plc_address();
            r.mirror_topology();
            r.define_segments();
            r.define_panel_layout();
            r.define_sequence();
            r.define_multi_line();
            r.define_trades();
            r.define_harness();
            r.define_segment_templates();
            r.define_pct();
            crate::part_lists::define(&mut r);
            r.define_parts();
            r.define_interruption_messages();
            r.define_layout_spaces();
            r.mirror_thermal();
            r.mirror_computed();
            r.describe();
            r
        })
    }

    /// Definitions written here say how a property works; what it means stays the spec's,
    /// unless they tell it themselves.
    fn describe(&mut self) {
        let catalog = Self::catalog().expect("bundled property catalog is valid");
        for (class, defs) in &mut self.classes {
            for d in defs.values_mut().filter(|d| d.description.is_empty()) {
                if let Some(of) = catalog.get(class, &d.key) {
                    d.description.clone_from(&of.description);
                }
            }
        }
    }

    /// FLU-012: a definition point's multi-line pairs; the point a generated connection
    /// comes from.
    fn define_multi_line(&mut self) {
        use crate::multi_line as ml;
        self.define(
            crate::definition_point::CLASS,
            PropertyDef::new(ml::PAIRS_KEY, "Multi-line connections", ValueType::Text).internal(),
        );
        self.define(
            crate::connection::CLASS,
            PropertyDef::new(ml::DEFINED_AT_KEY, "Defined at", ValueType::Text).internal(),
        );
    }

    /// FLU-040: connection dimensions are text, not the catalogue's numbers: thread sizes
    /// such as "G3/4" are compared as written. Defined before the definition point mirrors
    /// the connection's data.
    fn define_dimensions(&mut self) {
        use crate::fluid_check as fc;
        for (class, key, name) in [
            (
                crate::function::CLASS,
                fc::ALL_KEY,
                "Connection dimension (all)",
            ),
            (
                crate::function::CLASS,
                fc::SOURCE_KEY,
                "Connection dimension source",
            ),
            (
                crate::function::CLASS,
                fc::TARGET_KEY,
                "Connection dimension target",
            ),
            (
                crate::connection::CLASS,
                fc::SOURCE_KEY,
                "Connection dimension source",
            ),
            (
                crate::connection::CLASS,
                fc::TARGET_KEY,
                "Connection dimension target",
            ),
        ] {
            let category = self
                .get(class, key)
                .map_or_else(|| "Data".to_string(), |d| d.category.clone());
            self.define(
                class,
                PropertyDef::new(key, name, ValueType::Text).category(&category),
            );
        }
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                crate::hose::CONFIGURATION_KEY,
                "Hose line configuration",
                ValueType::Text,
            )
            .internal(),
        );
    }

    /// CAB-070: functions join a wire harness or cable unit by name, as connections do.
    /// PRE-030…032 (ADR-0113): the template class, a segment's record of what its template
    /// filled, and pipe class and substance wherever the catalogue gives only one of them.
    /// PRE-044: the PCT type matrix's rows and columns, chosen by name.
    fn define_pct(&mut self) {
        use crate::pct;
        for key in [pct::IMPLEMENTATION_KEY, pct::SITE_KEY] {
            let Some(d) = self.get(crate::segments::CLASS, key).cloned() else {
                continue;
            };
            let d = if key == pct::IMPLEMENTATION_KEY {
                d.choices::<pct::Implementation>()
            } else {
                d.choices::<pct::Site>()
            };
            self.define(crate::segments::CLASS, d);
        }
    }

    fn define_segment_templates(&mut self) {
        use crate::segment_template as st;
        let c = st::CLASS;
        for (k, n) in [
            (st::NAME_KEY, "Identifying name"),
            (st::KIND_KEY, "Template kind"),
            (st::VALUES_KEY, "Template values"),
            (st::CHILDREN_KEY, "Subordinate templates"),
            (crate::segments::DEFINITION_KEY, "Segment definition"),
        ] {
            self.define(
                c,
                PropertyDef::new(k, n, ValueType::Text).category("Segment template"),
            );
        }
        self.define(
            c,
            PropertyDef::new(st::DESCRIPTION_KEY, "Description", ValueType::MlText)
                .category("Segment template"),
        );
        for (k, n) in [
            (st::NOMINAL_PRESSURE_KEY, "Nominal pressure level"),
            (st::MATERIAL_KEY, "Material"),
            (st::STANDARD_KEY, "Standard"),
        ] {
            self.define(
                crate::segments::CLASS,
                PropertyDef::new(k, n, ValueType::Text).category("Pipe class"),
            );
        }
        self.define(
            crate::segments::CLASS,
            PropertyDef::new(
                st::FILLED_KEY,
                "Values from the segment template",
                ValueType::Text,
            )
            .read_only()
            .category("Segment template"),
        );
        self.define(
            crate::segments::CLASS,
            PropertyDef::new(
                st::HELD_FILLED_KEY,
                "Data from the segment template",
                ValueType::Text,
            )
            .read_only()
            .category("Segment template"),
        );
        // Assignment goes through the template logic, never the property editor.
        if let Some(d) = self.get(crate::segments::CLASS, st::SEGMENT_KEY).cloned() {
            self.define(crate::segments::CLASS, d.read_only());
        }
        for key in [st::PIPE_CLASS_KEY, st::SUBSTANCE_KEY] {
            let Some(d) = self.get(crate::segments::CLASS, key).cloned() else {
                continue;
            };
            for class_ in [crate::function::CLASS, crate::connection::CLASS] {
                if self.get(class_, key).is_none() {
                    self.define(class_, d.clone());
                }
            }
        }
    }

    /// P3D-002: a layout space's description and structure identifiers.
    fn define_layout_spaces(&mut self) {
        use crate::layout_space as ls;
        self.define(
            ls::CLASS,
            PropertyDef::new(ls::NAME_KEY, "Layout space", ValueType::Text)
                .category("Layout space"),
        );
        self.define(
            ls::CLASS,
            PropertyDef::new(ls::DESCRIPTION_KEY, "Description", ValueType::Text)
                .category("Layout space"),
        );
        // P3D-044: the 3D macro a layout space of a macro project is.
        {
            use crate::macro3d::space as sp;
            for (key, label) in [
                (sp::NAME_KEY, "Name"),
                (sp::VARIANT_KEY, "Variant"),
                (sp::DESCRIPTION_KEY, "Description"),
                (sp::VERSION_KEY, "Version"),
                (sp::SOURCE_REFERENCE_KEY, "Source / reference"),
            ] {
                let p = PropertyDef::new(key, label, ValueType::Text).category("3D macro");
                self.define(ls::CLASS, p);
            }
            let source =
                PropertyDef::new(sp::SOURCE_PROJECT_KEY, "Source project", ValueType::Text)
                    .category("3D macro")
                    .read_only();
            self.define(ls::CLASS, source);
            for (key, label) in [
                (sp::HANDLE_KEY, "Handle"),
                (sp::DEFINITION_KEY, "Macro definition"),
            ] {
                let p = PropertyDef::new(key, label, ValueType::Text).internal();
                self.define(ls::CLASS, p);
            }
        }
        // 3D items (ADR-0120): the model and transform are internal, the name shown.
        use crate::assembly3d as a3;
        use crate::placement3d as p3;
        self.define(
            crate::function::CLASS,
            PropertyDef::new(p3::NAME_KEY, "Item name", ValueType::Text).category("3D"),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(p3::MODEL_KEY, "3D model", ValueType::Text).internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(p3::CORNER_KEY, "Corner of the device", ValueType::Text).internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(a3::NODE_KEY, "Assembly", ValueType::Bool).internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                a3::POSITIONS_KEY,
                "Positions of the assembly",
                ValueType::Text,
            )
            .internal(),
        );
        for key in p3::PLACEMENT_KEYS {
            self.define(
                crate::function::CLASS,
                PropertyDef::new(key, key, ValueType::Dec).internal(),
            );
        }
        // Enclosures, panels, rails and ducts (T8.5).
        use crate::mechanics3d as m3;
        self.define(
            crate::function::CLASS,
            PropertyDef::new(m3::GROUPING_KEY, "Grouping sign", ValueType::Text).category("3D"),
        );
        for (key, name) in [
            (m3::LENGTH_KEY, "Length"),
            (m3::PROFILE_WIDTH_KEY, "Profile width"),
            (m3::PROFILE_HEIGHT_KEY, "Profile height"),
        ] {
            self.define(
                crate::function::CLASS,
                PropertyDef::new(key, name, ValueType::Dec)
                    .category("3D")
                    .read_only(),
            );
        }
        self.define(
            crate::function::CLASS,
            PropertyDef::new(m3::LENGTH_KIND_KEY, "Length-variable item", ValueType::Text)
                .internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(m3::OUTLINE_KEY, "Outline", ValueType::Text).internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(m3::ENCLOSURE_SIZE_KEY, "Enclosure size", ValueType::Text).internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(m3::DOOR_SIZE_KEY, "Door size", ValueType::Text).internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                crate::catalogue3d::EQUIPMENT_KEY,
                "Part of the enclosure's equipment",
                ValueType::Bool,
            )
            .internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                crate::exchange3d::MISPLACED_KEY,
                "Incorrectly placed",
                ValueType::Bool,
            )
            .internal(),
        );
        // DEV-058: the 3D format, and a mounting panel's dimensions, read-only because
        // only Resize (a free panel's) writes them, with the model.
        self.define(
            crate::function::CLASS,
            PropertyDef::new(m3::TRANSPARENCY_KEY, "Transparency (%)", ValueType::Int)
                .category("Format (3D)"),
        );
        for (key, name) in m3::PANEL_SIZE_KEYS.iter().zip(["Width", "Height", "Depth"]) {
            self.define(
                crate::function::CLASS,
                PropertyDef::new(key, name, ValueType::Dec)
                    .category("Dimensions")
                    .read_only(),
            );
        }
        // MFG-023…027 (ADR-0127): bent busbars, their bundles.
        {
            use crate::{copper as cu, copper_rail as cr};
            self.define(
                crate::function::CLASS,
                PropertyDef::new(cu::COPPER_KEY, "Bent busbar", ValueType::Bool).internal(),
            );
            for (key, name, t) in [
                (cr::PATH_KEY, "Form", ValueType::Text),
                (cr::BEND_RADII_KEY, "Bending radii", ValueType::Text),
                (
                    crate::bending::CORRECTIONS_KEY,
                    "Bending corrections",
                    ValueType::Text,
                ),
                (cr::FRONT_KEY, "Front", ValueType::Text),
                (cr::STYLE_KEY, "Bending style", ValueType::Text),
                (cu::BUNDLE_KEY, "Copper bundle", ValueType::Text),
            ] {
                self.define(
                    crate::function::CLASS,
                    PropertyDef::new(key, name, t).category("Copper").internal(),
                );
            }
            for (key, name) in [
                (cr::RADIUS_KEY, "Bending radius"),
                (cr::WIDTH_KEY, "Width"),
                (cr::THICKNESS_KEY, "Depth"),
                (cr::DELIVERY_KEY, "Delivery length"),
                (crate::bending::LENGTH_KEY, "Unfolded length"),
            ] {
                // Written with the path by placing and reshaping only (ADR-0127): a value
                // typed here would leave the model behind.
                self.define(
                    crate::function::CLASS,
                    PropertyDef::new(key, name, ValueType::Dec)
                        .category("Copper")
                        .internal(),
                );
            }
            self.define(
                crate::function::CLASS,
                PropertyDef::new(cu::PREFABRICATED_KEY, "Prefabricated", ValueType::Bool)
                    .category("Copper"),
            );
            self.define(
                crate::function::CLASS,
                PropertyDef::new(
                    cu::MULTIPLE_KEY,
                    "Multiple cut-out possible",
                    ValueType::Bool,
                )
                .category("Copper"),
            );
            self.define(
                crate::function::CLASS,
                PropertyDef::new(cu::HELD_KEY, "Cut-outs taken over held", ValueType::Bool)
                    .internal(),
            );
            self.define(
                crate::logic3d::CLASS,
                PropertyDef::new(cu::SOURCES_KEY, "Cut-outs taken over from", ValueType::Text)
                    .internal(),
            );
            self.define(
                crate::drilling::CUTOUT_CLASS,
                PropertyDef::new(cu::TAKEN_KEY, "Taken over", ValueType::Bool).internal(),
            );
            self.define(
                cu::BUNDLE_CLASS,
                PropertyDef::new(cu::BUNDLE_NAME_KEY, "Name", ValueType::Text)
                    .category("Copper bundle"),
            );
            self.define(
                cu::BUNDLE_CLASS,
                PropertyDef::new(cu::BUNDLE_DESCRIPTION_KEY, "Description", ValueType::Text)
                    .category("Copper bundle"),
            );
            // Its full device tag.
            for b in crate::identifier::DEVICE_BLOCKS {
                self.define(
                    cu::BUNDLE_CLASS,
                    PropertyDef::new(b.key(), b.label(), ValueType::Text).category("Structure"),
                );
            }
            self.define(
                cu::BUNDLE_CLASS,
                PropertyDef::new(cu::BUNDLE_NUMBER_KEY, "Number", ValueType::Int)
                    .category("Copper bundle")
                    .read_only(),
            );
            self.define(
                crate::layout_space::CLASS,
                PropertyDef::new(cu::ACTIVE_KEY, "Active copper bundle", ValueType::Text)
                    .internal(),
            );
            // GED-050: the simplified view of a layout space.
            self.define(
                crate::layout_space::CLASS,
                PropertyDef::new(
                    crate::simplified3d::SPACE_KEY,
                    "Simplified representation",
                    ValueType::Bool,
                )
                .category("3D"),
            );
            // MFG-031: a bundle's mounting list.
            self.define(
                cu::BUNDLE_CLASS,
                PropertyDef::new(
                    crate::mounting_list::OUTPUT_KEY,
                    "Create mounting list",
                    ValueType::Bool,
                )
                .category("Copper bundle"),
            );
        }
        // MFG-041…043 (ADR-0142): thermal design on placements.
        {
            use crate::thermal as th;
            for (key, name, t) in [
                (th::FIELD_KEY, "Air-conditioning field", ValueType::Int),
                (
                    th::DEVICE_FIELD_KEY,
                    "Air-conditioning field (device)",
                    ValueType::Int,
                ),
                (
                    th::SIMULTANEITY_KEY,
                    "Simultaneity factor (device)",
                    ValueType::Dec,
                ),
                (th::CURRENT_KEY, "Operating current", ValueType::Dec),
                (th::LOSS_KEY, "Device power dissipation", ValueType::Dec),
            ] {
                let d = PropertyDef::new(key, name, t).category("Thermal design");
                let d = if key == th::LOSS_KEY {
                    d.read_only()
                } else {
                    d
                };
                self.define(crate::function::CLASS, d);
            }
            // MFG-045: an enclosure's calculated total weight.
            self.define(
                crate::function::CLASS,
                PropertyDef::new(
                    crate::enclosure_weight::TOTAL_KEY,
                    "Total weight",
                    ValueType::Dec,
                )
                .category("Thermal design")
                .read_only(),
            );
        }
        // MFG-002 (ADR-0126): whether an item is machined, and whether it needs holes in the
        // surface it is mounted on.
        for (key, name) in [
            (crate::machining::MACHINING_KEY, "Machining"),
            (
                crate::machining::REQUIRES_HOLES_KEY,
                "Item requires holes in mounting surface",
            ),
        ] {
            self.define(
                crate::function::CLASS,
                PropertyDef::new(key, name, ValueType::Bool).category("Machining"),
            );
        }
        // Placing devices (T8.6): hidden items and busbar system parts.
        use crate::busbars3d as bb;
        use crate::devices3d as d3;
        self.define(
            crate::function::CLASS,
            PropertyDef::new(d3::HIDDEN_KEY, "Hidden", ValueType::Bool).internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(bb::BUSBAR_ROLE_KEY, "Busbar system part", ValueType::Text).internal(),
        );
        for key in bb::BUSBAR_KEYS.into_iter().chain(bb::SUPPORT_KEYS) {
            self.define(
                crate::function::CLASS,
                PropertyDef::new(key, key, ValueType::Dec).internal(),
            );
        }
        // Connection points and routing paths (T8.7, ADR-0121).
        use crate::routing3d as r3;
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                r3::LOCAL_KEY,
                "Local connection point pattern",
                ValueType::Bool,
            )
            .category("Connection point pattern")
            // The connection point table changes it together with the points (ADR-0239).
            .internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                crate::point_pattern3d::RENAMED_KEY,
                "Connection point identities",
                ValueType::Text,
            )
            .internal(),
        );
        for key in r3::PATH_START_KEYS.into_iter().chain(r3::PATH_END_KEYS) {
            self.define(
                r3::PATH_CLASS,
                PropertyDef::new(key, key, ValueType::Dec).internal(),
            );
        }
        for (key, name) in [
            (r3::PATH_SECTION_KEY, "Routing path cross-section"),
            (r3::PATH_LENGTH_KEY, "Length"),
        ] {
            self.define(
                r3::PATH_CLASS,
                PropertyDef::new(key, name, ValueType::Dec).category("Routing path"),
            );
        }
        self.define(
            r3::PATH_CLASS,
            PropertyDef::new(
                r3::PATH_AUTOMATIC_LENGTH_KEY,
                "Length (automatic)",
                ValueType::Dec,
            )
            .category("Routing path")
            .read_only(),
        );
        self.define(
            ls::CLASS,
            PropertyDef::new(r3::SIGNATURE_KEY, "Routing network", ValueType::Text).internal(),
        );
        // 3D routing connections (T8.8): their layout space and polyline.
        for key in [crate::route3d::SPACE_KEY, crate::route3d::POINTS_KEY] {
            self.define(
                crate::routing::CLASS,
                PropertyDef::new(key, key, ValueType::Text).internal(),
            );
        }
        // P3D-044, PART-017: the part's 3D macro.
        self.define(
            crate::parts::CLASS,
            PropertyDef::new(
                crate::parts_tree::GRAPHIC_MACRO_KEY,
                "Graphical macro",
                ValueType::Text,
            ),
        );
        // P3D-046: a 3D placement with a mounting list of its own.
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                crate::mounting_list::OUTPUT_KEY,
                "Output in mounting list",
                ValueType::Bool,
            )
            .category("3D"),
        );
        // ADR-0124: model views and what they generate.
        {
            use crate::model_view as mv;
            for (key, label, t) in [
                (mv::NAME_KEY, "View name", ValueType::Text),
                (mv::DESCRIPTION_KEY, "Description", ValueType::Text),
                (mv::SPACE_KEY, "Layout space", ValueType::Text),
                (mv::ITEMS_KEY, "Basic items", ValueType::Text),
                (mv::VIEWPOINT_KEY, "Viewpoint", ValueType::Int),
                (mv::STYLE_KEY, "Style", ValueType::Int),
                (mv::SCALE_MODE_KEY, "Scale setting", ValueType::Int),
                (mv::SCALE_KEY, "Scale", ValueType::Dec),
                (mv::ROTATION_KEY, "Rotation", ValueType::Int),
                (mv::UPRIGHT_KEY, "Do not rotate texts", ValueType::Bool),
                (
                    mv::ALIGN_KEY,
                    "Apply viewpoint to mounting surface",
                    ValueType::Bool,
                ),
                (mv::FROZEN_KEY, "Frozen", ValueType::Bool),
                (mv::OFFSET_KEY, "Content offset", ValueType::Text),
                (mv::DRAWN_SCALE_KEY, "Drawn at scale 1:", ValueType::Dec),
                (mv::SIGNATURE_KEY, "Generated from", ValueType::Text),
                (mv::LABELING_KEY, "Item labeling", ValueType::Text),
                (mv::SELECTION_KEY, "Selection scheme", ValueType::Text),
                (mv::EDGE_WIDTH_KEY, "Edge width", ValueType::Coord),
                (
                    mv::BLACK_EDGES_KEY,
                    "Display item edges in black",
                    ValueType::Bool,
                ),
                (
                    mv::DIMENSIONING_KEY,
                    "Automatic dimensioning",
                    ValueType::Text,
                ),
                (mv::HIDDEN_KEY, "Hidden items", ValueType::Text),
                (mv::MOVED_KEY, "Moved property texts", ValueType::Text),
                (
                    crate::view_template::TEMPLATE_KEY,
                    "Template for model views",
                    ValueType::Text,
                ),
                (
                    mv::SUPPRESS_LEGEND_KEY,
                    "Suppress generation of enclosure legend",
                    ValueType::Bool,
                ),
                (mv::DRILLING_KEY, "Drilling view", ValueType::Bool),
                (
                    mv::SILHOUETTES_KEY,
                    "Display item silhouettes",
                    ValueType::Bool,
                ),
                (mv::LEGEND_FORM_KEY, "Legend form", ValueType::Text),
                (mv::UNFOLD_KEY, "Copper unfold", ValueType::Text),
            ] {
                let d = PropertyDef::new(key, label, t).category("Model view");
                let d = if matches!(
                    key,
                    mv::SIGNATURE_KEY
                        | mv::OFFSET_KEY
                        | mv::DRAWN_SCALE_KEY
                        | mv::SPACE_KEY
                        | mv::ITEMS_KEY
                        | mv::HIDDEN_KEY
                        | mv::MOVED_KEY
                ) {
                    d.internal()
                } else {
                    d
                };
                self.define(mv::CLASS, d);
            }
            self.define(
                mv::CLASS,
                PropertyDef::new(crate::graphics::GEOMETRY_KEY, "Geometry", ValueType::Shape)
                    .internal(),
            );
            for (key, label) in [
                (crate::arrangement::KEY, "Property arrangement"),
                (
                    crate::project_arrangements::REF_KEY,
                    "Property arrangement name",
                ),
            ] {
                self.define(
                    mv::CLASS,
                    PropertyDef::new(key, label, ValueType::Text)
                        .category("Model view")
                        .internal(),
                );
            }
            for c in [
                class::GRAPHICAL_ELEMENT,
                class::TEXT,
                class::DIMENSION,
                // MFG-018: a drilling view's cut-out records.
                crate::drilling::ITEM_CLASS,
            ] {
                self.define(
                    c,
                    PropertyDef::new(mv::OF_KEY, "Model view", ValueType::Text).internal(),
                );
            }
            self.define(
                class::TEXT,
                PropertyDef::new(mv::ITEM_KEY, "Model view item", ValueType::Text).internal(),
            );
            // MFG-030: which part of a copper unfold an element is.
            for c in [class::GRAPHICAL_ELEMENT, class::TEXT] {
                self.define(
                    c,
                    PropertyDef::new(
                        crate::copper_unfold::PART_KEY,
                        "Copper unfold part",
                        ValueType::Text,
                    )
                    .internal(),
                );
            }
            // ECM-055: the configurator component a generated layout space comes from.
            self.define(
                crate::layout_space::CLASS,
                PropertyDef::new(
                    "configurator_component",
                    "Configurator component",
                    ValueType::Text,
                )
                .category("Lifecycle"),
            );
            self.define(
                crate::layout_space::CLASS,
                PropertyDef::new(
                    crate::layout_space::LABELS_KEY,
                    "Item labeling",
                    ValueType::Text,
                )
                .category("3D"),
            );
        }
        // ADR-0134: route control.
        {
            use crate::route3d as rt;
            use crate::routing_aids3d as ra;
            for c in [
                crate::function::CLASS,
                crate::routing3d::PATH_CLASS,
                ra::RANGE_CLASS,
                ra::CUTOUT_CLASS,
                ra::ACCESSORY_CLASS,
                ra::CURVE_CLASS,
            ] {
                self.define(
                    c,
                    PropertyDef::new(
                        rt::FILTER_KEY,
                        "Layout space: connection filter",
                        ValueType::Text,
                    )
                    .category("3D"),
                );
                self.define(
                    c,
                    PropertyDef::new(
                        rt::FILTER_OFF_KEY,
                        "Layout space: connection filter off",
                        ValueType::Bool,
                    )
                    .category("3D"),
                );
            }
            for (key, name) in [
                (rt::ENTRY_KEY, "Entry point into the routing path network"),
                (
                    rt::ENTRY_TARGET_KEY,
                    "Entry point into the routing path network, target",
                ),
            ] {
                self.define(
                    crate::connection::CLASS,
                    PropertyDef::new(key, name, ValueType::Text).internal(),
                );
            }
            self.define(
                crate::connection::CLASS,
                PropertyDef::new(
                    crate::route_control3d::INSERTED_KEY,
                    "Inserted in the layout space",
                    ValueType::Bool,
                )
                .internal(),
            );
            // T8.19: net optimisation (ADR-0135).
            for (key, name) in [
                (
                    crate::net_chain::SUPERSEDED_KEY,
                    "Superseded by net optimisation",
                ),
                (crate::net_chain::CHAIN_KEY, "Net chain"),
            ] {
                self.define(
                    crate::connection::CLASS,
                    PropertyDef::new(key, name, ValueType::Bool).internal(),
                );
            }
            for (key, name) in [
                (rt::DIRECTION_KEY, "Routing direction source"),
                (rt::DIRECTION_TARGET_KEY, "Routing direction target"),
            ] {
                self.define(
                    crate::routing::CLASS,
                    PropertyDef::new(key, name, ValueType::Text).category("Routing"),
                );
            }
        }
        // ADR-0133: routing aids.
        {
            use crate::routing_aids3d as ra;
            self.define(
                ra::CURVE_CLASS,
                PropertyDef::new(ra::CURVE_POINTS_KEY, "Curve points", ValueType::Text).internal(),
            );
            // T8.20: free curves and piping runs (ADR-0136).
            use crate::free_route3d as fr;
            for c in [ra::CURVE_CLASS, fr::RUN_CLASS] {
                self.define(
                    c,
                    PropertyDef::new(
                        fr::CONNECTION_KEY,
                        "Freely routed connection",
                        ValueType::Text,
                    )
                    .internal(),
                );
            }
            self.define(
                fr::RUN_CLASS,
                PropertyDef::new(fr::RUN_POINTS_KEY, "Piping run points", ValueType::Text)
                    .internal(),
            );
            self.define(
                fr::RUN_CLASS,
                PropertyDef::new(fr::RADII_KEY, "Bend radii", ValueType::Text).internal(),
            );
            for c in [ra::RANGE_CLASS, ra::CUTOUT_CLASS, ra::ACCESSORY_CLASS] {
                self.define(
                    c,
                    PropertyDef::new(ra::FRAME_KEY, "Frame", ValueType::Text).internal(),
                );
                for (k, n) in ra::SIZE_KEYS.iter().zip(["Width", "Height", "Depth"]) {
                    self.define(c, PropertyDef::new(k, n, ValueType::Dec).category("Format"));
                }
            }
            self.define(
                ra::CUTOUT_CLASS,
                PropertyDef::new(ra::EXTRA_LENGTH_KEY, "Extra length", ValueType::Dec)
                    .category("Wiring cut-out"),
            );
            for (k, n, t) in [
                (ra::ACCESSORY_KIND_KEY, "Accessory", ValueType::Text),
                (ra::HOSTS_KEY, "Routing paths", ValueType::Text),
                (
                    ra::MIN_DIAMETER_KEY,
                    "Minimum bundle diameter",
                    ValueType::Dec,
                ),
                (
                    ra::MAX_DIAMETER_KEY,
                    "Maximum bundle diameter",
                    ValueType::Dec,
                ),
            ] {
                self.define(
                    ra::ACCESSORY_CLASS,
                    PropertyDef::new(k, n, t).category("Routing accessory"),
                );
            }
        }
        // T8.13: saved layout space views (ADR-0129).
        {
            use crate::saved_views3d as sv;
            for (key, label, t) in [
                (sv::TILE_KEY, "Tile", ValueType::Int),
                (sv::NAME_KEY, "Name", ValueType::Text),
                (sv::DESCRIPTION_KEY, "Description", ValueType::Text),
                (sv::CAMERA_KEY, "Camera", ValueType::Text),
                (sv::HIDDEN_ITEMS_KEY, "Hidden items", ValueType::Text),
                (sv::USE_ANGLE_KEY, "Viewing angle", ValueType::Bool),
                (sv::USE_VISIBILITY_KEY, "Visibility", ValueType::Bool),
                (
                    sv::HIGHLIGHTED_ITEMS_KEY,
                    "Highlighted items",
                    ValueType::Text,
                ),
                (
                    sv::USE_HIGHLIGHT_KEY,
                    "Highlighted permanently",
                    ValueType::Bool,
                ),
                (sv::USE_CUTTING_KEY, "Cutting planes", ValueType::Bool),
                (
                    crate::harness_cutting::VIEW_PLANES_KEY,
                    "Saved cutting planes",
                    ValueType::Text,
                ),
            ] {
                self.define(sv::CLASS, PropertyDef::new(key, label, t).internal());
            }
            // T10.82: work instructions (HPRJ-068).
            {
                use crate::harness_instructions as wi;
                for c in [wi::SCENARIO_CLASS, wi::STEP_CLASS] {
                    for (key, label, t) in [
                        (wi::NAME_KEY, "Name", ValueType::Text),
                        (wi::DETAILS_KEY, "Details", ValueType::Text),
                        (wi::ORDER_KEY, "Order", ValueType::Int),
                        (wi::DONE_KEY, "Done", ValueType::Bool),
                    ] {
                        self.define(c, PropertyDef::new(key, label, t).internal());
                    }
                }
                for (key, label) in [
                    (wi::CAMERA_KEY, "Camera"),
                    (wi::HIDDEN_KEY, "Hidden objects"),
                    (wi::HIGHLIGHTED_KEY, "Highlighted objects"),
                    (wi::CUTTING_KEY, "Cutting planes"),
                ] {
                    self.define(
                        wi::STEP_CLASS,
                        PropertyDef::new(key, label, ValueType::Text).internal(),
                    );
                }
                for key in wi::USE_KEYS {
                    self.define(
                        wi::STEP_CLASS,
                        PropertyDef::new(key, key, ValueType::Bool).internal(),
                    );
                }
            }
            // T10.82: a harness document's cutting planes and their switch (HPRJ-069).
            for (key, label, t) in [
                (
                    crate::harness_cutting::PLANES_KEY,
                    "Cutting planes",
                    ValueType::Text,
                ),
                (
                    crate::harness_cutting::ON_KEY,
                    "Cutting planes on",
                    ValueType::Bool,
                ),
            ] {
                self.define(
                    crate::harness_project::DOCUMENT_CLASS,
                    PropertyDef::new(key, label, t).internal(),
                );
            }
        }
        // T8.12: locked areas and legend items.
        self.define(
            crate::collision3d::LOCKED_CLASS,
            PropertyDef::new(crate::collision3d::LOCKED_KEY, "Area", ValueType::Text).internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                crate::collision3d::LEGEND_KEY,
                "Legend item",
                ValueType::Text,
            )
            .category("3D"),
        );
        // P3D-045: the settings of one placement.
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                crate::placement3d::ATTACHED_KEY,
                "Immovably attached to superior item",
                ValueType::Bool,
            )
            .category("3D"),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                crate::drilling::USED_PATTERN_KEY,
                "Used drilling pattern",
                ValueType::Text,
            )
            .category("3D"),
        );
        // T8.11: element groups of 3D items, with their handles, and auxiliary lines.
        for class in [crate::function::CLASS, crate::logic3d::CLASS] {
            self.define(
                class,
                PropertyDef::new(crate::edit3d::GROUP_KEY, "Group", ValueType::Text).internal(),
            );
        }
        for key in crate::edit3d::AUX_KEYS {
            self.define(
                crate::edit3d::AUX_CLASS,
                PropertyDef::new(key, key, ValueType::Dec).internal(),
            );
        }
        // ADR-0137: what each wire fabrication export wrote, per connection and machine.
        for key in [
            crate::wirefab::RECORD_CONNECTION_KEY,
            crate::wirefab::RECORD_MACHINE_KEY,
            crate::wirefab::RECORD_HASH_KEY,
            crate::wirefab::RECORD_SHAPE_KEY,
            crate::wirefab::RECORD_ROW_KEY,
        ] {
            self.define(
                crate::wirefab::RECORD_CLASS,
                PropertyDef::new(key, key, ValueType::Text).internal(),
            );
        }
        // RTE-004, RTE-006: termination part allocation and routing messages.
        self.define(
            crate::routing::CLASS,
            PropertyDef::new(
                crate::wiring3d::MESSAGE_KEY,
                "Routing message",
                ValueType::Text,
            )
            .category("Routing")
            .read_only(),
        );
        for (key, ty) in [
            (crate::wiring3d::MESSAGE_NUMBER_KEY, ValueType::Int),
            (crate::wiring3d::MESSAGE_ARGS_KEY, ValueType::Text),
        ] {
            self.define(
                crate::routing::CLASS,
                PropertyDef::new(key, key, ty).internal(),
            );
        }
        // Device logic (ADR-0128): kind, name and description shown; geometry internal.
        use crate::logic3d as lg;
        for (key, name) in [(lg::NAME_KEY, "Name"), (lg::DESCRIPTION_KEY, "Description")] {
            self.define(
                lg::CLASS,
                PropertyDef::new(key, name, ValueType::Text).category("Device logic"),
            );
        }
        for key in [lg::KIND_KEY, lg::OUTLINE_KEY, lg::FIELD_KEY, lg::POINTS_KEY] {
            self.define(
                lg::CLASS,
                PropertyDef::new(key, key, ValueType::Text).internal(),
            );
        }
        for key in p3::PLACEMENT_KEYS.into_iter().chain([
            lg::WIDTH_KEY,
            lg::HEIGHT_KEY,
            lg::GRID_DX_KEY,
            lg::GRID_DY_KEY,
        ]) {
            self.define(
                lg::CLASS,
                PropertyDef::new(key, key, ValueType::Dec).internal(),
            );
        }
        for key in [lg::GRID_NX_KEY, lg::GRID_NY_KEY] {
            self.define(
                lg::CLASS,
                PropertyDef::new(key, key, ValueType::Int).internal(),
            );
        }
        self.define(
            lg::CLASS,
            PropertyDef::new(
                lg::ALL_POINTS_KEY,
                "All mounting points permitted",
                ValueType::Bool,
            )
            .category("Logic"),
        );
        for b in ls::structure_blocks() {
            self.define(
                ls::CLASS,
                PropertyDef::new(b.key(), b.label(), ValueType::Text)
                    .category("Structure identifiers"),
            );
        }
    }

    /// NEWS-011: an interruption point's check messages, as its navigator filters them.
    fn define_interruption_messages(&mut self) {
        for (key, name, ty) in [
            (
                crate::check::MESSAGES_AVAILABLE_KEY,
                "Check run messages available",
                ValueType::Bool,
            ),
            (
                crate::check::MESSAGE_TEXT_KEY,
                "Message text",
                ValueType::Text,
            ),
        ] {
            self.define(
                crate::interruption::CLASS,
                PropertyDef::new(key, name, ty)
                    .read_only()
                    .category("Messages"),
            );
        }
    }

    /// NEWS-005: the parts database a part was created in, shown to whoever later uses it.
    fn define_parts(&mut self) {
        self.define(
            crate::parts::CLASS,
            PropertyDef::new(crate::parts::ORIGIN_KEY, "Origin database", ValueType::Text)
                .category("General"),
        );
        // ADR-0153: the harness library's item type and category of a part, and the tree
        // and password on the database root.
        use crate::harness_library as hl;
        let types: Vec<(Value, String)> = hl::ItemType::ALL
            .iter()
            .map(|t| (Value::Text(t.key().into()), t.label().into()))
            .collect();
        self.define(
            crate::parts::CLASS,
            PropertyDef::new(hl::TYPE_KEY, "Harness item type", ValueType::Text)
                .editor(Editor::Choice(types))
                .category("Harness"),
        );
        self.define(
            crate::parts::CLASS,
            PropertyDef::new(hl::CATEGORY_KEY, "Harness category", ValueType::Text)
                .category("Harness"),
        );
        // ADR-0154: what the catalogue lacks of a harness item, and the part stamps.
        use crate::harness_part as hp;
        let statuses: Vec<(Value, String)> = hp::Status::ALL
            .iter()
            .map(|s| (Value::Text(s.key().into()), s.label().into()))
            .collect();
        for d in [
            PropertyDef::new(hp::STATUS_KEY, "Part status", ValueType::Text)
                .editor(Editor::Choice(statuses))
                .category("Harness"),
            PropertyDef::new(hp::COST_KEY, "Cost per item", ValueType::Dec).category("Harness"),
            PropertyDef::new(hp::CURRENCY_KEY, "Cost currency", ValueType::Text)
                .category("Harness"),
            PropertyDef::new(hp::LEAD_TIME_KEY, "Lead time (days)", ValueType::Dec)
                .category("Harness"),
            PropertyDef::new(hp::REVISION_KEY, "Revision counter", ValueType::Int).internal(),
            PropertyDef::new(
                hp::STATUS_BEFORE_KEY,
                "Status before obsolete",
                ValueType::Text,
            )
            .internal(),
            PropertyDef::new(crate::parts::CREATOR_KEY, "Creator", ValueType::Text)
                .category("General"),
            PropertyDef::new(crate::parts::CREATED_KEY, "Created", ValueType::DateTime)
                .read_only()
                .category("General"),
        ] {
            self.define(crate::parts::CLASS, d);
        }
        // ADR-0154: pins and the pin settings, connectors and wires.
        use crate::harness_pins as pn;
        let pin_defs = [
            PropertyDef::new(pn::PIN_KIND_KEY, "Pin kind", ValueType::Text).read_only(),
            PropertyDef::new(pn::DESIGNATION_KEY, "Pin designation", ValueType::Text),
            PropertyDef::new(pn::CP_KEY, "Connection point designations", ValueType::Text),
            PropertyDef::new(pn::X_KEY, "X", ValueType::Dec),
            PropertyDef::new(pn::Y_KEY, "Y", ValueType::Dec),
            PropertyDef::new(pn::Z_KEY, "Z", ValueType::Dec),
            PropertyDef::new(pn::RADIUS_KEY, "Radius", ValueType::Dec),
            PropertyDef::new(pn::COLOR_KEY, "Color", ValueType::Text),
            PropertyDef::new(pn::NOTCH_COLOR_KEY, "Notch color", ValueType::Text),
            PropertyDef::new(pn::LEVEL_KEY, "Level", ValueType::Text),
            PropertyDef::new(pn::TERMINAL_KEY, "Terminal designation", ValueType::Text),
            PropertyDef::new(pn::INDEX_KEY, "Contact or coil index", ValueType::Text),
            PropertyDef::new(pn::CUSTOMIZE_KEY, "Customize", ValueType::Bool),
            PropertyDef::new(pn::COUNT_KEY, "Number of pins", ValueType::Int),
            PropertyDef::new(pn::WIDTH_KEY, "Width", ValueType::Dec),
            PropertyDef::new(pn::HEIGHT_KEY, "Height", ValueType::Dec),
            PropertyDef::new(pn::LENGTH_KEY, "Length", ValueType::Dec),
            PropertyDef::new(pn::INLINE_KEY, "Inline", ValueType::Bool),
            PropertyDef::new(pn::MAPPED_KEY, "Mapped pins", ValueType::Text).internal(),
            PropertyDef::new(pn::ITEM_KEY, "Connectable object", ValueType::Text).read_only(),
        ];
        for d in pin_defs {
            self.define(pn::PIN_CLASS, d);
        }
        // Each pin setting on the part and, overriding it, on the pin (HPRT-012, HPRT-013).
        // The lengths are quantities, so imports and fields take any length unit (HLIB-013).
        for (part_key, pin_key, name) in pn::SETTINGS {
            let t = if part_key.ends_with("sealed") || part_key == pn::MULTIPLE_TERMINAL_KEY {
                ValueType::Bool
            } else if part_key.ends_with("coating") {
                ValueType::Text
            } else {
                ValueType::Quantity(crate::units::UnitGroup::Length)
            };
            self.define(
                crate::parts::CLASS,
                PropertyDef::new(part_key, name, t).category("Harness pins"),
            );
            self.define(pn::PIN_CLASS, PropertyDef::new(pin_key, name, t));
        }
        for (part_key, pin_key, name) in pn::LISTS {
            self.define(
                crate::parts::CLASS,
                PropertyDef::new(part_key, name, ValueType::Text).category("Harness pins"),
            );
            self.define(
                pn::PIN_CLASS,
                PropertyDef::new(pin_key, name, ValueType::Text),
            );
        }
        for (key, name) in pn::REQUIRED_KEYS {
            self.define(
                crate::parts::CLASS,
                PropertyDef::new(
                    key,
                    &format!("Requires {}", name.to_lowercase()),
                    ValueType::Bool,
                )
                .category("Harness pins"),
            );
        }
        let genders: Vec<(Value, String)> =
            [pn::Gender::NotSet, pn::Gender::Male, pn::Gender::Female]
                .iter()
                .map(|g| (Value::Text(g.key().into()), g.label().into()))
                .collect();
        for d in [
            PropertyDef::new(pn::GENDER_KEY, "Gender", ValueType::Text)
                .editor(Editor::Choice(genders))
                .category("Harness"),
            PropertyDef::new(pn::MATING_KEY, "Mating component", ValueType::Text)
                .category("Harness"),
            PropertyDef::new(
                pn::BENDING_FACTOR_KEY,
                "Minimum bending radius factor",
                ValueType::Dec,
            )
            .category("Harness"),
            PropertyDef::new(
                pn::ELECTRICAL_CLASS_KEY,
                "Electrical class",
                ValueType::Text,
            )
            .category("Harness"),
            PropertyDef::new(
                "part.harness_max_resistance",
                "Maximum resistance",
                ValueType::Dec,
            )
            .category("Harness"),
            PropertyDef::new(
                "part.harness_max_voltage",
                "Maximum voltage",
                ValueType::Dec,
            )
            .category("Harness"),
            PropertyDef::new(
                "part.harness_max_current",
                "Maximum current",
                ValueType::Dec,
            )
            .category("Harness"),
            PropertyDef::new(
                "part.harness_material_code",
                "Material code",
                ValueType::Text,
            )
            .category("Harness"),
            // RTE-007: what a cable tie or a protection takes.
            PropertyDef::new(
                crate::routing_aids3d::PART_MIN_BUNDLE_KEY,
                "Minimum bundle diameter",
                ValueType::Dec,
            )
            .category("Fluid power, process, mechanical and measuring data"),
            PropertyDef::new(
                crate::routing_aids3d::PART_MAX_BUNDLE_KEY,
                "Maximum bundle diameter",
                ValueType::Dec,
            )
            .category("Fluid power, process, mechanical and measuring data"),
            PropertyDef::new("part.harness_strands", "Wire strands", ValueType::Int)
                .category("Harness"),
            PropertyDef::new(pn::STRIPE_COLOR_KEY, "Stripe color", ValueType::Text)
                .category("Harness"),
            PropertyDef::new(pn::MULTI_COLOR_KEY, "Multi-color", ValueType::Bool)
                .category("Harness"),
            PropertyDef::new("part.harness_imprint", "Imprint", ValueType::Text)
                .category("Harness"),
            PropertyDef::new(
                "part.harness_designation_1",
                "Designation 1",
                ValueType::Text,
            )
            .category("Harness"),
            PropertyDef::new(
                "part.harness_designation_2",
                "Designation 2",
                ValueType::Text,
            )
            .category("Harness"),
            PropertyDef::new(
                "part.harness_designation_3",
                "Designation 3",
                ValueType::Text,
            )
            .category("Harness"),
        ] {
            self.define(crate::parts::CLASS, d);
        }
        // ADR-0155: harness projects, their variants and documents.
        use crate::harness_project as hpj;
        for c in [
            hpj::VARIANT_CLASS,
            hpj::DOCUMENT_CLASS,
            crate::harness_revisions::CLASS,
        ] {
            for d in [
                PropertyDef::new(hpj::NAME_KEY, "Name", ValueType::Text),
                PropertyDef::new(hpj::CREATOR_KEY, "Creator", ValueType::Text),
                PropertyDef::new(hpj::DESCRIPTION_KEY, "Description", ValueType::Text),
                // Stamped by the program, shown read-only in the General info (HPRJ-020).
                PropertyDef::new(hpj::CREATED_KEY, "Created", ValueType::DateTime).internal(),
                PropertyDef::new(hpj::MODIFIED_KEY, "Last change", ValueType::DateTime).internal(),
                PropertyDef::new(hpj::EDITOR_KEY, "Last changed by", ValueType::Text).internal(),
            ] {
                self.define(c, d);
            }
        }
        self.define(
            hpj::DOCUMENT_CLASS,
            PropertyDef::new(hpj::KIND_KEY, "Document kind", ValueType::Text).read_only(),
        );
        self.define(
            hpj::DOCUMENT_CLASS,
            PropertyDef::new(hpj::FILE_KEY, "File", ValueType::Text),
        );
        // ADR-0156: the content of 3D documents.
        use crate::harness_doc as hd;
        self.define(
            hpj::DOCUMENT_CLASS,
            PropertyDef::new(hd::REVISION_KEY, "Revision", ValueType::Text),
        );
        for c in [hd::PLACEMENT_CLASS, hd::PATH_CLASS] {
            for d in [
                PropertyDef::new(hd::NAME_KEY, "Name", ValueType::Text),
                PropertyDef::new(hd::HIDDEN_KEY, "Hidden", ValueType::Bool),
                PropertyDef::new(hd::UNSELECTABLE_KEY, "Not selectable", ValueType::Bool),
                PropertyDef::new(
                    hd::HIGHLIGHTED_KEY,
                    "Highlighted permanently",
                    ValueType::Bool,
                ),
            ] {
                self.define(c, d);
            }
        }
        for d in [
            PropertyDef::new(hd::PART_KEY, "Part number", ValueType::Text).read_only(),
            PropertyDef::new(hd::VARIANT_KEY, "Part variant", ValueType::Text).read_only(),
            PropertyDef::new(hd::TYPE_KEY, "Item type", ValueType::Text).internal(),
        ] {
            self.define(hd::PLACEMENT_CLASS, d);
        }
        for k in hd::TRANSFORM_KEYS {
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(k, k, ValueType::Dec).internal(),
            );
        }
        // ADR-0161: the 3D exportable flag, imported models and their parts.
        {
            use crate::harness_doc_exchange as hx;
            for d in [
                PropertyDef::new(hx::EXPORTABLE_KEY, "3D exportable", ValueType::Bool),
                PropertyDef::new(hx::TRANSPARENCY_KEY, "Transparency", ValueType::Dec),
                PropertyDef::new(hx::CUTTING_KEY, "Allow cutting", ValueType::Bool),
                PropertyDef::new(hx::SCALE_KEY, "Scale", ValueType::Dec),
                PropertyDef::new(hx::ORIGINAL_NAME_KEY, "Original file", ValueType::Text)
                    .read_only(),
                PropertyDef::new(hx::ORIGINAL_KEY, "Original file's content", ValueType::Text)
                    .internal(),
                PropertyDef::new(hx::SOURCE_PATH_KEY, "Read from", ValueType::Text).read_only(),
                PropertyDef::new(hx::SOURCE_HASH_KEY, "Hash of the file", ValueType::Text)
                    .internal(),
            ] {
                self.define(hd::PLACEMENT_CLASS, d);
            }
            for d in [
                PropertyDef::new(hx::MODEL_KEY, "Model", ValueType::Text).internal(),
                PropertyDef::new(hx::PART_AID_KEY, "Reference object", ValueType::Bool).read_only(),
                PropertyDef::new(hx::PART_NAME_KEY, "Name", ValueType::Text).read_only(),
                PropertyDef::new(hx::PART_PROPS_KEY, "Free properties", ValueType::Text)
                    .read_only(),
                PropertyDef::new(hx::TRANSPARENCY_KEY, "Transparency", ValueType::Dec),
            ] {
                self.define(hx::IMPORTED_PART_CLASS, d);
            }
        }
        self.define(
            hd::PATH_CLASS,
            PropertyDef::new(hd::PATH_KIND_KEY, "Path kind", ValueType::Text).read_only(),
        );
        // T10.8: paths, their control points and auxiliary pins (ADR-0156).
        use crate::harness_paths as hpa;
        for k in hpa::CP_POSITION_KEYS {
            let name = k.rsplit('.').next().unwrap_or(k).to_uppercase();
            self.define(
                hpa::CONTROL_POINT_CLASS,
                PropertyDef::new(k, &name, ValueType::Dec),
            );
        }
        self.define(
            hpa::CONTROL_POINT_CLASS,
            PropertyDef::new(hpa::CP_ORDER_KEY, "Order", ValueType::Int).internal(),
        );
        self.define(
            hpa::CONTROL_POINT_CLASS,
            PropertyDef::new(hpa::CP_RADIUS_KEY, "Bending radius", ValueType::Dec),
        );
        for k in hpa::AUX_POSITION_KEYS {
            let name = k.rsplit('.').next().unwrap_or(k).to_uppercase();
            self.define(
                hpa::AUX_PIN_CLASS,
                PropertyDef::new(k, &name, ValueType::Dec),
            );
        }
        self.define(
            hpa::AUX_PIN_CLASS,
            PropertyDef::new(hd::NAME_KEY, "Name", ValueType::Text),
        );
        for (k, n) in [
            (hpa::INTERPOLATION_KEY, "Interpolation"),
            (hpa::PART_KEY, "Part number"),
            (hpa::VARIANT_KEY, "Part variant"),
            (hpa::COLOR_KEY, "Colour"),
        ] {
            self.define(hd::PATH_CLASS, PropertyDef::new(k, n, ValueType::Text));
        }
        self.define(
            hd::PATH_CLASS,
            PropertyDef::new(hpa::TRUE_CONTENT_KEY, "Show true content", ValueType::Bool),
        );
        for k in hpa::END_OWNER_KEYS
            .into_iter()
            .chain(hpa::END_PIN_KEYS)
            .chain(hpa::END_AT_KEYS)
        {
            self.define(
                hd::PATH_CLASS,
                PropertyDef::new(k, k, ValueType::Text).internal(),
            );
        }
        for (k, n) in [
            (hpa::RADIUS_KEY, "Bending radius"),
            (hpa::DIAMETER_KEY, "Diameter"),
            (hpa::EMPTY_DIAMETER_KEY, "Empty diameter"),
        ] {
            self.define(hd::PATH_CLASS, PropertyDef::new(k, n, ValueType::Dec));
        }
        for side in [hpa::EndSide::A, hpa::EndSide::B] {
            for f in hpa::EndField::ALL {
                self.define(
                    hd::PATH_CLASS,
                    PropertyDef::new(f.key(side), f.label(), ValueType::Dec),
                );
            }
        }
        // T10.41: wire end coatings (HPRJ-085), set through their check only.
        {
            use crate::harness_connections as hcn;
            for k in hcn::COATING_KEYS {
                self.define(
                    hd::PATH_CLASS,
                    PropertyDef::new(k, "Coating", ValueType::Bool).internal(),
                );
            }
            for k in hcn::COATING_LENGTH_KEYS {
                self.define(
                    hd::PATH_CLASS,
                    PropertyDef::new(k, "Coating length", ValueType::Dec).internal(),
                );
            }
            for k in hcn::COATING_MATERIAL_KEYS {
                self.define(
                    hd::PATH_CLASS,
                    PropertyDef::new(k, "Coating material", ValueType::Text).internal(),
                );
            }
        }
        for k in hpa::USER_DEFINED_KEYS {
            self.define(
                hd::PATH_CLASS,
                PropertyDef::new(k, "User-defined", ValueType::Bool),
            );
        }
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(
                hpa::REMEMBERED_DIAMETER_KEY,
                "Bundle diameter",
                ValueType::Dec,
            )
            .internal(),
        );
        // T10.25: special components' and cable ducts' type-specific fields (HPRT-018,
        // HPRT-026).
        {
            use crate::harness_special as hs;
            use crate::units::UnitGroup as G;
            let q = ValueType::Quantity;
            let connections: Vec<(Value, String)> = hs::CONNECTIONS
                .iter()
                .map(|(k, n)| (Value::Text((*k).into()), (*n).into()))
                .collect();
            for d in [
                PropertyDef::new(
                    hs::SPLICE_CONNECTION_KEY,
                    "Connection type",
                    ValueType::Text,
                )
                .editor(Editor::Choice(connections)),
                PropertyDef::new(hs::EMBEDDED_LENGTH_KEY, "Embedded length", q(G::Length)),
                PropertyDef::new(hs::RESPONSE_TIME_KEY, "Time to respond", q(G::Time)),
                PropertyDef::new(hs::RATED_CURRENT_KEY, "Rated current", q(G::Current)),
                PropertyDef::new(hs::POWER_CONSUMPTION_KEY, "Power consumption", q(G::Power)),
                PropertyDef::new(hs::CAPACITY_KEY, "Capacity", q(G::Capacitance)),
                PropertyDef::new(hs::RESISTANCE_KEY, "Resistance", q(G::Resistance)),
                PropertyDef::new(hs::POWER_DISSIPATION_KEY, "Power dissipation", q(G::Power)),
                PropertyDef::new(hs::SIZE_KEY, "Size", q(G::Length)),
                PropertyDef::new(hs::REPRESENTATION_KEY, "3D representation", ValueType::Bool)
                    .internal(),
                PropertyDef::new(hs::DELIVERY_LENGTH_KEY, "Delivery length", q(G::Length)),
                PropertyDef::new(hs::SOLID_KEY, "Solid", ValueType::Bool),
                PropertyDef::new(hs::FINGER_WIDTH_KEY, "Finger width", q(G::Length)),
                PropertyDef::new(hs::SLOT_WIDTH_KEY, "Slot width", q(G::Length)),
                PropertyDef::new(hs::MAX_BUNDLE_KEY, "Max. bundle diameter", q(G::Length)),
                PropertyDef::new(hs::TIE_WIDTH_KEY, "Cable tie width", q(G::Length)),
                PropertyDef::new(hs::DIAMETER_MIN_KEY, "Diameter from", q(G::Length)),
                PropertyDef::new(hs::DIAMETER_MAX_KEY, "Diameter to", q(G::Length)),
                PropertyDef::new(hs::LABEL_TEXT_KEY, "Label text", ValueType::Text),
                PropertyDef::new(hs::DENSITY_KEY, "Knitted density (%)", ValueType::Dec),
                PropertyDef::new(
                    hs::CROSSINGS_KEY,
                    "Braid crossings per inch",
                    ValueType::Dec,
                ),
                PropertyDef::new(
                    hs::LENGTH_CORRECTION_KEY,
                    "Length correction (%)",
                    ValueType::Dec,
                ),
                PropertyDef::new(hs::MATERIAL_KEY, "Material", ValueType::Text),
                PropertyDef::new(hs::HATCH_KEY, "Hatch", ValueType::Text),
                PropertyDef::new(hs::WALL_THICKNESS_KEY, "Wall thickness", q(G::Length)),
                PropertyDef::new(hs::INSIDE_DIAMETER_KEY, "Inside diameter", q(G::Length)),
                PropertyDef::new(hs::FILL_RATIO_KEY, "Fill ratio (%)", ValueType::Dec),
                PropertyDef::new(hs::DIAMETER_KEY, "Diameter", q(G::Length)),
                PropertyDef::new(hs::SHRINK_DIAMETER_KEY, "Shrink diameter", q(G::Length)),
                PropertyDef::new(hs::THICKNESS_KEY, "Thickness", q(G::Length)),
                PropertyDef::new(hs::OVERLAP_RATIO_KEY, "Overlap ratio (%)", ValueType::Dec),
                PropertyDef::new(hs::OVERLAP_LENGTH_KEY, "Overlap length", q(G::Length)),
            ] {
                self.define(crate::parts::CLASS, d.category("Harness"));
            }
        }
        // T10.31: electrical options and configurations (HPRJ-021 ... HPRJ-023).
        {
            use crate::harness_options as op;
            for c in [op::OPTION_CLASS, op::CONFIGURATION_CLASS] {
                self.define(c, PropertyDef::new(op::NAME_KEY, "Name", ValueType::Text));
                self.define(
                    c,
                    PropertyDef::new(op::DESCRIPTION_KEY, "Description", ValueType::Text),
                );
            }
            self.define(
                op::CONFIGURATION_CLASS,
                PropertyDef::new(op::OPTIONS_KEY, "Electrical options", ValueType::Text),
            );
            self.define(
                op::CONFIGURATION_CLASS,
                PropertyDef::new(op::NUMBER_KEY, "Number", ValueType::Text),
            );
            for c in [
                crate::harness_doc::PLACEMENT_CLASS,
                crate::harness_doc::PATH_CLASS,
            ] {
                self.define(
                    c,
                    PropertyDef::new(
                        op::OBJECT_OPTIONS_KEY,
                        "Electrical options",
                        ValueType::Text,
                    )
                    .category("Advanced"),
                );
                self.define(
                    c,
                    PropertyDef::new(
                        crate::harness_doc::SUPPLIER_KEY,
                        "Supplier",
                        ValueType::Text,
                    )
                    .category("Advanced"),
                );
                self.define(
                    c,
                    PropertyDef::new(
                        crate::harness_project::FREE_KEY,
                        "Free properties",
                        ValueType::Text,
                    )
                    .internal(),
                );
            }
            self.define(
                crate::harness_project::DOCUMENT_CLASS,
                PropertyDef::new(op::SELECTED_KEY, "Configuration", ValueType::Text),
            );
        }
        // T10.37: highlight colours (HPRJ-079).
        {
            use crate::harness_visibility as vis;
            self.define(
                class::PROJECT,
                PropertyDef::new(vis::COLORS_KEY, "Highlight colours", ValueType::Text).internal(),
            );
            for c in [
                crate::harness_doc::PLACEMENT_CLASS,
                crate::harness_doc::PATH_CLASS,
            ] {
                self.define(
                    c,
                    PropertyDef::new(vis::COLOR_KEY, "Highlight colour", ValueType::Text),
                );
            }
        }
        // T10.36: patterns (HPRJ-061).
        {
            use crate::harness_pattern as pt;
            self.define(
                pt::CLASS,
                PropertyDef::new(pt::NAME_KEY, "Name", ValueType::Text),
            );
            self.define(
                crate::harness_doc::PLACEMENT_CLASS,
                PropertyDef::new(pt::MEMBER_KEY, "Pattern", ValueType::Text).internal(),
            );
        }
        // T10.35: auxiliary objects and annotations (HWS-020, HWS-021).
        {
            use crate::harness_auxiliary as ax;
            self.define(
                ax::CLASS,
                PropertyDef::new(ax::KIND_KEY, "Kind", ValueType::Text).internal(),
            );
            for (keys, label) in [(ax::AT_KEYS, "Position"), (ax::END_KEYS, "Second point")] {
                for (k, axis) in keys.iter().zip(["X", "Y", "Z"]) {
                    self.define(
                        ax::CLASS,
                        PropertyDef::new(k, &format!("{label} {axis} (mm)"), ValueType::Dec),
                    );
                }
            }
            self.define(
                ax::ANNOTATION_CLASS,
                PropertyDef::new(ax::TEXT_KEY, "Text", ValueType::Text),
            );
            self.define(
                ax::ANNOTATION_CLASS,
                PropertyDef::new(ax::TARGET_KEY, "Target", ValueType::Text).internal(),
            );
            for (keys, label) in [
                (ax::TEXT_AT_KEYS, "Position"),
                (ax::TARGET_AT_KEYS, "Leader end"),
            ] {
                for (k, axis) in keys.iter().zip(["X", "Y", "Z"]) {
                    self.define(
                        ax::ANNOTATION_CLASS,
                        PropertyDef::new(k, &format!("{label} {axis} (mm)"), ValueType::Dec),
                    );
                }
            }
        }
        // T10.35: anchoring and constraints (HPRJ-060, HPRJ-071).
        {
            use crate::harness_manipulate as hm;
            for c in [
                crate::harness_doc::PLACEMENT_CLASS,
                crate::harness_paths::CONTROL_POINT_CLASS,
            ] {
                self.define(
                    c,
                    PropertyDef::new(hm::ANCHORED_KEY, "Anchored", ValueType::Bool)
                        .category("Position"),
                );
            }
            for d in [
                PropertyDef::new(hm::MASTER_KEY, "Master", ValueType::Text).internal(),
                PropertyDef::new(hm::SLAVE_KEY, "Slave", ValueType::Text).internal(),
                PropertyDef::new(hm::CONSTRAINT_KIND_KEY, "Kind", ValueType::Text).internal(),
                PropertyDef::new(hm::OFFSET_KEY, "Offset (mm)", ValueType::Dec),
                PropertyDef::new(hm::NORMAL_KEY, "Direction of the offset", ValueType::Text)
                    .internal(),
            ] {
                self.define(hm::CONSTRAINT_CLASS, d);
            }
        }
        // T10.34: drawings and images behind 3D documents (HPRJ-047, HPRJ-048).
        {
            use crate::harness_background as bg;
            for d in [
                PropertyDef::new(bg::KIND_KEY, "Kind", ValueType::Text).read_only(),
                PropertyDef::new(bg::NAME_KEY, "Name", ValueType::Text),
                PropertyDef::new(bg::FILE_KEY, "File", ValueType::Text).read_only(),
                PropertyDef::new(bg::X_KEY, "Position X (mm)", ValueType::Dec),
                PropertyDef::new(bg::Y_KEY, "Position Y (mm)", ValueType::Dec),
                PropertyDef::new(bg::ROTATION_KEY, "Rotation (°)", ValueType::Dec),
                PropertyDef::new(bg::WIDTH_KEY, "Width (mm)", ValueType::Dec),
                PropertyDef::new(bg::HEIGHT_KEY, "Height (mm)", ValueType::Dec),
                PropertyDef::new(bg::SCALE_KEY, "Scale factor", ValueType::Dec),
                PropertyDef::new(bg::RATIO_KEY, "Aspect ratio", ValueType::Dec).internal(),
                PropertyDef::new(bg::NATURAL_WIDTH_KEY, "Own width", ValueType::Dec).internal(),
                PropertyDef::new(bg::LOCKED_KEY, "Keep aspect ratio", ValueType::Bool),
                PropertyDef::new(bg::BORDER_KEY, "Border colour", ValueType::Text),
            ] {
                self.define(bg::CLASS, d);
            }
        }
        // T10.34: the workdesk's global grid and active dimensions (HPRJ-038, HWS-036).
        {
            use crate::harness_workdesk as wd;
            for d in [
                PropertyDef::new(wd::GRID_NAME_KEY, "Grid name", ValueType::Text),
                PropertyDef::new(wd::GRID_DISTANCE_KEY, "Grid distance (mm)", ValueType::Dec),
                PropertyDef::new(wd::GRID_PATTERN_KEY, "Grid line pattern", ValueType::Text),
                PropertyDef::new(
                    wd::GRID_THICKNESS_KEY,
                    "Grid line thickness (mm)",
                    ValueType::Dec,
                ),
                PropertyDef::new(wd::GRID_COLOR_KEY, "Grid colour", ValueType::Text),
                PropertyDef::new(wd::GRID_LINE_COLOR_KEY, "Grid line colour", ValueType::Text),
                PropertyDef::new(wd::DIMENSION_VALUE_KEY, "Displayed value", ValueType::Text),
                PropertyDef::new(wd::RADIAL_NAME_KEY, "Radial grid name", ValueType::Text),
                PropertyDef::new(wd::RADIAL_SEGMENTS_KEY, "No. of segments", ValueType::Int),
                PropertyDef::new(wd::RADIAL_STEPPING_KEY, "Stepping option", ValueType::Text),
                PropertyDef::new(
                    wd::RADIAL_CIRCLES_KEY,
                    "Circles (distance or number)",
                    ValueType::Dec,
                ),
                PropertyDef::new(wd::RADIAL_COLOR_KEY, "Radial grid colour", ValueType::Text),
                PropertyDef::new(
                    wd::RADIAL_PATTERN_KEY,
                    "Radial grid line pattern",
                    ValueType::Text,
                ),
                PropertyDef::new(
                    wd::RADIAL_THICKNESS_KEY,
                    "Radial grid line thickness (mm)",
                    ValueType::Dec,
                ),
                PropertyDef::new(
                    wd::RADIAL_LINE_COLOR_KEY,
                    "Radial grid line colour",
                    ValueType::Text,
                ),
                PropertyDef::new(
                    wd::DIMENSION_SELECTABLE_KEY,
                    "Active dimensions selectable",
                    ValueType::Bool,
                ),
                PropertyDef::new(
                    wd::DIMENSION_THICKNESS_KEY,
                    "Active dimension line thickness (mm)",
                    ValueType::Dec,
                ),
                PropertyDef::new(
                    wd::DIMENSION_COLOR_KEY,
                    "Active dimension colour",
                    ValueType::Text,
                ),
                PropertyDef::new(
                    wd::DIMENSION_FONT_KEY,
                    "Active dimension font",
                    ValueType::Text,
                ),
                PropertyDef::new(
                    wd::DIMENSION_SIZE_KEY,
                    "Active dimension font size",
                    ValueType::Int,
                ),
                PropertyDef::new(
                    wd::DIMENSION_BOLD_KEY,
                    "Active dimensions bold",
                    ValueType::Bool,
                ),
                PropertyDef::new(
                    wd::DIMENSION_ITALIC_KEY,
                    "Active dimensions italic",
                    ValueType::Bool,
                ),
            ] {
                self.define(
                    crate::harness_project::DOCUMENT_CLASS,
                    d.category("Workdesk"),
                );
            }
            for k in [wd::DIM_DELETED_KEY, wd::DIM_FLIPPED_KEY, wd::DIM_SPACE_KEY] {
                self.define(
                    crate::harness_doc::PATH_CLASS,
                    PropertyDef::new(k, "Active dimensions", ValueType::Text).internal(),
                );
            }
        }
        // T10.33: free properties and previews of harness project nodes (HPRJ-017).
        for c in [
            class::PROJECT,
            crate::harness_project::VARIANT_CLASS,
            crate::harness_project::DOCUMENT_CLASS,
        ] {
            self.define(
                c,
                PropertyDef::new(
                    crate::harness_project::FREE_KEY,
                    "Free properties",
                    ValueType::Text,
                )
                .internal(),
            );
            self.define(
                c,
                PropertyDef::new(
                    crate::harness_project::PREVIEW_KEY,
                    "Preview",
                    ValueType::Text,
                )
                .internal(),
            );
        }
        // T10.33: Project BOM IDs (HPRJ-019) on the project root.
        {
            use crate::harness_bom as bom;
            for d in [
                PropertyDef::new(bom::PATTERN_KEY, "Project BOM ID pattern", ValueType::Text),
                PropertyDef::new(
                    bom::INITIAL_KEY,
                    "Project BOM ID initial value",
                    ValueType::Int,
                ),
                PropertyDef::new(
                    bom::IN_REPORTS_KEY,
                    "Project BOM ID in bill of material reports",
                    ValueType::Bool,
                ),
                PropertyDef::new(bom::NEXT_KEY, "Next Project BOM ID", ValueType::Int).internal(),
                PropertyDef::new(bom::LAST_KEY, "Last Project BOM ID", ValueType::Text).internal(),
                PropertyDef::new(bom::IDS_KEY, "Project BOM IDs", ValueType::Text).internal(),
            ] {
                self.define(class::PROJECT, d);
            }
        }
        // ADR-0164: the style library's materials and hatches, and their assignments to 3D
        // window objects and to placed parts and paths of 3D documents.
        {
            use crate::harness_style as st;
            for c in [st::MATERIAL_CLASS, st::HATCH_CLASS] {
                self.define(c, PropertyDef::new(st::NAME_KEY, "Name", ValueType::Text));
                self.define(
                    c,
                    PropertyDef::new(st::DEFINITION_KEY, "Definition", ValueType::Text).internal(),
                );
            }
            for c in [
                crate::harness_window3d::CLASS,
                crate::harness_doc::PLACEMENT_CLASS,
                crate::harness_doc::PATH_CLASS,
                crate::harness_protection::CLASS,
                crate::harness_protection::SHRINK_CLASS,
                st::DRAWING_CLASS,
            ] {
                for d in [
                    PropertyDef::new(st::MATERIAL_KEY, "Material", ValueType::Text),
                    PropertyDef::new(st::HATCH_KEY, "Hatch", ValueType::Text),
                    PropertyDef::new(st::OWN_MATERIAL_KEY, "Own material", ValueType::Text)
                        .internal(),
                    PropertyDef::new(st::OWN_HATCH_KEY, "Own hatch", ValueType::Text).internal(),
                ] {
                    self.define(c, d);
                }
            }
            self.define(
                st::DRAWING_CLASS,
                PropertyDef::new(st::DRAWING_OF_KEY, "Object", ValueType::Text).internal(),
            );
        }
        // T10.25: leading items' 2D end and clip points (HPRT-027, HPRT-028).
        {
            use crate::harness_points2d as ep;
            for d in [
                PropertyDef::new(ep::KIND_KEY, "Kind", ValueType::Text).read_only(),
                PropertyDef::new(ep::NAME_KEY, "Name", ValueType::Text),
                PropertyDef::new(ep::SOURCE_KEY, "3D object", ValueType::Text).internal(),
                PropertyDef::new(ep::END_KEY, "End", ValueType::Int).internal(),
                PropertyDef::new(ep::X_KEY, "X", ValueType::Dec),
                PropertyDef::new(ep::Y_KEY, "Y", ValueType::Dec),
                PropertyDef::new(ep::ROTATION_KEY, "Rotation", ValueType::Dec),
                PropertyDef::new(ep::SHAPE_KEY, "Shape", ValueType::Text),
                PropertyDef::new(ep::SIZE_KEY, "Size", ValueType::Dec),
                PropertyDef::new(ep::COLOR_KEY, "Color", ValueType::Text),
                PropertyDef::new(ep::VISIBLE_KEY, "Visible", ValueType::Bool),
                PropertyDef::new(
                    ep::CUSTOM_LENGTH_KEY,
                    "Customized length",
                    ValueType::Quantity(crate::units::UnitGroup::Length),
                ),
            ] {
                self.define(ep::CLASS, d);
            }
        }
        // HPRT-044: the windows a part uses in nailboards and on each cable drawing side.
        for u in crate::harness_window2d::Use::ALL {
            self.define(
                crate::parts::CLASS,
                PropertyDef::new(u.key(), u.label(), ValueType::Text).internal(),
            );
        }
        // T10.23: 2D windows (ADR-0160) and what their elements carry there (HLIB-064).
        {
            use crate::harness_window2d as w2;
            for d in [
                PropertyDef::new(w2::NAME_KEY, "Name", ValueType::Text),
                PropertyDef::new(w2::WIDTH_KEY, "Background width", ValueType::Dec),
                PropertyDef::new(w2::HEIGHT_KEY, "Background height", ValueType::Dec),
                PropertyDef::new(
                    w2::BACKGROUND_SHOWN_KEY,
                    "Background shown",
                    ValueType::Bool,
                ),
                PropertyDef::new(w2::GRID_X_KEY, "Grid distance X", ValueType::Dec),
                PropertyDef::new(w2::GRID_Y_KEY, "Grid distance Y", ValueType::Dec),
                PropertyDef::new(w2::GRID_MODE_KEY, "Grid mode", ValueType::Text),
                PropertyDef::new(w2::CP_X_KEY, "Connecting point X", ValueType::Dec),
                PropertyDef::new(w2::CP_Y_KEY, "Connecting point Y", ValueType::Dec),
                PropertyDef::new(
                    w2::CP_ROTATION_KEY,
                    "Connecting point rotation",
                    ValueType::Dec,
                ),
            ] {
                self.define(w2::WINDOW_CLASS, d);
            }
            // HLIB-062: a table's settings and cells, on its group.
            self.define(
                class::GROUP,
                PropertyDef::new(crate::harness_table::TABLE_KEY, "Table", ValueType::Text)
                    .internal(),
            );
            // ADR-0163: a text's formula.
            self.define(
                class::TEXT,
                PropertyDef::new(crate::formula::FORMULA_KEY, "Formula", ValueType::Text)
                    .internal(),
            );
            self.define(
                class::TEXT,
                PropertyDef::new(w2::SHOWN_KEY, "Value taken", ValueType::MlText).internal(),
            );
            // HPRT-039: a wire symbol element's formula-driven properties; HPRT-047: merged
            // groups.
            for c in [class::GRAPHICAL_ELEMENT, class::TEXT] {
                self.define(
                    c,
                    PropertyDef::new(
                        crate::harness_symbol::STYLE_FORMULAS_KEY,
                        "Formulas",
                        ValueType::Text,
                    )
                    .internal(),
                );
            }
            self.define(
                class::GROUP,
                PropertyDef::new(w2::MERGED_KEY, "Merged", ValueType::Bool).internal(),
            );
            for c in w2::TURNED {
                for d in [
                    PropertyDef::new(w2::ELEMENT_NAME_KEY, "Name", ValueType::Text),
                    PropertyDef::new(w2::SELECTABLE_KEY, "Selectable", ValueType::Bool),
                    PropertyDef::new(w2::HIGHLIGHTABLE_KEY, "Highlightable", ValueType::Bool),
                    PropertyDef::new(w2::ROTATION_KEY, "Rotation", ValueType::Dec).internal(),
                    PropertyDef::new(w2::SCALE_KEY, "Scale", ValueType::Dec).internal(),
                    PropertyDef::new(w2::ANCHORS_KEY, "Fixed ends", ValueType::Text).internal(),
                ] {
                    self.define(c, d);
                }
            }
        }
        // T10.19: the 3D window's objects (ADR-0160).
        use crate::harness_window3d as w3;
        for (k, n) in [
            (w3::PRIMITIVE_KEY, "Dimensions"),
            (w3::AUX_KEY, "Auxiliary object"),
            (crate::harness_part_logic::INSERT_KEY, "Inserted item"),
            (crate::harness_window_exchange::MESH_KEY, "Imported mesh"),
            (crate::harness_window_exchange::FREE_KEY, "Free properties"),
            (
                crate::harness_window_exchange::ORIGINAL_NAME_KEY,
                "Original file",
            ),
            (
                crate::harness_window_exchange::ORIGINAL_KEY,
                "Original file's content",
            ),
            (crate::harness_window_exchange::SOURCE_PATH_KEY, "Read from"),
            (
                crate::harness_window_exchange::SOURCE_HASH_KEY,
                "Hash of the file",
            ),
            (w3::NAME_KEY, "Name"),
            (w3::COLOR_KEY, "Color"),
            (w3::ANCHOR_KEY, "Anchor"),
        ] {
            self.define(w3::CLASS, PropertyDef::new(k, n, ValueType::Text));
        }
        self.define(
            w3::CLASS,
            PropertyDef::new(w3::MARKER_SIZE_KEY, "Size", ValueType::Dec),
        );
        for k in w3::PLACEMENT_KEYS {
            self.define(w3::CLASS, PropertyDef::new(k, k, ValueType::Dec).internal());
        }
        for (k, n) in [
            (w3::SELECTABLE_KEY, "Selectable"),
            (w3::HIGHLIGHTABLE_KEY, "Highlightable"),
            (w3::VISIBLE_KEY, "Visible"),
            (crate::harness_master::FROM_MACRO_KEY, "From the 3D macro"),
        ] {
            self.define(w3::CLASS, PropertyDef::new(k, n, ValueType::Bool));
        }
        self.define(
            crate::harness_pins::PIN_CLASS,
            PropertyDef::new(w3::PIN_SELECTABLE_KEY, "Selectable", ValueType::Bool),
        );
        // T10.18: cable content, cable ratings, wire terminals and crimp applicators.
        use crate::harness_cable as hc;
        let length = || ValueType::Quantity(crate::units::UnitGroup::Length);
        for (k, n) in [
            (hc::NODE_KIND_KEY, "Kind"),
            (hc::NODE_NAME_KEY, "Name"),
            (hc::NODE_COLOR_KEY, "Color"),
            (hc::NODE_STRIPE_KEY, "Stripe color"),
            (hc::NODE_PRODUCT_COLOR_KEY, "Product color"),
            (hc::NODE_IMPRINT_KEY, "Imprint"),
            (hc::NODE_MATERIAL_KEY, "Material"),
        ] {
            self.define(hc::NODE_CLASS, PropertyDef::new(k, n, ValueType::Text));
        }
        for (k, n) in [
            (hc::NODE_DIAMETER_KEY, "Outside diameter"),
            (hc::NODE_THICKNESS_KEY, "Thickness"),
        ] {
            self.define(hc::NODE_CLASS, PropertyDef::new(k, n, length()));
        }
        for (k, n) in [
            (hc::NODE_SECTION_KEY, "Cross-section"),
            (hc::NODE_TWIST_KEY, "Twist factor"),
            (hc::NODE_BENDING_KEY, "Min. bending radius factor"),
        ] {
            self.define(hc::NODE_CLASS, PropertyDef::new(k, n, ValueType::Dec));
        }
        for (k, n, group) in [
            (
                hc::NODE_RESISTIVITY_KEY,
                "Resistivity",
                crate::units::UnitGroup::Resistivity,
            ),
            (
                hc::NODE_MAX_CURRENT_KEY,
                "Max. current",
                crate::units::UnitGroup::Current,
            ),
            (
                hc::NODE_MAX_VOLTAGE_KEY,
                "Max. voltage",
                crate::units::UnitGroup::Voltage,
            ),
        ] {
            self.define(
                hc::NODE_CLASS,
                PropertyDef::new(k, n, ValueType::Quantity(group)),
            );
        }
        self.define(
            hc::NODE_CLASS,
            PropertyDef::new(hc::NODE_STRANDS_KEY, "Wire strands", ValueType::Int),
        );
        for (k, n) in [
            (hc::NODE_INSULATION_KEY, "Insulation"),
            (hc::NODE_CONDUCTIVE_KEY, "Conductive"),
        ] {
            self.define(hc::NODE_CLASS, PropertyDef::new(k, n, ValueType::Bool));
        }
        self.define(
            hc::NODE_CLASS,
            PropertyDef::new(hc::NODE_ORDER_KEY, "Order", ValueType::Int).internal(),
        );
        for (k, n, t) in [
            (
                hc::BENDING_FACTOR_KEY,
                "Min. bending radius factor",
                ValueType::Dec,
            ),
            (hc::MAX_VOLTAGE_KEY, "Max. voltage", ValueType::Dec),
            (
                hc::MAX_LINE_VOLTAGE_KEY,
                "Max. line voltage",
                ValueType::Dec,
            ),
            (hc::FIXED_LENGTH_KEY, "Fixed length", length()),
            (
                hc::ELECTRICAL_CLASS_KEY,
                "Electrical class",
                ValueType::Text,
            ),
            (hc::SECTION_MIN_KEY, "Cross-section from", ValueType::Dec),
            (hc::SECTION_MAX_KEY, "Cross-section to", ValueType::Dec),
            (
                hc::INSULATION_CRIMP_KEY,
                "Insulation crimp required",
                ValueType::Bool,
            ),
            (hc::BASE_MATERIAL_KEY, "Base material", ValueType::Text),
            (hc::PULL_OFF_KEY, "Pull-off force", ValueType::Dec),
            (hc::PROTECTION_KEY, "With protection", ValueType::Bool),
            (hc::APPLICATOR_ID_KEY, "Applicator ID", ValueType::Text),
            (hc::TOOL_OPTIONS_KEY, "Tool options", ValueType::Text),
            (hc::CRIMP_FORCE_KEY, "Crimp force", ValueType::Dec),
            (hc::APPLICATORS_KEY, "Crimp applicators", ValueType::Text),
        ] {
            if self.get(crate::parts::CLASS, k).is_none() {
                self.define(
                    crate::parts::CLASS,
                    PropertyDef::new(k, n, t).category("Harness"),
                );
            }
        }
        // T10.17: free properties, preview, documents, accessories and lists.
        use crate::harness_part_extras as px;
        for (k, n) in [
            (px::FREE_KEY, "Free properties"),
            (px::PREVIEW_KEY, "Preview"),
        ] {
            self.define(
                crate::parts::CLASS,
                PropertyDef::new(k, n, ValueType::Text).internal(),
            );
        }
        for (k, n) in [
            (px::DOC_KIND_KEY, "Kind"),
            (px::DOC_NAME_KEY, "Name"),
            (px::DOC_PATH_KEY, "Path"),
            (px::DOC_DATA_KEY, "Data"),
            (px::DOC_DESCRIPTION_KEY, "Description"),
        ] {
            self.define(px::DOCUMENT_CLASS, PropertyDef::new(k, n, ValueType::Text));
        }
        for (k, n) in [
            (px::LINK_KIND_KEY, "Kind"),
            (px::LINK_NUMBER_KEY, "Part number"),
            (px::LINK_VARIANT_KEY, "Variant"),
            (px::LINK_AMOUNT_KEY, "Number/units"),
        ] {
            self.define(px::LINK_CLASS, PropertyDef::new(k, n, ValueType::Text));
        }
        for (k, n) in [
            (px::LINK_MANDATORY_KEY, "Mandatory"),
            (px::LINK_GRAPHICAL_KEY, "Place graphically"),
        ] {
            self.define(px::LINK_CLASS, PropertyDef::new(k, n, ValueType::Bool));
        }
        self.define(
            px::LIST_CLASS,
            PropertyDef::new(px::LIST_NAME_KEY, "Name", ValueType::Text),
        );
        // T10.16: the library format (HLIB-002).
        self.define(
            crate::parts::DATABASE_CLASS,
            PropertyDef::new(
                crate::harness_library_exchange::FORMAT_KEY,
                "Library format",
                ValueType::Int,
            )
            .internal(),
        );
        self.define(
            crate::parts::DATABASE_CLASS,
            PropertyDef::new(
                crate::harness_library_exchange::SHARED_KEY,
                "Shared library",
                ValueType::Bool,
            ),
        );
        // HPRT-041: how 2D pins are made.
        for (key, name, t) in [
            (
                crate::harness_points2d::PIN_SHAPE_SETTING,
                "Shape of 2D pins",
                ValueType::Text,
            ),
            (
                crate::harness_points2d::PIN_SIZE_SETTING,
                "Size of grouped 2D pins",
                ValueType::Dec,
            ),
            (
                crate::harness_points2d::PIN_COLOR_SETTING,
                "Color of grouped 2D pins",
                ValueType::Text,
            ),
        ] {
            self.define(
                crate::parts::DATABASE_CLASS,
                PropertyDef::new(key, name, t).internal(),
            );
        }
        // T10.15: stored queries and ranged values.
        use crate::harness_queries as hq;
        self.define(
            crate::parts::DATABASE_CLASS,
            PropertyDef::new(hq::QUERIES_KEY, "Queries", ValueType::Text).internal(),
        );
        for (_, lo_key, hi_key) in hq::RANGES {
            for (k, n) in [
                (*lo_key, "Outside diameter from"),
                (*hi_key, "Outside diameter to"),
            ] {
                self.define(
                    crate::parts::CLASS,
                    PropertyDef::new(k, n, ValueType::Quantity(crate::units::UnitGroup::Length))
                        .category("Harness"),
                );
            }
        }
        // T10.14: library drafts and the parts list's columns.
        use crate::harness_library_ops as lo;
        self.define(
            crate::parts::CLASS,
            PropertyDef::new(lo::DRAFT_KEY, "Not saved", ValueType::Bool).internal(),
        );
        self.define(
            crate::parts::DATABASE_CLASS,
            PropertyDef::new(lo::COLUMNS_KEY, "Visible properties", ValueType::Text).internal(),
        );
        // T14.25: a library kept apart from the master data (ADR-0286).
        use crate::harness_sync as sync;
        self.define(
            crate::parts::DATABASE_CLASS,
            PropertyDef::new(sync::MASTER_KEY, "Master data", ValueType::Text).internal(),
        );
        for (k, n, t) in [
            (sync::LIBRARY_PART_KEY, "Library part", ValueType::Text),
            (sync::MASTER_PART_KEY, "Master data part", ValueType::Text),
            (sync::STAMP_KEY, "Synchronized", ValueType::DateTime),
        ] {
            self.define(sync::RECORD_CLASS, PropertyDef::new(k, n, t).internal());
        }
        // T10.13: reports (ADR-0159).
        use crate::harness_reports as rep;
        for (k, n) in [
            (rep::TYPE_KEY, "Report type"),
            (rep::SOURCES_KEY, "Report sources"),
            (rep::COLUMNS_KEY, "Columns"),
            (rep::FILTER_KEY, "Filter"),
            (rep::SETTINGS_KEY, "Report settings"),
            (crate::harness_report_content::CONTENT_KEY, "Report content"),
        ] {
            self.define(
                crate::harness_project::DOCUMENT_CLASS,
                PropertyDef::new(k, n, ValueType::Text).internal(),
            );
        }
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(rep::HEADER_KEY, "Export header row", ValueType::Bool),
        );
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(
                crate::harness_report_content::UPDATED_KEY,
                "Last report update",
                ValueType::DateTime,
            )
            .internal(),
        );
        // T10.12: nailboards (ADR-0158).
        use crate::harness_nailboard as nb;
        for k in [
            nb::PAGE_KEY,
            nb::SOURCES_KEY,
            nb::SIGNATURE_KEY,
            nb::RADII_KEY,
        ] {
            self.define(
                crate::harness_project::DOCUMENT_CLASS,
                PropertyDef::new(k, k, ValueType::Text).internal(),
            );
        }
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(nb::UPDATED_KEY, "Last drawing update", ValueType::DateTime)
                .internal(),
        );
        for c in crate::graphics::ELEMENT_CLASSES {
            self.define(
                c,
                PropertyDef::new(nb::OF_KEY, "Derived from", ValueType::Text).internal(),
            );
            // T10.61: the nailboard tree's states (HDOC-004, HDOC-037).
            for (k, n) in [
                (hd::HIDDEN_KEY, "Hidden"),
                (hd::UNSELECTABLE_KEY, "Not selectable"),
                (hd::HIGHLIGHTED_KEY, "Highlighted permanently"),
            ] {
                self.define(c, PropertyDef::new(k, n, ValueType::Bool).internal());
            }
            // HDOC-007: a drawn object's name in the tree, and free properties.
            for (k, n) in [
                (hd::NAME_KEY, "Name"),
                (crate::harness_project::FREE_KEY, "Free properties"),
            ] {
                self.define(c, PropertyDef::new(k, n, ValueType::Text).internal());
            }
        }
        // T10.62: a 2D document's layers and environment (ADR-0166; HDOC-006, HDOC-010).
        {
            use crate::harness_board_layers as bl;
            for c in crate::graphics::ELEMENT_CLASSES {
                self.define(
                    c,
                    PropertyDef::new(bl::ELEMENT_KEY, "Board layer", ValueType::Text).internal(),
                );
            }
            self.define(
                bl::CLASS,
                PropertyDef::new(hd::NAME_KEY, "Name", ValueType::Text),
            );
            self.define(
                bl::CLASS,
                PropertyDef::new(bl::ORDER_KEY, "Order", ValueType::Int).internal(),
            );
            self.define(
                bl::CLASS,
                PropertyDef::new(bl::TYPES_KEY, "Types", ValueType::Text).internal(),
            );
            for (k, n) in [
                (bl::VISIBLE_KEY, "Visible"),
                (bl::SELECTABLE_KEY, "Selectable"),
                (bl::DEFAULT_KEY, "Default"),
            ] {
                self.define(bl::CLASS, PropertyDef::new(k, n, ValueType::Bool));
            }
            let d = crate::harness_project::DOCUMENT_CLASS;
            self.define(
                d,
                PropertyDef::new(bl::GLOBAL_GRID_KEY, "Show global grid", ValueType::Bool),
            );
            self.define(
                d,
                PropertyDef::new(bl::GLOBAL_SNAP_KEY, "Snap to global grid", ValueType::Bool),
            );
            self.define(
                d,
                PropertyDef::new(bl::ROTATION_STEP_KEY, "Rotation grid step", ValueType::Dec),
            );
            self.define(
                d,
                PropertyDef::new(bl::GAP_DISTANCE_KEY, "Gap grid distance", ValueType::Dec),
            );
            self.define(
                d,
                PropertyDef::new(
                    crate::harness_drawing::NO_WIRE_SYMBOLS_KEY,
                    "Symbols without wire symbols",
                    ValueType::Text,
                )
                .internal(),
            );
            for (k, n) in [
                (bl::GAP_PERCENT_KEY, "Gap grid distance (%)"),
                (bl::GAP_ANGLE_KEY, "Gap grid angle"),
            ] {
                self.define(d, PropertyDef::new(k, n, ValueType::Dec));
            }
            self.define(
                d,
                PropertyDef::new(
                    bl::GAP_SEGMENTS_KEY,
                    "Gap grid segmentation",
                    ValueType::Int,
                ),
            );
        }
        // T10.64: bound objects, nails and fan points (HDOC-024, HDOC-030, HDOC-040).
        {
            use crate::harness_board_bound as bb;
            for c in crate::graphics::ELEMENT_CLASSES {
                for (k, n, t) in [
                    (bb::BOUND_KEY, "Bound to", ValueType::Text),
                    (bb::OFFSET_KEYS[0], "Offset X", ValueType::Dec),
                    (bb::OFFSET_KEYS[1], "Offset Y", ValueType::Dec),
                    (bb::NAIL_KEY, "Nail offset", ValueType::Dec),
                ] {
                    self.define(c, PropertyDef::new(k, n, t).internal());
                }
            }
            use crate::harness_board_fans as bf;
            for c in [bf::CLASS, crate::harness_drawing_layout::USER_POINT_CLASS] {
                self.define(c, PropertyDef::new(hd::NAME_KEY, "Name", ValueType::Text));
            }
            for (k, n, t) in [
                (bf::AT_KEY, "Control point", ValueType::Text),
                (bf::MODE_KEY, "Fan mode", ValueType::Text),
                (bf::SPAN_KEY, "Wire span", ValueType::Dec),
                (bf::DIRECTION_KEY, "Direction", ValueType::Dec),
                (bf::NOTES_KEY, "Notes", ValueType::Text),
            ] {
                self.define(bf::CLASS, PropertyDef::new(k, n, t).internal());
            }
        }
        // T10.65: segment editing (HDOC-038, HDOC-043, HDOC-046).
        {
            use crate::harness_board_segments as bs;
            let d = crate::harness_project::DOCUMENT_CLASS;
            for k in [
                bs::ANGLES_KEY,
                bs::OFFSETS_KEY,
                bs::TURNS_KEY,
                bs::SHRINKS_KEY,
            ] {
                self.define(d, PropertyDef::new(k, k, ValueType::Text).internal());
            }
            self.define(
                d,
                PropertyDef::new(bs::CHECK_KEY, "Check bending radii", ValueType::Bool),
            );
        }
        // T10.66: board dimensions and spider diagrams (HDOC-032, HDOC-035).
        {
            use crate::harness_board_dims as bd;
            for (k, t) in [
                (bd::DIM_A_KEY, ValueType::Text),
                (bd::DIM_B_KEY, ValueType::Text),
                (bd::DIM_INNER_KEY, ValueType::Bool),
                (bd::DIM_OFFSET_KEY, ValueType::Dec),
            ] {
                self.define(
                    crate::props::class::DIMENSION,
                    PropertyDef::new(k, k, t).internal(),
                );
            }
            for (k, n, t) in [
                (bd::SPIDER_OF_KEY, "Component", ValueType::Text),
                (bd::SPIDER_AT_KEYS[0], "X", ValueType::Dec),
                (bd::SPIDER_AT_KEYS[1], "Y", ValueType::Dec),
                (bd::SPIDER_LEG_KEY, "Leg length", ValueType::Dec),
                (bd::SPIDER_TEXTS_KEY, "Leg texts", ValueType::Text),
                (bd::SPIDER_ENDS_KEY, "Leg ends", ValueType::Text),
            ] {
                self.define(bd::SPIDER_CLASS, PropertyDef::new(k, n, t).internal());
            }
        }
        // T10.67: board tables and balloons (HDOC-023, HDOC-025, HDOC-026).
        {
            use crate::harness_board_tables as bt;
            for k in [bt::KIND_KEY, bt::SPEC_KEY] {
                self.define(
                    class::GROUP,
                    PropertyDef::new(k, k, ValueType::Text).internal(),
                );
            }
            use crate::harness_board_balloons as bb;
            for c in crate::graphics::ELEMENT_CLASSES {
                for (k, n) in [(bb::OF_KEY, "Balloon of"), (bb::AT_KEY, "Balloon drawn at")] {
                    self.define(c, PropertyDef::new(k, n, ValueType::Text).internal());
                }
            }
        }
        // T14.24: what is moved by hand, points added and annotations on harness drawings
        // (HDOC-001, HDOC-022, HDOC-030, HDOC-042).
        {
            use crate::harness_drawing_layout as hl;
            for c in crate::graphics::ELEMENT_CLASSES {
                for k in [
                    crate::harness_board_move::MOVED_KEY,
                    crate::harness_board_bound::SPOTS_KEY,
                ] {
                    self.define(c, PropertyDef::new(k, k, ValueType::Text).internal());
                }
            }
            for (k, n, t) in [
                (hl::USER_PATH_KEY, "Path", ValueType::Text),
                (hl::USER_SEGMENT_KEY, "Segment", ValueType::Int),
                (hl::USER_AT_KEY, "Position", ValueType::Dec),
            ] {
                self.define(hl::USER_POINT_CLASS, PropertyDef::new(k, n, t).internal());
            }
            use crate::harness_board_annotations as ba;
            use crate::harness_board_looks as looks;
            for (k, n, t) in [
                (hd::NAME_KEY, "Name", ValueType::Text),
                (looks::AREA_KEY, "Area", ValueType::Text),
                (looks::HIGHLIGHTS_KEY, "Highlights", ValueType::Text),
                (looks::RESTORE_KEY, "Restore highlights", ValueType::Bool),
            ] {
                self.define(looks::VIEW_CLASS, PropertyDef::new(k, n, t).internal());
            }
            for c in crate::graphics::ELEMENT_CLASSES {
                let color = crate::harness_visibility::COLOR_KEY;
                self.define(
                    c,
                    PropertyDef::new(color, "Highlight colour", ValueType::Text).internal(),
                );
            }
            self.define(
                ba::CLASS,
                PropertyDef::new(ba::SPEC_KEY, "Annotation", ValueType::Text).internal(),
            );
            let d = crate::harness_project::DOCUMENT_CLASS;
            for k in [
                crate::harness_cable_drawing::DRAWN_KEY,
                crate::harness_board_layers::ROTATION_MODE_KEY,
            ] {
                self.define(d, PropertyDef::new(k, k, ValueType::Text).internal());
            }
        }
        // T10.68: the raster (HDOC-034).
        {
            use crate::harness_board_raster as br;
            self.define(
                br::CLASS,
                PropertyDef::new(br::SPEC_KEY, "Raster", ValueType::Text).internal(),
            );
            // T14.24: print frames (HDOC-047).
            use crate::harness_board_print as bp;
            // T14.24: borders and headers of the library (HDOC-033).
            use crate::harness_board_sheet as bsh;
            for (k, n) in [
                (hd::PART_KEY, "Part number"),
                (hd::VARIANT_KEY, "Variant"),
                (bsh::SPEC_KEY, "Place"),
            ] {
                self.define(
                    bsh::CLASS,
                    PropertyDef::new(k, n, ValueType::Text).internal(),
                );
            }
            self.define(
                bp::CLASS,
                PropertyDef::new(bp::SPEC_KEY, "Print frame", ValueType::Text).internal(),
            );
        }
        // T10.70: display configuration sets (HDOC-011, HDOC-018).
        {
            use crate::harness_display as dc;
            for k in [dc::SETS_KEY, dc::DEFAULT_KEY] {
                self.define(
                    class::PROJECT,
                    PropertyDef::new(k, k, ValueType::Text).internal(),
                );
            }
            self.define(
                crate::harness_project::DOCUMENT_CLASS,
                PropertyDef::new(dc::SET_KEY, "Display configuration", ValueType::Text),
            );
            self.define(
                crate::harness_project::DOCUMENT_CLASS,
                PropertyDef::new(
                    crate::harness_board_template::LEFT_OUT_KEY,
                    "Templates leave out",
                    ValueType::Text,
                )
                .internal(),
            );
            for c in crate::graphics::ELEMENT_CLASSES {
                self.define(
                    c,
                    PropertyDef::new(dc::ROLE_KEY, "Role", ValueType::Text).internal(),
                );
                self.define(
                    c,
                    PropertyDef::new(
                        dc::AVOID_KEY,
                        "Avoid display configuration",
                        ValueType::Bool,
                    ),
                );
            }
        }
        // T10.73: how many revisions a document has made (HPRJ-014).
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(
                crate::harness_revisions::MADE_KEY,
                "Revisions made",
                ValueType::Int,
            )
            .internal(),
        );
        // T10.72: a cable drawing's connector mode (HDOC-014).
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(
                crate::harness_cable_drawing::MODE_KEY,
                "Connector mode",
                ValueType::Text,
            ),
        );
        // HDOC-002: a 2D document's informational scale.
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(crate::harness_board::SCALE_KEY, "Scale", ValueType::Text),
        );
        // T10.43: cable content (HWS-003, HWS-006).
        {
            use crate::harness_cable_place as cp;
            for k in [cp::CABLE_KEY, cp::NODE_KEY] {
                self.define(
                    hd::PATH_CLASS,
                    PropertyDef::new(k, k, ValueType::Text).internal(),
                );
            }
            self.define(
                hd::PATH_CLASS,
                PropertyDef::new(cp::LATENT_KEY, "Latent", ValueType::Bool).internal(),
            );
        }
        // T10.44: cable mapping, prefabricated and ribbon cables (HPRT-022 … HPRT-024).
        {
            use crate::harness_cable_map as cm;
            for k in cm::END_KEYS {
                self.define(
                    crate::parts::CLASS,
                    PropertyDef::new(k, "Carried object", ValueType::Text).category("Harness"),
                );
            }
            for (k, n) in [
                (cm::MAP_NODE_KEY, "Wire"),
                (cm::MAP_END_KEY, "End"),
                (cm::MAP_PIN_KEY, "Pin"),
            ] {
                self.define(cm::MAP_CLASS, PropertyDef::new(k, n, ValueType::Text));
            }
            for (k, n) in [(cm::WIDTH_KEY, "Width"), (cm::HEIGHT_KEY, "Height")] {
                self.define(
                    crate::parts::CLASS,
                    PropertyDef::new(k, n, ValueType::Dec).category("Harness"),
                );
            }
            self.define(
                crate::parts::CLASS,
                PropertyDef::new(cm::LENGTHS_KEY, "Supplied lengths", ValueType::Text)
                    .category("Harness"),
            );
            self.define(
                crate::parts::CLASS,
                PropertyDef::new(cm::LENGTHS_ONLY_KEY, "Fixed lengths only", ValueType::Bool)
                    .category("Harness"),
            );
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(cm::PREFAB_KEY, "Prefabricated cable", ValueType::Text).internal(),
            );
        }
        // HWS-046: what placed objects show of the electrical project.
        for c in [hd::PLACEMENT_CLASS, hd::PATH_CLASS] {
            self.define(
                c,
                PropertyDef::new(
                    crate::harness_platform::VALUES_KEY,
                    "Schematic platform properties",
                    ValueType::Text,
                )
                .internal(),
            );
        }
        // T10.59: Export to schematic (HWS-046).
        for c in [
            hd::PLACEMENT_CLASS,
            hd::PATH_CLASS,
            crate::harness_groups::HARNESS_CLASS,
            crate::harness_cable_units::CLASS,
            crate::harness_attached::CLASS,
            crate::harness_accessories::CLASS,
            crate::harness_protection::CLASS,
        ] {
            self.define(
                c,
                PropertyDef::new(
                    crate::harness_schematic_export::EXPORT_KEY,
                    "Export to schematic",
                    ValueType::Bool,
                )
                .category("General"),
            );
        }
        // T10.58: the hub's filters, exclusions and deletion marks (HWS-042, HWS-043).
        {
            use crate::harness_hub_views as hv;
            for (k, n) in [
                (hv::ACTIVE_KEY, "Hub filter"),
                (hv::DRAFT_KEY, "Unsaved hub filter"),
                (crate::harness_hub_place::SETTINGS_KEY, "Hub place settings"),
                (hv::EXCLUDED_KEY, "Excluded hub items"),
                (hv::MARKED_KEY, "Hub items marked for deletion"),
            ] {
                self.define(
                    crate::harness_project::DOCUMENT_CLASS,
                    PropertyDef::new(k, n, ValueType::Text).internal(),
                );
            }
        }
        // T10.56: imported connectable object names (HPRJ-044).
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(
                crate::harness_doc_import::NAMES_KEY,
                "Imported names",
                ValueType::Text,
            )
            .internal(),
        );
        // T10.54: tasks (HWS-037, ADR-0162).
        {
            use crate::harness_tasks as tk;
            for (k, n) in [
                (tk::TYPE_KEY, "Task type"),
                (tk::OBJECT_KEY, "Object"),
                (tk::OTHER_KEY, "Second object"),
                (tk::ARGS_KEY, "Arguments"),
                (tk::TEXT_KEY, "Text"),
            ] {
                self.define(
                    tk::CLASS,
                    PropertyDef::new(k, n, ValueType::Text).internal(),
                );
            }
            for (k, n) in [(tk::USER_KEY, "User task"), (tk::RESOLVED_KEY, "Resolved")] {
                self.define(
                    tk::CLASS,
                    PropertyDef::new(k, n, ValueType::Bool).internal(),
                );
            }
            for (k, n) in [
                (tk::FILTERS_KEY, "Task filters"),
                (tk::ACTIVE_FILTER_KEY, "Task filter"),
            ] {
                self.define(
                    crate::harness_project::DOCUMENT_CLASS,
                    PropertyDef::new(k, n, ValueType::Text).internal(),
                );
            }
        }
        // T10.54: the separation code checked by the tasks list (HWS-038).
        self.define(
            hd::PATH_CLASS,
            PropertyDef::new(
                crate::harness_route_class::SEPARATION_KEY,
                "Separation code",
                ValueType::Text,
            )
            .category("Routing"),
        );
        // T10.53: rapid prototypes (HPRJ-096).
        {
            use crate::harness_prototypes as rp;
            self.define(
                crate::harness_project::DOCUMENT_CLASS,
                PropertyDef::new(rp::SHARE_KEY, "Share general properties", ValueType::Bool)
                    .category("Harness"),
            );
            self.define(
                crate::parts::CLASS,
                PropertyDef::new(rp::MIN_ORDER_KEY, "Minimum order quantity", ValueType::Int)
                    .category("Harness"),
            );
            self.define(
                crate::parts::CLASS,
                PropertyDef::new(rp::SHAPE_KEY, "Prototype shape", ValueType::Text).internal(),
            );
        }
        // T10.51: terminal strips (HWS-035).
        {
            use crate::harness_terminal_strips as ts;
            self.define(
                ts::CLASS,
                PropertyDef::new(hd::NAME_KEY, "Name", ValueType::Text).category("General"),
            );
            for (k, n) in ts::AT_KEYS.iter().zip(["X", "Y", "Z"]) {
                self.define(
                    ts::CLASS,
                    PropertyDef::new(k, n, ValueType::Dec).category("Position"),
                );
            }
            self.define(
                ts::CLASS,
                PropertyDef::new(ts::SORTING_KEY, "Part sorting", ValueType::Text)
                    .category("General"),
            );
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(ts::STRIP_KEY, "Terminal strip", ValueType::Text).internal(),
            );
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(ts::POSITION_KEY, "Terminal device position", ValueType::Int)
                    .category("General"),
            );
        }
        // T10.51: complex entities (HWS-034).
        {
            use crate::harness_complex as cx;
            self.define(
                cx::CLASS,
                PropertyDef::new(hd::NAME_KEY, "Name", ValueType::Text).category("General"),
            );
            self.define(
                cx::CLASS,
                PropertyDef::new(cx::MEMBERS_KEY, "Members", ValueType::Text).internal(),
            );
        }
        // T10.51: boxes (HWS-031).
        {
            use crate::harness_boxes as bx;
            self.define(
                bx::CLASS,
                PropertyDef::new(hd::NAME_KEY, "Name", ValueType::Text).category("General"),
            );
            self.define(
                bx::CLASS,
                PropertyDef::new(bx::KIND_KEY, "Box type", ValueType::Text).internal(),
            );
            self.define(
                bx::CLASS,
                PropertyDef::new(bx::SOURCE_KEY, "Schematic item", ValueType::Text).internal(),
            );
            for c in [bx::CLASS, hd::PLACEMENT_CLASS] {
                self.define(
                    c,
                    PropertyDef::new(bx::IN_KEY, "Box", ValueType::Text).internal(),
                );
            }
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(bx::MAIN_OF_KEY, "Main part of", ValueType::Text).internal(),
            );
        }
        // T10.60: the imported panel layout (HWS-051).
        {
            use crate::harness_panel_layout as hpl;
            for c in [hpl::SPACE_CLASS, hpl::ITEM_CLASS] {
                self.define(
                    c,
                    PropertyDef::new(hd::NAME_KEY, "Name", ValueType::Text).read_only(),
                );
                self.define(
                    c,
                    PropertyDef::new(hpl::SOURCE_KEY, "Source", ValueType::Text).internal(),
                );
            }
            for (k, n) in [
                (hpl::KIND_KEY, "Kind"),
                (hpl::ENCLOSURE_KEY, "Enclosure"),
                (hpl::MODEL_KEY, "Model"),
                (hpl::POINTS_KEY, "Points"),
            ] {
                self.define(
                    hpl::ITEM_CLASS,
                    PropertyDef::new(k, n, ValueType::Text).internal(),
                );
            }
            self.define(
                hpl::ITEM_CLASS,
                PropertyDef::new(hpl::HIDDEN_KINDS_KEY, "Hidden kinds", ValueType::Text).internal(),
            );
            self.define(
                hpl::ITEM_CLASS,
                PropertyDef::new(hd::HIDDEN_KEY, "Hidden", ValueType::Bool),
            );
            for k in hd::TRANSFORM_KEYS {
                self.define(
                    hpl::ITEM_CLASS,
                    PropertyDef::new(k, k, ValueType::Dec).internal(),
                );
            }
            for k in [hpl::SOURCE_KEY, hpl::SPACE_KEY] {
                self.define(
                    hd::PLACEMENT_CLASS,
                    PropertyDef::new(k, k, ValueType::Text).internal(),
                );
            }
        }
        // T10.50: cable units (HWS-033).
        {
            use crate::harness_cable_units as cu;
            self.define(
                cu::CLASS,
                PropertyDef::new(hd::NAME_KEY, "Name", ValueType::Text).category("General"),
            );
            for (k, n) in [
                (cu::PART_KEY, "Part number"),
                (cu::ERP_KEY, "ERP number"),
                (cu::DESCRIPTION_KEY, "Description"),
            ] {
                self.define(
                    cu::CLASS,
                    PropertyDef::new(k, n, ValueType::Text).category("General"),
                );
            }
            for (k, n) in [
                (cu::CONTENT_KEY, "Content"),
                (crate::harness_project::FREE_KEY, "Free properties"),
            ] {
                self.define(
                    cu::CLASS,
                    PropertyDef::new(k, n, ValueType::Text).internal(),
                );
            }
        }
        // T10.49: cable trays and their junctions (HWS-026).
        {
            use crate::harness_trays as ct;
            for (k, n) in [
                (ct::WIDTH_KEY, "Width"),
                (ct::HEIGHT_KEY, "Height"),
                (ct::OPACITY_KEY, "Opacity"),
            ] {
                self.define(
                    hd::PATH_CLASS,
                    PropertyDef::new(k, n, ValueType::Dec).category("Harness"),
                );
            }
            self.define(
                hd::PATH_CLASS,
                PropertyDef::new(ct::UP_KEY, "Up direction", ValueType::Text).internal(),
            );
            self.define(
                hd::PATH_CLASS,
                PropertyDef::new(
                    crate::harness_ducts::SHOW_SLOTS_KEY,
                    "Show slots",
                    ValueType::Bool,
                )
                .internal(),
            );
            self.define(
                hd::PATH_CLASS,
                PropertyDef::new(ct::DIRECTION_KEY, "Routing direction", ValueType::Text)
                    .category("Harness"),
            );
            self.define(
                ct::JUNCTION_CLASS,
                PropertyDef::new(ct::JUNCTION_TRAYS_KEY, "Cable trays", ValueType::Text).internal(),
            );
            for k in ct::JUNCTION_AT_KEYS {
                self.define(
                    ct::JUNCTION_CLASS,
                    PropertyDef::new(k, k.rsplit('.').next().unwrap_or(k), ValueType::Dec)
                        .internal(),
                );
            }
        }
        // T10.48: surface protections (HWS-028 … HWS-030).
        {
            use crate::harness_protection as pr;
            for (k, n) in [(pr::PART_KEY, "Part number"), (pr::VARIANT_KEY, "Variant")] {
                self.define(pr::CLASS, PropertyDef::new(k, n, ValueType::Text));
                self.define(pr::SHRINK_CLASS, PropertyDef::new(k, n, ValueType::Text));
            }
            self.define(
                pr::CLASS,
                PropertyDef::new(pr::COVERS_KEY, "Covers", ValueType::Text).internal(),
            );
            self.define(
                pr::SHRINK_CLASS,
                PropertyDef::new(pr::HOST_KEY, "On", ValueType::Text).internal(),
            );
            for (k, n) in [
                (pr::LENGTH_KEY, "Length"),
                (pr::OUTER_KEY, "Outer overlap length"),
                (pr::INNER_KEY, "Inner overlap length"),
            ] {
                self.define(pr::SHRINK_CLASS, PropertyDef::new(k, n, ValueType::Dec));
            }
            self.define(
                pr::SHRINK_CLASS,
                PropertyDef::new(
                    pr::OVERLAPPING_KEY,
                    "Overlapping component",
                    ValueType::Bool,
                ),
            );
            for c in [pr::CLASS, pr::SHRINK_CLASS] {
                self.define(
                    c,
                    PropertyDef::new(
                        crate::harness_groups::MEMBER_KEY,
                        "Wire harness",
                        ValueType::Text,
                    )
                    .internal(),
                );
            }
        }
        // T10.47: attached parts (HWS-014 … HWS-018).
        {
            use crate::harness_attached as at;
            for k in [
                at::KIND_KEY,
                at::PLACEMENT_KEY,
                at::PIN_KEY,
                at::HOME_KEY,
                at::WIRE_KEY,
                at::SIDE_KEY,
                at::SHOWN_KEY,
                at::SHARED_KEY,
            ] {
                self.define(
                    at::CLASS,
                    PropertyDef::new(k, k, ValueType::Text).internal(),
                );
            }
            for (k, n) in [(at::PART_KEY, "Part number"), (at::VARIANT_KEY, "Variant")] {
                self.define(at::CLASS, PropertyDef::new(k, n, ValueType::Text));
            }
            self.define(
                at::CLASS,
                PropertyDef::new(
                    crate::harness_groups::MEMBER_KEY,
                    "Wire harness",
                    ValueType::Text,
                )
                .internal(),
            );
        }
        // T10.46: ties, labels and accessories (HWS-012, HWS-013, HWS-017, HWS-019).
        {
            use crate::harness_accessories as ac;
            use crate::harness_ties as ti;
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(ti::ON_PATH_KEY, "On path", ValueType::Text).internal(),
            );
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(
                    ti::ON_PROTECTION_KEY,
                    "On surface protection",
                    ValueType::Text,
                )
                .internal(),
            );
            for c in [crate::harness_attached::CLASS, hd::PLACEMENT_CLASS] {
                self.define(
                    c,
                    PropertyDef::new(
                        crate::harness_attached::APPLICATOR_KEY,
                        "Crimp applicator",
                        ValueType::Text,
                    ),
                );
            }
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(ti::AT_LENGTH_KEY, "Position on path", ValueType::Dec),
            );
            for c in [ac::CLASS, hd::PLACEMENT_CLASS] {
                self.define(
                    c,
                    PropertyDef::new(ac::HOST_KEY, "Accessory of", ValueType::Text).internal(),
                );
                self.define(
                    c,
                    PropertyDef::new(ac::PIN_KEY, "Accessory of pin", ValueType::Text).internal(),
                );
            }
            for (k, n) in [
                (ac::PART_KEY, "Part number"),
                (ac::VARIANT_KEY, "Variant"),
                (ac::AMOUNT_KEY, "Amount"),
            ] {
                self.define(ac::CLASS, PropertyDef::new(k, n, ValueType::Text));
            }
            self.define(
                ac::CLASS,
                PropertyDef::new(
                    crate::harness_groups::MEMBER_KEY,
                    "Wire harness",
                    ValueType::Text,
                )
                .internal(),
            );
        }
        // T10.45: parts on paths and assemblies (HWS-008, HWS-011).
        {
            use crate::harness_path_parts as pp;
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(pp::ON_POINT_KEY, "On control point", ValueType::Text).internal(),
            );
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(
                    crate::harness_attached::ONE_TERMINAL_KEY,
                    "Use one wire terminal for multiple wires",
                    ValueType::Bool,
                )
                .internal(),
            );
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(
                    crate::harness_merge::JOINS_KEY,
                    "Bundle ends at the component",
                    ValueType::Text,
                )
                .internal(),
            );
            for (k, n) in [
                (pp::BREAK_UP_KEY, "Break up in bill of materials"),
                (pp::PREFER_SYMBOL_KEY, "Prefer assembly symbol"),
            ] {
                self.define(
                    crate::parts::CLASS,
                    PropertyDef::new(k, n, ValueType::Bool).category("Harness"),
                );
            }
        }
        // T10.44: ribbon cable folds and branches (HWS-005).
        {
            use crate::harness_ribbon as rb;
            self.define(
                hpa::CONTROL_POINT_CLASS,
                PropertyDef::new(rb::FOLD_KEY, "Fold", ValueType::Text),
            );
            for k in [rb::BRANCH_OF_KEY, rb::BRANCH_AT_KEY] {
                self.define(
                    hd::PATH_CLASS,
                    PropertyDef::new(k, k, ValueType::Text).internal(),
                );
            }
        }
        // T10.43: twists (HWS-025).
        self.define(
            hd::PATH_CLASS,
            PropertyDef::new(hpa::TWIST_FACTOR_KEY, "Twist factor", ValueType::Dec),
        );
        // T10.42: fixed lengths (HPRJ-074).
        {
            use crate::harness_fixed_length as fl;
            for class in [hd::PATH_CLASS, crate::harness_protection::CLASS] {
                for (k, n) in [(fl::FIXED_KEY, "Fixed length"), (fl::SNAP_KEY, "Snap")] {
                    self.define(class, PropertyDef::new(k, n, ValueType::Bool));
                }
                for (k, n) in [
                    (fl::REQUIRED_KEY, "Required length"),
                    (fl::TOLERANCE_KEY, "Customized tolerance"),
                ] {
                    self.define(class, PropertyDef::new(k, n, ValueType::Dec));
                }
            }
            for (k, n) in [
                (fl::RELATIVE_KEY, "Relative length tolerance"),
                (fl::ABSOLUTE_KEY, "Absolute length tolerance"),
            ] {
                self.define(
                    crate::harness_project::DOCUMENT_CLASS,
                    PropertyDef::new(k, n, ValueType::Dec),
                );
            }
        }
        // T10.42: loops (HPRJ-082) and the shared point colour (HPRJ-077).
        {
            use crate::harness_loops as lp;
            self.define(
                lp::CLASS,
                PropertyDef::new(hd::NAME_KEY, "Name", ValueType::Text),
            );
            self.define(
                lp::CLASS,
                PropertyDef::new(lp::AT_KEY, "Control point", ValueType::Text).internal(),
            );
            self.define(
                lp::CLASS,
                PropertyDef::new(lp::DIAMETER_KEY, "Diameter", ValueType::Dec),
            );
            self.define(
                lp::CLASS,
                PropertyDef::new(lp::TURNS_KEY, "Number of loops", ValueType::Int),
            );
            self.define(
                lp::CLASS,
                PropertyDef::new(lp::LENGTH_KEY, "Length", ValueType::Dec),
            );
            self.define(
                lp::CLASS,
                PropertyDef::new(
                    crate::harness_groups::MEMBER_KEY,
                    "Wire harness",
                    ValueType::Text,
                )
                .internal(),
            );
        }
        // T10.11: wire harnesses.
        use crate::harness_groups as hg;
        self.define(
            hg::HARNESS_CLASS,
            PropertyDef::new(hd::NAME_KEY, "Name", ValueType::Text),
        );
        for (k, n) in [
            (hg::PART_KEY, "Part number"),
            (hg::ERP_KEY, "ERP number"),
            (hg::DESCRIPTION_KEY, "Description"),
        ] {
            self.define(
                hg::HARNESS_CLASS,
                PropertyDef::new(k, n, ValueType::Text).category("General"),
            );
        }
        for c in [hd::PLACEMENT_CLASS, hd::PATH_CLASS] {
            self.define(
                c,
                PropertyDef::new(hg::MEMBER_KEY, "Wire harness", ValueType::Text).internal(),
            );
        }
        self.define(
            hd::PLACEMENT_CLASS,
            PropertyDef::new(hg::SEPARATOR_KEY, "Wire harness separator", ValueType::Bool),
        );
        self.define(
            hd::PLACEMENT_CLASS,
            PropertyDef::new(
                crate::harness_report_cells::FUNCTION_TEXT_KEY,
                "Function text",
                ValueType::Text,
            )
            .category("General"),
        );
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(
                hg::TEMPLATE_KEY,
                "Wire harness name template",
                ValueType::Text,
            ),
        );
        // ECA-027: which state of its template a generated project was made from.
        self.define(
            class::PROJECT,
            PropertyDef::new(
                "configurator_template",
                "Configurator template",
                ValueType::Text,
            )
            .internal(),
        );
        // ECA-027: which state of its template a generated project was made from.
        self.define(
            class::PROJECT,
            PropertyDef::new(
                "configurator_template",
                "Configurator template",
                ValueType::Text,
            )
            .internal(),
        );
        // T10.10: the integration hub (ADR-0157).
        use crate::harness_hub as hh;
        for (k, n) in [
            (hh::SOURCE_KEY, "Hub source"),
            (hh::SOURCE_KIND_KEY, "Hub source kind"),
            (hh::FILTER_KEY, "Hub data filter"),
            (crate::harness_hub_views::FILTERS_KEY, "Hub filters"),
            (
                crate::harness_platform::ROWS_KEY,
                "Schematic platform properties shown",
            ),
        ] {
            self.define(
                class::PROJECT,
                PropertyDef::new(k, n, ValueType::Text).internal(),
            );
        }
        for c in [
            hd::PLACEMENT_CLASS,
            hd::PATH_CLASS,
            crate::harness_attached::CLASS,
            crate::harness_accessories::CLASS,
            crate::harness_protection::CLASS,
        ] {
            let key = hh::source_key_of(c).expect("the hub places it");
            self.define(
                c,
                PropertyDef::new(key, "Source", ValueType::Text).internal(),
            );
        }
        self.define(
            crate::parts::CLASS,
            PropertyDef::new(hh::PROTOTYPE_KEY, "Rapid prototype", ValueType::Bool).read_only(),
        );
        // T10.9: routing and lengths (ADR-0156).
        use crate::harness_routing as hr;
        self.define(
            hd::PATH_CLASS,
            PropertyDef::new(hr::ROUTED_KEY, "Routed through", ValueType::Text).internal(),
        );
        let lead = crate::harness_course::LEAD_KEY;
        self.define(
            hd::PATH_CLASS,
            PropertyDef::new(lead, "Points before its organizers", ValueType::Int).internal(),
        );
        // T10.40: electrical-class-based routing (HPRJ-058).
        use crate::harness_route_class as rc;
        for (k, n) in [
            (rc::CLASSES_KEY, "Electrical classes"),
            (rc::FILTER_KEY, "Electrical classes routing filter"),
            (rc::FILTER_MODE_KEY, "Routing filter mode"),
        ] {
            self.define(
                hd::PATH_CLASS,
                PropertyDef::new(k, n, ValueType::Text).category("Routing"),
            );
        }
        // HDOC-073, HDOC-074, HDOC-075: the document settings of the table.
        for p in crate::harness_doc_prefs::ALL {
            self.define(
                crate::harness_project::DOCUMENT_CLASS,
                PropertyDef::new(p.key, p.label, p.value_type()),
            );
        }
        // T10.77: extra length by ranges, name templates (HDOC-074, HDOC-075), and the
        // project's length rounding (HDOC-068).
        for (k, n) in [
            (hr::EXTRA_RANGES_KEY, "Extra length by ranges"),
            (crate::harness_preview::KEPT_KEY, "Kept view of the preview"),
            (crate::harness_names::TEMPLATES_KEY, "Name templates"),
        ] {
            self.define(
                crate::harness_project::DOCUMENT_CLASS,
                PropertyDef::new(k, n, ValueType::Text),
            );
        }
        // T11.1: the configurator model's assemblies and units (ADR-0172).
        {
            use crate::config_model as cm;
            for c in [cm::ASSEMBLY_CLASS, cm::UNIT_CLASS] {
                for (key, label) in [(cm::NAME_KEY, "Name"), (cm::COMMENT_KEY, "Comment")] {
                    self.define(c, PropertyDef::new(key, label, ValueType::Text));
                }
            }
            for (key, label) in [
                (cm::KIND_KEY, "Kind"),
                (cm::IMPORTS_KEY, "Imported libraries"),
            ] {
                self.define(
                    cm::ASSEMBLY_CLASS,
                    PropertyDef::new(key, label, ValueType::Text).internal(),
                );
            }
        }
        // T11.50: commands and methods (ADR-0181).
        {
            use crate::config_method as cmeth;
            use crate::config_model as cm;
            for c in [cmeth::COMMAND_CLASS, cmeth::METHOD_CLASS] {
                self.define(c, PropertyDef::new(cm::NAME_KEY, "Name", ValueType::Text));
                self.define(
                    c,
                    PropertyDef::new(cm::COMMENT_KEY, "Comment", ValueType::Text),
                );
            }
            for (key, label, t) in [
                (cmeth::LANGUAGE_KEY, "Language", ValueType::Text),
                (cmeth::STATIC_KEY, "Static", ValueType::Bool),
                (cmeth::ARGUMENTS_KEY, "Arguments", ValueType::Text),
                (cmeth::BODY_KEY, "Script", ValueType::Text),
                (cmeth::NATIVE_KEY, "Native action", ValueType::Text),
            ] {
                self.define(cmeth::METHOD_CLASS, PropertyDef::new(key, label, t));
            }
        }
        // T11.2: classes, parameters, installed components, placeholders, instances and their
        // values (ADR-0173).
        {
            use crate::config_component as cc;
            use crate::config_model as cm;
            for c in [
                cc::CLASS_CLASS,
                cc::PARAMETER_CLASS,
                cc::INSTALLED_CLASS,
                cc::PLACEHOLDER_CLASS,
                cc::INSTANCE_CLASS,
                cc::VALUE_CLASS,
            ] {
                self.define(c, PropertyDef::new(cm::NAME_KEY, "Name", ValueType::Text));
            }
            // T11.44: a project component has a comment of its own too (ECU-014 edits it).
            for c in [cc::CLASS_CLASS, cc::PARAMETER_CLASS, cc::INSTANCE_CLASS] {
                self.define(
                    c,
                    PropertyDef::new(cm::COMMENT_KEY, "Comment", ValueType::Text),
                );
            }
            for (c, key, label, t) in [
                (
                    cc::CLASS_CLASS,
                    cc::SUPER_KEY,
                    "Superclass",
                    ValueType::Text,
                ),
                (
                    cc::CLASS_CLASS,
                    cc::INTERFACES_KEY,
                    "Interfaces",
                    ValueType::Text,
                ),
                (
                    cc::CLASS_CLASS,
                    crate::config_project::ORIGINAL_KEY,
                    "Original",
                    ValueType::Text,
                ),
                (
                    cc::CLASS_CLASS,
                    crate::config_project::ORIGINAL_NAME_KEY,
                    "Original's name",
                    ValueType::Text,
                ),
                (
                    cc::CLASS_CLASS,
                    cc::INTERFACE_KEY,
                    "Interface",
                    ValueType::Bool,
                ),
                (
                    cc::CLASS_CLASS,
                    cc::PERMITTED_KEY,
                    "Permitted levels",
                    ValueType::Text,
                ),
                (cc::CLASS_CLASS, cc::TOP_KEY, "Top level", ValueType::Bool),
                (
                    cc::CLASS_CLASS,
                    cc::ABSTRACT_KEY,
                    "Abstract",
                    ValueType::Bool,
                ),
                (cc::CLASS_CLASS, cc::IMAGE_KEY, "Image", ValueType::Text),
                (cc::PARAMETER_CLASS, cc::TYPE_KEY, "Type", ValueType::Text),
                (
                    cc::PARAMETER_CLASS,
                    cc::FORMULA_KEY,
                    "Formula",
                    ValueType::Text,
                ),
                (cc::PLACEHOLDER_CLASS, cc::TYPE_KEY, "Type", ValueType::Text),
                (
                    cc::PLACEHOLDER_CLASS,
                    cc::MULTIPLICITY_KEY,
                    "Multiplicity",
                    ValueType::Text,
                ),
                (cc::INSTALLED_CLASS, cc::OF_KEY, "Class", ValueType::Text),
                (
                    cc::INSTALLED_CLASS,
                    cc::INSTALLED_ORDER_KEY,
                    "Position in the component",
                    ValueType::Int,
                ),
                (cc::INSTANCE_CLASS, cc::OF_KEY, "Class", ValueType::Text),
                (
                    cc::INSTANCE_CLASS,
                    cc::PLACEHOLDER_KEY,
                    "Placeholder",
                    ValueType::Text,
                ),
                (
                    cc::INSTANCE_CLASS,
                    cc::POSITION_KEY,
                    "Position on the placeholder",
                    ValueType::Int,
                ),
                (cc::VALUE_CLASS, cc::DATUM_KEY, "Value", ValueType::Text),
                (cc::VALUE_CLASS, cc::FORMULA_KEY, "Formula", ValueType::Text),
                (
                    cc::INSTALLED_CLASS,
                    cc::DISABLER_KEY,
                    "Disabler",
                    ValueType::Text,
                ),
                (
                    cc::INSTANCE_CLASS,
                    cc::DISABLER_KEY,
                    "Disabler",
                    ValueType::Text,
                ),
                (
                    cc::CLASS_CLASS,
                    crate::config_discipline::RESOURCE_KEY,
                    "Resource",
                    ValueType::Text,
                ),
            ] {
                self.define(c, PropertyDef::new(key, label, t));
            }
        }
        // T11.25: data sources, images, image registers and their extensions (ADR-0183).
        {
            use crate::config_model as cm;
            use crate::config_source as cs;
            for c in [
                cs::SOURCE_CLASS,
                cs::IMAGE_CLASS,
                cs::REGISTER_CLASS,
                cs::EXTENSION_CLASS,
            ] {
                self.define(c, PropertyDef::new(cm::NAME_KEY, "Name", ValueType::Text));
            }
            for (c, key, label, t) in [
                (cs::SOURCE_CLASS, cs::KIND_KEY, "Kind", ValueType::Text),
                (cs::SOURCE_CLASS, cs::FILE_KEY, "File", ValueType::Text),
                (
                    cs::SOURCE_CLASS,
                    cs::SEPARATOR_KEY,
                    "Separator",
                    ValueType::Text,
                ),
                (
                    cs::SOURCE_CLASS,
                    cs::COMMENT_CHAR_KEY,
                    "Comment character",
                    ValueType::Text,
                ),
                (
                    cs::SOURCE_CLASS,
                    cs::URL_KEY,
                    "Connection URL",
                    ValueType::Text,
                ),
                (cs::SOURCE_CLASS, cs::USER_KEY, "User", ValueType::Text),
                (
                    cs::SOURCE_CLASS,
                    cs::PASSWORD_KEY,
                    "Encrypted password",
                    ValueType::Text,
                ),
                (
                    cs::SOURCE_CLASS,
                    cs::ENCODING_KEY,
                    "Encoding",
                    ValueType::Text,
                ),
                (
                    cs::SOURCE_CLASS,
                    cs::DRIVER_KEY,
                    "Java driver",
                    ValueType::Text,
                ),
                // ECM-026, ECM-027: file sources and images in the model.
                (
                    cs::SOURCE_CLASS,
                    crate::config_resource::CONTENT_KEY,
                    "Internal resource",
                    ValueType::Text,
                ),
                (
                    cs::IMAGE_CLASS,
                    crate::config_resource::CONTENT_KEY,
                    "Internal resource",
                    ValueType::Text,
                ),
                (
                    cs::SOURCE_CLASS,
                    cs::TABLE_KEY,
                    "Default table",
                    ValueType::Text,
                ),
                (
                    cs::SOURCE_CLASS,
                    cs::CONVERT_KEY,
                    "Convert column types",
                    ValueType::Bool,
                ),
                (cs::IMAGE_CLASS, cs::IMAGE_FILE_KEY, "File", ValueType::Text),
                (
                    cs::EXTENSION_CLASS,
                    cs::EXTENDS_KEY,
                    "Extends",
                    ValueType::Text,
                ),
                (cs::ASSIGNMENT_CLASS, cs::FOR_KEY, "Class", ValueType::Text),
                (
                    cs::ASSIGNMENT_CLASS,
                    cs::LIBRARY_IMAGE_KEY,
                    "Library image",
                    ValueType::Text,
                ),
                (
                    cs::ASSIGNMENT_CLASS,
                    cs::PROJECT_IMAGE_KEY,
                    "Project image",
                    ValueType::Text,
                ),
            ] {
                self.define(c, PropertyDef::new(key, label, t));
            }
        }
        // T11.28, T11.31: text disciplines, their parser configurations, the classes' output
        // types (ADR-0180) and internal resources.
        {
            use crate::config_component as cc;
            use crate::config_model as cm;
            use crate::config_text_discipline as td;
            for c in [td::DISCIPLINE_CLASS, td::PARSER_CLASS] {
                self.define(c, PropertyDef::new(cm::NAME_KEY, "Name", ValueType::Text));
            }
            for (c, key, label, t) in [
                (cc::CLASS_CLASS, td::OUTPUT_KEY, "Output", ValueType::Text),
                // T11.31: resources (ECM-010).
                (
                    cc::CLASS_CLASS,
                    crate::config_resource::CONTENT_KEY,
                    "Internal resource",
                    ValueType::Text,
                ),
                (
                    cc::PARAMETER_CLASS,
                    crate::config_param_def::RESOURCE_SELECTION_KEY,
                    "Selection values from the resource",
                    ValueType::Text,
                ),
                (
                    cc::PARAMETER_CLASS,
                    crate::config_resource::FROM_RESOURCE_KEY,
                    "From the resource",
                    ValueType::Bool,
                ),
                (
                    td::DISCIPLINE_CLASS,
                    td::TOP_KEY,
                    "Top-level component",
                    ValueType::Text,
                ),
                // T11.38: PLC disciplines and their variable kinds (ADR-0193).
                (
                    td::DISCIPLINE_CLASS,
                    td::PLC_KEY,
                    "PLC discipline",
                    ValueType::Bool,
                ),
                (
                    cc::PARAMETER_CLASS,
                    crate::config_plc::KIND_KEY,
                    "Variable kind",
                    ValueType::Text,
                ),
                (
                    td::DISCIPLINE_CLASS,
                    td::ROOT_KEY,
                    "Discipline root",
                    ValueType::Text,
                ),
                (
                    td::DISCIPLINE_CLASS,
                    td::FOLDER_KEY,
                    "Resource folder",
                    ValueType::Text,
                ),
                (
                    td::DISCIPLINE_CLASS,
                    td::PARSER_KEY,
                    "Parser configuration",
                    ValueType::Text,
                ),
                (
                    td::DISCIPLINE_CLASS,
                    td::NAMES_KEY,
                    "Names define sockets",
                    ValueType::Bool,
                ),
                (
                    td::DISCIPLINE_CLASS,
                    td::LABEL_KEY,
                    "Display name",
                    ValueType::Text,
                ),
                (
                    td::DISCIPLINE_CLASS,
                    td::UNIT_KEY,
                    "Parameter unit",
                    ValueType::Text,
                ),
                (
                    td::DISCIPLINE_CLASS,
                    td::SINGLE_FILE_KEY,
                    "One file for all contents",
                    ValueType::Bool,
                ),
                (
                    td::DISCIPLINE_CLASS,
                    td::INTERNAL_KEY,
                    "Store new resources in the model",
                    ValueType::Bool,
                ),
                (
                    td::DISCIPLINE_CLASS,
                    crate::config_plc_symbols::FORMAT_KEY,
                    "Symbol table",
                    ValueType::Text,
                ),
                (td::DISCIPLINE_CLASS, td::ICON_KEY, "Icon", ValueType::Text),
                (
                    td::DISCIPLINE_CLASS,
                    td::ROOT_LABEL_KEY,
                    "Name of the root",
                    ValueType::Text,
                ),
                (td::PARSER_CLASS, td::START_KEY, "Start", ValueType::Text),
                (
                    td::PARSER_CLASS,
                    td::SEPARATOR_KEY,
                    "Type separator",
                    ValueType::Text,
                ),
                (
                    td::PARSER_CLASS,
                    td::ASSIGN_KEY,
                    "Assignment",
                    ValueType::Text,
                ),
                (
                    td::PARSER_CLASS,
                    td::COMMENT_KEY,
                    "Comment",
                    ValueType::Text,
                ),
                (td::PARSER_CLASS, td::END_KEY, "End", ValueType::Text),
            ] {
                self.define(c, PropertyDef::new(key, label, t));
            }
        }
        // T11.6: configurator sequence actions and their command calls (ADR-0176).
        {
            use crate::config_action as ca;
            for (c, key, label, t) in [
                (
                    ca::ACTION_CLASS,
                    crate::config_model::NAME_KEY,
                    "Name",
                    ValueType::Text,
                ),
                (
                    ca::ACTION_CLASS,
                    ca::LABEL_KEY,
                    "Display name",
                    ValueType::Text,
                ),
                (
                    ca::ACTION_CLASS,
                    ca::PATH_KEY,
                    "Popup path",
                    ValueType::Text,
                ),
                (
                    ca::ACTION_CLASS,
                    ca::FOR_CLASS_KEY,
                    "Class",
                    ValueType::Text,
                ),
                (
                    ca::ACTION_CLASS,
                    ca::IN_LIBRARY_KEY,
                    "Visible in libraries",
                    ValueType::Bool,
                ),
                (
                    ca::ACTION_CLASS,
                    ca::IN_PROJECT_KEY,
                    "Visible in projects",
                    ValueType::Bool,
                ),
                (
                    ca::ACTION_CLASS,
                    ca::COUNT_KEY,
                    "Selection count",
                    ValueType::Text,
                ),
                (ca::CALL_CLASS, ca::COMMAND_KEY, "Command", ValueType::Text),
                (
                    ca::CALL_CLASS,
                    ca::ARGUMENTS_KEY,
                    "Arguments",
                    ValueType::Text,
                ),
                (ca::CALL_CLASS, ca::ORDER_KEY, "Order", ValueType::Int),
            ] {
                self.define(c, PropertyDef::new(key, label, t));
            }
        }
        // T11.12: parameter definitions and the parameters attached from them (ADR-0188).
        {
            use crate::config_param_def as pd;
            for (c, key, label, t) in [
                (
                    pd::DEF_CLASS,
                    crate::config_model::NAME_KEY,
                    "Name",
                    ValueType::Text,
                ),
                (
                    pd::DEF_CLASS,
                    crate::config_component::TYPE_KEY,
                    "Type",
                    ValueType::Text,
                ),
                (
                    pd::DEF_CLASS,
                    crate::config_model::COMMENT_KEY,
                    "Comment",
                    ValueType::Text,
                ),
                (pd::DEF_CLASS, pd::VALIDITY_KEY, "Validity", ValueType::Text),
                (pd::DEF_CLASS, pd::WARNING_KEY, "Warning", ValueType::Text),
                (
                    pd::DEF_CLASS,
                    pd::SELECTION_KEY,
                    "Selection values",
                    ValueType::Text,
                ),
                (
                    pd::DEF_CLASS,
                    pd::STANDARDIZED_KEY,
                    "Standardized",
                    ValueType::Bool,
                ),
                (
                    crate::config_component::PARAMETER_CLASS,
                    pd::DEFINITION_KEY,
                    "Definition",
                    ValueType::Text,
                ),
            ] {
                self.define(c, PropertyDef::new(key, label, t));
            }
        }
        // T11.15: notes on configurator objects (ECC-028).
        for (key, label) in [
            (crate::config_model::NAME_KEY, "Name"),
            (crate::config_finder::NOTE_TEXT_KEY, "Text"),
            (crate::config_finder::NOTE_FILE_KEY, "File"),
        ] {
            self.define(
                crate::config_finder::NOTE_CLASS,
                PropertyDef::new(key, label, ValueType::Text),
            );
        }
        // T11.14: project formulas and the static variant update (ADR-0190).
        for (c, key, label, t) in [
            (
                crate::config_component::VALUE_CLASS,
                crate::config_param_def::PROJECT_FORMULA_KEY,
                "Project formula",
                ValueType::Text,
            ),
            (
                crate::config_model::ASSEMBLY_CLASS,
                crate::config_model::TIER_KEY,
                "Reuse",
                ValueType::Text,
            ),
            (
                crate::config_action::ACTION_CLASS,
                crate::config_action::IMAGE_KEY,
                "Image",
                ValueType::Text,
            ),
            (
                crate::config_action::ACTION_CLASS,
                crate::config_action::TOOLBAR_KEY,
                "Project toolbar",
                ValueType::Bool,
            ),
            (
                crate::config_model::ASSEMBLY_CLASS,
                crate::config_project::STATIC_KEY,
                "Explicit variant update",
                ValueType::Bool,
            ),
            (
                crate::config_component::INSTANCE_CLASS,
                crate::config_project::OFF_KEY,
                "Switched off",
                ValueType::Bool,
            ),
        ] {
            self.define(c, PropertyDef::new(key, label, t));
        }
        // T11.13: extension points and the selection class limit (ADR-0189).
        for (c, key, label, t) in [
            (
                crate::config_component::PLACEHOLDER_CLASS,
                crate::config_component::EXTENSION_KEY,
                "Extension point",
                ValueType::Bool,
            ),
            (
                crate::config_component::PLACEHOLDER_CLASS,
                crate::config_component::SELECTION_KEY,
                "Selection formula",
                ValueType::Text,
            ),
        ] {
            self.define(c, PropertyDef::new(key, label, t));
        }
        // The model variables (ADR-0182, ADR-0292).
        for v in crate::config_model_vars::VARIABLES {
            use crate::config_model_vars::Kind;
            let t = match v.kind {
                Kind::Bool => ValueType::Bool,
                Kind::Int { .. } => ValueType::Int,
                Kind::Text | Kind::Choice(_) | Kind::Secret => ValueType::Text,
            };
            self.define(
                crate::config_model::MODEL_CLASS,
                PropertyDef::new(v.key, v.label, t),
            );
        }
        // T11.7: a class's form UI document (ADR-0177).
        self.define(
            crate::config_component::CLASS_CLASS,
            PropertyDef::new(crate::config_form::FORM_UI_KEY, "Form UI", ValueType::Text),
        );
        // T10.83: a nailboard's comparison setup (HDOC-039).
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(
                crate::harness_board_compare::SETUP_KEY,
                "Comparison",
                ValueType::Text,
            )
            .internal(),
        );
        // T10.83: a report's or drawing's user-defined translation (HDOC-049, HDOC-075).
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(
                crate::harness_translation::ENABLED_KEY,
                "User-defined translation",
                ValueType::Bool,
            ),
        );
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(
                crate::harness_translation::LANGUAGE_KEY,
                "Translation language",
                ValueType::Text,
            ),
        );
        self.define(
            crate::harness_project::DOCUMENT_CLASS,
            PropertyDef::new(
                crate::harness_translation::TEXTS_KEY,
                "Translated texts",
                ValueType::Text,
            )
            .internal(),
        );
        self.define(
            class::PROJECT,
            PropertyDef::new(
                crate::harness_reports::ROUNDING_KEY,
                "Length rounding",
                ValueType::Dec,
            ),
        );
        self.define(
            class::PROJECT,
            PropertyDef::new(
                crate::harness_report_types::GROUP_VARIANTS_KEY,
                "Group variants in the aggregated bill of materials",
                ValueType::Bool,
            ),
        );
        // T10.7: tags, constraints, mounting points and placed terminal levels.
        use crate::harness_navigator as hn;
        self.define(
            crate::parts::CLASS,
            PropertyDef::new(hn::TAGS_KEY, "Tags", ValueType::Text).category("Harness"),
        );
        self.define(
            crate::harness_manipulate::CONSTRAINT_CLASS,
            PropertyDef::new(hn::POINT_KEY, "Mounting point", ValueType::Int).internal(),
        );
        for (k, n) in [
            (hn::MOUNTING_POINTS_KEY, "Mounting points"),
            (hn::LEVELS_KEY, "Terminal designations per level"),
        ] {
            self.define(
                hd::PLACEMENT_CLASS,
                PropertyDef::new(k, n, ValueType::Text).internal(),
            );
        }
        self.define(
            class::PROJECT,
            PropertyDef::new(hpj::LIBRARIES_KEY, "Library connections", ValueType::Text).internal(),
        );
        self.define(
            class::PROJECT,
            PropertyDef::new(hpj::ACTIVE_LIBRARY_KEY, "Active library", ValueType::Text)
                .category("Harness"),
        );
        // HPRJ-088: chosen at creation, never changed.
        self.define(
            class::PROJECT,
            PropertyDef::new(hpj::FLAVOUR_KEY, "Harness flavour", ValueType::Text).internal(),
        );
        let types: Vec<(Value, String)> = hp::NumberType::ALL
            .iter()
            .map(|t| (Value::Text(t.key().into()), t.label().into()))
            .collect();
        for d in [
            PropertyDef::new(hp::NUMBER_TYPE_KEY, "Type", ValueType::Text)
                .editor(Editor::Choice(types)),
            PropertyDef::new(hp::NUMBER_COMPANY_KEY, "Company", ValueType::Text),
            PropertyDef::new(hp::NUMBER_VALUE_KEY, "Number", ValueType::Text),
        ] {
            self.define(hp::NUMBER_CLASS, d);
        }
        self.define(
            crate::parts::DATABASE_CLASS,
            PropertyDef::new(hl::CATEGORIES_KEY, "Harness categories", ValueType::Text).internal(),
        );
        self.define(
            crate::parts::DATABASE_CLASS,
            PropertyDef::new(
                hl::PASSWORD_KEY,
                "Harness library password",
                ValueType::Text,
            )
            .internal(),
        );
    }

    fn define_harness(&mut self) {
        use crate::format::Choice;
        for k in crate::harness::Kind::ALL {
            if let Some(d) = self.get(crate::connection::CLASS, k.name_key()).cloned() {
                self.define(crate::function::CLASS, d);
            }
        }
    }

    /// FLU-016: a function's subtrade, a text in the project's languages (the catalogue has it
    /// on connections).
    fn define_trades(&mut self) {
        // FLU-016: a trade is chosen by name.
        for class in [crate::function::CLASS, class::PAGE] {
            if let Some(d) = self.get(class, crate::trade::KEY).cloned() {
                self.define(class, d.choices::<crate::trade::Trade>());
            }
        }
        // FLU-028: a connection's trade, derived from its ends by the update.
        if let Some(d) = self.get(crate::function::CLASS, crate::trade::KEY).cloned() {
            self.define(crate::connection::CLASS, d.read_only());
        }
        if let Some(d) = self
            .get(crate::connection::CLASS, crate::trade::SUBTRADE_KEY)
            .cloned()
        {
            self.define(crate::function::CLASS, d);
        }
    }

    /// ADR-0106, ADR-0256: what a part placement stores of its own: its clearances, whether
    /// its extension is its part's, the macro it is drawn with and its rail (GED-078,
    /// GED-084, GED-086).
    fn define_panel_layout(&mut self) {
        use crate::panel_layout as pl;
        for (key, name, t) in [
            (pl::CLEARANCE_LEFT_KEY, "Clearance left", ValueType::Dec),
            (pl::CLEARANCE_RIGHT_KEY, "Clearance right", ValueType::Dec),
            (pl::CLEARANCE_ABOVE_KEY, "Clearance above", ValueType::Dec),
            (pl::CLEARANCE_BELOW_KEY, "Clearance below", ValueType::Dec),
            (pl::MANUAL_KEY, "Extension of its own", ValueType::Bool),
            (pl::GRAPHIC_KEY, "Part graphic", ValueType::Text),
            (pl::RAIL_KEY, "Mounting rail", ValueType::Text),
        ] {
            self.define(
                crate::function::CLASS,
                PropertyDef::new(key, name, t).internal(),
            );
        }
        // GED-081: entered on the panel and on a device's main function.
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                pl::MOUNTING_SITE_KEY,
                "Mounting site (describing)",
                ValueType::MlText,
            )
            .category("General"),
        );
    }

    /// ADR-0116, ADR-0257: what operational sequence sheets store: the function a functional
    /// placement shows, a GRAFCET element's kind, variant and links, and what a line between
    /// elements links.
    fn define_sequence(&mut self) {
        use crate::grafcet as g;
        let internal =
            |key: &str, name: &str| PropertyDef::new(key, name, ValueType::Text).internal();
        self.define(
            crate::function::CLASS,
            internal(crate::sequence::SOURCE_KEY, "Function shown"),
        );
        self.define(
            class::GRAPHICAL_ELEMENT,
            internal(g::LINK_KEY, "GRAFCET link"),
        );
        for (key, name) in [
            (g::KIND_KEY, "GRAFCET element"),
            (g::VARIANT_KEY, "GRAFCET variant"),
            (g::STEP_KEY, "GRAFCET step"),
        ] {
            self.define(class::GROUP, internal(key, name));
        }
        self.define(
            class::GROUP,
            internal(g::FOLLOWS_KEY, "GRAFCET predecessor").slots(Slots::Open),
        );
    }

    /// ADR-0113: a segment definition's own data, beside the catalogue's.
    fn define_segments(&mut self) {
        use crate::segments as sg;
        for (key, name, t) in [
            (sg::NAME_KEY, "Identifying name", ValueType::Text),
            (sg::BASIC_KEY, "Basic segment definition", ValueType::Int),
            (sg::INSERT_IN_KEY, "Can be inserted in", ValueType::Text),
            (sg::CONFIGURATION_KEY, "Configuration", ValueType::Text),
            (sg::DO_NOT_USE_KEY, "Do not use anymore", ValueType::Bool),
        ] {
            self.define(
                sg::DEFINITION_CLASS,
                PropertyDef::new(key, name, t).internal(),
            );
        }
        if let Some(d) = self
            .classes
            .get_mut(class::PAGE)
            .and_then(|m| m.get_mut(crate::segment_graphics::PAGE_SEGMENT_KEY))
        {
            d.editor = Editor::Segment;
        }
        // PRE-013: the planned PLC rows carry the segment's PLC address keys.
        use crate::planning as pl;
        let rows: Vec<PropertyDef> = self
            .classes
            .get(sg::CLASS)
            .into_iter()
            .flat_map(|m| m.values())
            .filter(|d| d.key.starts_with("plc_address_"))
            .cloned()
            .collect();
        // On a segment they are indexed rows; a row object holds one of each.
        for mut d in rows {
            d.slots = Slots::Single;
            match d.key.as_str() {
                pl::DIRECTION_KEY => {
                    let names = ["Undefined", "Input", "Output"];
                    d.editor = Editor::Choice(
                        (0..)
                            .zip(names)
                            .map(|(n, name)| (Value::Int(n), name.to_string()))
                            .collect(),
                    );
                }
                pl::DATA_TYPE_KEY => {
                    let types = crate::plc_address::DATA_TYPES;
                    d.editor = Editor::Suggest(types.iter().map(|t| t.to_string()).collect());
                }
                _ => {}
            }
            self.define(pl::PLC_CLASS, d);
        }
        self.define(
            pl::PLC_CLASS,
            PropertyDef::new(pl::PLC_POSITION_KEY, "Row", ValueType::Int).internal(),
        );
        for (key, name) in [
            (pl::DOCUMENTS_KEY, "Documents"),
            (pl::PAGES_KEY, "Pages"),
            (crate::planning_macro::VALUES_KEY, "Placeholder values"),
        ] {
            self.define(
                sg::CLASS,
                PropertyDef::new(key, name, ValueType::Text).internal(),
            );
        }
        // PRE-020, PRE-021: the segment a function or structure box is linked to.
        for class in [crate::function::CLASS, crate::boxes::STRUCTURE_BOX_CLASS] {
            for (key, name) in [
                (pl::LINK_KEY, "Linked segment"),
                (
                    crate::planning_place::ITEM_KEY,
                    "Linked template or PLC address",
                ),
            ] {
                self.define(
                    class,
                    PropertyDef::new(key, name, ValueType::Text).internal(),
                );
            }
        }
        // PRE-026: a template's macro ID.
        if let Some(d) = self
            .get(crate::function::CLASS, pl::MACRO_ID_FUNCTION_KEY)
            .cloned()
        {
            self.define(crate::function_template::CLASS, d);
        }
        // PRE-018: a link names the segment it stands for.
        self.define(
            sg::LINK_CLASS,
            PropertyDef::new(sg::LINK_TARGET_KEY, "Linked segment", ValueType::Text).internal(),
        );
    }

    /// ADR-0217: what the catalogue lists for strips, plugs and cables in reports and for 3D
    /// functions, on the objects it is computed for; no object has those classes, so property
    /// lists, filters and forms would never offer it.
    /// ADR-0119, ADR-0142: a placement in a layout space is a function, so what the catalogue
    /// says of thermal design on placements are function properties (MFG-041, MFG-042).
    fn mirror_thermal(&mut self) {
        use crate::thermal as th;
        use crate::thermal_air as air;
        let on_placements = [
            th::FIELD_KEY,
            th::DEVICE_FIELD_KEY,
            th::SIMULTANEITY_KEY,
            th::CURRENT_KEY,
            th::LOSS_KEY,
            th::SITUATION_KEY,
        ];
        let temperatures = th::TEMPERATURES.map(|(key, _)| key);
        let angles = [air::INTAKE_KEY, air::DISCHARGE_KEY, air::REACH_KEY];
        let reserved = air::RESERVED_KEYS.into_iter().flatten();
        for (class, keys) in [
            (
                "3d_function",
                on_placements.into_iter().chain(temperatures).collect(),
            ),
            ("3d_part_placement_thermal_design", angles.to_vec()),
            ("mechanical_object", reserved.collect::<Vec<_>>()),
        ] {
            for key in keys {
                let Some(mut d) = self.get(class, key).cloned() else {
                    continue;
                };
                d.category = "Thermal design".into();
                if key == th::SITUATION_KEY {
                    d = d.choices::<th::Situation>();
                }
                self.define(crate::function::CLASS, d);
            }
        }
    }

    fn mirror_computed(&mut self) {
        for (carrier, class, keys) in crate::computed::carried() {
            for key in keys {
                if self.get(carrier, &key).is_none()
                    && let Some(d) = self.get(class, &key).cloned()
                {
                    self.define(carrier, d);
                }
            }
        }
    }

    /// ADR-0110: routing paths are functions, so the catalogue's routing path properties
    /// are function properties; connections are routed like cables, with a track and its
    /// path types.
    fn mirror_topology(&mut self) {
        // CAB-075: a harness definition's descriptive mounting site, which its part
        // references read as they read a structure box's.
        if let Some(d) = self
            .get(
                crate::boxes::STRUCTURE_BOX_CLASS,
                "mounting_site_describing",
            )
            .cloned()
        {
            self.define(crate::function::CLASS, d);
        }
        use crate::routing as rt;
        use crate::topology as t;
        // CAB-050: the order of the part, for the placeholders of a summarized parts list.
        for (key, name, ty) in [
            (
                rt::ORDER_UNITS_KEY,
                "Order quantity in delivery units",
                ValueType::Int,
            ),
            (rt::ORDER_LENGTH_KEY, "Order length (m)", ValueType::Dec),
        ] {
            self.define(
                crate::part_reference::CLASS,
                PropertyDef::new(key, name, ty)
                    .read_only()
                    .category("Placement, quantities and assignment"),
            );
        }
        for key in [
            t::SOURCE_KEY,
            t::TARGET_KEY,
            t::PATH_TYPE_KEY,
            t::AUTOMATIC_LENGTH_KEY,
            rt::HEIGHT_KEY,
            rt::DIRECTION_KEY,
            rt::FILL_KEY,
            rt::PATH_CROSS_SECTION_KEY,
            rt::FILTER_KEY,
            t::AUTOMATIC_PATH_KEY,
        ] {
            if let Some(d) = self.get("routing_path_topology", key).cloned() {
                self.define(crate::function::CLASS, d);
            }
        }
        for key in [t::TRACK_KEY, t::PATH_TYPES_KEY] {
            if let Some(d) = self.get(crate::function::CLASS, key).cloned() {
                self.define(crate::connection::CLASS, d);
            }
        }
        for class in [crate::function::CLASS, crate::connection::CLASS] {
            self.define(
                class,
                PropertyDef::new(t::TRACK_IDS_KEY, "Routing track (paths)", ValueType::Text)
                    .internal(),
            );
        }
        // CAB-055, CAB-061: generation at structure routing points.
        {
            use crate::topology_structures as ts;
            self.define(
                crate::function::CLASS,
                PropertyDef::new(ts::FILTER_KEY, "Connected structures", ValueType::Text)
                    .internal(),
            );
            self.define(
                crate::function::CLASS,
                PropertyDef::new(
                    ts::GENERATED_FOR_KEY,
                    "Generated for structure routing point",
                    ValueType::Text,
                )
                .internal(),
            );
        }
        // CAB-045: routing connections carry a connection's route data.
        for key in [
            rt::LENGTH_KEY,
            rt::POINT_LENGTH_SOURCE_KEY,
            rt::POINT_LENGTH_TARGET_KEY,
            rt::SPECIFICATION_KEY,
            rt::PROTECTED_KEY,
            // CAB-045: what the ends' connection points ask for.
            crate::wiring3d::SOURCE_TERMINATION_KEY,
            crate::wiring3d::TARGET_TERMINATION_KEY,
            crate::fluid_check::SOURCE_KEY,
            crate::fluid_check::TARGET_KEY,
            t::TRACK_KEY,
            t::PATH_TYPES_KEY,
            // CAB-052: the splicers passed.
            rt::SPLICERS_EXIST_KEY,
            rt::SPLICERS_KEY,
            rt::SPLICERS_SORTED_KEY,
            rt::SPLICER_DISTANCE_KEY,
        ] {
            if let Some(d) = self.get(crate::connection::CLASS, key).cloned() {
                self.define(rt::CLASS, d);
            }
        }
        if let Some(d) = self
            .get("routing_connection_topology", rt::SINGLE_LINE_KEY)
            .cloned()
        {
            self.define(rt::CLASS, d);
        }
        // CAB-045: a cable is protected at its functions.
        if let Some(d) = self
            .get(crate::connection::CLASS, rt::PROTECTED_KEY)
            .cloned()
        {
            self.define(crate::function::CLASS, d);
        }
        for (key, name) in [
            (rt::ROUTED_KEY, "Routed connection"),
            (rt::SOURCE_KEY, "Source topology function"),
            (rt::TARGET_KEY, "Target topology function"),
            (t::TRACK_IDS_KEY, "Routing track (paths)"),
        ] {
            self.define(
                rt::CLASS,
                PropertyDef::new(key, name, ValueType::Text).internal(),
            );
        }
        // CAB-060: a topology function's local connection point pattern, edited in its tab.
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                t::LOCAL_PATTERN_KEY,
                "Local connection point pattern",
                ValueType::Text,
            )
            .internal(),
        );
        self.define(
            crate::function::CLASS,
            PropertyDef::new(
                t::RENAMED_POINTS_KEY,
                "Identities of the part's connection points",
                ValueType::Text,
            )
            .internal(),
        );
        // CAB-054: the general switch of a path's connection filter.
        self.define(
            crate::function::CLASS,
            PropertyDef::new(rt::FILTER_OFF_KEY, "Connection filter off", ValueType::Bool)
                .internal(),
        );
    }

    /// ADR-0061: a free address of the assignment list carries a PLC point's address data
    /// under the same keys, with the CPU it belongs to.
    fn mirror_free_plc_address(&mut self) {
        use crate::plc_list as l;
        for key in [
            crate::plc::ADDRESS_KEY,
            crate::plc::DATA_TYPE_KEY,
            crate::plc::SYMBOLIC_ADDRESS_KEY,
            crate::plc::SIGNAL_RANGE_KEY,
            l::GROUP_KEY,
            l::DELETE_KEY,
            crate::function::FUNCTION_TEXT_KEY,
        ] {
            if let Some(d) = self.get(crate::function::CLASS, key).cloned() {
                self.define(l::FREE_CLASS, Self::writable(d));
            }
        }
        self.define(
            l::FREE_CLASS,
            PropertyDef::new(l::CPU_KEY, "CPU", ValueType::Text).category("PLC data"),
        );
    }

    /// ADR-0043: a connection definition point carries the connection's data under the
    /// same keys, as the connection defines them, except what only a definition point can
    /// set: its function definition, representation type and exchange flag are user edits
    /// there, read-only results on the connection.
    fn mirror_definition_point(&mut self) {
        use crate::connection as c;
        use crate::definition_point as dp;
        for key in crate::connection_data::definition_point_keys() {
            if let Some(d) = self.get(c::CLASS, key).cloned() {
                self.define(dp::CLASS, Self::writable(d));
            }
        }
        for key in [
            crate::connection_data::CROSS_SECTION_WITH_UNIT_KEY,
            crate::connection_data::COLOR_NAME_KEY,
        ] {
            if let Some(d) = self.get(c::CLASS, key).cloned() {
                self.define(dp::CLASS, d);
            }
        }
        // ADR-0046: a potential definition point gives the potential's connections their
        // data defaults (CON-028), except what only a connection definition point gives;
        // ADR-0112: a net definition point the same to its net's.
        for key in crate::connection_data::definition_point_keys()
            .filter(|k| !crate::connection_data::only_from_definition_points(k))
        {
            if let Some(d) = self.get(c::CLASS, key).cloned() {
                self.define(crate::potential::CLASS, Self::writable(d.clone()));
                self.define(crate::net::CLASS, Self::writable(d));
            }
        }
        // PRE-046, PRE-055: a piping definition point gives its piping the cross-section or
        // diameter and the graphic of its lines.
        for key in crate::connection_data::FORMAT.into_iter().chain([
            crate::connection_data::CROSS_SECTION_KEY,
            crate::connection_data::CROSS_SECTION_UNIT_KEY,
        ]) {
            if let Some(d) = self.get(c::CLASS, key).cloned() {
                self.define(crate::piping::CLASS, Self::writable(d));
            }
        }
        // EDT-048: block properties and their formats on the connection objects, as on
        // functions.
        for key in [
            crate::block_format::VALUE_KEY,
            crate::block_format::FORMAT_KEY,
        ] {
            if let Some(d) = self.get(crate::function::CLASS, key).cloned() {
                for class in crate::block_format::CLASSES
                    .into_iter()
                    .filter(|k| *k != crate::function::CLASS && *k != class::PAGE)
                {
                    self.define(class, d.clone());
                }
            }
        }
    }

    fn writable(mut d: PropertyDef) -> PropertyDef {
        d.read_only = false;
        d
    }

    /// A page deleted in a revision project keeps the page's properties (PDAT-049).
    fn mirror_deleted_page(&mut self) {
        let defs: Vec<PropertyDef> = self.class(class::PAGE).cloned().collect();
        for d in defs {
            self.define(crate::revision::DELETED_PAGE_CLASS, d);
        }
    }

    /// Parses the bundled catalog (`props/catalog.toml`, generated by `tools/gen_props.py`).
    pub fn catalog() -> Result<Self, String> {
        Self::from_catalog_toml(include_str!("../props/catalog.toml"))
    }

    pub fn from_catalog_toml(text: &str) -> Result<Self, String> {
        #[derive(serde::Deserialize)]
        struct Entry {
            class: String,
            key: String,
            name: String,
            r#type: String,
            unit: String,
            category: String,
            description: String,
            slots: i64,
            read_only: bool,
        }
        #[derive(serde::Deserialize)]
        struct Catalog {
            prop: Vec<Entry>,
        }
        let cat: Catalog = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut r = Self::new();
        for e in cat.prop {
            let value_type = match e.r#type.as_str() {
                "text" => ValueType::Text,
                "ml_text" => ValueType::MlText,
                "int" => ValueType::Int,
                "dec" => ValueType::Dec,
                "bool" => ValueType::Bool,
                "coord" => ValueType::Coord,
                "datetime" => ValueType::DateTime,
                "quantity" => {
                    ValueType::Quantity(UnitGroup::from_key(&e.unit).ok_or_else(|| {
                        format!("{}.{}: unknown unit '{}'", e.class, e.key, e.unit)
                    })?)
                }
                other => return Err(format!("{}.{}: unknown type '{other}'", e.class, e.key)),
            };
            let slots = match e.slots {
                0 => Slots::Single,
                n if n < 0 => Slots::Open,
                n => Slots::Fixed(u16::try_from(n).map_err(|_| format!("{}: slots", e.key))?),
            };
            r.define(
                &e.class,
                PropertyDef {
                    key: e.key,
                    name: e.name,
                    value_type,
                    slots,
                    read_only: e.read_only,
                    category: e.category,
                    description: e.description,
                    editor: Editor::Plain,
                    internal: false,
                },
            );
        }
        Ok(r)
    }

    /// The hand-written minimal registry for project and page objects. The full catalog
    /// (T1.2) is generated from the spec and merged on top; keys match the spec tables.
    pub fn builtin() -> Self {
        use ValueType::*;
        let mut r = Self::new();
        // TRN-004: any object's texts may have fragments that are not translated.
        r.define(
            class::OBJECT,
            PropertyDef::new(
                crate::dictionary::EXCLUDED_FRAGMENTS_KEY,
                "Text excluded from translation",
                Text,
            )
            .internal(),
        );
        for d in [
            PropertyDef::new("project_name", "Project name", Text).read_only(),
            PropertyDef::new("project_description", "Project description", MlText),
            PropertyDef::new("job_number", "Job number", Text),
            PropertyDef::new("commission", "Commission", MlText),
            PropertyDef::new("customer_name", "Customer", Text).category("Customer"),
            PropertyDef::new("creator", "Creator", Text).category("Lifecycle"),
            PropertyDef::new("creation_date", "Created", DateTime)
                .read_only()
                .category("Lifecycle"),
        ] {
            r.define(class::PROJECT, d);
        }
        for d in [
            PropertyDef::new("page_name", "Page name", Text),
            PropertyDef::new("page_description", "Page description", MlText),
            PropertyDef::new("page_type", "Page type", Text),
            PropertyDef::new("page_name_full", "Full page name", Text).read_only(),
            PropertyDef::new("functional_assignment", "Functional assignment", Text)
                .category("Structure"),
            PropertyDef::new("function_designation", "Function designation", Text)
                .category("Structure"),
            PropertyDef::new("installation_site", "Installation site", Text).category("Structure"),
            PropertyDef::new("location_designation", "Location designation", Text)
                .category("Structure"),
            PropertyDef::new("document_type", "Document type", Text).category("Structure"),
            PropertyDef::new("user_defined_structure", "User-defined structure", Text)
                .category("Structure"),
            PropertyDef::new("plot_frame_name", "Plot frame", Text).category("Format"),
            PropertyDef::new("form_name", "Form", Text).category("Format"),
            PropertyDef::new("scale", "Scale", Dec).category("Format"),
            PropertyDef::new("grid", "Grid", Quantity(UnitGroup::Length)).category("Format"),
            // Path designations (ADR-0014): written by "Update path designations".
            PropertyDef::new(crate::plot_frame::FIRST_PATH_KEY, "First path", Int)
                .read_only()
                .category("Format"),
            PropertyDef::new(crate::plot_frame::PATH_SUFFIX_KEY, "Path suffix", Text)
                .read_only()
                .category("Format"),
            // DEV-056: overriding the plot frame's coordinates for automatic placement.
            PropertyDef::new(
                crate::plot_frame::AUTO_Y_KEY,
                "Y coordinate for automatic property placement",
                Dec,
            )
            .category("Format"),
            PropertyDef::new(
                crate::plot_frame::AUTO_X_KEY,
                "X coordinate for automatic property placement",
                Dec,
            )
            .category("Format"),
            PropertyDef::new("external_document", "External document", Text),
            // MAC-011, MAC-013: the page macro a macro project's page belongs to; set by the
            // macro navigator, not typed.
            PropertyDef::new(crate::macros::PAGE_MACRO_NAME_KEY, "Page macro", Text)
                .read_only()
                .category("Macro"),
            PropertyDef::new(
                crate::macros::PAGE_MACRO_INSERTED_BY_KEY,
                "Macro inserted by",
                Text,
            )
            .read_only()
            .category("Macro"),
            // PRE-025: pages made from the macros of planning objects.
            PropertyDef::new(
                crate::planning_place::GENERATED_PAGE_KEY,
                "Automatically generated by pre-planning",
                Bool,
            )
            .read_only()
            .category("Macro"),
            PropertyDef::new(
                crate::planning_place::MACRO_OF_KEY,
                "Page macro of segment",
                Text,
            )
            .internal(),
            storage_def(),
            source_def(),
            PropertyDef::new("creator", "Creator", Text).category("Lifecycle"),
            PropertyDef::new("creation_date", "Created", DateTime)
                .read_only()
                .category("Lifecycle"),
            PropertyDef::new("modification_date_automatic", "Last modified", DateTime)
                .read_only()
                .category("Lifecycle"),
            // PAGE-054: "changed pages only" prints what changed since this.
            // ECM-048: the configurator component a generated page comes from.
            PropertyDef::new("configurator_component", "Configurator component", Text)
                .category("Lifecycle"),
            PropertyDef::new(crate::page::PRINT_DATE_KEY, "Last printed", DateTime)
                .read_only()
                .category("Lifecycle"),
            PropertyDef::new("last_editor_sign_in_name", "Last editor", Text)
                .read_only()
                .category("Lifecycle"),
            PropertyDef::new("supplementary_field", "Supplementary field", MlText)
                .slots(Slots::Fixed(1000))
                .category("Supplementary"),
            // ADR-0026: like the other structure identifiers, changed through the page dialogs.
            PropertyDef::new(
                crate::identifier::Block::ObjectIdentifier.key(),
                "Object identifier (EN 61355)",
                Text,
            )
            .read_only()
            .category("structure identifiers of the page"),
        ] {
            r.define(class::PAGE, d);
        }
        // The format of graphical elements (T2.13; GED-054, PRPC-041).
        {
            use crate::format::{self as f, Fill, LineEnd, LineType};
            let fill_patterns = f::PATTERNS
                .iter()
                .map(|p| (Value::Text(p.key.into()), p.name.to_string()))
                .collect();
            for d in [
                PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                PropertyDef::new(crate::graphics::LINE_THICKNESS_KEY, "Line thickness", Coord),
                PropertyDef::new(f::LINE_TYPE_KEY, "Line type", Int).choices::<LineType>(),
                PropertyDef::new(f::PATTERN_LENGTH_KEY, "Pattern length", Coord),
                PropertyDef::new(f::LINE_END_KEY, "Line end style", Int).choices::<LineEnd>(),
                PropertyDef::new(f::PROJECTION_KEY, "Projection", Bool),
                PropertyDef::new(f::NOT_PRINTED_KEY, "Not printed", Bool).internal(),
                PropertyDef::new(f::VISIBILITY_KEY, "Visibility", Int).choices::<f::Visibility>(),
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                PropertyDef::new(f::FILL_KEY, "Fill", Int).choices::<Fill>(),
                PropertyDef::new(f::FILL_OWN_COLOR_KEY, "Fill in its own colour", Bool),
                PropertyDef::new(f::FILL_COLOR_KEY, "Fill colour", Int).editor(Editor::Color),
                PropertyDef::new(f::FILL_PATTERN_KEY, "Fill pattern", Text)
                    .editor(Editor::Choice(fill_patterns)),
                PropertyDef::new(f::FILL_SCALE_KEY, "Pattern scale (%)", Dec),
                PropertyDef::new(f::FILL_ANGLE_KEY, "Pattern angle", Dec),
            ] {
                r.define(class::GRAPHICAL_ELEMENT, d.category("Format"));
            }
            // The border of a model view (P3D-050).
            for d in [
                PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                PropertyDef::new(crate::graphics::LINE_THICKNESS_KEY, "Line thickness", Coord),
                PropertyDef::new(f::LINE_TYPE_KEY, "Line type", Int).choices::<LineType>(),
                PropertyDef::new(f::PATTERN_LENGTH_KEY, "Pattern length", Coord),
                PropertyDef::new(f::VISIBILITY_KEY, "Visibility", Int).choices::<f::Visibility>(),
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
            ] {
                r.define(crate::model_view::CLASS, d.category("Format"));
            }
            // A component's symbol graphics take a format too (DEV-052, GED-032).
            for d in [
                PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                PropertyDef::new(crate::graphics::LINE_THICKNESS_KEY, "Line thickness", Coord),
                PropertyDef::new(f::LINE_TYPE_KEY, "Line type", Int).choices::<LineType>(),
                PropertyDef::new(f::VISIBILITY_KEY, "Visibility", Int).choices::<f::Visibility>(),
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                // DEV-052: boxes fill in their line colour.
                PropertyDef::new(f::FILL_KEY, "Fill", Int).choices::<Fill>(),
            ] {
                r.define(crate::function::CLASS, d.category("Format"));
            }
            // Device cross-references (EDT-002, EDT-013, ADR-0048).
            {
                use crate::xref as x;
                let modes = x::Display::ALL
                    .iter()
                    .map(|m| (Value::Int(m.code()), m.label().to_string()))
                    .collect();
                for d in [
                    PropertyDef::new(x::KEY, "Cross-reference", Text).read_only(),
                    PropertyDef::new(x::PLACEMENT_KEY, "Placement (cross-reference)", Text)
                        .read_only(),
                    PropertyDef::new(x::MANUAL_KEY, "Manual cross-reference", Text),
                    PropertyDef::new(x::DISPLAY_KEY, "Cross-reference display", Int)
                        .editor(Editor::Choice(modes)),
                    PropertyDef::new(x::PER_LINE_KEY, "Cross-references per row / column", Int),
                ] {
                    r.define(crate::function::CLASS, d.category("Cross-reference"));
                }
                // EDT-007, DEV-057: the contact image, edited on the Display tab.
                r.define(
                    crate::function::CLASS,
                    PropertyDef::new(crate::contact_image::KEY, "Contact image", Text).internal(),
                );
            }
            // CAB-030: a cable's units, as on connections (CON-031), and its formatted
            // properties for reports.
            {
                use crate::cable as cb;
                use crate::connection_data::{CrossSectionUnit, LengthUnit};
                for d in [
                    PropertyDef::new(
                        cb::CROSS_SECTION_UNIT_KEY,
                        "Unit (cross-section / diameter)",
                        Int,
                    )
                    .choices::<CrossSectionUnit>(),
                    PropertyDef::new(
                        cb::ALTERNATIVE_UNIT_KEY,
                        "Unit (alternative cross-section / diameter)",
                        Int,
                    )
                    .choices::<CrossSectionUnit>(),
                    PropertyDef::new(cb::LENGTH_UNIT_KEY, "Unit of length", Int)
                        .choices::<LengthUnit>(),
                ] {
                    r.define(crate::function::CLASS, d.category("Cable"));
                }
                // CAB-006: where a cable's or shield's DT shows.
                for d in [
                    PropertyDef::new(cb::ARRANGEMENT_KEY, "Property arrangement (cable)", Int)
                        .choices::<cb::Arrangement>(),
                    PropertyDef::new(cb::ANGLE_KEY, "Angle (cable)", Int)
                        .choices::<cb::LabelAngle>(),
                    PropertyDef::new(cb::OFFSET_X_KEY, "Offset X (cable)", Coord),
                    PropertyDef::new(cb::OFFSET_Y_KEY, "Offset Y (cable)", Coord),
                ] {
                    r.define(crate::function::CLASS, d.category("Display"));
                }
                for (key, name) in [
                    (
                        cb::CROSS_SECTION_WITH_UNIT_KEY,
                        "Cross-section / diameter with unit",
                    ),
                    (
                        cb::ALTERNATIVE_WITH_UNIT_KEY,
                        "Alternative cross-section / diameter with unit",
                    ),
                    (
                        cb::CONNECTIONS_CROSS_SECTION_KEY,
                        "Connections x cross-section",
                    ),
                    (
                        cb::CONNECTIONS_CROSS_SECTION_UNIT_KEY,
                        "Connections x cross-section with unit",
                    ),
                    (
                        cb::TYPE_CONNECTIONS_KEY,
                        "Type, connections x cross-section",
                    ),
                    (
                        cb::TYPE_CONNECTIONS_LENGTH_KEY,
                        "Type, connections x cross-section and length",
                    ),
                ] {
                    r.define(
                        crate::function::CLASS,
                        PropertyDef::new(key, name, Text)
                            .read_only()
                            .category("Cable"),
                    );
                }
            }
            // Part references (T5.7, ADR-0065): a row's quantity, source and position; the
            // function's part keys read its rows.
            {
                use crate::part_reference as pr;
                for d in [
                    PropertyDef::new(pr::COUNT_KEY, "Quantity", Int),
                    PropertyDef::new(pr::SOURCE_KEY, "Data source", Text),
                    PropertyDef::new(pr::POSITION_KEY, "Position", Int).internal(),
                ] {
                    r.define(
                        pr::CLASS,
                        d.category("placement, quantities and assignment"),
                    );
                }
                // TRM-027: the form position of each connection point's connections.
                r.define(
                    crate::function::CLASS,
                    PropertyDef::new(
                        crate::function::FORM_POSITION_KEY,
                        "Connection point logic form position",
                        Int,
                    )
                    .slots(Slots::Open)
                    .category("Function data"),
                );
                // T5.8: a function's row in its part's device definition.
                r.define(
                    crate::function::CLASS,
                    PropertyDef::new(
                        crate::device_selection::DEFINITION_POSITION_KEY,
                        "Position in the device definition",
                        Int,
                    )
                    .internal(),
                );
                for key in [pr::FUNCTION_NUMBER_KEY, pr::FUNCTION_VARIANT_KEY] {
                    if let Some(d) = r.get(crate::function::CLASS, key).cloned() {
                        r.define(crate::function::CLASS, d.read_only());
                    }
                }
            }
            // Check messages and the status of check runs (T5.29, ADR-0070).
            {
                use crate::check as ck;
                for (k, n, t) in [
                    (ck::NUMBER_KEY, "Number", Int),
                    (ck::CATEGORY_KEY, "Category", Int),
                    (ck::TYPE_KEY, "Type of check", Int),
                    (ck::OBJECT_KEY, "Object", Text),
                    (ck::PAGE_KEY, "Page", Text),
                    (ck::DT_KEY, "Device tag", Text),
                    (ck::ARGS_KEY, "Arguments", Text),
                    (ck::GENERATOR_KEY, "Generated by", Text),
                    (ck::X_KEY, "X", Int),
                    (ck::Y_KEY, "Y", Int),
                ] {
                    r.define(ck::MESSAGE_CLASS, PropertyDef::new(k, n, t).read_only());
                }
                r.define(
                    ck::MESSAGE_CLASS,
                    PropertyDef::new(ck::COMPLETED_KEY, "Completed", Bool),
                );
                for (k, n, t) in [
                    (ck::STATUS_CLASS_KEY, "Message class", Int),
                    (ck::STATUS_DATE_KEY, "Date of project check", DateTime),
                    (ck::STATUS_VERSION_KEY, "Version", Text),
                    (ck::STATUS_SCHEME_KEY, "Test scheme", Text),
                    (ck::STATUS_COUNTS_KEY, "Errors, warnings, notes", Text),
                    (ck::STATUS_DURATION_KEY, "Duration (ms)", Int),
                ] {
                    r.define(ck::STATUS_CLASS, PropertyDef::new(k, n, t).read_only());
                }
            }
            // Report blocks and their pages (T5.18, ADR-0067).
            {
                use crate::report as rp;
                for d in [
                    PropertyDef::new(rp::TYPE_KEY, "Report type", Text).read_only(),
                    PropertyDef::new(rp::FORM_KEY, "Form", Text),
                    PropertyDef::new(rp::USE_FORM_KEY, "Update using this form", Bool),
                    PropertyDef::new(rp::RECORD_FORM_KEY, "Form of its records", Text)
                        .read_only()
                        .internal(),
                    PropertyDef::new(rp::SCOPE_KEY, "Structure identifiers", Text).read_only(),
                    PropertyDef::new(rp::START_KEY, "Start page", Text),
                    PropertyDef::new(rp::START_STRUCTURE_KEY, "Start page structure", Text)
                        .internal(),
                    PropertyDef::new("creator", "Creator", Text).read_only(),
                    PropertyDef::new("creation_date", "Creation date", DateTime).read_only(),
                    PropertyDef::new(
                        crate::report_template::TEMPLATE_KEY,
                        "Report template",
                        Text,
                    )
                    .read_only(),
                    PropertyDef::new(rp::EMBEDDED_PAGE_KEY, "Embedded on page", Text)
                        .read_only()
                        .internal(),
                    PropertyDef::new(rp::EMBEDDED_AT_KEY, "Embedded at", Text)
                        .read_only()
                        .internal(),
                    PropertyDef::new(rp::CURRENT_PAGE_KEY, "Current page only", Bool).read_only(),
                    // RPT-017: a pasted embedded report's selection follows the copies.
                    PropertyDef::new(rp::SETTINGS_KEY, "Report settings", Text)
                        .read_only()
                        .internal(),
                ] {
                    r.define(rp::BLOCK_CLASS, d.category("Report"));
                }
                // RPT-029: report templates.
                {
                    use crate::report_template as rt;
                    for d in [
                        PropertyDef::new(rt::NAME_KEY, "Name", Text),
                        PropertyDef::new(rt::TYPE_KEY, "Report type", Text).read_only(),
                        PropertyDef::new(rt::DATA_KEY, "Template settings", Text).internal(),
                    ] {
                        r.define(rt::CLASS, d.category("Report template"));
                    }
                }
                r.define(
                    class::PAGE,
                    PropertyDef::new(rp::PAGE_BLOCK_KEY, "Report block", Text).internal(),
                );
                // RPT-033: a criterion of page filters.
                r.define(
                    class::PAGE,
                    PropertyDef::new(rp::FROZEN_PAGE_KEY, "Frozen report page", Bool)
                        .read_only()
                        .category("Report"),
                );
                for c in [class::TEXT, class::GRAPHICAL_ELEMENT] {
                    r.define(
                        c,
                        PropertyDef::new(rp::GENERATED_KEY, "Generated by a report", Bool)
                            .read_only(),
                    );
                    r.define(
                        c,
                        PropertyDef::new(rp::SOURCE_KEY, "Report source object", Text)
                            .read_only()
                            .internal(),
                    );
                    r.define(
                        c,
                        PropertyDef::new(rp::EMBEDDED_BLOCK_KEY, "Embedded report", Text)
                            .read_only()
                            .internal(),
                    );
                    r.define(
                        c,
                        PropertyDef::new(
                            rp::FORM_GRAPHIC_KEY,
                            "Graphic of the report's form",
                            Bool,
                        )
                        .read_only()
                        .internal(),
                    );
                }
            }
            // A project's copy of a form (T5.15, ADR-0066): the form file's text.
            r.define(
                crate::form::CLASS,
                PropertyDef::new(crate::form::DEFINITION_KEY, "Form definition", Text).internal(),
            );
            // A project's copy of a plot frame (T5.17, ADR-0076): its name and file's text.
            {
                use crate::plot_frame as pf;
                r.define(pf::CLASS, PropertyDef::new(pf::NAME_KEY, "Name", Text));
                r.define(
                    pf::CLASS,
                    PropertyDef::new(pf::DEFINITION_KEY, "Plot frame definition", Text).internal(),
                );
            }
            // ADR-0085: when a project's copy of master data was changed or taken over.
            for class in [
                crate::form::CLASS,
                crate::plot_frame::CLASS,
                crate::project_symbols::LIBRARY_CLASS,
            ] {
                r.define(
                    class,
                    PropertyDef::new(crate::master_data::MODIFIED_KEY, "Modified", DateTime)
                        .internal(),
                );
            }
            // A user's function definition (ADR-0254).
            r.define(
                crate::own_definitions::CLASS,
                PropertyDef::new(
                    crate::own_definitions::DATA_KEY,
                    "Function definition",
                    Text,
                )
                .internal(),
            );
            // Connection point patterns (T5.3, PART-028) and a part's pattern (PART-013).
            {
                use crate::part_data as pd;
                for d in [
                    PropertyDef::new(pd::PATTERN_NAME_KEY, "Name", Text),
                    PropertyDef::new(pd::DEFAULT_KEYS[0], "Connection category", Text),
                    PropertyDef::new(pd::DEFAULT_KEYS[1], "Connection dimension", Text),
                    PropertyDef::new(pd::DEFAULT_KEYS[2], "Routing direction", Text),
                    PropertyDef::new(pd::DEFAULT_KEYS[3], "Additional length", Dec),
                ] {
                    r.define(pd::PATTERN_CLASS, d.category("Data"));
                }
                r.define(
                    pd::POINT_CLASS,
                    PropertyDef::new(pd::POINT_POSITION_KEY, "Position", Int).internal(),
                );
                r.define(
                    crate::parts::CLASS,
                    PropertyDef::new(pd::PATTERN_KEY, "Connection point pattern", Text)
                        .category("Data"),
                );
                r.define(
                    crate::parts::CLASS,
                    PropertyDef::new(pd::RAIL_MATERIAL_KEY, "Rail material", Int)
                        .choices::<pd::RailMaterial>()
                        .category("Enclosure geometry, busbars and thermal management"),
                );
            }
            // Accessories, lists, placements and positions (T5.5, ADR-0071): what the
            // catalogue's row classes lack, and the choices of its keys.
            {
                use crate::part_structure as ps;
                for (class, key) in [
                    (ps::ACCESSORY_CLASS, ps::ACC_POSITION_KEY),
                    (ps::ENTRY_CLASS, ps::ENTRY_POSITION_KEY),
                    (ps::PLACEMENT_ROW_CLASS, ps::PLACEMENT_POSITION_KEY),
                    (ps::POSITION_CLASS, ps::POS_POSITION_KEY),
                    (ps::SAFETY_CLASS, ps::SAFETY_POSITION_KEY),
                    (ps::DOOR_CLASS, ps::DOOR_POSITION_KEY),
                    (ps::PANEL_CLASS, ps::PANEL_POSITION_KEY),
                    (ps::RAIL_CLASS, ps::RAIL_POSITION_KEY),
                    (ps::KEEP_OUT_CLASS, ps::KEEP_OUT_POSITION_KEY),
                ] {
                    r.define(class, PropertyDef::new(key, "Position", Int).internal());
                }
                // PART-027, FDEF-079, FDEF-093, FDEF-094: drilling patterns (ADR-0138).
                {
                    use crate::drilling as dr;
                    let dp = "Drilling pattern";
                    for (class, key) in [
                        (dr::ITEM_CLASS, dr::ITEM_POSITION_KEY),
                        (dr::REF_CLASS, dr::REF_POSITION_KEY),
                    ] {
                        r.define(class, PropertyDef::new(key, "Position", Int).internal());
                    }
                    r.define(
                        dr::PATTERN_CLASS,
                        PropertyDef::new(dr::NAME_KEY, "Name", Text).category(dp),
                    );
                    r.define(
                        dr::PATTERN_CLASS,
                        PropertyDef::new(dr::DESCRIPTION_KEY, "Description", MlText).category(dp),
                    );
                    r.define(
                        dr::PATTERN_CLASS,
                        PropertyDef::new(dr::VARIANT_KEY, "Drilling pattern variant", Text)
                            .category(dp),
                    );
                    for key in dr::RECORD_TEXT_KEYS {
                        r.define(
                            dr::PATTERN_CLASS,
                            PropertyDef::new(key, key, Text).read_only().category(dp),
                        );
                    }
                    for key in dr::RECORD_DATE_KEYS {
                        r.define(
                            dr::PATTERN_CLASS,
                            PropertyDef::new(key, key, DateTime)
                                .read_only()
                                .category(dp),
                        );
                    }
                    let mf = "Manufacturing";
                    r.define(
                        dr::REF_CLASS,
                        PropertyDef::new(dr::REF_NAME_KEY, "Drilling pattern", Text).category(mf),
                    );
                    r.define(
                        dr::REF_CLASS,
                        PropertyDef::new(dr::REF_X_KEY, "X offset", Dec).category(mf),
                    );
                    r.define(
                        dr::REF_CLASS,
                        PropertyDef::new(dr::REF_Y_KEY, "Y offset", Dec).category(mf),
                    );
                    r.define(
                        dr::CUTOUT_CLASS,
                        PropertyDef::new(dr::CUTOUT_KEY, "Cut-out", Text).internal(),
                    );
                    r.define(
                        dr::CUTOUT_CLASS,
                        PropertyDef::new(dr::CUTOUT_OUTLINE_KEY, "Outline", Text).category("3D"),
                    );
                    r.define(
                        crate::collision3d::LOCKED_CLASS,
                        PropertyDef::new(dr::RESTRICTED_KEY, "Restricted cut-out area", Bool)
                            .internal(),
                    );
                    // MFG-037: drilling pattern frames (ADR-0139).
                    use crate::drilling_frame as df;
                    let fr = "Drilling pattern frame";
                    for (key, name, t) in [
                        (df::NAME_KEY, "Name", Text),
                        (df::DESCRIPTION_KEY, "Description", Text),
                        (
                            df::DIRECTORY_KEY,
                            "Subdirectory for outline (NC data)",
                            Text,
                        ),
                        (df::MANUAL_KEY, "Manual object assignment", Bool),
                        (df::ORIGIN_ACTIVE_KEY, "Point of origin active", Bool),
                        (df::ORIGIN_KEY, "Point of origin", Text),
                    ] {
                        r.define(df::CLASS, PropertyDef::new(key, name, t).category(fr));
                    }
                    r.define(
                        df::CLASS,
                        PropertyDef::new(df::MEMBERS_KEY, "Assigned objects", Text).internal(),
                    );
                }
                // PART-031, FDEF-084…087: the mechanics part tables.
                for (class, keys, category) in [
                    (ps::DOOR_CLASS, &ps::DOOR_KEYS[..], "Doors"),
                    (ps::PANEL_CLASS, &ps::PANEL_KEYS[..], "Mounting panels"),
                    (ps::RAIL_CLASS, &ps::RAIL_KEYS[..], "Mounting rails"),
                    (ps::KEEP_OUT_CLASS, &ps::KEEP_OUT_KEYS[..], "Keep-out areas"),
                ] {
                    for (key, name) in keys {
                        let def = if key.ends_with("mounting_location") {
                            PropertyDef::new(key, name, Int).choices::<ps::MountingLocation>()
                        } else if key.ends_with(".front") {
                            PropertyDef::new(key, name, Bool)
                        } else if key.ends_with(".type") {
                            PropertyDef::new(key, name, Int)
                        } else if key.contains("part_number") || key.ends_with("variant") {
                            PropertyDef::new(key, name, Text)
                        } else {
                            PropertyDef::new(key, name, Dec)
                        };
                        r.define(class, def.category(category));
                    }
                }
                // PART-030, FDEF-088: a part's safety-related values per use case.
                let safety = "Safety-related values";
                for (n, key) in ps::SAFETY_LEVEL_KEYS.iter().enumerate() {
                    r.define(
                        ps::SAFETY_CLASS,
                        PropertyDef::new(key, &format!("Hierarchy level {}", n + 1), MlText)
                            .category(safety),
                    );
                }
                for (key, name) in ps::SAFETY_RANGE_KEYS.iter().zip([
                    "Input (collect)",
                    "Output (react)",
                    "Logic (generate)",
                ]) {
                    r.define(
                        ps::SAFETY_CLASS,
                        PropertyDef::new(key, name, Bool).category(safety),
                    );
                }
                for (key, name) in ps::SAFETY_TEXT_KEYS {
                    r.define(
                        ps::SAFETY_CLASS,
                        PropertyDef::new(key, name, Text).category(safety),
                    );
                }
                for (key, name) in ps::SAFETY_DECIMAL_KEYS {
                    r.define(
                        ps::SAFETY_CLASS,
                        PropertyDef::new(key, name, Dec).category(safety),
                    );
                }
                for (class, name, description) in [
                    (ps::LIST_CLASS, ps::LIST_NAME_KEY, ps::LIST_DESCRIPTION_KEY),
                    (
                        ps::PLACEMENT_CLASS,
                        ps::PLACEMENT_NAME_KEY,
                        ps::PLACEMENT_DESCRIPTION_KEY,
                    ),
                ] {
                    r.define(class, PropertyDef::new(name, "Name", Text).category("Data"));
                    r.define(
                        class,
                        PropertyDef::new(description, "Description", MlText).category("Data"),
                    );
                }
                r.define(
                    crate::function_template::CLASS,
                    PropertyDef::new(ps::SUMMARY_KEY, "Summarized", Bool).internal(),
                );
                // T5.14: a connection's part, at connections and their definition points.
                for class in [crate::connection::CLASS, crate::definition_point::CLASS] {
                    for (key, name) in [
                        (crate::connection_data::PART_NUMBER_KEY, "Part number"),
                        (crate::connection_data::PART_VARIANT_KEY, "Part variant"),
                    ] {
                        r.define(class, PropertyDef::new(key, name, Text));
                    }
                }
                // FLU-027, FLU-031: the line type of a fluid connection.
                for class in [crate::connection::CLASS, crate::definition_point::CLASS] {
                    r.define(
                        class,
                        PropertyDef::new(
                            crate::fluid_line::PORT_KEY,
                            "Pressure / control port",
                            Int,
                        )
                        .choices::<crate::point_logic::Port>(),
                    );
                }
                r.define(
                    crate::connection::CLASS,
                    PropertyDef::new(crate::cable::ASSOCIATION_KEY, "Connection association", Int)
                        .choices::<crate::cable::Association>(),
                );
                // PLC-005: a PLC point template's signal range.
                r.define(
                    crate::function_template::CLASS,
                    PropertyDef::new(
                        crate::function_template::SIGNAL_RANGE_KEY,
                        "Signal range",
                        Text,
                    ),
                );
                // FLU-040: the dimensions of a fluid template's points.
                r.define(
                    crate::function_template::CLASS,
                    PropertyDef::new(
                        crate::function_template::CONNECTION_DIMENSION_KEY,
                        "Connection dimension",
                        Text,
                    ),
                );
                // ADR-0074: project parts' origin and the cable length exclusion (CAB-031).
                r.define(
                    crate::part_reference::CLASS,
                    PropertyDef::new(crate::cable_parts::PROJECT_PART_KEY, "Project part", Text)
                        .read_only(),
                );
                r.define(
                    crate::function::CLASS,
                    PropertyDef::new(
                        crate::cable_parts::EXCLUDE_LENGTH_KEY,
                        "Exclude from adding up cable lengths",
                        Bool,
                    ),
                );
                // ADR-0074: a cable part's conductor templates.
                for (key, name, ty) in [
                    (
                        crate::cable_parts::COLOR_KEY,
                        "Connection color / number",
                        Text,
                    ),
                    (crate::cable_parts::PAIR_KEY, "Pair index", Text),
                    (crate::cable_parts::POTENTIAL_KEY, "Potential type", Int),
                    (crate::cable_parts::SHIELD_KEY, "Shield designation", Text),
                ] {
                    r.define(
                        crate::function_template::CLASS,
                        PropertyDef::new(key, name, ty),
                    );
                }
                // TRM-006: the terminal designation a template of a strip's device
                // definition is keyed by; empty fits any designation.
                r.define(
                    crate::function_template::CLASS,
                    PropertyDef::new(
                        crate::terminal_devices::TEMPLATE_DESIGNATION_KEY,
                        "Terminal designation",
                        Text,
                    ),
                );
                if let Some(d) = r.get(ps::ACCESSORY_CLASS, ps::ACC_TYPE_KEY).cloned() {
                    r.define(
                        ps::ACCESSORY_CLASS,
                        d.choices::<ps::AccessoryTarget>().read_only(),
                    );
                }
                for key in ps::BREAK_UP_KEYS {
                    if let Some(d) = r.get(crate::parts::CLASS, key).cloned() {
                        r.define(crate::parts::CLASS, d.choices::<ps::BreakUp>());
                    }
                }
            }
            // When a part was last changed (T5.11, FUN-045).
            r.define(
                crate::parts::CLASS,
                PropertyDef::new(crate::parts::MODIFIED_KEY, "Last change", DateTime)
                    .read_only()
                    .category("Identity, manufacturer, supplier and descriptions"),
            );
            // The device list's trade and subtrade (T5.10, FUN-024), hand-written.
            {
                use crate::device_list as dl;
                for d in [
                    // The function's trade code, which inserting from the list copies.
                    PropertyDef::new(dl::TRADE_KEY, "Trade", Int),
                    PropertyDef::new(dl::SUBTRADE_KEY, "Subtrade", Text),
                ] {
                    r.define(dl::CLASS, d);
                }
            }
            // A part's graphical (3D) macro with its preset variant (T5.3, PART-014).
            {
                use crate::part_macro as pm;
                for d in [
                    PropertyDef::new(pm::GRAPHICAL_KEY, "Graphical macro", Text),
                    PropertyDef::new(
                        pm::GRAPHICAL_VARIANT_KEY,
                        "Graphical macro preset variant",
                        Int,
                    ),
                ] {
                    r.define(
                        crate::parts::CLASS,
                        d.category("Macros (schematic symbols and 3D requirements)"),
                    );
                }
            }
            // Function templates (T5.4, PART-021): what a template carries beyond the
            // catalogue's columns, and its row in the part's list.
            {
                use crate::function_template as ft;
                for d in [
                    PropertyDef::new(ft::TECHNICAL_KEY, "Technical characteristics", Text),
                    PropertyDef::new(ft::PLC_ADDRESS_KEY, "PLC address", Text).category("PLC data"),
                    PropertyDef::new(ft::SYMBOLIC_ADDRESS_KEY, "Symbolic address", Text)
                        .category("PLC data"),
                    PropertyDef::new(ft::DATA_TYPE_KEY, "Data type", Text).category("PLC data"),
                    PropertyDef::new(ft::LEVEL_KEY, "Level", Int),
                    PropertyDef::new(ft::POSITION_KEY, "Position", Int).internal(),
                ] {
                    r.define(ft::CLASS, d);
                }
            }
            // Parts (T5.1, ADR-0064): the address records, and the product classification as
            // the keys of FDEF-100…103 with their lists.
            {
                use crate::parts as pt;
                for d in [
                    PropertyDef::new(pt::SHORT_NAME_KEY, "Short name", Text),
                    PropertyDef::new(pt::LONG_NAME_KEY, "Long name", Text),
                    PropertyDef::new(pt::ADDRESS_KIND_KEY, "Kind of address", Int)
                        .choices::<pt::AddressKind>(),
                ] {
                    r.define(pt::ADDRESS_CLASS, d.category("Address"));
                }
                // PART-002: the unit system the database exchanges parts in.
                r.define(
                    pt::DATABASE_CLASS,
                    PropertyDef::new(
                        pt::UNIT_SYSTEM_KEY,
                        "Unit system for import and export",
                        Int,
                    )
                    .choices::<pt::UnitSystem>()
                    .category("Settings"),
                );
                r.define(
                    pt::CLASS,
                    PropertyDef::new(pt::RECORD_TYPE_KEY, "Record type", Int)
                        .choices::<pt::RecordType>()
                        .category("Identity, manufacturer, supplier and descriptions"),
                );
                let c = crate::product_groups::classification();
                let list = |m: &std::collections::BTreeMap<String, String>| {
                    m.iter()
                        .map(|(k, v)| (Value::Text(k.clone()), v.clone()))
                        .collect::<Vec<_>>()
                };
                for (key, name, values) in [
                    (
                        pt::GENERIC_GROUP_KEY,
                        "Generic product group",
                        list(&c.generic),
                    ),
                    (pt::GROUP_KEY, "Product group", list(&c.groups)),
                    (pt::SUBGROUP_KEY, "Product subgroup", list(&c.subgroups)),
                ] {
                    r.define(
                        pt::CLASS,
                        PropertyDef::new(key, name, Text)
                            .editor(Editor::Choice(values))
                            .category("Identity, manufacturer, supplier and descriptions"),
                    );
                }
            }
            // Macro boxes (MAC-003, MAC-005, ADR-0087): their outline's format and the macro
            // they delimit.
            {
                use crate::macro_box as mb;
                for d in [
                    PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                    PropertyDef::new(crate::graphics::LINE_THICKNESS_KEY, "Line thickness", Coord),
                    PropertyDef::new(f::LINE_TYPE_KEY, "Line type", Int).choices::<LineType>(),
                    PropertyDef::new(f::VISIBILITY_KEY, "Visibility", Int)
                        .choices::<f::Visibility>(),
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                ] {
                    r.define(mb::CLASS, d.category("Format"));
                }
                for d in [
                    PropertyDef::new(mb::USAGE_KEY, "Type of usage", Int).choices::<mb::Usage>(),
                    PropertyDef::new(mb::NAME_KEY, "Name", Text),
                    PropertyDef::new(mb::REPRESENTATION_KEY, "Representation type", Int),
                    PropertyDef::new(mb::VARIANT_KEY, "Variant", Text),
                    PropertyDef::new(mb::VERSION_KEY, "Version", Text),
                    PropertyDef::new(mb::SOURCE_PROJECT_KEY, "Source project", Text),
                    PropertyDef::new(mb::SOURCE_REFERENCE_KEY, "Source / reference", Text),
                    PropertyDef::new(mb::DESCRIPTION_KEY, "Description", Text),
                    PropertyDef::new(mb::MANUAL_KEY, "Manual object assignment", Bool),
                    PropertyDef::new(mb::MEMBERS_KEY, "Assigned objects", Text).internal(),
                    PropertyDef::new(mb::SETTINGS_KEY, "Settings", Text).internal(),
                    PropertyDef::new(mb::PARTS_DATA_KEY, "Parts data assignment", Text).internal(),
                    PropertyDef::new(mb::DEFINITION_KEY, "Macro definition", Text).internal(),
                ] {
                    r.define(mb::CLASS, d.category("Macro box"));
                }
            }
            // Revisions (PDAT-035…039, ADR-0090): the project state, revisions and their pages.
            {
                use crate::revision as rv;
                r.define(
                    class::PROJECT,
                    PropertyDef::new(rv::STATE_KEY, "Revision state", Int)
                        .choices::<rv::State>()
                        .category("Revision")
                        .read_only(),
                );
                r.define(
                    class::PROJECT,
                    PropertyDef::new(rv::REFERENCE_CREATOR_KEY, "Reference made by", Text)
                        .category("Revision")
                        .read_only(),
                );
                r.define(
                    class::PROJECT,
                    PropertyDef::new(rv::REFERENCE_DATE_KEY, "Reference made", DateTime)
                        .category("Revision")
                        .read_only(),
                );
                r.define(
                    class::PROJECT,
                    PropertyDef::new(rv::REFERENCES_KEY, "Reference projects", Text)
                        .category("Revision")
                        .read_only(),
                );
                r.define(
                    class::PROJECT,
                    PropertyDef::new(rv::PROTECTED_KEY, "Write-protected", Bool)
                        .category("Revision")
                        .read_only(),
                );
                for d in [
                    PropertyDef::new(rv::NAME_KEY, "Revision", Text),
                    PropertyDef::new(rv::COMMENT_KEY, "Comment", MlText),
                    PropertyDef::new(rv::CREATED_BY_KEY, "User", Text).read_only(),
                    PropertyDef::new(rv::CREATED_KEY, "Date", DateTime).read_only(),
                ] {
                    r.define(rv::CLASS, d.category("Revision"));
                }
            }
            // Revision markers (PDAT-047, PDAT-049, ADR-0090).
            {
                use crate::revision as rv;
                for c in crate::graphics::ELEMENT_CLASSES {
                    r.define(
                        c,
                        PropertyDef::new(rv::MARKER_KEY, "Revision marker", Int)
                            .choices::<rv::Marker>()
                            .category("Revision")
                            .read_only(),
                    );
                    r.define(
                        c,
                        PropertyDef::new(rv::MARKER_TEXT_KEY, "Revision marker text", Text)
                            .category("Revision"),
                    );
                }
                r.define(
                    class::PROJECT,
                    PropertyDef::new(rv::DELETION_MARKERS_KEY, "Create deletion markers", Bool)
                        .category("Revision"),
                );
                r.define(
                    class::PROJECT,
                    PropertyDef::new(
                        rv::MARKER_TEMPLATE_KEY,
                        "Revision marker text template",
                        Text,
                    )
                    .category("Revision"),
                );
                r.define(
                    class::PROJECT,
                    PropertyDef::new(rv::LATEST_KEY, "Latest revision name", Text)
                        .category("Revision")
                        .read_only(),
                );
                for d in [
                    PropertyDef::new(rv::MARKER_KEY, "Revision marker", Int)
                        .choices::<rv::Marker>()
                        .read_only(),
                    PropertyDef::new(rv::MARKER_TEXT_KEY, "Revision marker text", Text),
                    PropertyDef::new(
                        rv::DRAFT_DESCRIPTION_KEY,
                        "Description of the draft",
                        MlText,
                    ),
                    PropertyDef::new(
                        rv::DRAFT_REASON_KEY,
                        "Reason for the draft's change",
                        MlText,
                    ),
                ] {
                    r.define(class::PAGE, d.category("Revision"));
                }
                r.define(
                    rv::DELETED_PAGE_CLASS,
                    PropertyDef::new(rv::DELETED_SECTION_KEY, "Working section", Text)
                        .category("Revision")
                        .read_only(),
                );
                for d in [
                    PropertyDef::new(rv::DELETED_NAME_KEY, "Deleted object", Text)
                        .slots(Slots::Open),
                    PropertyDef::new(rv::DELETED_CLASS_KEY, "Type", Text)
                        .slots(Slots::Open)
                        .read_only(),
                    PropertyDef::new(rv::DELETED_BY_KEY, "User", Text)
                        .slots(Slots::Open)
                        .read_only(),
                    PropertyDef::new(rv::DELETED_AT_KEY, "Date", DateTime)
                        .slots(Slots::Open)
                        .read_only(),
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                ] {
                    r.define(rv::DELETION_CLASS, d.category("Revision"));
                }
            }
            // Property comparison results (PDAT-042, PDAT-046, ADR-0090).
            {
                use crate::compare as cm;
                for d in [
                    PropertyDef::new(cm::OBJECT_KEY, "Object", Text),
                    PropertyDef::new(cm::OBJECT_CLASS_KEY, "Object type", Text),
                    PropertyDef::new(cm::PAGE_KEY, "Page", Text),
                    PropertyDef::new(cm::KIND_KEY, "Kind of change", Int).choices::<cm::Kind>(),
                    PropertyDef::new(cm::PROPERTY_KEY, "Property", Text),
                    PropertyDef::new(cm::SLOT_KEY, "Index", Int),
                    PropertyDef::new(cm::OLD_KEY, "Previous value", Text),
                    PropertyDef::new(cm::NEW_KEY, "New value", Text),
                ] {
                    r.define(cm::RESULT_CLASS, d.category("Comparison").read_only());
                }
            }
            // Project options (MAC-026…028, ADR-0089): groups, options and sections.
            {
                use crate::options as po;
                for c in [po::GROUP_CLASS, po::OPTION_CLASS, po::SECTION_CLASS] {
                    r.define(
                        c,
                        PropertyDef::new(po::NAME_KEY, "Name", Text).category("Project option"),
                    );
                    r.define(
                        c,
                        PropertyDef::new(po::DESCRIPTION_KEY, "Description", MlText)
                            .category("Project option"),
                    );
                }
                r.define(
                    po::OPTION_CLASS,
                    PropertyDef::new(po::GROUP_KEY, "Project options group", Text)
                        .category("Project option")
                        .internal(),
                );
                r.define(
                    po::OPTION_CLASS,
                    PropertyDef::new(po::ON_KEY, "Switched on", Bool).category("Project option"),
                );
                for d in [
                    PropertyDef::new(po::OPTION_KEY, "Project option", Text).internal(),
                    PropertyDef::new(po::KIND_KEY, "Kind", Int)
                        .choices::<po::SectionKind>()
                        .read_only(),
                    PropertyDef::new(po::MEMBERS_KEY, "Objects", Text).internal(),
                ] {
                    r.define(po::SECTION_CLASS, d.category("Project option"));
                }
            }
            // Placeholder objects (MAC-017…019, ADR-0088): name, description and their data.
            {
                use crate::placeholder as ph;
                for d in [
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                    PropertyDef::new(f::VISIBILITY_KEY, "Visibility", Int)
                        .choices::<f::Visibility>(),
                ] {
                    r.define(ph::CLASS, d.category("Format"));
                }
                for d in [
                    PropertyDef::new(ph::NAME_KEY, "Name", Text),
                    PropertyDef::new(ph::DESCRIPTION_KEY, "Description", MlText),
                    PropertyDef::new(ph::LAST_SET_KEY, "Last selected value set", Text),
                    PropertyDef::new(
                        ph::USE_IN_GENERATION_KEY,
                        "Use placeholder object in generation modules",
                        Bool,
                    ),
                    PropertyDef::new(
                        ph::REMOVE_AFTER_GENERATION_KEY,
                        "Remove placeholder object after generation",
                        Bool,
                    ),
                    PropertyDef::new(
                        ph::IN_PRE_PLANNING_KEY,
                        "Consider placeholder object in the pre-planning",
                        Bool,
                    ),
                    PropertyDef::new(ph::DATA_KEY, "Assignments and value sets", Text).internal(),
                    // ECM-046: the way from a generated macro back to its component.
                    PropertyDef::new("configurator_component", "Configurator component", Text),
                ] {
                    r.define(ph::CLASS, d.category("Placeholder object"));
                }
                // ADR-0103: arrangements as components have them.
                for d in [
                    PropertyDef::new(crate::arrangement::KEY, "Property arrangement", Text),
                    PropertyDef::new(
                        crate::project_arrangements::REF_KEY,
                        "Property arrangement name",
                        Text,
                    ),
                ] {
                    r.define(ph::CLASS, d.category("Display"));
                }
            }
            // Review comments (PRJ-069…075): text, status and format; replies and history rows.
            {
                use crate::comment as cm;
                for d in [
                    PropertyDef::new(cm::KIND_KEY, "Comment type", Int)
                        .choices::<cm::Kind>()
                        .read_only(),
                    PropertyDef::new(cm::TEXT_KEY, "Comment text", MlText),
                    PropertyDef::new(cm::AUTHOR_KEY, "Author", Text).read_only(),
                    PropertyDef::new(cm::CREATED_KEY, "Creation date", DateTime).read_only(),
                    PropertyDef::new(cm::MODIFIED_KEY, "Modification date", DateTime).read_only(),
                    PropertyDef::new(cm::STATUS_KEY, "Status", Text),
                    PropertyDef::new(cm::FROM_PDF_KEY, "Imported from PDF", Bool).read_only(),
                    PropertyDef::new(cm::PDF_ID_KEY, "PDF annotation", Text)
                        .read_only()
                        .internal(),
                    PropertyDef::new(cm::CLOUD_KEY, "Cloud line", Bool),
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                    PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                    PropertyDef::new(crate::graphics::LINE_THICKNESS_KEY, "Line thickness", Coord),
                ] {
                    r.define(cm::CLASS, d.category("Comment"));
                }
                for d in [
                    PropertyDef::new(cm::TEXT_KEY, "Reply text", MlText),
                    PropertyDef::new(cm::AUTHOR_KEY, "Author", Text).read_only(),
                    PropertyDef::new(cm::MODIFIED_KEY, "Modification date", DateTime).read_only(),
                ] {
                    r.define(cm::REPLY_CLASS, d.category("Comment"));
                }
                for d in [
                    PropertyDef::new(cm::CHANGE_KIND_KEY, "Change", Int)
                        .choices::<cm::ChangeKind>(),
                    PropertyDef::new(cm::CHANGE_USER_KEY, "User name", Text),
                    PropertyDef::new(cm::CHANGE_DATE_KEY, "Modification date", DateTime),
                    PropertyDef::new(cm::CHANGE_PROPERTY_KEY, "Property", Text),
                    PropertyDef::new(cm::CHANGE_OLD_KEY, "Previous value", Text),
                    PropertyDef::new(cm::CHANGE_NEW_KEY, "New value", Text),
                ] {
                    r.define(cm::HISTORY_CLASS, d.category("History").read_only());
                }
            }
            // Structure boxes (EDT-028): their outline's format and the identifiers they set.
            for d in [
                PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                PropertyDef::new(crate::graphics::LINE_THICKNESS_KEY, "Line thickness", Coord),
                PropertyDef::new(f::LINE_TYPE_KEY, "Line type", Int).choices::<LineType>(),
                PropertyDef::new(f::VISIBILITY_KEY, "Visibility", Int).choices::<f::Visibility>(),
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                PropertyDef::new(f::FILL_KEY, "Fill", Int).choices::<Fill>(),
            ] {
                r.define(crate::boxes::STRUCTURE_BOX_CLASS, d.category("Format"));
            }
            // EDT-028: a structure box shows its cross-references only when every box of its
            // DT has the display on.
            r.define(
                crate::boxes::STRUCTURE_BOX_CLASS,
                PropertyDef::new(crate::xref::DISPLAY_KEY, "Cross-reference display", Int)
                    .editor(Editor::Choice(
                        crate::xref::Display::ALL
                            .iter()
                            .map(|m| (Value::Int(m.code()), m.label().to_string()))
                            .collect(),
                    ))
                    .category("Cross-reference"),
            );
            for b in crate::identifier::DEVICE_BLOCKS {
                if b != crate::identifier::Block::Device {
                    r.define(
                        crate::boxes::STRUCTURE_BOX_CLASS,
                        PropertyDef::new(b.key(), b.label(), Text).category("Structure"),
                    );
                }
            }
        }
        // Layers (T2.14; ADR-0008, PDAT-014..016): the description comes from the catalog.
        {
            use crate::format::{self as f, LineType};
            use crate::layers::{self as l, TextBox};
            for d in [
                PropertyDef::new(l::ID_KEY, "Layer number", Int).read_only(),
                PropertyDef::new(l::NAME_KEY, "Layer", Text),
                PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                PropertyDef::new(f::LINE_TYPE_KEY, "Line type", Int).choices::<LineType>(),
                PropertyDef::new(f::PATTERN_LENGTH_KEY, "Pattern length", Coord),
                PropertyDef::new(crate::graphics::LINE_THICKNESS_KEY, "Line thickness", Coord),
                PropertyDef::new(l::FONT_SIZE_KEY, "Font size", Coord),
                PropertyDef::new(l::ALIGNMENT_KEY, "Alignment", Int),
                PropertyDef::new(l::TEXT_ANGLE_KEY, "Angle", Dec),
                PropertyDef::new(l::ROW_SPACING_KEY, "Row spacing", Dec),
                PropertyDef::new(l::PARAGRAPH_SPACING_KEY, "Paragraph spacing", Coord),
                PropertyDef::new(l::TEXT_BOX_KEY, "Text box", Int).choices::<TextBox>(),
                PropertyDef::new(l::VISIBLE_KEY, "Visible", Bool),
                PropertyDef::new(l::PRINT_KEY, "Print", Bool),
                PropertyDef::new(l::LOCKED_KEY, "Locked", Bool),
                PropertyDef::new(l::BACKGROUND_KEY, "Background", Bool),
                PropertyDef::new(l::SCALABLE_KEY, "Scalable", Bool),
                PropertyDef::new(l::THREE_D_KEY, "3D layer", Bool),
            ] {
                r.define(l::CLASS, d);
            }
        }
        // Free texts (T2.15; GED-055): format beside the catalog's keys of the text class.
        {
            use crate::format as f;
            use crate::text::{self as t, Alignment};
            let fonts = (1..=t::FONT_SLOTS)
                .map(|n| (Value::Int(n), format!("Font {n}")))
                .collect();
            for d in [
                PropertyDef::new(t::SIZE_KEY, "Font size", Coord),
                PropertyDef::new(t::FONT_KEY, "Font", Int).editor(Editor::Choice(fonts)),
                PropertyDef::new(t::ALIGNMENT_KEY, "Alignment", Int).choices::<Alignment>(),
                PropertyDef::new(t::ANGLE_KEY, "Angle", Dec),
                PropertyDef::new(t::ROW_SPACING_KEY, "Row spacing", Dec),
                PropertyDef::new(t::NO_TRANSLATE_KEY, "Do not translate automatically", Bool),
                PropertyDef::new(t::ONE_LANGUAGE_KEY, "One language (variable)", Bool),
                PropertyDef::new(t::SPECIAL_KEY, "Special text", Text).read_only(),
                PropertyDef::new(crate::path_text::KEY, "Path function text", Bool),
                PropertyDef::new(t::HYPERLINK_KEY, "Document", Text),
                PropertyDef::new(t::HYPERLINK_DESCRIPTION_KEY, "Description", Text),
                storage_def(),
                source_def(),
                PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                PropertyDef::new(f::VISIBILITY_KEY, "Visibility", Int).choices::<f::Visibility>(),
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
            ] {
                r.define(class::TEXT, d.category("Format"));
            }
            r.define(
                class::TEXT,
                PropertyDef::new(t::TEXT_BOX_KEY, "Text box", Int)
                    .choices::<crate::layers::TextBox>()
                    .category("Text box"),
            );
            // GED-031: docking to a main text.
            for d in [
                PropertyDef::new(t::DOCKED_TO_KEY, "Docked to", Text).internal(),
                PropertyDef::new(t::DOCK_X_KEY, "Docking offset X", Coord),
                PropertyDef::new(t::DOCK_Y_KEY, "Docking offset Y", Coord),
                PropertyDef::new(t::DOCK_ABOVE_KEY, "Docked above", Bool),
            ] {
                r.define(class::TEXT, d.category("Docking"));
            }
            // GED-055: the alignment box section.
            for d in [
                PropertyDef::new(t::BOX_ACTIVE_KEY, "Alignment box", Bool),
                PropertyDef::new(t::BOX_WIDTH_KEY, "Alignment box width", Coord),
                PropertyDef::new(t::BOX_HEIGHT_KEY, "Alignment box height", Coord),
                PropertyDef::new(t::WIDTH_FIXED_KEY, "Text width fixed", Bool),
                PropertyDef::new(t::HEIGHT_FIXED_KEY, "Text height fixed", Bool),
                PropertyDef::new(t::FITTING_KEY, "Text fitting permitted", Bool),
            ] {
                r.define(class::TEXT, d.category("Alignment box"));
            }
        }
        // Dimensions (GED-068, GED-069): the Dimensioning, Lines and Format sections.
        {
            use crate::dimension as d;
            let units = d::UNITS
                .iter()
                .map(|u| (Value::Text(u.to_string()), u.to_string()))
                .collect();
            for (def, category) in [
                (
                    PropertyDef::new(d::PREFIX_KEY, "Prefix", Text),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::SUFFIX_KEY, "Suffix", Text),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::AUTOMATIC_KEY, "Automatic value", Bool),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::MANUAL_KEY, "Dimension value", Text),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::UNIT_KEY, "Unit", Text).editor(Editor::Choice(units)),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::DISPLAY_UNITS_KEY, "Display units", Bool),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::TWO_UNITS_KEY, "Display two units", Bool),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::PRECISION_KEY, "Precision", Int),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::VALUE_FACTOR_KEY, "Value factor", Dec).internal(),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::SUPPRESS_ZERO_KEY, "Suppress zero", Bool),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::FRACTION_KEY, "Display value as fraction", Bool),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::HORIZONTAL_KEY, "Horizontal dimension value", Bool),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::IN_LINE_KEY, "Value centred in dimension line", Bool),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::TEXT_DISTANCE_KEY, "Distance to dimension line", Coord),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::EXTENSION_KEY, "Extension of help line", Coord),
                    "Lines",
                ),
                (
                    PropertyDef::new(d::GAP_1_KEY, "Distance of 1st help line", Coord),
                    "Lines",
                ),
                (
                    PropertyDef::new(d::GAP_2_KEY, "Distance of 2nd help line", Coord),
                    "Lines",
                ),
                (
                    PropertyDef::new(d::SUPPRESS_HELP_1_KEY, "Suppress first help line", Bool),
                    "Lines",
                ),
                (
                    PropertyDef::new(d::SUPPRESS_HELP_2_KEY, "Suppress second help line", Bool),
                    "Lines",
                ),
                (
                    PropertyDef::new(d::TERMINATION_KEY, "Line termination", Int)
                        .choices::<d::Termination>(),
                    "Lines",
                ),
                (
                    PropertyDef::new(d::SUPPRESS_LINE_KEY, "Suppress dimension line", Bool),
                    "Lines",
                ),
                (
                    PropertyDef::new(d::INTERRUPTED_KEY, "Line interrupted by value", Bool),
                    "Lines",
                ),
                // GED-068: what each segment of a chain may have of its own.
                (
                    PropertyDef::new(d::SEGMENT_KEYS[0].1, "Segment prefix", Text)
                        .slots(Slots::Open),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::SEGMENT_KEYS[1].1, "Segment suffix", Text)
                        .slots(Slots::Open),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::SEGMENT_KEYS[2].1, "Segment automatic value", Bool)
                        .slots(Slots::Open),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(d::SEGMENT_KEYS[3].1, "Segment dimension value", Text)
                        .slots(Slots::Open),
                    "Dimensioning",
                ),
                (
                    PropertyDef::new(crate::text::SIZE_KEY, "Font size", Coord),
                    "Format",
                ),
                (
                    PropertyDef::new(crate::text::FONT_KEY, "Font", Int),
                    "Format",
                ),
                (
                    PropertyDef::new(crate::format::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                    "Format",
                ),
                (
                    PropertyDef::new(crate::format::VISIBILITY_KEY, "Visibility", Int)
                        .choices::<crate::format::Visibility>(),
                    "Format",
                ),
                (
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                    "Format",
                ),
            ] {
                r.define(class::DIMENSION, def.category(category));
            }
        }
        // Images (GED-044): the Image file section; of the format only layer and visibility.
        {
            use crate::image as im;
            for (def, category) in [
                (
                    PropertyDef::new(im::FILE_KEY, "File", Text).read_only(),
                    "Image file",
                ),
                (storage_def(), "Image file"),
                (source_def(), "Image file"),
                (
                    PropertyDef::new(im::KEEP_ASPECT_KEY, "Keep aspect ratio", Bool),
                    "Image file",
                ),
                (
                    PropertyDef::new(im::BORDER_COLOR_KEY, "Border colour", Int)
                        .editor(Editor::Color),
                    "Image file",
                ),
                (
                    PropertyDef::new(im::ORIGINAL_WIDTH_KEY, "Original width", Coord).read_only(),
                    "Image file",
                ),
                (
                    PropertyDef::new(im::ORIGINAL_HEIGHT_KEY, "Original height", Coord).read_only(),
                    "Image file",
                ),
                (
                    PropertyDef::new(crate::format::VISIBILITY_KEY, "Visibility", Int)
                        .choices::<crate::format::Visibility>(),
                    "Format",
                ),
                (
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                    "Format",
                ),
            ] {
                r.define(class::IMAGE, def.category(category));
            }
        }
        // QR codes (GED-047): only the content, and like images layer and visibility.
        for (def, category) in [
            (
                PropertyDef::new(crate::qr::CONTENT_KEY, "Content", Text),
                "QR code",
            ),
            (
                PropertyDef::new(crate::format::VISIBILITY_KEY, "Visibility", Int)
                    .choices::<crate::format::Visibility>(),
                "Format",
            ),
            (
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                "Format",
            ),
        ] {
            r.define(class::QR_CODE, def.category(category));
        }
        // ADR-0011: membership of groups and blocks, and the stacking order; every page
        // element can be grouped, symbols too (GED-025).
        for c in crate::graphics::ELEMENT_CLASSES
            .into_iter()
            .chain([class::GROUP, class::BLOCK])
        {
            r.define(
                c,
                PropertyDef::new(crate::groups::GROUP_KEY, "Group", Text)
                    .category("Group")
                    .internal(),
            );
        }
        for c in crate::graphics::ELEMENT_CLASSES {
            r.define(
                c,
                PropertyDef::new(crate::graphics::STACK_KEY, "Stacking order", Int)
                    .category("Group"),
            );
        }
        // PLC-053 (ADR-0099): the representation a generated page was made for; cleared,
        // regeneration leaves the page alone.
        r.define(
            class::PAGE,
            PropertyDef::new(
                crate::plc_generation::GENERATED_KEY,
                "Automatically generated",
                Int,
            )
            .category("PLC"),
        );
        r.define(
            class::PAGE,
            PropertyDef::new(
                crate::plc_generation::WIRING_KEY,
                "Generated wiring macros",
                Text,
            )
            .category("PLC")
            .read_only(),
        );
        // MAC-004: a protected group, made by inserting a macro.
        r.define(
            class::GROUP,
            PropertyDef::new(crate::groups::PROTECTED_KEY, "Protected group", Bool)
                .category("Group")
                .read_only(),
        );
        // FUN-021: a device group, made in a macro project.
        r.define(
            class::GROUP,
            PropertyDef::new(crate::groups::DEVICE_GROUP_KEY, "Device group", Bool)
                .category("Group")
                .read_only(),
        );
        r.define(
            class::BLOCK,
            PropertyDef::new(crate::groups::BLOCK_NAME_KEY, "Block name", Text),
        );
        // HDOC-036: the place of a free symbol on a harness drawing.
        {
            use crate::harness_free_symbol as fs;
            for (key, label) in [
                (fs::TURN_X_KEY, "Rotation X"),
                (fs::TURN_Y_KEY, "Rotation Y"),
                (fs::HEIGHT_KEY, "Height above the page"),
            ] {
                let def = PropertyDef::new(key, label, Dec).category("Position");
                r.define(class::BLOCK, def.read_only());
            }
            for c in crate::graphics::ELEMENT_CLASSES {
                r.define(c, PropertyDef::new(fs::LOOK_KEY, "Form", Text).internal());
            }
        }
        // ADR-0076: the plot frame editor's fields and the frame on its page.
        {
            use crate::frame_page as fr;
            r.define(
                fr::FIELD_CLASS,
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int)
                    .editor(Editor::Layer)
                    .category("Plot frame"),
            );
            r.define(
                fr::FIELD_CLASS,
                PropertyDef::new(fr::DATA_KEY, "Title block field", Text)
                    .internal()
                    .category("Plot frame"),
            );
            for d in [
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                PropertyDef::new(fr::PATH_TEXT_KEY, "Column or row text", Text).internal(),
            ] {
                r.define(fr::PATH_TEXT_CLASS, d.category("Plot frame"));
            }
            r.define(
                class::PAGE,
                PropertyDef::new(fr::FRAME_KEY, "Plot frame", Text)
                    .internal()
                    .category("Plot frame"),
            );
        }
        // ADR-0250: the outline editor's own elements and the outline on its page.
        {
            use crate::outline_page as op;
            for c in op::CLASSES {
                r.define(
                    c,
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int)
                        .editor(Editor::Layer)
                        .category("Outline"),
                );
            }
            for c in [op::RECORD_CLASS, op::DRILL_CLASS, op::FIN_CLASS] {
                r.define(
                    c,
                    PropertyDef::new(op::NC_KEY, "NC data", Text)
                        .internal()
                        .category("Outline"),
                );
            }
            for d in [
                PropertyDef::new(op::KIND_KEY, "Definition point kind", Text).internal(),
                PropertyDef::new(op::COUNTER_KEY, "Counter", Int),
                PropertyDef::new(op::SUBCOUNTER_KEY, "Subcounter", Int),
                PropertyDef::new(op::DIRECTION_KEY, "Direction", Dec),
                PropertyDef::new(crate::arrangement::KEY, "Property arrangement", Text).internal(),
                PropertyDef::new(
                    crate::project_arrangements::REF_KEY,
                    "Property arrangement name",
                    Text,
                )
                .internal(),
            ] {
                r.define(op::POINT_CLASS, d.category("Outline"));
            }
            for d in [
                PropertyDef::new(op::OUTLINE_KEY, "Outline", Text),
                PropertyDef::new(op::SHOWN_KEY, "NC record shown", Text),
            ] {
                r.define(class::PAGE, d.internal().category("Outline"));
            }
        }
        // ADR-0075: the form editor's own elements and the form on its page.
        {
            use crate::form_page as fp;
            for c in fp::CLASSES {
                r.define(
                    c,
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int)
                        .editor(Editor::Layer)
                        .category("Form"),
                );
                if c != fp::ORIGIN_CLASS {
                    r.define(
                        c,
                        PropertyDef::new(fp::DATA_KEY, "Form element", Text)
                            .internal()
                            .category("Form"),
                    );
                }
            }
            r.define(
                class::PAGE,
                PropertyDef::new(fp::FORM_KEY, "Form", Text)
                    .internal()
                    .category("Form"),
            );
        }
        // ADR-0027: the symbol editor's own elements.
        {
            use crate::symbol_page as sp;
            for d in [
                PropertyDef::new(sp::NUMBER_KEY, "Connection point number", Int),
                PropertyDef::new(sp::DIRECTION_KEY, "Connection point direction", Text),
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
            ] {
                r.define(sp::POINT_CLASS, d.category("Symbol"));
            }
            for d in [
                PropertyDef::new(sp::PROPERTY_KEY, "Placed property", Text),
                PropertyDef::new(sp::SLOT_KEY, "Placed property index", Int),
                PropertyDef::new(crate::text::ALIGNMENT_KEY, "Alignment", Int),
                PropertyDef::new(crate::text::ANGLE_KEY, "Angle", Dec),
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
            ] {
                r.define(sp::PLACEHOLDER_CLASS, d.category("Symbol"));
            }
            r.define(
                sp::ORIGIN_CLASS,
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int)
                    .editor(Editor::Layer)
                    .category("Symbol"),
            );
            // ADR-0028: changed through the arrangement chooser, which swaps the elements.
            r.define(
                class::PAGE,
                PropertyDef::new(sp::ARRANGEMENT_KEY, "Symbol arrangement", Text)
                    .read_only()
                    .category("Symbol"),
            );
            // MD-021: the variant's default contact image, set in the symbol editor.
            r.define(
                class::PAGE,
                PropertyDef::new(sp::CONTACT_IMAGE_KEY, "Contact image", Text)
                    .internal()
                    .category("Symbol"),
            );
        }
        // ADR-0007: the geometry of page content, drawn rather than typed.
        for c in crate::graphics::ELEMENT_CLASSES {
            r.define(
                c,
                PropertyDef::new(crate::graphics::GEOMETRY_KEY, "Geometry", Shape)
                    .category("Geometry"),
            );
        }
        // PRJ-079, PRJ-080: what the catalogue defines for functions and pages only.
        {
            use crate::working_section as ws;
            r.define(
                crate::interruption::CLASS,
                PropertyDef::new(crate::xref::EXTERNAL_KEY, "Cross reference external", Text)
                    .category("Data"),
            );
            for c in [crate::layout_space::CLASS, crate::segments::CLASS] {
                r.define(
                    c,
                    PropertyDef::new(ws::NUMBER_KEY, "Subproject number", Text).category("Data"),
                );
            }
        }
        // DEV-062/067: change protection's sources and its lifting, on everything that can be
        // protected; the indicators are derived (ADR-0034).
        {
            use crate::protection as p;
            for c in p::PROTECTABLE {
                r.define(
                    c,
                    PropertyDef::new(p::SOURCES_KEY, "Change protection: sources", Text)
                        .read_only()
                        .category("Protection"),
                );
                r.define(
                    c,
                    PropertyDef::new(
                        p::SUSPENDED_KEY,
                        "Automatic protection lifted temporarily",
                        Bool,
                    )
                    .read_only()
                    .category("Protection"),
                );
                r.define(
                    c,
                    PropertyDef::new(p::CHANGE_KEY, "Change protection", Bool)
                        .read_only()
                        .category("Protection"),
                );
                r.define(
                    c,
                    PropertyDef::new(
                        p::HIERARCHICAL_KEY,
                        "Change protection (hierarchical)",
                        Bool,
                    )
                    .read_only()
                    .category("Protection"),
                );
            }
            // DEV-066: device protection of individual connection objects; the catalog
            // has it on functions.
            for c in p::DEVICE_PROTECTABLE
                .into_iter()
                .filter(|c| *c != crate::function::CLASS)
            {
                r.define(
                    c,
                    PropertyDef::new(p::DEVICE_KEY, "Device protection", Bool)
                        .read_only()
                        .category("Protection"),
                );
            }
        }
        // EDT-057: what the spec catalog lacks of user-defined properties.
        {
            use crate::user_properties as u;
            for d in [
                PropertyDef::new(u::UNIT_GROUP_KEY, "Unit group", Text),
                PropertyDef::new(u::WRITE_PROTECTED_KEY, "Write-protected", Bool),
                PropertyDef::new(
                    u::PART_REFERENCES_KEY,
                    "Also valid for part references",
                    Bool,
                ),
                PropertyDef::new(u::FROM_PARTS_KEY, "From the parts database", Bool).read_only(),
                PropertyDef::new(
                    u::LOCAL_FORMAT_KEY,
                    "Block format at the object rewritable",
                    Bool,
                ),
            ] {
                r.define(u::CLASS, d);
            }
        }
        for d in [
            PropertyDef::new(crate::identifier_db::BLOCK_KEY, "Identifier block", Text).read_only(),
            PropertyDef::new(
                crate::identifier_db::IDENTIFIER_KEY,
                "Complete structure identifier",
                Text,
            ),
            PropertyDef::new(
                crate::identifier_db::DESCRIPTION_KEY,
                "Structure description",
                MlText,
            ),
            // Not read-only: reordering the table (PDAT-006) is a user edit.
            PropertyDef::new(crate::identifier_db::POSITION_KEY, "Position", Int),
        ] {
            r.define(crate::identifier_db::CLASS, d);
        }
        // ADR-0018: functions store their definition's key and their DT by blocks.
        {
            use crate::function as f;
            r.define(
                f::CLASS,
                PropertyDef::new(f::DEFINITION_KEY, "Function definition (key)", Text),
            );
            r.define(
                f::CLASS,
                PropertyDef::new(f::POINT_COUNT_KEY, "Number of connection points", Int),
            );
            r.define(
                f::CLASS,
                PropertyDef::new(crate::arrangement::KEY, "Property arrangement", Text)
                    .category("Display"),
            );
            // ADR-0086, FUN-028: an existing function placed through a macro takes the
            // insertion's marks (inserted copies carry them from the start).
            for (key, name, t) in [
                (crate::macros::INSTANCE_KEY, "Macro insertion", Text),
                (
                    crate::macros::SOURCE_FILE_KEY,
                    "Macro file and variant",
                    Text,
                ),
                (crate::macros::HANDLE_KEY, "Macro handle", Shape),
                (crate::macros::OBJECT_KEY, "Macro object", Text),
            ] {
                r.define(f::CLASS, PropertyDef::new(key, name, t).internal());
            }
            // CAB-017: a cable definition line generation placed or named.
            for d in [
                PropertyDef::new(crate::cable_auto::AUTO_KEY, "Automatically generated", Bool),
                PropertyDef::new(
                    crate::cable_auto::NAME_AUTO_KEY,
                    "Name automatically assigned",
                    Bool,
                ),
            ] {
                r.define(f::CLASS, d.category("Cable"));
            }
            // TRM-042, TRM-012: a pin's end and its saddle jumper.
            {
                use crate::plug as p;
                let ends = vec![
                    (Value::Int(0), "Automatic".to_string()),
                    (Value::Int(1), "Male pin end".to_string()),
                    (Value::Int(2), "Female pin end".to_string()),
                ];
                let jumpers = p::PinJumper::ALL
                    .iter()
                    .map(|j| (Value::Int(j.code()), j.label().to_string()))
                    .collect();
                for d in [
                    PropertyDef::new(p::END_KEY, "Assignment to male / female pin end", Int)
                        .editor(Editor::Choice(ends)),
                    PropertyDef::new(p::JUMPER_KEY, "Saddle jumper (pin)", Int)
                        .editor(Editor::Choice(jumpers)),
                ] {
                    r.define(f::CLASS, d.category("Pin"));
                }
            }
            // PLC-035, PLC-038: the bus systems by name and a mixed card's second start
            // address; the rest of the PLC data comes from the catalog.
            {
                use crate::plc as p;
                for d in [
                    PropertyDef::new(p::BUS_SYSTEM_KEY, "Bus system", Int)
                        .choices::<p::BusSystem>(),
                    PropertyDef::new(p::START_ADDRESS_2_KEY, "Start address 2 of PLC card", Text),
                ] {
                    r.define(f::CLASS, d.category("PLC data"));
                }
            }
            // DEV-035: where the component looks for the DT it adopts.
            r.define(
                f::CLASS,
                PropertyDef::new(
                    crate::adoption::DIRECTION_KEY,
                    "DT adoption: search direction",
                    Int,
                )
                .choices::<crate::adoption::SearchDirection>()
                .category("Settings"),
            );
            r.define(
                f::CLASS,
                PropertyDef::new(
                    crate::project_arrangements::REF_KEY,
                    "Property arrangement name",
                    Text,
                )
                .category("Display"),
            );
            use crate::component as c;
            for d in [
                PropertyDef::new(c::LIBRARY_KEY, "Symbol library", Text).read_only(),
                PropertyDef::new(c::NUMBER_KEY, "Symbol number", Int).read_only(),
                PropertyDef::new(c::VARIANT_KEY, "Symbol variant", Text),
                // One designation per connection point, slot = point number (catalog: 4).
                PropertyDef::new(
                    crate::symbol::POINT_DESIGNATION,
                    "Connection point designation",
                    Text,
                )
                .slots(Slots::Open),
                PropertyDef::new(f::POINT_DESCRIPTION, "Connection point description", Text)
                    .slots(Slots::Open),
            ] {
                r.define(f::CLASS, d.category("Symbol / function data"));
            }
            for b in crate::identifier::DEVICE_BLOCKS {
                r.define(
                    f::CLASS,
                    PropertyDef::new(b.key(), b.label(), Text).category("Device tag"),
                );
            }
        }
        // ADR-0037: a connection's ends and what the connection update derives.
        {
            use crate::connection as c;
            for d in [
                PropertyDef::new(c::SOURCE_FUNCTION_KEY, "Source (function)", Text)
                    .read_only()
                    .internal(),
                PropertyDef::new(c::SOURCE_POINT_KEY, "Source (connection point)", Int).read_only(),
                PropertyDef::new(c::TARGET_FUNCTION_KEY, "Target (function)", Text)
                    .read_only()
                    .internal(),
                PropertyDef::new(c::TARGET_POINT_KEY, "Target (connection point)", Int).read_only(),
                PropertyDef::new(c::KIND_KEY, "Connection point type", Int).read_only(),
                PropertyDef::new(c::DEFINITION_KEY, "Function definition (key)", Text).read_only(),
                PropertyDef::new(c::ADMINISTRATION_KEY, "Type of administration", Int)
                    .choices::<c::Administration>()
                    .read_only(),
                PropertyDef::new(c::REPRESENTATION_KEY, "Representation type", Int)
                    .choices::<c::ConnectionRepresentation>()
                    .read_only(),
                PropertyDef::new(c::EXCHANGE_KEY, "Exchange source and target", Bool).read_only(),
                PropertyDef::new(c::PAGES_KEY, "Produced from pages", Text)
                    .read_only()
                    .internal(),
            ] {
                r.define(c::CLASS, d.category("Connection"));
            }
            // T4.4 (ADR-0043): the data a connection inherits, with their editors, and what
            // the update derives from them.
            use crate::connection_data as cd;
            use crate::format::{Choice, LineType};
            for d in [
                PropertyDef::new(
                    cd::CROSS_SECTION_UNIT_KEY,
                    "Unit (cross-section / diameter)",
                    Int,
                )
                .choices::<cd::CrossSectionUnit>(),
                PropertyDef::new(
                    cd::ALTERNATIVE_UNIT_KEY,
                    "Unit (alternative cross-section / diameter)",
                    Int,
                )
                .choices::<cd::CrossSectionUnit>(),
                PropertyDef::new(cd::LENGTH_UNIT_KEY, "Unit of length", Int)
                    .choices::<cd::LengthUnit>(),
                PropertyDef::new(cd::REMARK_KEY, "Remark", MlText),
                PropertyDef::new(
                    cd::COLOR_NAME_KEY,
                    "Connection colour (multilingual)",
                    MlText,
                )
                .read_only(),
                PropertyDef::new(cd::LENGTH_FULL_KEY, "Length in the project unit", Dec)
                    .read_only(),
                PropertyDef::new(
                    cd::CROSS_SECTION_WITH_UNIT_KEY,
                    "Cross-section / diameter with unit",
                    Text,
                )
                .read_only(),
            ] {
                r.define(c::CLASS, d.category("Connection"));
            }
            let lt: Vec<(Value, String)> = LineType::choices()
                .into_iter()
                .map(|(k, n)| (Value::Int(k), n))
                .collect();
            for d in [
                PropertyDef::new(cd::FORMAT[0], "Layer", Int).editor(Editor::Layer),
                PropertyDef::new(cd::FORMAT[1], "Colour", Int).editor(Editor::Color),
                PropertyDef::new(cd::FORMAT[2], "Line thickness", Coord),
                PropertyDef::new(cd::FORMAT[3], "Line type", Int).editor(Editor::Choice(lt)),
                PropertyDef::new(cd::FORMAT[4], "Pattern length", Coord),
            ] {
                r.define(c::CLASS, d.category("Connection graphic"));
            }
            for b in crate::identifier::DEVICE_BLOCKS {
                r.define(
                    c::CLASS,
                    PropertyDef::new(b.key(), b.label(), Text).category("Cable / conduit"),
                );
            }
            // Only a definition point sets these; on the connection they are results.
            use crate::definition_point as dp;
            for d in [
                PropertyDef::new(c::DEFINITION_KEY, "Function definition (key)", Text),
                PropertyDef::new(c::REPRESENTATION_KEY, "Representation type", Int)
                    .choices::<c::ConnectionRepresentation>(),
                PropertyDef::new(c::EXCHANGE_KEY, "Exchange source and target", Bool),
                PropertyDef::new(cd::VALID_DATA_KEY, "Valid data", Int).choices::<cd::ValidData>(),
                // CAB-002: whether the point's DT names a cable.
                PropertyDef::new(crate::cable::ASSOCIATION_KEY, "Association", Int)
                    .choices::<crate::cable::Association>(),
                PropertyDef::new(crate::cable::DEFINED_BY_KEY, "Placed by cable line", Text)
                    .read_only()
                    .internal(),
                PropertyDef::new(crate::cable::SHIELDED_BY_KEY, "Shielded by", Text),
                // CAB-017: placed by cable generation.
                PropertyDef::new(crate::cable_auto::AUTO_KEY, "Automatically generated", Bool),
            ] {
                r.define(dp::CLASS, d.category("Connection definition point"));
            }
            {
                use crate::component as cp;
                for d in [
                    PropertyDef::new(cp::LIBRARY_KEY, "Symbol library", Text).read_only(),
                    PropertyDef::new(cp::NUMBER_KEY, "Symbol number", Int),
                    PropertyDef::new(cp::VARIANT_KEY, "Symbol variant", Text),
                    PropertyDef::new(crate::arrangement::KEY, "Property arrangement", Text)
                        .category("Display"),
                    PropertyDef::new(
                        crate::project_arrangements::REF_KEY,
                        "Property arrangement name",
                        Text,
                    )
                    .category("Display"),
                ] {
                    r.define(dp::CLASS, d.category("Symbol data"));
                }
                use crate::format as f;
                for d in [
                    PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                ] {
                    r.define(dp::CLASS, d.category("Format"));
                }
            }
            // ADR-0046: what a potential gives connections, and the potential points.
            {
                use crate::potential as pt;
                let potentials: Vec<(Value, String)> = crate::point_logic::Potential::ALL
                    .iter()
                    .map(|p| (Value::Int(p.code()), format!("{p:?}")))
                    .collect();
                for d in [
                    PropertyDef::new(pt::NAME_KEY, "Potential name", Text),
                    PropertyDef::new(pt::SIGNAL_KEY, "Signal name", Text),
                    PropertyDef::new(pt::TYPE_KEY, "Potential type", Int)
                        .editor(Editor::Choice(potentials)),
                    PropertyDef::new(pt::VALUE_KEY, "Potential value", Text),
                    PropertyDef::new(pt::FREQUENCY_KEY, "Frequency", Text),
                    PropertyDef::new(pt::COUNTER_KEY, "Possible counter potentials", Text),
                ] {
                    r.define(c::CLASS, d.clone().read_only().category("Potential"));
                    r.define(pt::CLASS, d.category("Potential definition"));
                }
                r.define(
                    crate::function::CLASS,
                    PropertyDef::new(c::CONTINUOUS_KEY, "Continuous connection points", Text)
                        .category("Symbol / function data"),
                );
                r.define(
                    c::CLASS,
                    PropertyDef::new(c::DEFINITION_POINTS_KEY, "Definition points", Text)
                        .read_only()
                        .internal(),
                );
                r.define(
                    c::CLASS,
                    PropertyDef::new(c::FEEDTHROUGHS_KEY, "Mechanical feedthroughs", Text)
                        .read_only()
                        .internal(),
                );
                use crate::component as cp;
                for d in [
                    PropertyDef::new(cp::LIBRARY_KEY, "Symbol library", Text).read_only(),
                    PropertyDef::new(cp::NUMBER_KEY, "Symbol number", Int),
                    PropertyDef::new(cp::VARIANT_KEY, "Symbol variant", Text),
                    PropertyDef::new(crate::arrangement::KEY, "Property arrangement", Text)
                        .category("Display"),
                    PropertyDef::new(
                        crate::project_arrangements::REF_KEY,
                        "Property arrangement name",
                        Text,
                    )
                    .category("Display"),
                    PropertyDef::new(crate::format::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                ] {
                    r.define(pt::CLASS, d.category("Symbol data"));
                }
            }
            // ADR-0113: segment placements on pre-planning pages (PRE-022).
            {
                use crate::segment_graphics as sg;
                for d in [
                    PropertyDef::new(sg::SEGMENT_KEY, "Segment", Text)
                        .read_only()
                        .internal(),
                    PropertyDef::new(sg::MAIN_KEY, "Main placement", Bool).read_only(),
                    // PRE-044: changed on the symbol data tab.
                    PropertyDef::new(crate::pct::LIBRARY_KEY, "Symbol library", Text).read_only(),
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                    PropertyDef::new(crate::arrangement::KEY, "Property arrangement", Text)
                        .category("Display"),
                    PropertyDef::new(
                        crate::project_arrangements::REF_KEY,
                        "Property arrangement name",
                        Text,
                    )
                    .category("Display"),
                ] {
                    r.define(sg::CLASS, d);
                }
            }
            // ADR-0112: net definition points, the nets' data on connections, net IDs.
            {
                use crate::component as cp;
                use crate::net as n;
                for d in [
                    PropertyDef::new(cp::LIBRARY_KEY, "Symbol library", Text).read_only(),
                    PropertyDef::new(cp::NUMBER_KEY, "Symbol number", Int),
                    PropertyDef::new(cp::VARIANT_KEY, "Symbol variant", Text),
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                ] {
                    r.define(n::CLASS, d.category("Symbol data"));
                }
                r.define(
                    n::CLASS,
                    PropertyDef::new(n::NAME_KEY, "Net name", Text).category("Net definition"),
                );
                r.define(
                    n::CLASS,
                    PropertyDef::new(n::CHAINS_KEY, "Daisy chains", Text)
                        .category("Net connections"),
                );
                for (key, name) in [
                    (crate::potential::NAME_KEY, "Potential name"),
                    (crate::potential::SIGNAL_KEY, "Signal name"),
                ] {
                    r.define(
                        n::CLASS,
                        PropertyDef::new(key, name, Text).category("Net definition"),
                    );
                }
                for (key, name) in [
                    (n::MEMBERS_KEY, "Connection points of the net"),
                    (n::DATA_KEY, "Data of the net's connections"),
                    (n::TARGET_ORDER_KEY, "Target order"),
                ] {
                    r.define(n::CLASS, PropertyDef::new(key, name, Text).internal());
                }
                r.define(
                    crate::function::CLASS,
                    PropertyDef::new(n::IDS_KEY, "Net IDs", Text)
                        .category("Symbol / function data"),
                );
                for (key, name) in [
                    (n::NDP_KEY, "Net definition point"),
                    (n::MANAGED_BY_KEY, "Managed by net definition point"),
                ] {
                    r.define(
                        c::CLASS,
                        PropertyDef::new(key, name, Text).read_only().internal(),
                    );
                }
            }
            // ADR-0114: piping definition points, the piping data on connections and
            // connection definition points, route editing.
            {
                use crate::component as cp;
                use crate::piping as pp;
                for d in [
                    PropertyDef::new(cp::LIBRARY_KEY, "Symbol library", Text).read_only(),
                    PropertyDef::new(cp::NUMBER_KEY, "Symbol number", Int),
                    PropertyDef::new(cp::VARIANT_KEY, "Symbol variant", Text),
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                ] {
                    r.define(pp::CLASS, d.category("Symbol data"));
                }
                let names = [
                    (pp::NAME_KEY, "Piping name"),
                    (pp::PIPE_CLASS_KEY, "Pipe class"),
                    (pp::SUBSTANCE_KEY, "Substance"),
                    (pp::STATE_KEY, "State"),
                ];
                for (key, name) in names {
                    for class_ in [pp::CLASS, crate::definition_point::CLASS, c::CLASS] {
                        if r.get(class_, key).is_none() {
                            r.define(
                                class_,
                                PropertyDef::new(key, name, Text).category("Piping definition"),
                            );
                        }
                    }
                }
                // PRE-052: a container connection point's container.
                r.define(
                    crate::function::CLASS,
                    PropertyDef::new(pp::CONTAINER_KEY, "Container", Text)
                        .read_only()
                        .internal(),
                );
                r.define(
                    pp::CLASS,
                    PropertyDef::new(pp::PLANNING_OBJECT_KEY, "Piping planning object", Text)
                        .read_only()
                        .internal(),
                );
                r.define(
                    c::CLASS,
                    PropertyDef::new(pp::PDP_KEY, "Piping definition point", Text)
                        .read_only()
                        .internal(),
                );
                r.define(
                    c::CLASS,
                    PropertyDef::new(pp::EXCLUDED_KEY, "Not in the piping", Bool)
                        .category("Piping definition"),
                );
                r.define(
                    crate::connection_symbol::CLASS,
                    PropertyDef::new(pp::SEPARATE_KEY, "Separate substance at junction", Bool)
                        .category("Piping definition"),
                );
                r.define(
                    pp::CLASS,
                    PropertyDef::new(pp::EXCHANGE_KEY, "Exchange source and target", Bool)
                        .category("Piping definition"),
                );
                for (key, kind) in [
                    (pp::TRANSFERRED_KEY, Text),
                    (pp::SIZE_KEY, Text),
                    (pp::FLOW_KEY, Bool),
                ] {
                    r.define(
                        c::CLASS,
                        PropertyDef::new(key, "Data of the piping", kind)
                            .read_only()
                            .internal(),
                    );
                }
            }
            // ADR-0045: interruption points carry a DT and their pairing data.
            {
                use crate::component as cp;
                use crate::interruption as ip;
                for d in [
                    PropertyDef::new(cp::LIBRARY_KEY, "Symbol library", Text).read_only(),
                    PropertyDef::new(cp::NUMBER_KEY, "Symbol number", Int),
                    PropertyDef::new(cp::VARIANT_KEY, "Symbol variant", Text),
                    PropertyDef::new(crate::arrangement::KEY, "Property arrangement", Text)
                        .category("Display"),
                    PropertyDef::new(
                        crate::project_arrangements::REF_KEY,
                        "Property arrangement name",
                        Text,
                    )
                    .category("Display"),
                ] {
                    r.define(ip::CLASS, d.category("Symbol data"));
                }
                for d in [
                    PropertyDef::new(ip::STAR_KEY, "Star source", Bool),
                    PropertyDef::new(crate::xref::KEY, "Cross-reference", Text).read_only(),
                    PropertyDef::new(crate::symbol_starter::DT_KEY, "DT (displayed)", Text)
                        .read_only(),
                ] {
                    r.define(ip::CLASS, d.category("Interruption point"));
                }
                r.define(
                    ip::CLASS,
                    PropertyDef::new(crate::bundle::CONTINUED_KEY, "Bundle continued", Bool)
                        .read_only()
                        .internal(),
                );
                for b in crate::identifier::DEVICE_BLOCKS {
                    r.define(
                        ip::CLASS,
                        PropertyDef::new(b.key(), b.label(), Text).category("Device tag"),
                    );
                }
                use crate::format as f;
                for d in [
                    PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                ] {
                    r.define(ip::CLASS, d.category("Format"));
                }
            }
            // ADR-0107: bundle connection points carry a symbol and their designation; the
            // catalogue gives the designation and description.
            {
                use crate::component as cp;
                for d in [
                    PropertyDef::new(cp::LIBRARY_KEY, "Symbol library", Text).read_only(),
                    PropertyDef::new(cp::NUMBER_KEY, "Symbol number", Int),
                    PropertyDef::new(cp::VARIANT_KEY, "Symbol variant", Text),
                    PropertyDef::new(crate::arrangement::KEY, "Property arrangement", Text)
                        .category("Display"),
                    PropertyDef::new(
                        crate::project_arrangements::REF_KEY,
                        "Property arrangement name",
                        Text,
                    )
                    .category("Display"),
                ] {
                    r.define(crate::bundle::CLASS, d.category("Symbol data"));
                }
                use crate::format as f;
                for d in [
                    PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                    PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
                ] {
                    r.define(crate::bundle::CLASS, d.category("Format"));
                }
            }
            r.define(
                class::PAGE,
                PropertyDef::new(c::FINGERPRINT_KEY, "Connections updated from", Text)
                    .read_only()
                    .internal()
                    .category("Connection"),
            );
        }
        // ADR-0042: connection symbols name their special symbol like components, and
        // junctions their target choice.
        {
            use crate::component as c;
            use crate::connection_symbol as cs;
            use crate::format::{self as f, LineType};
            for d in [
                PropertyDef::new(c::LIBRARY_KEY, "Symbol library", Text).read_only(),
                // Drawing over a connection symbol exchanges it (CON-007): a user edit.
                PropertyDef::new(c::NUMBER_KEY, "Symbol number", Int),
                PropertyDef::new(c::VARIANT_KEY, "Symbol variant", Text),
                PropertyDef::new(cs::TARGET_VARIANT_KEY, "Target variant", Int),
                PropertyDef::new(cs::SPECIFY_TARGETS_KEY, "Specify targets", Bool),
                PropertyDef::new(cs::DRAW_AS_POINT_KEY, "Draw as point", Bool),
            ] {
                r.define(cs::CLASS, d.category("Connection symbol"));
            }
            for d in [
                PropertyDef::new(f::COLOR_KEY, "Colour", Int).editor(Editor::Color),
                PropertyDef::new(crate::graphics::LINE_THICKNESS_KEY, "Line thickness", Coord),
                PropertyDef::new(f::LINE_TYPE_KEY, "Line type", Int).choices::<LineType>(),
                PropertyDef::new(crate::layers::LAYER_KEY, "Layer", Int).editor(Editor::Layer),
            ] {
                r.define(cs::CLASS, d.category("Format"));
            }
        }
        // ADR-0018: a project's symbol libraries (MD-013) and their symbol copies.
        {
            use crate::project_symbols as ps;
            for d in [
                PropertyDef::new(ps::PREFIX_KEY, "Preceding sign", Text),
                PropertyDef::new(ps::DEFAULT_VARIANT_KEY, "Default variant", Text),
                PropertyDef::new(ps::SYNCHRONIZE_KEY, "Synchronize", Bool),
            ] {
                r.define(ps::LIBRARY_CLASS, d);
            }
            r.define(
                ps::SYMBOL_CLASS,
                PropertyDef::new(ps::DATA_KEY, "Symbol data", Text).read_only(),
            );
        }
        // ADR-0019: named property arrangements (DEV-040).
        {
            use crate::component as c;
            use crate::project_arrangements as pa;
            for d in [
                PropertyDef::new(pa::NAME_KEY, "Name", Text).read_only(),
                PropertyDef::new(pa::DISPLAY_KEY, "Displayed name", MlText),
                PropertyDef::new(c::LIBRARY_KEY, "Symbol library", Text).read_only(),
                PropertyDef::new(c::NUMBER_KEY, "Symbol number", Int).read_only(),
                PropertyDef::new(c::VARIANT_KEY, "Variant", Text).read_only(),
                PropertyDef::new(pa::DEFAULT_KEY, "Default", Bool),
                PropertyDef::new(pa::CABLE_DEFAULT_KEY, "Default for cable connections", Bool),
                PropertyDef::new(pa::DATA_KEY, "Arrangement", Text),
            ] {
                r.define(pa::CLASS, d);
            }
        }
        r
    }
}

/// Object class keys.
/// How a referenced file is kept (ADR-0013): on pages, hyperlinks and images.
fn storage_def() -> PropertyDef {
    PropertyDef::new(crate::files::STORAGE_KEY, "Storage", ValueType::Int)
        .choices::<crate::files::Storage>()
        .read_only()
}

/// The file a stored copy was made from (ADR-0013).
fn source_def() -> PropertyDef {
    PropertyDef::new(crate::files::SOURCE_KEY, "Original file", ValueType::Text).read_only()
}

pub mod class {
    /// Shared base class: its properties apply to every object.
    pub const OBJECT: &str = "object";
    pub const PROJECT: &str = "project";
    pub const PAGE: &str = "page";
    /// Lines, polylines, rectangles, circles, arcs, … on a page (ADR-0007).
    pub const GRAPHICAL_ELEMENT: &str = "graphical_element";
    pub const TEXT: &str = "text";
    /// Groups and blocks of page elements (ADR-0011).
    pub const GROUP: &str = "group";
    pub const BLOCK: &str = "block";
    /// Dimensions (ADR-0012).
    pub const DIMENSION: &str = "dimension";
    /// Raster images (GED-043).
    pub const IMAGE: &str = "image";
    /// QR codes (GED-047).
    pub const QR_CODE: &str = "qr_code";
}

/// Parses what a user typed: as [`parse_value`], where a number without a unit is in the unit
/// `f` shows (HDOC-068).
pub fn parse_typed(
    def: &PropertyDef,
    text: &str,
    current: Option<&Value>,
    f: &crate::value::DisplayFormat,
) -> Result<Option<Value>, String> {
    if let ValueType::Quantity(g) = def.value_type
        && let Ok(q) = crate::units::Quantity::parse(g, text, Some(f.units.of(g)))
    {
        return Ok(Some(Value::Quantity(q)));
    }
    parse_value(def, text, current, &f.lang)
}

/// Parses edited text into a value of the property's type. Empty text clears the value.
pub fn parse_value(
    def: &PropertyDef,
    text: &str,
    current: Option<&Value>,
    lang: &crate::value::Lang,
) -> Result<Option<Value>, String> {
    let t = text.trim();
    if t.is_empty() && def.value_type != ValueType::MlText {
        return Ok(None);
    }
    Ok(Some(match def.value_type {
        ValueType::Text => Value::Text(text.to_string()),
        ValueType::MlText => {
            let mut m = current.and_then(Value::as_ml).cloned().unwrap_or_default();
            m.set(lang.clone(), text);
            if m.is_empty() {
                return Ok(None);
            }
            Value::MlText(m)
        }
        ValueType::Int => Value::Int(
            t.parse()
                .map_err(|_| format!("'{t}' is not a whole number"))?,
        ),
        ValueType::Dec => Value::Dec(
            t.replace(',', ".")
                .parse()
                .map_err(|_| format!("'{t}' is not a number"))?,
        ),
        ValueType::Bool => Value::Bool(matches!(t.to_lowercase().as_str(), "yes" | "true" | "1")),
        ValueType::Quantity(g) => {
            Value::Quantity(crate::units::Quantity::parse(g, t, None).map_err(|e| e.to_string())?)
        }
        ValueType::Coord => Value::Coord(
            t.trim_end_matches("mm")
                .trim()
                .replace(',', ".")
                .parse()
                .map_err(|_| format!("'{t}' is not a length in mm"))?,
        ),
        // EDT-057: a user-defined date property is typed as YYYY-MM-DD.
        ValueType::DateTime if def.editor == Editor::Date => Value::DateTime(
            crate::datetime::parse_date(t)
                .ok_or_else(|| format!("'{t}' is not a date (YYYY-MM-DD)"))?,
        ),
        ValueType::DateTime => return Err("dates are set by Seized Schematic".into()),
        ValueType::Shape => return Err("geometry is edited on the page".into()),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trade_is_chosen_by_name() {
        for class in [
            crate::function::CLASS,
            crate::connection::CLASS,
            class::PAGE,
        ] {
            let d = PropertyRegistry::shared().get(class, crate::trade::KEY);
            assert!(
                matches!(&d.unwrap().editor, Editor::Choice(c) if !c.is_empty()),
                "{class}"
            );
        }
    }

    #[test]
    fn slots_accept_ranges() {
        assert!(Slots::Single.accepts(0));
        assert!(!Slots::Single.accepts(1));
        assert!(Slots::Fixed(3).accepts(3));
        assert!(!Slots::Fixed(3).accepts(0) && !Slots::Fixed(3).accepts(4));
        assert!(Slots::Open.accepts(60_000));
    }

    #[test]
    fn internal_properties_are_stored_but_not_listed() {
        // Object ids and fingerprints mean nothing to users (ADR-0037).
        let r = PropertyRegistry::standard();
        for (class, key) in [
            (class::PAGE, crate::connection::FINGERPRINT_KEY),
            (crate::connection::CLASS, crate::connection::PAGES_KEY),
            (
                crate::connection::CLASS,
                crate::connection::SOURCE_FUNCTION_KEY,
            ),
            (class::TEXT, crate::text::DOCKED_TO_KEY),
        ] {
            assert!(r.get(class, key).is_some(), "{class}.{key} is defined");
            assert!(
                r.listed(class).all(|d| d.key != key),
                "{class}.{key} is not listed"
            );
        }
        assert!(r.listed(class::PAGE).any(|d| d.key == "page_name"));
    }

    #[test]
    fn catalog_loads_completely() {
        let r = PropertyRegistry::catalog().unwrap();
        assert!(r.len() > 3000, "catalog has {} properties", r.len());
        assert!(r.classes().count() > 80);
        let rated = r
            .class("part")
            .filter(|d| matches!(d.value_type, ValueType::Quantity(_)))
            .count();
        assert!(rated > 300, "part quantities: {rated}");
        assert!(
            r.get("part", "order_number").is_some()
                || r.class("part").any(|d| d.key.contains("order"))
        );
    }

    /// Display names come from `tools/gen_props.py`'s key → name rules; these catch a
    /// regenerated catalog that lost them (dotted keys leaking in, acronyms title-cased).
    #[test]
    fn catalog_names_are_display_cased() {
        let r = PropertyRegistry::catalog().unwrap();
        const ACRONYMS: [&str; 9] = ["AC", "CPU", "DC", "DT", "GUID", "ID", "IP", "PE", "PLC"];
        for class in r.classes() {
            for d in r.class(class) {
                let n = &d.name;
                // A full stop ends an abbreviation ("acc. to", "P.O. box"); one followed by
                // a lowercase letter is a dotted key such as `part.description`.
                let dotted = n
                    .as_bytes()
                    .windows(2)
                    .any(|w| w[0] == b'.' && (w[1].is_ascii_lowercase() || w[1] == b'_'));
                assert!(!dotted && !n.contains('_'), "{class}.{}: {n:?}", d.key);
                for w in n.split([' ', '/', '-', '(', ')']) {
                    assert!(
                        !ACRONYMS
                            .iter()
                            .any(|a| w.eq_ignore_ascii_case(a) && w != *a),
                        "{class}.{}: miscased acronym in {n:?}",
                        d.key
                    );
                }
            }
        }
        for (class, key, name) in [
            ("function", "dt_displayed", "DT displayed"),
            ("function", "plc_card_name", "PLC card name"),
            ("part", "part.description", "Description"),
            ("part", "part.flow_rate_m3_h_max", "Flow rate m³/h max"),
            (
                "part_reference",
                "part_ref.safety_related_values_mttfd",
                "Safety related values MTTFd",
            ),
        ] {
            assert_eq!(r.get(class, key).map(|d| d.name.as_str()), Some(name));
        }
    }

    #[test]
    fn standard_overlays_builtin_and_inherits_object() {
        let r = PropertyRegistry::shared();
        let pt = r.get(class::PAGE, "page_type").unwrap();
        assert!(!pt.read_only, "builtin override keeps page_type writable");
        let base_key = r
            .class(class::OBJECT)
            .next()
            .expect("object class")
            .key
            .clone();
        assert!(
            r.get(class::PAGE, &base_key).is_some(),
            "page inherits object property {base_key}"
        );
    }

    #[test]
    fn builtin_has_page_and_project() {
        let r = PropertyRegistry::builtin();
        assert!(r.get(class::PAGE, "page_name").is_some());
        assert!(r.get(class::PAGE, "page_name_full").unwrap().read_only);
        assert!(r.get(class::PROJECT, "job_number").is_some());
        assert!(r.get(class::PAGE, "nope").is_none());
        assert!(r.len() > 20);
    }

    #[test]
    fn parse_by_type() {
        let reg = PropertyRegistry::shared();
        let en = crate::value::Lang::new("en");
        let grid = reg.get("page", "grid").unwrap();
        assert_eq!(
            parse_value(grid, "5 mm", None, &en).unwrap(),
            Some(Value::Quantity(crate::units::Quantity::in_base(
                UnitGroup::Length,
                5.0
            )))
        );
        let scale = reg.get("page", "scale").unwrap();
        assert_eq!(
            parse_value(scale, "1,5", None, &en).unwrap(),
            Some(Value::Dec(1.5))
        );
        assert!(parse_value(scale, "abc", None, &en).is_err());
        assert_eq!(parse_value(scale, "  ", None, &en).unwrap(), None);
        let desc = reg.get("page", "page_description").unwrap();
        let de = Value::MlText(crate::value::MlText::single(
            crate::value::Lang::new("de"),
            "Motor",
        ));
        let v = parse_value(desc, "Engine", Some(&de), &en)
            .unwrap()
            .unwrap();
        let m = v.as_ml().unwrap();
        assert_eq!(
            m.get_exact(&crate::value::Lang::new("de")),
            Some("Motor"),
            "other languages kept"
        );
        assert_eq!(m.get_exact(&en), Some("Engine"));
    }
}
