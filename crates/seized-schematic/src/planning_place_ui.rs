//! Placing pre-planning in the detailed planning (T7.27, T14.22, ADR-0113, ADR-0278; spec
//! PRE-020, PRE-021, PRE-024…028, PRE-038): planning objects, their templates and PLC
//! addresses on the cursor, their macros on the open page or on new pages, segments assigned
//! to what is clicked, and the update of what was placed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::PageType;
use seized_core::command::Change;
use seized_core::function::Representation;
use seized_core::identifier::Block;
use seized_core::macros::{Kind, Variant};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::planning as pl;
use seized_core::planning_place::{self as place, Item};
use seized_core::planning_update as pu;
use seized_core::segments as sg;
use seized_core::value::Value;
use seized_store::macro_file;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// What generated pages keep free of macros right of and below the drawing, mm: with the
/// standard A3 frame, its drawing border and title block.
const FREE_RIGHT: f64 = 40.0;
const FREE_BELOW: f64 = 37.0;

/// The macro of a planning object with the variants to choose from (PRE-020, PRE-025).
#[derive(Debug, Clone, PartialEq)]
pub struct MacroRow {
    pub segment: ObjectId,
    pub designation: String,
    pub file: PathBuf,
    pub variants: Vec<Variant>,
    pub chosen: BTreeSet<char>,
}

/// Where chosen macros go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum To {
    Cursor,
    /// New pages, beginning on this one while it has room.
    Pages(Option<ObjectId>),
}

/// The representation type and variant selection (PRE-020, PRE-025).
#[derive(Debug, Clone, PartialEq)]
pub struct MacroPlacement {
    pub rows: Vec<MacroRow>,
    pub to: To,
    pub error: Option<String>,
}

/// The Update detailed planning dialog (PRE-024).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DetailedUpdate {
    pub segments: Vec<ObjectId>,
    pub options: pu::Options,
    /// Replacing the parts of the detailed planning is confirmed first (PRE-027).
    pub confirm: bool,
    pub error: Option<String>,
}

fn representation(v: &Variant) -> Representation {
    v.representation
        .and_then(|c| Representation::ALL.into_iter().find(|r| r.code() == c))
        .unwrap_or(Representation::MultiLine)
}

/// The type of the pages macros of representation type `r` are drawn on.
fn page_type(r: Representation) -> PageType {
    match r {
        Representation::SingleLine => PageType::SchematicSingleLine,
        Representation::Overview => PageType::Overview,
        Representation::PAndI => PageType::ProcessInstrumentation,
        Representation::PrePlanning => PageType::PrePlanning,
        Representation::FluidPower => PageType::FluidSchematic,
        Representation::Topology => PageType::Topology,
        _ => PageType::SchematicMultiLine,
    }
}

/// How far macros may reach on `page`, to the right or down (PRE-025).
fn room(doc: &Document, page: ObjectId, below: bool) -> f64 {
    let Some(p) = doc.get(page) else { return 0.0 };
    let (width, height) = seized_core::plot_frame::of(doc, p).size_mm;
    if below {
        height - FREE_BELOW
    } else {
        width - FREE_RIGHT
    }
}

/// Where the drawing on `page` ends, to the right or down.
fn drawn_to(doc: &Document, page: ObjectId, below: bool) -> Option<f64> {
    doc.children(page)
        .filter_map(seized_core::graphics::shape_of)
        .map(|s| s.bounds())
        .map(|b| if below { b.max.y } else { b.max.x })
        .max_by(f64::total_cmp)
}

impl AppState {
    fn adoption(&self) -> place::Adoption {
        place::Adoption {
            only_structure: self.settings.bool(pl::ONLY_STRUCTURE_SETTING),
            protect: self.settings.bool(pl::DEVICE_PROTECTION_SETTING),
            overwrites: self.overwrites(),
        }
    }

    fn overwrites(&self) -> pu::Overwrites {
        use seized_core::function as f;
        pu::Overwrites {
            empty: self.settings.bool(f::EMPTY_OVERWRITES_SETTING),
            filled: self.settings.bool(f::FILLED_OVERWRITES_SETTING),
        }
    }

