//! Derived properties (T3.19; ADR-0031): read-only properties computed from others when they
//! are shown or queried, never stored. Everything that shows property values (placed
//! property texts, the property panel, table editing, navigator tree formats, block formats)
//! reads through [`value`], so a derived property reads the same everywhere.
//!
//! Derived are the block properties (EDT-048), the full and the displayed device tag and
//! the full page name.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::device_tag::Completion;
use crate::object::{Document, Object, ObjectId};
use crate::page::{PageIndex, PageRef, PageStructure};
use crate::props::{PropertyRegistry, class};
use crate::value::{DisplayFormat, Lang, Value};

/// The full device tag of a function.
pub const DT_FULL_KEY: &str = "dt_full";
/// The full name of a page.
pub const PAGE_NAME_FULL_KEY: &str = "page_name_full";

/// Translates an English name into a language (the dialog-language catalogues live in the
/// application).
pub type Translate<'a> = Box<dyn Fn(&str, &str) -> String + 'a>;

/// What computing derived properties needs: the document, how values are shown, and the
/// project's structure settings.
pub struct Context<'a> {
    pub doc: &'a Document,
    pub display: DisplayFormat,
    pub completion: Completion,
    pub pages: PageStructure,
    /// How interruption points write their cross-references (EDT-016).
    pub interruption_xref: crate::interruption::XrefSettings,
    /// How device cross-references are written and which there are (EDT-015, EDT-018).
    pub xref: crate::xref::Settings,
    /// Where components look for path function texts (GED-058, GED-059).
    pub path_text: crate::path_text::Settings,
    /// CAB-007, CAB-008: how cables find their source and target.
    pub cable_ends: crate::cable::Ends,
    /// CAB-019: how cables write their formatted properties.
    pub cable_format: crate::cable::FormatOptions,
    /// CON-043: what shown routing tracks hold.
    pub track_output: crate::topology::TrackOutput,
    /// PLC-024, PLC-025: how symbolic addresses are determined.
    pub plc_symbolic: crate::plc_symbolic::Options,
    /// The project's registry (its user-defined properties included, ADR-0032); the
    /// standard one unless given.
    pub registry: &'a PropertyRegistry,
    /// Page names are padded with leading zeros to this length (PAGE-005: in reports
    /// only); 0 leaves them as they are.
    pub pad_page_names: usize,
    /// Full DTs are written against this context while a report is filled (RPT-020: hide
    /// identical structure identifiers); none writes them in full.
    pub dt_against: RefCell<Option<crate::device_tag::Context>>,
    /// The units "as in project" stands for (CON-031, CAB-019).
    pub project_length_unit: crate::connection_data::LengthUnit,
    pub cross_section_unit: crate::connection_data::CrossSectionUnit,
    /// The project holds macros, not a schematic (MAC-016).
    pub macro_project: bool,
    /// Unfinished pages carry a watermark (the project's text for it).
    pub revision_watermark: String,
    /// The functions of each device asked for, and the page order: both read the whole
    /// document, and one property list asks for them once per property.
    devices: RefCell<HashMap<ObjectId, Rc<Vec<ObjectId>>>>,
    page_index: RefCell<Option<Rc<PageIndex>>>,
    /// The user-defined properties computed from a block format (EDT-057).
    user_blocks: std::collections::HashSet<String>,
    translate: Option<Translate<'a>>,
    depth: Cell<u8>,
}

impl<'a> Context<'a> {
    pub fn new(
        doc: &'a Document,
        settings: &crate::settings::Settings,
        display: DisplayFormat,
    ) -> Context<'a> {
        let pages = PageStructure::from_settings(settings).unwrap_or_default();
        Context {
            doc,
            display,
            completion: Completion::new(pages.syntax.clone(), settings),
            pages,
            interruption_xref: crate::interruption::XrefSettings::from_settings(settings),
            xref: crate::xref::Settings::from_settings(settings),
            path_text: crate::path_text::Settings::from_settings(settings),
            cable_ends: crate::cable::Ends::from_settings(settings),
            cable_format: crate::cable::FormatOptions::from_settings(settings),
            track_output: crate::topology::TrackOutput::from_settings(settings),
            plc_symbolic: crate::plc_symbolic::Options::from_settings(settings),
            registry: PropertyRegistry::shared(),
            pad_page_names: 0,
            dt_against: RefCell::new(None),
            project_length_unit: crate::cable::project_length_unit(settings),
            cross_section_unit: crate::connection_data::project_cross_section_unit(settings),
            macro_project: crate::macro_box::is_macro_project(settings),
            revision_watermark: settings.text(crate::revision::WATERMARK_SETTING),
            devices: RefCell::new(HashMap::new()),
            page_index: RefCell::new(None),
            user_blocks: crate::user_properties::all(doc)
                .into_iter()
                .filter(|p| p.is_block_property() && !p.do_not_use)
                .map(|p| p.name)
                .collect(),
            translate: None,
            depth: Cell::new(0),
        }
    }

    /// The context report pages are filled in (PAGE-005): page names padded to the
    /// project's minimum length.
    pub fn for_reports(mut self, settings: &crate::settings::Settings) -> Context<'a> {
        self.pad_page_names =
            usize::try_from(settings.int(crate::page::MIN_NAME_LENGTH_SETTING)).unwrap_or(0);
        // CAB-019: lengths entered without a unit show the project's in reports.
        self.cable_format.length_unit = Some(crate::cable::project_length_unit(settings));
        self
    }

    /// Value lists and names come from `registry`, the project's.
    pub fn with_registry(mut self, registry: &'a PropertyRegistry) -> Context<'a> {
        self.registry = registry;
        self
    }

    /// Names (yes/no, value lists) are output translated by `t` (EDT-052 "as text").
    pub fn with_translate(mut self, t: Translate<'a>) -> Context<'a> {
        self.translate = Some(t);
        self
    }

    /// `english` in language `lang`; English without a translator.
    pub fn translate(&self, lang: &str, english: &str) -> String {
        match &self.translate {
            Some(t) => t(lang, english),
            None => english.to_string(),
        }
    }

    /// The functions of the device `f` belongs to, `f` included.
    pub fn device(&self, f: ObjectId) -> Rc<Vec<ObjectId>> {
        if let Some(d) = self.devices.borrow().get(&f) {
            return d.clone();
        }
        let d = Rc::new(crate::function::device_of(self.doc, f, &self.completion));
        let mut cache = self.devices.borrow_mut();
        // Every function of the device has the same answer.
        for id in d.iter() {
            cache.insert(*id, d.clone());
        }
        cache.insert(f, d.clone());
        d
    }

    /// The project's pages in page order.
    pub fn page_index(&self) -> Rc<PageIndex> {
        self.page_index
            .borrow_mut()
            .get_or_insert_with(|| Rc::new(PageIndex::build(self.doc, &self.pages)))
            .clone()
    }

    /// The displayed languages, first to last. Until the project's translation settings
    /// choose more (TRN), only the language shown.
    pub fn displayed_languages(&self) -> Vec<Lang> {
        vec![self.display.lang.clone()]
    }

    /// One more nesting level, dropped with the guard; `None` past `max`.
    pub(crate) fn nest(&self, max: u8) -> Option<Nesting<'_>> {
        let d = self.depth.get();
        if d >= max {
            return None;
        }
        self.depth.set(d + 1);
        Some(Nesting(&self.depth))
    }
}

pub(crate) struct Nesting<'a>(&'a Cell<u8>);

impl Drop for Nesting<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