    /// Runs `f` so that all its steps are one step `label`; an error takes them back.
    pub(crate) fn one_step<T>(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let mark = self.session().ok_or("no project is open")?.history.mark();
        let result = f(self);
        let label = self.i18n.tr(label).to_string();
        let session = &mut self.project.as_mut().ok_or("no project is open")?.session;
        match result {
            Ok(_) => session.history.squash_since(mark, &label),
            Err(_) => {
                session.roll_back_since(mark).map_err(|e| e.to_string())?;
            }
        }
        result
    }

    /// Place (PRE-020): `items` become linked functions, placed on `page` one per click in
    /// representation type `shown`, or the page's.
    pub fn place_planning_items(
        &mut self,
        page: ObjectId,
        items: &[Item],
        shown: Option<Representation>,
    ) -> Result<usize, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let target = place::Target {
            page: Some(page),
            representation: shown,
        };
        let (ids, mut changes) =
            place::functions(&p.session.doc, p.root, items, target, &self.completion())?;
        // PRE-038: device protection for functions placed for planning objects.
        if self.settings.bool(pl::DEVICE_PROTECTION_SETTING) {
            changes.extend(pl::protect_linked(&changes));
        }
        self.segment_system_step("Place planning object", changes)?;
        let n = ids.len();
        self.placed_as = shown.map(|r| (ids.clone(), r));
        self.drop_functions(page, ids);
        Ok(n)
    }

    /// The macro files planning object `o` can be placed with, with the variant asked for
    /// (PRE-015): its own macro, else its part's.
    pub(crate) fn planning_macro(
        &self,
        doc: &Document,
        o: &Object,
    ) -> Option<(PathBuf, Option<char>)> {
        let letter = o.text(pl::VARIANT_KEY).trim().chars().next();
        let own = o.text(pl::MACRO_KEY);
        if !own.trim().is_empty() {
            return Some((self.macro_path(own)?, letter));
        }
        let (name, variant) = self.segment_part_macro(doc, o)?;
        Some((self.macro_path(&name)?, letter.or(variant.chars().next())))
    }

    fn macro_row(&self, id: ObjectId) -> Result<MacroRow, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("No such segment")?;
        let designation = o.text(sg::DESIGNATION_KEY).to_string();
        let (file, letter) = self
            .planning_macro(doc, o)
            .ok_or_else(|| format!("{designation} has no macro"))?;
        let mut variants = macro_file::variants(&file)?;
        if let Some(l) = letter
            && variants.iter().any(|v| v.letter == l)
        {
            variants.retain(|v| v.letter == l);
        }
        let first = variants
            .first()
            .ok_or_else(|| format!("{} holds no variant", file.display()))?
            .letter;
        Ok(MacroRow {
            segment: id,
            designation,
            file,
            variants,
            chosen: [first].into(),
        })
    }

    /// Place macro (PRE-020): the macro of planning object `id` on the cursor, the
    /// representation type and variant asked for where there is a choice.
    pub fn place_segment_macro(&mut self, id: ObjectId) -> Result<(), String> {
        let page = self.selected_page.ok_or("Open the page to place on")?;
        let mut row = self.macro_row(id)?;
        // The variant fitting the page is proposed.
        if Kind::of_path(&row.file) != Some(Kind::Page) {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let of_page = doc
                .get(page)
                .map(|p| seized_core::page::PageRef(p).page_type());
            let fits = row
                .variants
                .iter()
                .find(|v| Some(page_type(representation(v))) == of_page);
            if let Some(v) = fits {
                row.chosen = [v.letter].into();
            }
        }
        self.place_macros(vec![row], To::Cursor)
    }

    /// PRE-029: the macro for pre-planning and P&I diagrams of segment `id` on the cursor,
    /// when it has one with a variant of `page`'s type; whether it has.
    pub(crate) fn start_graphical_macro(
        &mut self,
        page: ObjectId,
        id: ObjectId,
    ) -> Result<bool, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let name = doc
            .get(id)
            .map_or("", |o| o.text(sg::GRAPHICAL_MACRO_KEY))
            .trim()
            .to_string();
        if name.is_empty() {
            return Ok(false);
        }
        let of_page = doc
            .get(page)
            .map(|p| seized_core::page::PageRef(p).page_type());
        let file = self
            .macro_path(&name)
            .ok_or_else(|| format!("{} {name}", self.i18n.tr("There is no macro")))?;
        let Some(letter) = macro_file::variants(&file)?
            .iter()
            .find(|v| Some(page_type(representation(v))) == of_page)
            .map(|v| v.letter)
        else {
            return Ok(false);
        };
        self.insert_macro(&file, letter)?;
        if let Some(i) = self.inserting.as_mut() {
            i.structure = Some(id);
        }
        Ok(true)
    }

    /// Generate new page from macro (PRE-025): the macros of planning objects `ids` on new
    /// pages, or beginning on page `on`; asks where a macro has several variants.
    pub fn generate_from_macros(
        &mut self,
        ids: &[ObjectId],
        on: Option<ObjectId>,
    ) -> Result<(), String> {
        let rows = ids
            .iter()
            .map(|id| self.macro_row(*id))
            .collect::<Result<Vec<_>, _>>()?;
        if rows.is_empty() {
            return Err("Select planning objects with macros".into());
        }
        self.place_macros(rows, To::Pages(on))
    }

    fn place_macros(&mut self, rows: Vec<MacroRow>, to: To) -> Result<(), String> {
        let d = MacroPlacement {
            rows,
            to,
            error: None,
        };
        if d.rows.iter().any(|r| r.variants.len() > 1) {
            self.dialog = Some(Dialog::MacroPlacement(Box::new(d)));
            return Ok(());
        }
        self.apply_macro_placement(&d)
    }

    pub fn apply_macro_placement(&mut self, d: &MacroPlacement) -> Result<(), String> {
        match d.to {
            To::Pages(on) => self.macro_pages(&d.rows, on).map(|_| ()),
            To::Cursor => {
                let row = d
                    .rows
                    .first()
                    .ok_or("Select planning objects with macros")?;
                if Kind::of_path(&row.file) == Some(Kind::Page) {
                    return self.macro_pages(&d.rows, None).map(|_| ());
                }
                let letter = *row.chosen.first().ok_or("Select a variant")?;
                self.insert_macro(&row.file, letter)?;
                if let Some(i) = self.inserting.as_mut() {
                    i.segment = Some(row.segment);
                }
                Ok(())
            }
        }
    }

    /// The macro objects `placed` for planning object `seg` take over its data (PRE-025),
    /// and the placeholder objects among them its values (PRE-015): those are returned.
    pub(crate) fn adopt_segment_macro(
        &mut self,
        seg: ObjectId,
        placed: &[ObjectId],
    ) -> Result<Vec<ObjectId>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = place::adopt(doc, seg, placed, self.adoption(), &self.completion())?;
        self.segment_system_step("Insert macro", changes)?;
        self.fill_segment_macro(seg, placed)
    }

    /// The placeholder objects among `placed` take the values planned at segment `seg`
    /// (PRE-015, PRE-024): those that did are returned.
    fn fill_segment_macro(
        &mut self,
        seg: ObjectId,
        placed: &[ObjectId],
    ) -> Result<Vec<ObjectId>, String> {
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(seg).ok_or("No such segment")?;
        let ctx = self.derived().ok_or("no project is open")?;
        let changes = seized_core::planning_macro::fill(&ctx, &s.doc, o, placed, &s.registry)?;
        drop(ctx);
        let filled = changes
            .iter()
            .filter(|c| matches!(c, Change::SetProp { key, .. } if key == seized_core::placeholder::LAST_SET_KEY))
            .map(Change::target)
            .collect();
        self.segment_system_step("Insert macro", changes)?;
        Ok(filled)
    }

    /// The pages made from the macros of `rows` (PRE-025), named from the planning objects'
    /// structure identifiers: one per macro and representation type, or with the setting
    /// several on one page, side by side or in a column, until a page is full. The pages are
    /// entered in the objects' page lists and, with the setting, protected (PRE-038). `on`
    /// is the page to begin with, if there is room.
    pub fn macro_pages(
        &mut self,
        rows: &[MacroRow],
        on: Option<ObjectId>,
    ) -> Result<Vec<ObjectId>, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        self.one_step("Generate new page from macro", |s| {
            s.macro_pages_in(rows, on)
        })
    }

    fn macro_pages_in(
        &mut self,
        rows: &[MacroRow],
        on: Option<ObjectId>,
    ) -> Result<Vec<ObjectId>, String> {
        let several = self.settings.bool(pl::SEVERAL_MACROS_SETTING);
        let below = several && self.settings.bool(pl::BELOW_SETTING);
        let margin = self.settings.dec(pl::MARGIN_SETTING);
        let spacing = self.settings.dec(pl::SPACING_SETTING);
        let mut made: Vec<ObjectId> = Vec::new();
        // The page being filled for each type, and up to where it is.
        let mut open: Vec<(PageType, ObjectId, f64)> = Vec::new();
        if let Some(page) = on {
            let doc = &self.session().ok_or("no project is open")?.doc;
            if let Some(p) = doc.get(page) {
                let from = drawn_to(doc, page, below).map_or(margin, |x| x + spacing);
                let t = seized_core::page::PageRef(p).page_type();
                open.push((t, page, from));
            }
        }
        for row in rows {
            if Kind::of_path(&row.file) == Some(Kind::Page) {
                for letter in &row.chosen {
                    made.extend(self.insert_segment_pages(row.segment, &row.file, *letter)?);
                }
                continue;
            }
            for v in row
                .variants
                .iter()
                .filter(|v| row.chosen.contains(&v.letter))
            {
                let t = page_type(representation(v));
                let width = self.macro_extent(&row.file, v.letter, below)?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let started = open.iter().position(|(k, page, at)| {
                    *k == t
                            && (several || on == Some(*page))
                            // A macro wider than any page goes on one of its own.
                            && (*at <= margin || at + width <= room(doc, *page, below))
                });
                let (page, at) = match started {
                    Some(n) => (open[n].1, open[n].2),
                    None => {
                        let page = self.new_segment_page(row.segment, t)?;
                        made.push(page);
                        (page, margin)
                    }
                };
                open.retain(|(k, _, _)| *k != t);
                self.place_on_generated(row, v.letter, page, at, below)?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let end = drawn_to(doc, page, below).unwrap_or(at).max(at);
                open.push((t, page, end + spacing));
            }
        }
        // PRE-038: protected once all macros are on them, so a later macro still fits.
        if self.settings.bool(pl::PAGE_PROTECTION_SETTING) {
            self.protect_generated(&made, true)?;
        }
        Ok(made)
    }

    /// How much room variant `letter` of macro `file` takes, objects beside its macro box
    /// included, from its handle to the right or down.
    fn macro_extent(&self, file: &Path, letter: char, below: bool) -> Result<f64, String> {
        Ok(macro_file::load(file, letter)?
            .objects
            .iter()
            .filter_map(seized_core::graphics::shape_of)
            .map(|s| s.bounds())
            .map(|b| if below { b.max.y } else { b.max.x })
            .fold(0.0, f64::max))
    }

    fn place_on_generated(
        &mut self,
        row: &MacroRow,
        letter: char,
        page: ObjectId,
        at: f64,
        below: bool,
    ) -> Result<(), String> {
        let margin = self.settings.dec(pl::MARGIN_SETTING);
        let point = if below {
            seized_geom::Point::new(margin, at)
        } else {
            seized_geom::Point::new(at, 0.0)
        };
        let seg = row.segment;
        self.unattended(|s| {
            s.inserting = Some(s.load_insertion(&row.file, letter)?);
            if let Some(i) = s.inserting.as_mut() {
                i.segment = Some(seg);
            }
            s.place_clipboard(page, point)
        })?;
        self.enter_page(seg, page)
    }

    /// Page `page` entered in segment `seg`'s page list (PRE-025).
    fn enter_page(&mut self, seg: ObjectId, page: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(seg).ok_or("No such segment")?;
        let mut pages = pl::pages(doc, o);
        if pages.contains(&page) {
            return Ok(());
        }
        pages.push(page);
        let changes = vec![pl::set_pages(seg, &pages)];
        self.segment_system_step("Generate new page from macro", changes)
    }

    fn protect_generated(&mut self, pages: &[ObjectId], on: bool) -> Result<(), String> {
        use seized_core::protection as pr;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = pages
            .iter()
            .filter_map(|p| doc.get(*p))
            .map(|p| pr::set_source(p, pr::Source::PrePlanning, on))
            .collect();
        self.segment_system_step("Generate new page from macro", changes)
    }

    /// The page structure of planning object `seg`'s pages (PRE-025).
    fn segment_page_structure(&self, seg: ObjectId) -> Result<Vec<(Block, String)>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(seg).ok_or("No such segment")?;
        let only = self.settings.bool(pl::ONLY_STRUCTURE_SETTING);
        let own = place::page_structure(doc, o, only, &self.completion());
        let mut out = self.structure_of(None);
        for (b, v) in &mut out {
            *v = own
                .iter()
                .find(|(x, _)| x == b)
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
        }
        Ok(out)
    }

    /// The first free page number in `structure`, from 1.
    fn free_page_name(&self, structure: &[(Block, String)], used: &[String]) -> String {
        let taken: Vec<String> = self
            .session()
            .map(|s| {
                seized_core::page::pages(&s.doc, &self.page_structure)
                    .into_iter()
                    .filter(|p| structure.iter().all(|(b, v)| p.0.text(b.key()) == v))
                    .map(|p| p.name().to_string())
                    .collect()
            })
            .unwrap_or_default();
        (1u32..)
            .map(|n| n.to_string())
            .find(|n| !taken.contains(n) && !used.contains(n))
            .unwrap_or_default()
    }

    /// A new page of type `t` for planning object `seg`, marked as made by pre-planning.
    fn new_segment_page(&mut self, seg: ObjectId, t: PageType) -> Result<ObjectId, String> {
        let structure = self.segment_page_structure(seg)?;
        let name = self.free_page_name(&structure, &[]);
        let page = self.create_page_in(&name, t, "", &structure)?;
        self.mark_generated(&[page])?;
        Ok(page)
    }

    fn mark_generated(&mut self, pages: &[ObjectId]) -> Result<(), String> {
        let changes = pages
            .iter()
            .map(|p| Change::set(*p, place::GENERATED_PAGE_KEY, Value::Bool(true)))
            .collect();
        self.segment_system_step("Generate new page from macro", changes)
    }

    /// The pages of page macro `file` inserted for planning object `seg` (PRE-025, PRE-038):
    /// in the object's structure, named from 1 or as in the macro; a name taken is numbered
    /// on.
    fn insert_segment_pages(
        &mut self,
        seg: ObjectId,
        file: &Path,
        letter: char,
    ) -> Result<Vec<ObjectId>, String> {
        let structure = self.segment_page_structure(seg)?;
        let keep = self.settings.bool(pl::KEEP_PAGE_NAMES_SETTING);
        let mut d = self.page_macro_paste(file, Some(letter))?;
        let mut used: Vec<String> = Vec::new();
        for r in &mut d.rows {
            for (b, v) in &mut r.structure {
                if let Some((_, own)) = structure.iter().find(|(x, own)| x == b && !own.is_empty())
                {
                    v.clone_from(own);
                }
            }
            let name = r.source_name.clone();
            let free = |s: &Self| {
                !used.contains(&name)
                    && s.session().is_some_and(|x| {
                        !seized_core::page::pages(&x.doc, &s.page_structure)
                            .iter()
                            .any(|p| {
                                p.name() == name
                                    && r.structure.iter().all(|(b, v)| p.0.text(b.key()) == v)
                            })
                    })
            };
            r.name = if keep && free(self) {
                name
            } else {
                self.free_page_name(&r.structure, &used)
            };
            used.push(r.name.clone());
        }
        let before = self.page_ids();
        self.unattended(|s| s.paste_pages(&d))?;
        let mut pages: Vec<ObjectId> = self
            .page_ids()
            .into_iter()
            .filter(|p| !before.contains(p))
            .collect();
        let doc = &self.session().ok_or("no project is open")?.doc;
        pages.sort_by_key(|p| doc.get(*p).map(|p| p.text("page_name").to_string()));
        let placed: Vec<ObjectId> = pages
            .iter()
            .flat_map(|p| doc.children(*p))
            .map(|o| o.id)
            .collect();
        let marks = pages
            .iter()
            .map(|p| Change::set(*p, place::MACRO_OF_KEY, Value::Text(seg.to_string())))
            .collect();
        self.segment_system_step("Generate new page from macro", marks)?;
        self.mark_generated(&pages)?;
        self.adopt_segment_macro(seg, &placed)?;
        for p in &pages {
            self.enter_page(seg, *p)?;
        }
        Ok(pages)
    }

    /// Assign (PRE-021): `items` hang on the cursor, one for each component clicked, or in a
    /// 3D view for each placement.
    pub fn start_assigning(&mut self, items: Vec<Item>) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        if items.is_empty() {
            return Err("Select a segment".into());
        }
        if self.selected_page.is_none() && self.mouse_space().is_none() {
            return Err("Open the page or layout space of the component".into());
        }
        self.assigning = items;
        if self.selected_page.is_some() {
            self.start_tool(crate::tools::Tool::AssignSegment);
        }
        if self.mouse_space().is_some() {
            self.start_tool3d(crate::tools3d_ui::Command::AssignSegment)?;
        }
        Ok(())
    }

    /// The object clicked takes the next of the segments being assigned; the command ends
    /// with the last, on pages and in the 3D view.
    pub(crate) fn assign_next_segment(&mut self, target: ObjectId) -> Result<(), String> {
        let item = *self.assigning.first().ok_or("Select a segment")?;
        self.assign_segment(item, target)?;
        self.assigning.remove(0);
        if self.assigning.is_empty() {
            self.tools.cancel();
            self.cancel_tool3d();
        } else if self.mouse_space().is_some() {
            self.start_tool3d(crate::tools3d_ui::Command::AssignSegment)?;
        }
        Ok(())
    }

    /// What hangs on the cursor while a segment is assigned: its designation.
    pub(crate) fn assigning_text(&self) -> Option<String> {
        let item = self.assigning.first()?;
        let doc = &self.session()?.doc;
        Some(sg::full_designation(doc, doc.get(item.segment)?))
    }

    /// The object under `p` on `page` a segment can be assigned to.
    pub(crate) fn segment_target(
        &mut self,
        page: ObjectId,
        p: seized_geom::Point,
        tol: f64,
    ) -> Option<ObjectId> {
        let id = self.page_content(page)?.hit(p, tol)?.id;
        let doc = &self.session()?.doc;
        place::assignable(doc.get(id)?).then_some(id)
    }

    /// Links `target` to `item` as one step (PRE-021).
    pub fn assign_segment(&mut self, item: Item, target: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = place::assign(doc, item, target)?;
        // PRE-038: device protection for functions planning objects are assigned to.
        let function = doc.get(target).is_some_and(|o| {
            o.class == seized_core::function::CLASS && !seized_core::placement3d::is_item(o)
        });
        if function && self.settings.bool(pl::DEVICE_PROTECTION_SETTING) {
            changes.extend(pl::protect_linked(&changes));
        }
        let of = doc.get(item.segment).ok_or("No such segment")?;
        // PRE-028: assigning numbers the function as placing does.
        if function {
            changes.extend(self.assigned_tag(doc, of, target));
        }
        self.segment_system_step("Assign", changes)
    }

    /// The DT function `target` takes when segment `of` is assigned to it (PRE-028): only a
    /// product aspect or identifier planned at the object changes it.
    fn assigned_tag(&self, doc: &Document, of: &Object, target: ObjectId) -> Vec<Change> {
        let planned = of.text(sg::component_key(Block::Device)).trim();
        let Some(f) = doc.get(target).filter(|_| !planned.is_empty()) else {
            return Vec::new();
        };
        if seized_core::plc::is_point(f) {
            return Vec::new();
        }
        let page = f
            .parent
            .and_then(|p| doc.get(p))
            .filter(|p| p.class == seized_core::props::class::PAGE);
        let key = seized_core::function::Function(f).definition_key();
        place::device_tag(doc, of, page, key, "", &self.completion())
            .into_iter()
            .filter(|(b, v)| !v.is_empty() && f.text(b.key()) != v)
            .map(|(b, v)| Change::set(target, b.key(), Value::Text(v)))
            .collect()
    }

    /// Split (PRE-021): the links of the selected components removed.
    pub fn split_selection(&mut self) -> Result<(), String> {
        let mut ids: Vec<ObjectId> = self.element_selection.ids.iter().copied().collect();
        if ids.is_empty() {
            ids = self.selected_items_3d();
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let linked = |id: &ObjectId| {
            doc.get(*id)
                .is_some_and(|o| pl::linked_segment(o).is_some())
        };
        if !ids.iter().any(linked) {
            return Err("Select linked components".into());
        }
        self.disconnect_detailed(&ids)
    }

    /// The segment the one selected component is linked to (PRE-021).
    pub fn selected_linked_segment(&self) -> Option<ObjectId> {
        let id = match self.element_selection.ids.iter().collect::<Vec<_>>()[..] {
            [id] => *id,
            _ => return None,
        };
        let doc = &self.session()?.doc;
        pl::linked_segment(doc.get(id)?).filter(|s| doc.get(*s).is_some())
    }

    /// Update detailed planning (PRE-024) of segments `ids` and their descendants, as one
    /// step. Pages protected by pre-planning are opened for it. Returns whether anything
    /// changed.
    pub fn update_detailed_planning(
        &mut self,
        ids: &[ObjectId],
        o: &pu::Options,
    ) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let segments = pu::with_descendants(doc, ids);
        let protected: Vec<ObjectId> = doc
            .of_class(seized_core::props::class::PAGE)
            .filter(|p| {
                seized_core::protection::sources(p)
                    .contains(&seized_core::protection::Source::PrePlanning)
            })
            .map(|p| p.id)
            .collect();
        let mut n = 0;
        let o = pu::Options {
            overwrites: self.overwrites(),
            ..*o
        };
        self.one_step("Update detailed planning", |s| {
            s.protect_generated(&protected, false)?;
            if o.place_macros {
                for seg in &segments {
                    n += s.place_macros_again(*seg)?;
                }
            }
            let doc = &s.session().ok_or("no project is open")?.doc;
            let changes = pu::update(doc, &segments, &o, &s.completion())?;
            n += changes.len();
            s.segment_system_step("Update detailed planning", changes)?;
            if o.placeholders {
                for seg in &segments {
                    n += s.update_values(*seg)?;
                }
            }
            let doc = &s.session().ok_or("no project is open")?.doc;
            let still: Vec<ObjectId> = protected
                .into_iter()
                .filter(|p| doc.get(*p).is_some())
                .collect();
            s.protect_generated(&still, true)
        })?;
        Ok(n)
    }

    /// PRE-024 "Update value sets of placeholder objects": the placeholder objects of the
    /// macros placed for `seg` take its values.
    fn update_values(&mut self, seg: ObjectId) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let placed: Vec<ObjectId> = doc
            .of_class(seized_core::placeholder::CLASS)
            .filter(|o| place::macro_of(o) == Some(seg))
            .map(|o| o.id)
            .collect();
        Ok(self.fill_segment_macro(seg, &placed)?.len())
    }

    /// PRE-024 "Place macros again": every macro placed for `seg` is replaced by its present
    /// one, where it was; the variant of the same representation type is taken.
    fn place_macros_again(&mut self, seg: ObjectId) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let placed = place::placed_macros(doc, seg);
        let pages: Vec<ObjectId> = doc
            .of_class(seized_core::props::class::PAGE)
            .filter(|p| place::macro_of(p) == Some(seg))
            .map(|p| p.id)
            .collect();
        if placed.is_empty() && pages.is_empty() {
            return Ok(0);
        }
        let row = self.macro_row(seg)?;
        let page_macro = Kind::of_path(&row.file) == Some(Kind::Page);
        // The functions of what goes may be device-protected (PRE-038): that ends here.
        let unprotect = |doc: &Document, ids: &[ObjectId]| -> Vec<Change> {
            ids.iter()
                .filter(|id| doc.get(**id).is_some_and(seized_core::protection::device))
                .map(|id| seized_core::protection::set_device(*id, false))
                .collect()
        };
        let mut n = 0;
        if !pages.is_empty() {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let mut changes = Vec::new();
            for p in &pages {
                changes.extend(unprotect(doc, &doc.subtree(*p)));
                changes.extend(seized_core::command::remove_subtree(doc, *p));
            }
            self.segment_system_step("Update detailed planning", changes)?;
            if page_macro {
                for letter in &row.chosen {
                    self.insert_segment_pages(seg, &row.file, *letter)?;
                }
            } else {
                self.macro_pages_in(std::slice::from_ref(&row), None)?;
            }
            n += 1;
        }
        if page_macro && !placed.is_empty() {
            return Err(format!(
                "{} now has a page macro: delete its window macros and generate its pages",
                row.designation
            ));
        }
        for element in placed {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let Some(was) = doc
                .get(element)
                .and_then(|o| seized_core::macros::placed_of(doc, o))
            else {
                continue;
            };
            let old = macro_file::variants(Path::new(&was.file))
                .ok()
                .and_then(|v| v.into_iter().find(|v| v.letter == was.letter))
                .map(|v| representation(&v));
            let letter = row
                .variants
                .iter()
                .find(|v| v.letter == was.letter && Some(representation(v)) == old)
                .or_else(|| row.variants.iter().find(|v| Some(representation(v)) == old))
                .or(row.variants.first())
                .map(|v| v.letter)
                .ok_or("The macro holds no variant")?;
            let changes = unprotect(doc, &was.objects);
            self.segment_system_step("Update detailed planning", changes)?;
            let options = seized_core::macros::UpdateOptions {
                graphical: true,
                keep_dt_only: true,
                reassign_sets: true,
            };
            // The update is one step: it does not stop to ask where segments go.
            self.sorting = Some(crate::element_edit::Sorting::Proposed);
            let done = self.exchange_placed_macro(element, &row.file, letter, options);
            self.sorting = None;
            done?;
            let doc = &self.session().ok_or("no project is open")?.doc;
            let now: Vec<ObjectId> = doc
                .iter()
                .filter(|o| o.text(seized_core::macros::INSTANCE_KEY) == was.instance)
                .map(|o| o.id)
                .collect();
            self.adopt_segment_macro(seg, &now)?;
            n += 1;
        }
        Ok(n)
    }
}