/// Whether property `key` of `class` objects is one of the built-in derived properties.
pub(crate) fn is_builtin_derived(class: &str, key: &str) -> bool {
    // ADR-0034: the change protection indicators of everything that can be protected.
    if crate::protection::PROTECTABLE.contains(&class)
        && matches!(
            key,
            crate::protection::CHANGE_KEY | crate::protection::HIERARCHICAL_KEY
        )
    {
        return true;
    }
    // EDT-048: block properties, on every class that has them.
    if key == crate::block_format::VALUE_KEY && crate::block_format::CLASSES.contains(&class) {
        return true;
    }
    // CAB-041, CAB-048 (ADR-0110): a routing path's automatic length, a routed object's
    // path types.
    if matches!(
        class,
        crate::function::CLASS | crate::connection::CLASS | crate::routing::CLASS
    ) && matches!(
        key,
        crate::topology::PATH_TYPES_KEY
            | crate::topology::AUTOMATIC_LENGTH_KEY
            | crate::routing::HEIGHT_KEY
            | crate::topology::TRACK_KEY
    ) {
        return true;
    }
    match class {
        // FUN-024: what a device list entry shows from the project and its part.
        crate::device_list::CLASS => crate::device_list::is_derived(key),
        crate::function::CLASS => {
            matches!(
                key,
                DT_FULL_KEY
                    | crate::path_text::AUTOMATIC_KEY
                    | crate::path_text::MAIN_FUNCTION_KEY
                    | crate::bom::ITEM_NUMBER_LIST_KEY
                    | crate::xref::KEY
                    | crate::xref::PLACEMENT_KEY
                    | crate::plug::COUNTERPIECE_KEY
                    | crate::cable::SOURCE_KEY
                    | crate::cable::TARGET_KEY
                    | crate::cable::CONDUCTORS_USED_KEY
            ) || key == crate::symbol_starter::DT_KEY
                || matches!(
                    key,
                    crate::part_reference::FUNCTION_NUMBER_KEY
                        | crate::part_reference::FUNCTION_VARIANT_KEY
                        | crate::part_reference::FUNCTION_IMAGE_KEY
                        | crate::part_reference::FUNCTION_DOCUMENT_KEY
                        | crate::check::MESSAGE_TEXT_KEY
                        | crate::check::MESSAGES_AVAILABLE_KEY
                )
                || crate::cable::FORMATTED_KEYS.contains(&key)
                || crate::plc::is_derived(key)
                || matches!(
                    key,
                    crate::plc_symbolic::DETERMINED_KEY
                        | crate::plc_symbolic::AUTOMATIC_KEY
                        | crate::plc_symbolic::CONNECTED_AUTOMATIC_KEY
                )
        }
        crate::boxes::STRUCTURE_BOX_CLASS => key == crate::xref::BOX_KEY,
        crate::segments::CLASS => {
            matches!(
                key,
                crate::segments::LINKED_NAMES_KEY
                    | crate::segments::HAS_LINKED_KEY
                    | crate::segments::IS_LINKED_KEY
            ) || crate::planning::is_total(key)
        }
        crate::part_reference::CLASS => matches!(
            key,
            crate::cable_parts::TOTAL_CABLE_LENGTH_KEY
                | crate::routing::TOTAL_LENGTH_KEY
                | crate::routing::ORDER_UNITS_KEY
                | crate::routing::ORDER_LENGTH_KEY
        ),
        class::PAGE => key == PAGE_NAME_FULL_KEY,
        crate::connection::CLASS => matches!(
            key,
            crate::connection_data::CROSS_SECTION_WITH_UNIT_KEY
                | crate::connection::SOURCE_KEY
                | crate::connection::TARGET_KEY
        ),
        crate::interruption::CLASS => {
            matches!(
                key,
                crate::xref::KEY
                    | crate::symbol_starter::DT_KEY
                    | crate::check::MESSAGE_TEXT_KEY
                    | crate::check::MESSAGES_AVAILABLE_KEY
            )
        }
        crate::definition_point::CLASS => {
            key == crate::connection_data::CROSS_SECTION_WITH_UNIT_KEY
                || crate::connection_data::associated(key).is_some()
        }
        _ => false,
    }
}