/// The representation type and variant selection; true when it closes.
pub fn macro_placement_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut MacroPlacement,
) -> bool {
    let one = d.to == To::Cursor;
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            egui::Grid::new("macro_placement")
                .num_columns(4)
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "Planning object",
                        "Representation type",
                        "Variant",
                        "Description",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for row in &mut d.rows {
                        for (n, v) in row.variants.iter().enumerate() {
                            ui.label(if n == 0 { row.designation.as_str() } else { "" });
                            let mut on = row.chosen.contains(&v.letter);
                            let name = i.tr(representation(v).label());
                            let clicked = if one {
                                ui.radio(on, name).clicked()
                            } else {
                                ui.checkbox(&mut on, name).clicked()
                            };
                            if clicked && one {
                                row.chosen = [v.letter].into();
                            } else if clicked && on {
                                row.chosen.insert(v.letter);
                            } else if clicked {
                                row.chosen.remove(&v.letter);
                            }
                            ui.label(v.letter.to_string());
                            ui.label(&v.description);
                            ui.end_row();
                        }
                    }
                });
        });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_macro_placement(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The Update detailed planning dialog; true when it closes.
pub fn update_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DetailedUpdate,
) -> bool {
    let ok = if d.confirm {
        ui.label(i.tr(
            "The parts of the linked main functions are replaced by those of their segments. Part placements in layout spaces stay as they are.",
        ));
        match crate::app::ok_cancel(ui, i, "OK") {
            Some(false) => {
                d.confirm = false;
                return false;
            }
            answer => answer,
        }
    } else {
        let o = &mut d.options;
        for (on, text) in [
            (&mut o.place_macros, "Place macros again"),
            (
                &mut o.device_tags,
                "Update device tags and symbolic addresses",
            ),
            (
                &mut o.placeholders,
                "Update value sets of placeholder objects",
            ),
            (&mut o.piping, "Update piping data"),
            (&mut o.parts, "Synchronize parts"),
        ] {
            ui.checkbox(on, i.tr(text));
        }
        if let Some(e) = &d.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        crate::app::ok_cancel(ui, i, "OK")
    };
    match ok {
        Some(true) if d.options.parts && !d.confirm => {
            d.confirm = true;
            false
        }
        Some(true) => {
            d.confirm = false;
            match state.update_detailed_planning(&d.segments, &d.options) {
                Ok(n) => {
                    state.status = format!("{} {n}", i.tr("Changes:"));
                    true
                }
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}