/// Property `key[slot]` of `o`: computed when derived, else as stored.
pub fn value(ctx: &Context<'_>, o: &Object, key: &str, slot: u16) -> Option<Value> {
    if ctx.user_blocks.contains(key) {
        // EDT-057: a user-defined block property, from its format (or the object's own).
        let f = crate::user_properties::block_format(ctx.doc, o, key)?;
        let _guard = ctx.nest(crate::block_format::MAX_DEPTH)?;
        let text = f.evaluate(ctx, o);
        return (!text.is_empty()).then_some(Value::Text(text));
    }
    // PRE-031: a segment template shows what it presets.
    if o.class == crate::segment_template::CLASS
        && key != crate::segments::DEFINITION_KEY
        && !key.starts_with("segment_template")
    {
        return crate::segment_template::values(o).get(key).cloned();
    }
    // PAGE-005: page names padded in reports.
    if ctx.pad_page_names > 0 && o.class == class::PAGE && key == "page_name" {
        let name = PageRef(o).name();
        return (!name.is_empty())
            .then(|| Value::Text(crate::page::padded(name, ctx.pad_page_names)));
    }
    if !is_builtin_derived(&o.class, key) {
        if crate::computed::is_computed(&o.class, key) {
            return crate::computed::value(ctx, o, key, slot);
        }
        // A slot handed down by a report row (TRM-016: its connection point) is meant for
        // the indexed properties of a format. A property without slots has one value,
        // whatever slot is asked for; without this, a device tag part or a terminal
        // designation beside a connection point designation read as empty.
        return o
            .props
            .get(key, slot)
            .or_else(|| {
                let single = crate::props::PropertyRegistry::shared()
                    .get(&o.class, key)
                    .is_some_and(|d| matches!(d.slots, crate::props::Slots::Single));
                (slot != 0 && single).then(|| o.props.get(key, 0)).flatten()
            })
            .cloned();
    }
    // A connection's Source and Target: its ends by name, the DT as reports show DTs.
    if o.class == crate::connection::CLASS
        && matches!(
            key,
            crate::connection::SOURCE_KEY | crate::connection::TARGET_KEY
        )
    {
        let k = crate::connection::ConnectionRef(o);
        let end = if key == crate::connection::SOURCE_KEY {
            k.source()
        } else {
            k.target()
        }?;
        let f = ctx.doc.get(end.function)?;
        let dt = match value(ctx, f, DT_FULL_KEY, 0) {
            Some(Value::Text(t)) => t,
            _ => String::new(),
        };
        return Some(Value::Text(crate::connection::end_name(&dt, f, end.point)));
    }
    // DEV-062: the protection indicators, as yes or nothing.
    let flag = |b: bool| b.then_some(Value::Bool(true));
    match key {
        crate::protection::CHANGE_KEY => return flag(crate::protection::own(o)),
        crate::protection::HIERARCHICAL_KEY => {
            return flag(crate::protection::protected(ctx.doc, o));
        }
        _ => {}
    }
    if o.class == crate::device_list::CLASS {
        return crate::device_list::derived(ctx.doc, o, key, slot);
    }
    // PRE-018: a segment's links.
    if o.class == crate::segments::CLASS
        && let Some(v) = crate::segments::derived(ctx.doc, o, key, slot)
    {
        return v;
    }
    match key {
        crate::topology::PATH_TYPES_KEY => {
            let text =
                crate::topology::path_types(ctx.doc, o, &ctx.display.lang, &ctx.display.source);
            return (!text.is_empty()).then_some(Value::Text(text));
        }
        crate::topology::AUTOMATIC_LENGTH_KEY => {
            return crate::topology::automatic_length(o).map(Value::Dec);
        }
        crate::routing::HEIGHT_KEY => {
            return crate::routing::height_difference(o).map(|h| Value::Text(format!("{h:+}")));
        }
        crate::topology::TRACK_KEY => {
            let text = crate::topology::track_text(ctx.doc, o, &ctx.completion, ctx.track_output);
            return (!text.is_empty()).then_some(Value::Text(text));
        }
        _ => {}
    }
    // MD-031: a part reference's share of its part's total cable length.
    if key == crate::cable_parts::TOTAL_CABLE_LENGTH_KEY {
        return crate::cable_parts::counted_length(ctx.doc, o).map(Value::Dec);
    }
    // CAB-050: the length a part reference stands for, and its part's order.
    if o.class == crate::part_reference::CLASS {
        let unit = ctx.project_length_unit;
        match key {
            crate::routing::TOTAL_LENGTH_KEY => {
                return crate::routing::reference_length(ctx.doc, o, unit).map(|mm| {
                    Value::Dec(crate::connection_data::LengthUnit::Mm.convert(mm, unit, unit))
                });
            }
            crate::routing::ORDER_UNITS_KEY | crate::routing::ORDER_LENGTH_KEY => {
                let part = o.text(crate::part_reference::NUMBER_KEY);
                let order = crate::routing::order_lengths(ctx.doc, unit)
                    .into_iter()
                    .find(|l| l.part == part)?;
                return if key == crate::routing::ORDER_UNITS_KEY {
                    order.units().map(Value::Int)
                } else {
                    order.metres().map(Value::Dec)
                };
            }
            _ => {}
        }
    }
    // ADR-0065: a function's parts, row by row.
    if o.class == crate::function::CLASS
        && matches!(
            key,
            crate::part_reference::FUNCTION_NUMBER_KEY
                | crate::part_reference::FUNCTION_VARIANT_KEY
                | crate::part_reference::FUNCTION_IMAGE_KEY
                | crate::part_reference::FUNCTION_DOCUMENT_KEY
        )
    {
        return crate::part_reference::derived(ctx.doc, o, key, slot);
    }
    // RPT-012: the message text beside a component, and the flag of its messages; NEWS-011:
    // of interruption points too, so their navigator filters by them.
    if o.class == crate::function::CLASS || o.class == crate::interruption::CLASS {
        match key {
            crate::check::MESSAGE_TEXT_KEY => {
                return crate::check::message_text(ctx.doc, o.id).map(Value::Text);
            }
            crate::check::MESSAGES_AVAILABLE_KEY => {
                let any = crate::check::messages(ctx.doc)
                    .iter()
                    .any(|m| m.object == Some(o.id));
                return any.then_some(Value::Bool(true));
            }
            _ => {}
        }
    }
    // EDT-002…005, EDT-028: device cross-references.
    // EDT-010: where a function lies, as a cross-reference writes it.
    if key == crate::xref::PLACEMENT_KEY && o.class == crate::function::CLASS {
        let text = crate::xref::location(ctx.doc, o, None, &ctx.pages, &ctx.xref.format);
        return (!text.is_empty()).then_some(Value::Text(text));
    }
    if key == crate::xref::KEY && o.class == crate::function::CLASS {
        let text = crate::xref::text(ctx.doc, o, &ctx.completion, &ctx.xref, &ctx.pages);
        return (!text.is_empty()).then_some(Value::Text(text));
    }
    // CAB-007: a cable's source and target, by their DTs.
    if key == crate::cable::SOURCE_KEY || key == crate::cable::TARGET_KEY {
        if !crate::cable::is_cable(o) {
            return None;
        }
        let cable = crate::cable::cable_of(ctx.doc, o.id, &ctx.completion)?;
        // FLU-004: a cable of a plant overview runs between structure boxes.
        if let Some((s, t)) = crate::cable::structure_ends(ctx.doc, &cable, &ctx.completion.syntax)
        {
            return Some(Value::Text(if key == crate::cable::SOURCE_KEY {
                s
            } else {
                t
            }));
        }
        let (s, t) = crate::cable::source_target(
            ctx.doc,
            &cable,
            &ctx.completion,
            &ctx.pages,
            ctx.cable_ends,
        )?;
        let end = ctx.doc.get(if key == crate::cable::SOURCE_KEY {
            s
        } else {
            t
        })?;
        let text = crate::device_tag::shown(ctx.doc, end, &ctx.completion);
        return (!text.is_empty()).then_some(Value::Text(text));
    }
    if key == crate::cable::CONDUCTORS_USED_KEY {
        if !crate::cable::is_cable(o) {
            return None;
        }
        let cable = crate::cable::cable_of(ctx.doc, o.id, &ctx.completion)?;
        return crate::cable::conductors_used(ctx.doc, &cable).map(|n| Value::Int(n.into()));
    }
    // CAB-030: a cable's or shield's formatted properties.
    if crate::cable::FORMATTED_KEYS.contains(&key) {
        if !crate::cable::is_cable(o) && !crate::cable::is_shield(o) {
            return None;
        }
        let text = crate::cable::formatted(o, key, &ctx.display, ctx.cable_format);
        return (!text.is_empty()).then_some(Value::Text(text));
    }
    // PLC-001, PLC-005, PLC-008, PLC-038: what PLC functions take from their card, their
    // neighbours and their channel.
    if crate::plc::is_derived(key) {
        let text = crate::plc::derived(ctx.doc, o, key, &ctx.completion);
        return (!text.is_empty()).then_some(Value::Text(text));
    }
    // PLC-024, TRM-021: symbolic addresses and connected PLC addresses.
    {
        use crate::plc_symbolic as ps;
        let text = match key {
            ps::DETERMINED_KEY => Some(ps::determined(
                ctx.doc,
                o,
                &ctx.completion,
                &ctx.plc_symbolic,
            )),
            ps::AUTOMATIC_KEY => Some(ps::automatic(
                ctx.doc,
                o,
                &ctx.completion,
                &ctx.plc_symbolic,
            )),
            ps::CONNECTED_AUTOMATIC_KEY => Some(ps::connected_address(ctx.doc, o)),
            _ => None,
        };
        if let Some(text) = text {
            return (!text.is_empty()).then_some(Value::Text(text));
        }
    }
    // TRM-038: a pin's or plug definition's counterpart, by its location.
    if key == crate::plug::COUNTERPIECE_KEY {
        let other = crate::plug::counterpiece(ctx.doc, o, &ctx.completion)?;
        let target = ctx.doc.get(other)?;
        let text = crate::xref::location(ctx.doc, target, o.parent, &ctx.pages, &ctx.xref.format);
        return (!text.is_empty()).then_some(Value::Text(text));
    }
    if key == crate::xref::BOX_KEY {
        let text = crate::xref::box_text(ctx.doc, o, &ctx.xref, &ctx.pages);
        return (!text.is_empty()).then_some(Value::Text(text));
    }
    // GED-058: the function text, else the path's, line breaks removed.
    if key == crate::path_text::AUTOMATIC_KEY {
        return crate::path_text::automatic(ctx.doc, o, &ctx.path_text)
            .map(crate::path_text::single_line);
    }
    // PDAT-031: the item numbers of the function's parts.
    if key == crate::bom::ITEM_NUMBER_LIST_KEY {
        let v = crate::bom::item_number_list(ctx.doc, o);
        return (!v.is_empty()).then_some(Value::Text(v));
    }
    // GED-059: device tag lists and parts lists show the main function's text.
    if key == crate::path_text::MAIN_FUNCTION_KEY {
        return crate::path_text::of_main_function(ctx.doc, o, &ctx.completion, &ctx.path_text)
            .map(crate::path_text::single_line);
    }
    // CON-027: what a definition point shows of the connection under it, after an update:
    // the first connection's value.
    if let Some(of) = crate::connection_data::associated(key) {
        let options = crate::connection::Options::default();
        return crate::definition_point::connections_of(ctx.doc, o, &options)
            .into_iter()
            .find_map(|c| ctx.doc.get(c)?.props.get(of, 0).cloned());
    }
    // ADR-0045: an interruption point's cross-reference and displayed DT.
    if o.class == crate::interruption::CLASS {
        let text = if key == crate::xref::KEY {
            crate::interruption::cross_reference(ctx.doc, o, &ctx.pages, &ctx.interruption_xref)
        } else {
            crate::device_tag::shown(ctx.doc, o, &ctx.completion)
        };
        return (!text.is_empty()).then_some(Value::Text(text));
    }
    if key == crate::connection_data::CROSS_SECTION_WITH_UNIT_KEY {
        let text = crate::connection_data::cross_section_text(o);
        return (!text.is_empty()).then_some(Value::Text(text));
    }
    let text = match key {
        crate::block_format::VALUE_KEY => crate::block_format::value(ctx, o, slot)?,
        DT_FULL_KEY => match ctx.dt_against.borrow().as_ref() {
            Some(against) => crate::device_tag::displayed(
                &crate::device_tag::blocks_of(o),
                against,
                &ctx.completion.syntax,
                &crate::device_tag::DtSettings::default(),
            ),
            None => crate::function::Function(o).device_tag(&ctx.completion.syntax),
        },
        PAGE_NAME_FULL_KEY if ctx.pad_page_names > 0 => format!(
            "{}/{}",
            PageRef(o).structure_prefix(&ctx.pages),
            crate::page::padded(PageRef(o).name(), ctx.pad_page_names)
        ),
        PAGE_NAME_FULL_KEY => PageRef(o).full_name(&ctx.pages),
        // The displayed DT (DEV-033: a function adopting its DT shows none).
        _ if crate::adoption::adopts(ctx.doc, o, &ctx.completion.inheritance) => String::new(),
        _ => crate::device_tag::shown(ctx.doc, o, &ctx.completion),
    };
    (!text.is_empty()).then_some(Value::Text(text))
}

/// The slots of property `key` of `o` that have a value, stored or derived, ascending.
pub fn slots(ctx: &Context<'_>, o: &Object, key: &str) -> Vec<u16> {
    if key == crate::block_format::VALUE_KEY && is_builtin_derived(&o.class, key) {
        return crate::block_format::slots(ctx, o)
            .into_iter()
            .filter(|s| value(ctx, o, key, *s).is_some())
            .collect();
    }
    if o.class == crate::function::CLASS
        && matches!(
            key,
            crate::part_reference::FUNCTION_NUMBER_KEY
                | crate::part_reference::FUNCTION_VARIANT_KEY
                | crate::part_reference::FUNCTION_IMAGE_KEY
        )
    {
        let rows = crate::part_reference::references(ctx.doc, o.id).len();
        return (1..=rows as u16)
            .filter(|s| value(ctx, o, key, *s).is_some())
            .collect();
    }
    // DEV-049: the first part's 20 document links.
    if o.class == crate::function::CLASS && key == crate::part_reference::FUNCTION_DOCUMENT_KEY {
        return (1..=20u16)
            .filter(|s| value(ctx, o, key, *s).is_some())
            .collect();
    }
    if is_builtin_derived(&o.class, key) || ctx.user_blocks.contains(key) {
        return if value(ctx, o, key, 0).is_some() {
            vec![0]
        } else {
            Vec::new()
        };
    }
    if crate::computed::is_computed(&o.class, key) {
        return crate::computed::slots(ctx, o, key);
    }
    let mut out: Vec<u16> = o
        .props
        .iter()
        .filter(|(k, _, _)| *k == key)
        .map(|(_, s, _)| s)
        .collect();
    out.sort_unstable();
    out
}
