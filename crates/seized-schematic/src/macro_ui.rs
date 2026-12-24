//! Window and symbol macros in the editor (T6.1, ADR-0086; spec MAC-001, MAC-013): saving
//! the selected elements as a variant of a macro file, and inserting a macro's variant on
//! the cursor through the Place tool, as pasting does.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionContext, ActionError, Param};
use seized_core::adoption::Snapshot;
use seized_core::graphics;
use seized_core::macros::{Kind, Variant};
use seized_core::object::{Object, ObjectId};
use seized_geom::{Point, Rect, Shape, Transform};
use seized_store::macro_file::{self, NewVariant, SaveError};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The parameters of `insert.macro` (AUTO-051).
pub(crate) const INSERT_MACRO: &[Param] = &[
    Param::optional(
        "filename",
        "The macro file, one of the macros folder without a path; asked for without",
        "",
    ),
    Param::optional("variant", "The variant, 0 for A", ""),
    Param::optional(
        "RepresentationType",
        "Without variant: the variant of this type, Multi-line, Single-line, …",
        "",
    ),
];

/// The user setting naming the macros folder.
pub const DIR_SETTING: &str = "user.macros_dir";

/// What the Place tool inserts besides the clipboard: a drawing (PAGE-030), placed once and
/// not numbered, or a macro's variant (ADR-0086), placed until cancelled and numbered as
/// copies are.
#[derive(Debug, Clone)]
pub struct Insertion {
    pub objects: Vec<Object>,
    /// The DTs the components showed where they came from (ADR-0022).
    pub dts: Snapshot,
    pub kind: InsertKind,
    /// Where the objects' handle lies: a macro's objects move to each insertion, so the
    /// next follows the cursor from there and X/Y align it with the last.
    pub handle: Point,
    /// A macro "to page scale" (MAC-013): the scale of the page it came from; inserted on a
    /// page of another scale, it is scaled about its handle to keep its apparent size.
    pub source_scale: Option<f64>,
    /// A part's macro (PART-014, MAC-012): the part (number, variant) its main function
    /// gets on each insertion.
    pub part: Option<(String, String)>,
    /// The variant's parts data assignment (MAC-014), by the macro's objects: applied when
    /// a part is inserted through it.
    pub parts_data: seized_core::parts_data::Assignments,
    /// The project the macro was saved from (MAC-002: a box inserted referencing names it).
    pub source_project: String,
    /// Placing existing functions through the macro (FUN-028): the unplaced functions still
    /// to place; each insertion pairs what it can and the command ends when none is left.
    pub targets: Vec<ObjectId>,
    /// The functions placing began with, in their order (Space returns to it).
    pub selected: Vec<ObjectId>,
    /// The planning object the macro is placed for (PRE-025).
    pub segment: Option<ObjectId>,
    /// The segment the macro's topmost one stands for (PRE-029).
    pub structure: Option<ObjectId>,
}

/// A macro variant functions can be placed through (FUN-028).
#[derive(Debug, Clone, PartialEq)]
pub struct MacroCandidate {
    pub file: PathBuf,
    pub letter: char,
    /// How many of the functions to place it holds.
    pub covered: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InsertKind {
    Drawing,
    Macro {
        name: String,
        letter: char,
        file: PathBuf,
    },
}

impl Insertion {
    pub fn drawing(objects: Vec<Object>) -> Insertion {
        Insertion {
            objects,
            dts: Snapshot::default(),
            kind: InsertKind::Drawing,
            handle: Point::new(0.0, 0.0),
            source_scale: None,
            part: None,
            parts_data: Default::default(),
            source_project: String::new(),
            targets: Vec::new(),
            selected: Vec::new(),
            segment: None,
            structure: None,
        }
    }
}

/// Circling the cursor with Ctrl held (MAC-015): where Ctrl went down, and the angle turned
/// about it so far.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Circling {
    center: Option<Point>,
    last: Option<f64>,
    turned: f64,
}

/// How far from where Ctrl went down the cursor must be for its angle to count (mm).
const CIRCLE_RADIUS: f64 = 3.0;

impl Circling {
    /// The cursor at `p` with Ctrl held: true once it has gone a full turn about the point
    /// where Ctrl went down, either way; the count starts again then.
    pub fn step(&mut self, p: Point) -> bool {
        let Some(c) = self.center else {
            self.center = Some(p);
            return false;
        };
        let d = p - c;
        if d.x.hypot(d.y) < CIRCLE_RADIUS {
            return false;
        }
        let a = d.y.atan2(d.x);
        if let Some(last) = self.last {
            let mut delta = a - last;
            if delta > std::f64::consts::PI {
                delta -= std::f64::consts::TAU;
            } else if delta < -std::f64::consts::PI {
                delta += std::f64::consts::TAU;
            }
            self.turned += delta;
        }
        self.last = Some(a);
        if self.turned.abs() >= std::f64::consts::TAU {
            self.turned = 0.0;
            return true;
        }
        false
    }
}

/// The Save as dialog for macros (MAC-013).
#[derive(Debug, Clone, PartialEq)]
pub struct SaveMacroDialog {
    pub dir: String,
    pub name: String,
    pub kind: Kind,
    pub letter: char,
    /// The representation type, as a code of the function's representation type.
    pub representation: i64,
    pub description: String,
    pub to_page_scale: bool,
    /// The handle: the point that follows the cursor when the macro is inserted.
    pub handle: Point,
    /// The variant exists: saving again overwrites it after confirmation (MAC-001).
    pub confirm: bool,
    pub error: Option<String>,
    /// A page macro's pages (MAC-013): those selected in the page navigator, or with one
    /// selected, that many consecutive pages from it.
    pub pages: Vec<ObjectId>,
    pub page_count: u32,
    /// Extras > Assign parts data (MAC-014): the assignments, by the selected objects' ids,
    /// and the dialog while open.
    pub parts_data: seized_core::parts_data::Assignments,
    pub assigning: Option<crate::parts_data_ui::PartsDataDialog>,
    /// What a 3D macro is made of (P3D-044).
    pub space: Option<crate::macro3d_ui::Saved3d>,
}

impl SaveMacroDialog {
    /// The dialog for a macro of `kind` before anything is entered.
    pub fn new(kind: Kind) -> SaveMacroDialog {
        SaveMacroDialog {
            dir: String::new(),
            name: String::new(),
            kind,
            letter: 'A',
            representation: 0,
            description: String::new(),
            to_page_scale: false,
            handle: Point::new(0.0, 0.0),
            confirm: false,
            error: None,
            pages: Vec::new(),
            page_count: 1,
            parts_data: Default::default(),
            assigning: None,
            space: None,
        }
    }
}

/// The project setting naming the scheme of Update macros and Exchange macro variant
/// (MAC-010).
pub const MACRO_UPDATE_SCHEME_SETTING: &str = "project.macros.update_scheme";
/// The scheme group of Update macros and Exchange macro variant (MAC-010).
pub const MACRO_UPDATE_SCHEMES: &str = "macro_update";

/// The shipped scheme of Update macros and Exchange macro variant: assignment by function
/// definition, the logical data kept.
pub fn default_update_schemes() -> seized_core::scheme::SchemeSet {
    seized_core::scheme::SchemeSet::new(
        MACRO_UPDATE_SCHEMES,
        seized_core::macros::UpdateOptions::default().to_values(),
    )
}

/// Exchange macro variant (MAC-010): the placed macro's element and the variant it gets.
#[derive(Debug, Clone, PartialEq)]
pub struct ExchangeMacroDialog {
    pub element: ObjectId,
    pub variants: Vec<(char, String)>,
    pub letter: char,
    pub error: Option<String>,
}

/// Choosing the variant of a macro file to insert.
#[derive(Debug, Clone, PartialEq)]
pub struct InsertMacroDialog {
    pub path: PathBuf,
    pub variants: Vec<(char, String)>,
    pub letter: char,
}

impl AppState {
    /// The Save as dialog for the selected elements (MAC-013): the last used folder, name
    /// and kind; the handle at the selection's lower left; the representation type of the
    /// first selected function.
    pub fn ask_save_macro(&mut self) -> Result<(), String> {
        let page = self
            .element_selection
            .page
            .ok_or("no elements are selected")?;
        let elements = self.selected_elements(page);
        if elements.is_empty() {
            return Err("no elements are selected".into());
        }
        let handle = elements
            .iter()
            .filter_map(graphics::shape_of)
            .map(Shape::bounds)
            .reduce(Rect::union)
            .map_or(Point::new(0.0, 0.0), |r| r.min);
        let representation = elements
            .iter()
            .find(|o| o.class == seized_core::function::CLASS)
            .map(|o| seized_core::function::Function(o).representation())
            // PRE-029: segments drawn alone.
            .or_else(|| {
                use seized_core::function::Representation as R;
                elements
                    .iter()
                    .any(seized_core::segment_graphics::is)
                    .then(|| {
                        if self.is_pid_page(page) {
                            R::PAndI
                        } else {
                            R::PrePlanning
                        }
                    })
            })
            .map_or(0, |r| r.code());
        let last = self.last_macro.clone();
        self.dialog = Some(Dialog::SaveMacro(Box::new(SaveMacroDialog {
            dir: last
                .as_ref()
                .and_then(|p| p.parent())
                .unwrap_or(&self.macros_dir)
                .display()
                .to_string(),
            name: last
                .as_ref()
                .and_then(|p| p.file_stem())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            representation,
            to_page_scale: true,
            handle,
            ..SaveMacroDialog::new(
                last.as_deref()
                    .and_then(Kind::of_path)
                    .filter(|k| *k != Kind::Page)
                    .unwrap_or(Kind::Window),
            )
        })));
        Ok(())
    }

    /// Save as page macro (MAC-013): the pages selected in the page navigator, or the open
    /// page; with one page, the number of consecutive pages is asked.
    pub fn ask_save_page_macro(&mut self) -> Result<(), String> {
        let pages = self.selection();
        if pages.is_empty() {
            return Err("Select the pages to save".into());
        }
        let last = self
            .last_macro
            .clone()
            .filter(|p| Kind::of_path(p) == Some(Kind::Page));
        self.dialog = Some(Dialog::SaveMacro(Box::new(SaveMacroDialog {
            dir: last
                .as_ref()
                .and_then(|p| p.parent())
                .unwrap_or(&self.macros_dir)
                .display()
                .to_string(),
            name: last
                .as_ref()
                .and_then(|p| p.file_stem())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            pages,
            ..SaveMacroDialog::new(Kind::Page)
        })));
        Ok(())
    }

    /// The pages a page macro saves (MAC-013): the chosen ones in page order; with one and a
    /// number of pages, that many consecutive pages from it.
    fn page_macro_pages(&self, d: &SaveMacroDialog) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let order: Vec<ObjectId> = seized_core::page::pages(doc, &self.page_structure)
            .iter()
            .map(seized_core::page::PageRef::id)
            .collect();
        if let [one] = d.pages[..]
            && d.page_count > 1
        {
            let from = order.iter().position(|p| *p == one).unwrap_or(0);
            return order
                .into_iter()
                .skip(from)
                .take(d.page_count as usize)
                .collect();
        }
        order.into_iter().filter(|p| d.pages.contains(p)).collect()
    }

    /// Saves a page macro (MAC-013): the pages as page copies (ADR-0086), each naming the
    /// macro it now comes from.
    fn save_page_macro(&mut self, d: &SaveMacroDialog, overwrite: bool) -> Result<(), SaveError> {
        let name = d.name.trim();
        let ids = self.page_macro_pages(d);
        if ids.is_empty() {
            return Err(SaveError::Failed("Select the pages to save".into()));
        }
        let path = macro_file::path_of(Path::new(d.dir.trim()), name, Kind::Page);
        let mut variant = Variant::new('A');
        variant.description = d.description.trim().to_string();
        self.write_page_macro(&ids, &path, name, variant, overwrite)?;
        self.status = format!(
            "{} {} ({} {})",
            self.i18n.tr("Saved macro"),
            path.display(),
            ids.len(),
            self.i18n.tr("page(s)")
        );
        self.last_macro = Some(path);
        Ok(())
    }

    /// Writes pages `ids` as variant `variant` of page macro `name` into `path` (MAC-013);
    /// an existing variant is refused unless `overwrite`.
    pub(crate) fn write_page_macro(
        &mut self,
        ids: &[ObjectId],
        path: &Path,
        name: &str,
        mut variant: Variant,
        overwrite: bool,
    ) -> Result<(), SaveError> {
        let failed = SaveError::Failed;
        let source = self
            .project
            .as_ref()
            .map(|p| p.path.display().to_string())
            .unwrap_or_default();
        let elements = {
            let s = self
                .session()
                .ok_or_else(|| failed("no project is open".into()))?;
            let copies = seized_core::page_copy::copy_pages(
                &s.doc,
                ids,
                &self.page_structure,
                &self.completion(),
            );
            seized_core::macros::page_elements(&copies, name, &source)
        };
        let preview = self.preview_png(ids[0], None).ok();
        variant.source_project = source;
        variant.to_page_scale = false;
        macro_file::save(
            path,
            NewVariant {
                name,
                kind: Kind::Page,
                variant: &variant,
                elements,
                dts: &Snapshot::default(),
                page: None,
                preview: preview.as_deref(),
            },
            overwrite,
        )?;
        self.macro_file_changed(path);
        Ok(())
    }

    /// Insert page macros (MAC-015): each in turn through the structure adaptation dialog of
    /// page copying (PAGE-019), creating or overwriting pages.
    pub fn insert_page_macros(&mut self, paths: Vec<PathBuf>) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        self.page_macro_queue = paths;
        self.next_page_macro()
    }

    /// The structure adaptation dialog of the next page macro waiting, if any.
    pub(crate) fn next_page_macro(&mut self) -> Result<(), String> {
        if self.page_macro_queue.is_empty() {
            return Ok(());
        }
        let path = self.page_macro_queue.remove(0);
        let d = self.page_macro_paste(&path, None)?;
        self.dialog = Some(Dialog::PastePages(d));
        self.last_macro = Some(path);
        Ok(())
    }

    /// The paste of page macro `path` (MAC-015): the pages of its variant `letter` (the first
    /// without one), as the structure adaptation dialog of page copying (PAGE-019) proposes
    /// them.
    pub(crate) fn page_macro_paste(
        &self,
        path: &Path,
        letter: Option<char>,
    ) -> Result<crate::page_copy_ui::PasteDialog, String> {
        let loaded = macro_file::read(path).and_then(|doc| {
            let letter = letter
                .or_else(|| {
                    seized_core::macros::variants(&doc)
                        .first()
                        .map(|v| v.letter)
                })
                .ok_or_else(|| format!("{} holds no pages", path.display()))?;
            seized_core::macros::load_variant(&doc, letter)
                .ok_or_else(|| format!("{} holds no pages", path.display()))
        })?;
        let copies = seized_core::macros::page_copies(&loaded.objects);
        if copies.is_empty() {
            return Err(format!("{} holds no pages", path.display()));
        }
        let project = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        let clipboard = crate::page_copy_ui::PageClipboard {
            copies,
            structure: self.page_structure.clone(),
            project,
        };
        let mut d = self.paste_dialog_for(clipboard)?;
        d.from_macro = true;
        Ok(d)
    }

    /// Places variant `letter` of macro `file` on `page`, moved by `offset` (ADR-0086), as
    /// one click of the Place tool does; returns the objects placed. Callers run it
    /// [`unattended`](AppState::unattended).
    pub(crate) fn place_macro(
        &mut self,
        file: &Path,
        letter: char,
        page: ObjectId,
        offset: Point,
    ) -> Result<Vec<ObjectId>, String> {
        self.inserting = Some(self.load_insertion(file, letter)?);
        let placed = self.place_clipboard(page, offset);
        self.inserting = None;
        placed?;
        Ok(self.element_selection.ids.iter().copied().collect())
    }

    /// Runs `f` without asking (ADR-0099, ADR-0101): the dialogs insertions would open
    /// (value sets) are dropped, and the insertion-mode prompt numbers. The tool and the
    /// insertion end with it; the dialog open before stays.
    pub(crate) fn unattended<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let dialog = self.dialog.take();
        let mode = self.paste_mode;
        let sorting = self.sorting.replace(crate::element_edit::Sorting::Proposed);
        if self.completion().online.copy_mode == seized_core::numbering::CopyMode::Prompt {
            self.paste_mode = Some(seized_core::numbering::CopyMode::Number);
        }
        let result = f(self);
        self.inserting = None;
        self.tools.cancel();
        self.paste_mode = mode;
        self.sorting = sorting;
        self.dialog = dialog;
        result
    }

    /// Saves the selected elements as variant `d.letter` of macro `d.name` (MAC-001, MAC-013):
    /// what copying them would put on the clipboard (ADR-0086: unplaced functions left out,
    /// managed auxiliaries along), copied with fresh ids relative to the handle, with their
    /// DTs as displayed, the page's data and a preview of the elements. An existing variant
    /// is overwritten only with `overwrite`.
    pub fn save_macro(&mut self, d: &SaveMacroDialog, overwrite: bool) -> Result<(), SaveError> {
        let failed = SaveError::Failed;
        self.check_master_data_right().map_err(failed)?;
        let name = d.name.trim();
        if name.is_empty() {
            return Err(failed("Enter a file name".into()));
        }
        if d.kind == Kind::Page {
            return self.save_page_macro(d, overwrite);
        }
        if d.kind == Kind::Layout3d {
            return self.save_3d_macro(d, overwrite);
        }
        let page = self
            .element_selection
            .page
            .ok_or_else(|| failed("no elements are selected".into()))?;
        let elements = self.selected_elements(page);
        if elements.is_empty() {
            return Err(failed("no elements are selected".into()));
        }
        let mut variant = Variant::new(d.letter);
        variant.representation = Some(d.representation);
        variant.description = d.description.trim().to_string();
        variant.to_page_scale = d.to_page_scale;
        variant.parts_data = d.parts_data.clone();
        let path = macro_file::path_of(Path::new(d.dir.trim()), name, d.kind);
        self.write_macro(
            page, &elements, &path, name, d.kind, variant, d.handle, overwrite,
        )?;
        self.status = format!(
            "{} {} ({})",
            self.i18n.tr("Saved macro"),
            path.display(),
            d.letter
        );
        self.last_macro = Some(path);
        Ok(())
    }

    /// Writes `elements` of `page` (with what copying takes along) as variant `variant` of
    /// window or symbol macro `name` of `kind` into `path`, relative to `handle` (ADR-0086):
    /// the source project, its libraries and the page's data noted; a macro box among them
    /// stored referencing (MAC-003: inserted, a generated macro's box is referencing); the
    /// parts data assignment (by the elements' ids) following them. An existing variant is
    /// refused unless `overwrite`. The collection is read again (DEV-013).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn write_macro(
        &mut self,
        page: ObjectId,
        elements: &[Object],
        path: &Path,
        name: &str,
        kind: Kind,
        mut variant: Variant,
        handle: Point,
        overwrite: bool,
    ) -> Result<(), SaveError> {
        let failed = SaveError::Failed;
        let (objects, note) = self.copy_set(elements);
        // The copies, relative to the handle, onto a stand-in page: the variant becomes their
        // parent when stored.
        let t = Transform::translate(Point::new(-handle.x, -handle.y));
        let (_, changes, copied) = self
            .copies(&objects, &note, ObjectId::new(), |o| {
                Some((graphics::shape_of(o)?.transform(&t), Vec::new()))
            })
            .map_err(failed)?;
        let stored: Vec<Object> = changes
            .into_iter()
            .filter_map(|c| match c {
                seized_core::command::Change::Insert(mut o) => {
                    if seized_core::macro_box::is(&o) {
                        for c in seized_core::macro_box::set_usage(
                            o.id,
                            seized_core::macro_box::Usage::Referencing,
                        ) {
                            if let seized_core::command::Change::SetProp {
                                key,
                                slot,
                                value: Some(v),
                                ..
                            } = c
                            {
                                o.props.insert_raw(&key, slot, v);
                            }
                        }
                    }
                    Some(o)
                }
                _ => None,
            })
            .collect();
        // PRE-022, PRE-056: with the segments they show.
        let stored = match copied.structures.first() {
            Some(s) => seized_core::segment_carry::detached(stored, &s.objects),
            None => stored,
        };
        let only: std::collections::HashSet<ObjectId> = elements.iter().map(|o| o.id).collect();
        // A preview is a convenience: a macro is saved without one when rendering fails.
        let preview = self.preview_png(page, Some(&only)).ok();
        let (page_object, source) = {
            let s = self
                .session()
                .ok_or_else(|| failed("no project is open".into()))?;
            (
                s.doc.get(page).cloned(),
                self.project
                    .as_ref()
                    .map(|p| p.path.display().to_string())
                    .unwrap_or_default(),
            )
        };
        variant.libraries = self.project_library_names();
        variant.source_project = source;
        variant.origin = Some(handle);
        // ADR-0103: the named arrangements its objects reference go along.
        {
            use seized_core::project_arrangements as pa;
            let s = self
                .session()
                .ok_or_else(|| failed("no project is open".into()))?;
            let named = pa::referenced(&s.doc, elements);
            if !named.is_empty() {
                variant.arrangements = pa::Container::of(&named).to_text();
            }
        }
        // MAC-014: the assignments follow the objects into the stored copies.
        variant.parts_data = variant.parts_data.remapped(&copied.map);
        macro_file::save(
            path,
            NewVariant {
                name,
                kind,
                variant: &variant,
                elements: stored,
                dts: &copied.note,
                page: page_object.as_ref(),
                preview: preview.as_deref(),
            },
            overwrite,
        )?;
        self.macro_file_changed(path);
        Ok(())
    }

    /// Insert > Macro as an action (AUTO-051): the macro file and the variant of the call, by
    /// its number or its representation type; the user chooses what it does not say.
    pub(crate) fn insert_macro_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use crate::action_params::{failed, given, invalid, number};
        use seized_core::function::Representation;
        let Some(file) = given(c, "filename") else {
            self.ask_insert_macro();
            return Ok(());
        };
        // A file without a folder is one of the macros folder.
        let path = self.macros_dir.join(file);
        if let Some(n) = number::<u8>(c, "variant")? {
            let letter = char::from(b'A'.saturating_add(n));
            if !seized_core::macros::LETTERS.contains(&letter) {
                return Err(invalid("variant is a number from 0 (A) to 25 (Z)"));
            }
            return self.insert_macro(&path, letter).map_err(failed);
        }
        let Some(name) = given(c, "RepresentationType") else {
            return self.insert_macro_from(path).map_err(failed);
        };
        let r = Representation::ALL
            .into_iter()
            .find(|r| r.label().eq_ignore_ascii_case(name))
            .ok_or_else(|| invalid(format!("There is no representation type {name}")))?;
        let letter = macro_file::variants(&path)
            .map_err(failed)?
            .iter()
            .find(|v| v.representation == Some(r.code()))
            .map(|v| v.letter)
            .ok_or_else(|| failed(format!("{file} has no variant for {name}")))?;
        self.insert_macro(&path, letter).map_err(failed)
    }

    /// Places the macro file at `path` (MAC-001): the variant for the page's type, the only
    /// one, or the one the user chooses when there are several.
    pub fn insert_macro_from(&mut self, path: PathBuf) -> Result<(), String> {
        let variants = macro_file::variants(&path)?;
        // FLU-036: fluid and electrical sections go by the page type, without asking.
        let page_type = self
            .selected_page
            .and_then(|p| self.session()?.doc.get(p))
            .map(|p| seized_core::page::PageRef(p).page_type());
        if let Some(letter) =
            page_type.and_then(|t| seized_core::macros::variant_for_page(&variants, t))
        {
            return self.insert_macro(&path, letter);
        }
        match variants.as_slice() {
            [] => Err(format!("{} holds no variant", path.display())),
            [only] => self.insert_macro(&path, only.letter),
            _ => {
                self.dialog = Some(Dialog::InsertMacro(InsertMacroDialog {
                    letter: variants[0].letter,
                    variants: variants
                        .iter()
                        .map(|v| (v.letter, v.description.clone()))
                        .collect(),
                    path,
                }));
                Ok(())
            }
        }
    }

    /// Variant `letter` of the macro at `path` follows the cursor until cancelled (MAC-001,
    /// ADR-0086): each click inserts it, its devices numbered as copies are. Symbol
    /// libraries its components name and the project lacks are completed from the pool.
    pub fn insert_macro(&mut self, path: &Path, letter: char) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        if Kind::of_path(path) == Some(Kind::Layout3d) {
            return self.hold_3d_macro(path, letter);
        }
        if self.open_pages().is_empty() {
            return Err("Open a page to insert the macro on".into());
        }
        self.inserting = Some(self.load_insertion(path, letter)?);
        self.last_macro = Some(path.to_path_buf());
        self.start_tool(crate::tools::Tool::Place {
            anchor: Point::new(0.0, 0.0),
            align: crate::tools::Align::Free,
        });
        Ok(())
    }

    /// Variant `letter` of macro `path` made ready to insert (ADR-0086): the project's
    /// missing symbol libraries stored, its libraries mapped onto the project's (a missing
    /// one reported).
    pub(crate) fn load_insertion(
        &mut self,
        path: &Path,
        letter: char,
    ) -> Result<Insertion, String> {
        let (name, _) = seized_core::macros::header(&macro_file::read(path)?)
            .ok_or_else(|| format!("{} is no macro file", path.display()))?;
        let mut loaded = macro_file::load(path, letter)?;
        self.complete_symbol_libraries(&loaded.objects)?;
        self.complete_arrangements(&loaded.variant.arrangements)?;
        // DEV-019: libraries the project lacks by name, by their position; what cannot be
        // resolved shows as a red X.
        let missing = self.remap_macro_libraries(&mut loaded);
        if !missing.is_empty() {
            self.report_error(format!(
                "{} {}",
                self.i18n.tr("Symbol libraries of the macro are missing:"),
                missing.join(", ")
            ));
        }
        let source_scale = loaded.variant.to_page_scale.then(|| {
            loaded
                .page
                .as_ref()
                .map_or(1.0, |p| seized_core::page::PageRef(p).scale())
        });
        Ok(Insertion {
            objects: loaded.objects,
            dts: loaded.dts,
            kind: InsertKind::Macro {
                name,
                letter,
                file: path.to_path_buf(),
            },
            handle: Point::new(0.0, 0.0),
            source_scale,
            part: None,
            parts_data: loaded.variant.parts_data,
            source_project: loaded.variant.source_project,
            targets: Vec::new(),
            selected: Vec::new(),
            segment: None,
            structure: None,
        })
    }

    /// The named arrangements of container text `text` (a macro's, ADR-0103) that the
    /// project lacks by name, added without their default flags: the project's own of a
    /// name win, as with symbol libraries (DEV-019).
    pub(crate) fn complete_arrangements(&mut self, text: &str) -> Result<(), String> {
        use seized_core::project_arrangements as pa;
        if text.trim().is_empty() || !self.can_edit() {
            return Ok(());
        }
        let container = pa::Container::from_text(text)?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let have: Vec<String> = pa::all(&p.session.doc)
            .into_iter()
            .map(|n| n.name)
            .collect();
        let mut changes = Vec::new();
        for e in container
            .arrangements
            .into_iter()
            .filter(|e| !have.contains(&e.name))
        {
            // The objects reference them by name: they never become the project's
            // defaults, which would change what its other objects show.
            let e = pa::Exchanged {
                default: false,
                cable_default: false,
                ..e
            };
            changes.extend(pa::import(&p.session.doc, p.root, &e)?);
        }
        if changes.is_empty() {
            return Ok(());
        }
        p.session
            .commit("Property arrangements of the macro", changes)
            .map_err(|e| e.to_string())
    }

    /// After a macro was inserted with its handle moved by `offset` (ADR-0086): the macro
    /// moves there and follows the cursor again, X and Y aligning the next with it.
    pub(crate) fn macro_placed(&mut self, offset: Point) {
        let Some(i) = self.inserting.as_mut() else {
            return;
        };
        let t = Transform::translate(offset);
        for o in &mut i.objects {
            if let Some(s) = graphics::shape_of(o).map(|s| s.transform(&t)) {
                o.props.insert_raw(
                    graphics::GEOMETRY_KEY,
                    0,
                    seized_core::value::Value::Shape(s),
                );
            }
        }
        i.handle = i.handle + offset;
        let anchor = i.handle;
        self.start_tool(crate::tools::Tool::Place {
            anchor,
            align: crate::tools::Align::Free,
        });
    }

    /// The macro being placed switches to its next variant (MAC-015: Ctrl and circling), at
    /// the same place.
    pub fn cycle_macro_variant(&mut self) -> Result<(), String> {
        let Some(Insertion {
            kind: InsertKind::Macro { letter, .. },
            handle,
            ..
        }) = self.inserting.clone()
        else {
            return Ok(());
        };
        let path = self.last_macro.clone().ok_or("no macro is being placed")?;
        let letters: Vec<char> = macro_file::variants(&path)?
            .iter()
            .map(|v| v.letter)
            .collect();
        let at = letters.iter().position(|l| *l == letter).unwrap_or(0);
        let next = letters[(at + 1) % letters.len().max(1)];
        if next == letter {
            return Ok(());
        }
        let loaded = macro_file::load(&path, next)?;
        let t = Transform::translate(handle);
        let objects = loaded
            .objects
            .into_iter()
            .map(|mut o| {
                if let Some(s) = graphics::shape_of(&o).map(|s| s.transform(&t)) {
                    o.props.insert_raw(
                        graphics::GEOMETRY_KEY,
                        0,
                        seized_core::value::Value::Shape(s),
                    );
                }
                o
            })
            .collect();
        if let Some(i) = self.inserting.as_mut() {
            i.objects = objects;
            i.dts = loaded.dts;
            i.parts_data = loaded.variant.parts_data;
            if let InsertKind::Macro { letter, .. } = &mut i.kind {
                *letter = next;
            }
        }
        self.status = format!("{} {next}", self.i18n.tr("Variant"));
        Ok(())
    }

    /// Extras > Define handle (MAC-013): the dialog waits while a point is picked.
    pub fn define_macro_handle(&mut self, d: SaveMacroDialog) {
        // Starting a 3D command ends the one before, which gives a waiting dialog back.
        if d.space.is_some()
            && let Err(e) = self.start_tool3d(crate::tools3d_ui::Command::MacroHandle)
        {
            self.status = e;
            return;
        }
        if d.space.is_none() {
            self.start_tool(crate::tools::Tool::BasePoint);
        }
        self.macro_dialog_pending = Some(Box::new(d));
    }

    /// The Save as dialog that waits for a point of the 3D view returns without one.
    pub(crate) fn macro_handle_kept(&mut self) {
        if let Some(d) = self.macro_dialog_pending.take_if(|d| d.space.is_some()) {
            self.dialog = Some(Dialog::SaveMacro(d));
        }
    }

    /// As [`Self::macro_handle_picked`] with a point of the 3D view (P3D-044).
    pub(crate) fn macro_handle_picked_3d(&mut self, p: seized_geom::view3d::Vec3) {
        if let Some(from) = self
            .macro_dialog_pending
            .as_mut()
            .and_then(|d| d.space.as_mut())
        {
            from.handle = p;
        }
        self.macro_handle_kept();
    }

    /// The point picked for the handle: the dialog returns with it. False when no macro
    /// dialog waits for one.
    pub(crate) fn macro_handle_picked(&mut self, p: Point) -> bool {
        let Some(mut d) = self.macro_dialog_pending.take() else {
            return false;
        };
        d.handle = p;
        self.dialog = Some(Dialog::SaveMacro(d));
        true
    }

    /// What the macro collection covers (DEV-013): the macros folder with the included
    /// folders and exceptions of the user settings.
    pub fn macro_spec(&self) -> seized_store::macro_collection::Spec {
        let list = |k: &str| -> Vec<String> {
            self.settings
                .text(k)
                .split(';')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        };
        seized_store::macro_collection::Spec {
            root: self.macros_dir.clone(),
            include: list("user.macros.collection.include"),
            exclude: list("user.macros.collection.exclude"),
        }
    }

    /// Reads the macro collection again (DEV-013); problems go to the status line.
    pub fn update_macro_collection(&mut self) -> usize {
        let (entries, problems) = seized_store::macro_collection::scan(&self.macro_spec());
        let n = entries.len();
        self.macro_collection = Some((entries, std::time::Instant::now()));
        self.macro_previews.clear();
        self.macro_variants.clear();
        self.status = if problems.is_empty() {
            format!("{} {n}", self.i18n.tr("Macro collection updated:"))
        } else {
            problems.join("; ")
        };
        n
    }

    /// The macro collection, read when there is none yet, or again after a while when the
    /// user setting checks the folder for changes (DEV-013).
    pub fn macro_entries(&mut self) -> &[seized_store::macro_collection::Entry] {
        let stale = match &self.macro_collection {
            None => true,
            Some((_, at)) => {
                self.settings.bool("user.macros.collection.auto_check")
                    && at.elapsed() > std::time::Duration::from_secs(5)
            }
        };
        if stale {
            let (entries, _) = seized_store::macro_collection::scan(&self.macro_spec());
            self.macro_collection = Some((entries, std::time::Instant::now()));
        }
        self.macro_collection
            .as_ref()
            .map(|(e, _)| e.as_slice())
            .unwrap_or_default()
    }

    /// Macro file `path` was written: it joins the collection at once (DEV-013), and what was
    /// read of it is read again.
    pub(crate) fn macro_file_changed(&mut self, path: &Path) {
        self.macro_collection = None;
        self.macro_previews.retain(|(p, _), _| p != path);
        self.macro_variants.remove(path);
    }

    /// Deletes variant `letter` of macro file `path` for good; placed macros stay as they are.
    pub fn delete_macro_variant(&mut self, path: &Path, letter: char) -> Result<(), String> {
        macro_file::delete_variant(path, letter)?;
        self.macro_file_changed(path);
        Ok(())
    }

    /// The preview of variant `letter` of the macro at `path`, decoded once (MAC-015).
    pub(crate) fn macro_preview(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        letter: char,
    ) -> Option<egui::TextureId> {
        let key = (path.to_path_buf(), letter);
        if let Some(t) = self.macro_previews.get(&key) {
            return t.as_ref().map(egui::TextureHandle::id);
        }
        let texture = macro_file::preview(path, letter).and_then(|png| {
            crate::image_ui::png_texture(ctx, &format!("macro:{}:{letter}", path.display()), &png)
        });
        let id = texture.as_ref().map(egui::TextureHandle::id);
        self.macro_previews.insert(key, texture);
        id
    }

    /// The schematic macro part `number`/`variant` of the central parts database inserts
    /// with (MAC-012): the company-standard row, the standard's or the plain one by the
    /// project's preferred standards; its file (relative ones below the macros folder) and
    /// the variant letter its preset names (undefined: the file's first). None without one.
    pub fn part_macro(&self, number: &str, variant: &str) -> Option<(PathBuf, Option<char>)> {
        let db = self.parts.as_ref()?;
        self.macro_of_part(seized_core::parts::find(&db.session.doc, number, variant)?)
    }

    /// The schematic macro of part variant `part` by the project's preferred standards, as
    /// [`Self::part_macro`] chooses it.
    pub fn macro_of_part(&self, part: &Object) -> Option<(PathBuf, Option<char>)> {
        use seized_core::part_macro as pm;
        let standard = pm::Standard::from_key(self.settings.text(pm::STANDARD_SETTING).trim());
        let m = pm::schematic(part, &self.settings.text(pm::COMPANY_SETTING), standard)?;
        Some(self.macro_location(&m))
    }

    /// The file of macro reference `m` (a relative one below the macros folder) and the
    /// letter of its preset variant.
    pub(crate) fn macro_location(
        &self,
        m: &seized_core::part_macro::MacroRef,
    ) -> (PathBuf, Option<char>) {
        let file = PathBuf::from(m.file.trim());
        let file = if file.is_absolute() {
            file
        } else {
            self.macros_dir.join(file)
        };
        let letter = m
            .variant
            .and_then(|v| u32::try_from(v).ok())
            .and_then(|v| char::from_u32('A' as u32 + v))
            .filter(char::is_ascii_uppercase);
        (file, letter)
    }

    /// Assign function templates (PART-021) to the part variants `ids` of the central parts
    /// database, in one step: each takes the templates its schematic macro (its preset variant,
    /// else the file's first) defines from its one main function on. Parts without a macro,
    /// or whose macro has no or several main functions, are listed in the system messages
    /// under one message. Returns how many parts were given templates.
    pub fn assign_function_templates(&mut self, ids: &[ObjectId]) -> Result<usize, String> {
        let db = self.parts.as_ref().ok_or("no parts database is open")?;
        let doc = &db.session.doc;
        let mut changes = Vec::new();
        let mut errors = Vec::new();
        let mut n = 0;
        for id in ids {
            let Some(part) = doc
                .get(*id)
                .filter(|o| o.class == seized_core::parts::CLASS)
            else {
                continue;
            };
            let label = seized_core::parts::Part(part).label();
            let made = self
                .macro_of_part(part)
                .ok_or_else(|| self.i18n.tr("No schematic macro").to_string())
                .and_then(|(file, letter)| {
                    let letter = match letter {
                        Some(l) => l,
                        None => macro_file::variants(&file)?
                            .first()
                            .map(|v| v.letter)
                            .ok_or_else(|| format!("{} holds no variant", file.display()))?,
                    };
                    let loaded = macro_file::load(&file, letter)?;
                    seized_core::function_template::from_macro(doc, *id, &loaded.objects)
                });
            match made {
                Ok(c) => {
                    changes.extend(c);
                    n += 1;
                }
                Err(e) => errors.push(format!("{label}: {e}")),
            }
        }
        if !changes.is_empty() {
            self.parts_database()?
                .session
                .commit("Assign function templates", changes)
                .map_err(|e| e.to_string())?;
        }
        if !errors.is_empty() {
            use seized_store::system_log::{Severity, modules};
            let head = format!(
                "{}: {}",
                self.i18n.tr("Assign function templates"),
                errors.len()
            );
            let parent = self.log_message(modules::PARTS, 1, Severity::Error, &head, None);
            for e in &errors {
                self.log_message(modules::PARTS, 2, Severity::Error, e, parent);
            }
        }
        Ok(n)
    }

    /// Inserting part `number`/`variant` through its schematic macro (MAC-012, PART-014):
    /// the macro follows the cursor, and each insertion's main function gets the part, which
    /// the project's parts store takes.
    pub fn insert_part_macro(
        &mut self,
        file: &Path,
        letter: Option<char>,
        number: &str,
        variant: &str,
    ) -> Result<(), String> {
        // FUN-026: the preset variant only when its representation type fits the page.
        let letter = self.fitting_letters(file, letter)?[0];
        self.insert_macro(file, letter)?;
        if let Some(i) = self.inserting.as_mut() {
            i.part = Some((number.to_string(), variant.to_string()));
        }
        Ok(())
    }

    /// Placing existing unplaced functions `ids` through macro `file` (FUN-028, FUN-029):
    /// the macro follows the cursor and each insertion places the functions it pairs with,
    /// until all are placed or the command is cancelled.
    pub fn place_by_macro(
        &mut self,
        ids: Vec<ObjectId>,
        file: &Path,
        letter: Option<char>,
    ) -> Result<(), String> {
        let letter = match letter {
            Some(l) => l,
            None => self
                .rank_macros(&ids, &[(file.to_path_buf(), None)])?
                .first()
                .map(|c| c.letter)
                .ok_or_else(|| format!("{} holds no variant", file.display()))?,
        };
        self.insert_macro(file, letter)?;
        if let Some(i) = self.inserting.as_mut() {
            i.selected = ids.clone();
            i.targets = ids;
        }
        Ok(())
    }

    /// The letters of the variants of macro `file` for the page shown, best first: those of the
    /// representation type meant for the page (FLU-036: the fluid section on a fluid page),
    /// among equals `preset` (FUN-026), then their order; all of them when none fits.
    pub(crate) fn fitting_letters(
        &self,
        file: &Path,
        preset: Option<char>,
    ) -> Result<Vec<char>, String> {
        let wanted = self
            .selected_page
            .and_then(|p| self.session()?.doc.get(p))
            .map(|p| {
                seized_core::macro_placement::representations_on(
                    seized_core::page::PageRef(p).page_type(),
                )
            })
            .unwrap_or_default();
        let variants = macro_file::variants(file)?;
        // How well a variant suits the page: its place among the types wanted.
        let suits = |v: &Variant| match v.representation {
            Some(r) if !wanted.is_empty() => wanted.iter().position(|w| w.code() == r),
            _ => Some(0),
        };
        let mut found: Vec<(usize, char)> = variants
            .iter()
            .filter_map(|v| Some((suits(v)?, v.letter)))
            .collect();
        if found.is_empty() {
            found = variants.iter().map(|v| (0, v.letter)).collect();
        }
        if found.is_empty() {
            return Err(format!("{} holds no variant", file.display()));
        }
        found.sort_by_key(|(place, l)| (*place, Some(*l) != preset));
        Ok(found.into_iter().map(|(_, l)| l).collect())
    }

    /// The variants of `macros` (files, each with a preset variant) that can place some of the
    /// unplaced functions `ids`, the best first (FUN-028): the one covering most of them, then
    /// the one bringing fewest functions besides, then a preset one.
    pub fn rank_macros(
        &self,
        ids: &[ObjectId],
        macros: &[(PathBuf, Option<char>)],
    ) -> Result<Vec<MacroCandidate>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let completion = self.completion();
        let strict = self
            .settings
            .bool(seized_core::function::CONSIDER_DESIGNATIONS_SETTING);
        let mut found = Vec::new();
        for (file, preset) in macros {
            for letter in self.fitting_letters(file, *preset)? {
                let objects = macro_file::load(file, letter)?.objects;
                let fit =
                    seized_core::macro_placement::fit(doc, &objects, ids, &completion, strict);
                found.push((
                    (fit.rank(), Some(letter) != *preset),
                    MacroCandidate {
                        file: file.clone(),
                        letter,
                        covered: fit.covered,
                    },
                ));
            }
        }
        found.sort_by_key(|(rank, _)| *rank);
        Ok(found.into_iter().map(|(_, c)| c).collect())
    }

    /// The macros the functions `ids` can be placed through, the best first (FUN-028): those
    /// of the parts at their devices that cover at least one of them.
    pub fn part_macro_candidates(&self, ids: &[ObjectId]) -> Vec<MacroCandidate> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let completion = self.completion();
        let mut macros: Vec<(PathBuf, Option<char>)> = Vec::new();
        let mut seen: Vec<ObjectId> = Vec::new();
        for id in ids {
            if seen.contains(id) {
                continue;
            }
            let device = seized_core::function::device_of(doc, *id, &completion);
            for row in device
                .iter()
                .flat_map(|f| seized_core::part_reference::rows(doc, *f))
            {
                if let Some(m) = self.part_macro(&row.number, &row.variant)
                    && m.0.is_file()
                    && !macros.contains(&m)
                {
                    macros.push(m);
                }
            }
            seen.extend(device);
        }
        let mut found = self.rank_macros(ids, &macros).unwrap_or_default();
        found.retain(|c| c.covered > 0);
        found
    }

    /// N while functions are placed through a macro (FUN-029): the next function still to
    /// place goes first, the one in hand to the end.
    pub fn next_macro_target(&mut self) {
        let Some(i) = self.inserting.as_mut().filter(|i| i.targets.len() > 1) else {
            return;
        };
        i.targets.rotate_left(1);
        self.show_macro_target();
    }

    /// Space while functions are placed through a macro (FUN-029): the first of those still
    /// to place is in hand again.
    pub fn restart_macro_targets(&mut self) {
        let Some(i) = self.inserting.as_mut() else {
            return;
        };
        let selected = i.selected.clone();
        i.targets
            .sort_by_key(|t| selected.iter().position(|s| s == t));
        self.show_macro_target();
    }

    /// Names the function in hand in the status bar.
    fn show_macro_target(&mut self) {
        let shown = self
            .inserting
            .as_ref()
            .and_then(|i| i.targets.first())
            .and_then(|t| self.session()?.doc.get(*t))
            .map(|o| {
                format!(
                    "{} {}",
                    seized_core::device_tag::shown(
                        &self.session().expect("a project").doc,
                        o,
                        &self.completion()
                    ),
                    seized_core::device_tree::function_label(o)
                )
            });
        if let Some(s) = shown {
            self.status = s;
        }
    }

    /// The functions the other variants of part `number`'s macro `file` give the device just
    /// inserted by variant `letter` in `changes` (FUN-026, DEV-060), unplaced: with "Consider
    /// macro when generating devices" on. With the device's main function, whose DT they
    /// follow.
    pub(crate) fn other_variant_functions(
        &self,
        changes: &[seized_core::command::Change],
        (number, variant): (&str, &str),
        file: &Path,
        letter: char,
    ) -> Result<Option<(ObjectId, Vec<Object>)>, String> {
        use seized_core::command::Change;
        use seized_core::function::{self, Function};
        use seized_core::function_template as ft;
        if !self
            .settings
            .bool(crate::device_insert_ui::CONSIDER_MACRO_SETTING)
        {
            return Ok(None);
        }
        let functions: Vec<&Object> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o)
                    if o.class == function::CLASS
                        && Function(o).is_logical()
                        && !Function(o).is_part_definition() =>
                {
                    Some(o)
                }
                _ => None,
            })
            .collect();
        let Some(main) = functions.iter().copied().find(|o| Function(o).is_main()) else {
            return Ok(None);
        };
        let tag: Vec<(seized_core::identifier::Block, String)> =
            seized_core::identifier::DEVICE_BLOCKS
                .iter()
                .map(|b| (*b, main.text(b.key()).to_string()))
                .filter(|(_, v)| !v.is_empty())
                .collect();
        let placed: Vec<&Object> = functions
            .into_iter()
            .filter(|o| {
                seized_core::identifier::DEVICE_BLOCKS
                    .iter()
                    .all(|b| o.text(b.key()) == main.text(b.key()))
            })
            .collect();
        let central = &self
            .parts
            .as_ref()
            .ok_or("no parts database is open")?
            .session
            .doc;
        let part = seized_core::parts::find(central, number, variant)
            .ok_or_else(|| format!("Part {number} is not in the parts database"))?;
        let others = macro_file::variants(file)?
            .iter()
            .filter(|v| v.letter != letter)
            .map(|v| macro_file::load(file, v.letter).map(|l| l.objects))
            .collect::<Result<Vec<_>, _>>()?;
        let others: Vec<&[Object]> = others.iter().map(Vec::as_slice).collect();
        let templates = ft::templates(central, part.id);
        let made = ft::of_other_variants(&templates, &placed, &others)?;
        let p = self.project.as_ref().ok_or("no project is open")?;
        let c = self.completion();
        let mut out = Vec::new();
        for t in &made {
            let (_, ch) =
                function::create(&p.session.doc, p.root, t.text(ft::DEFINITION_KEY), &tag, &c)?;
            for ch in ch {
                let Change::Insert(mut o) = ch else { continue };
                o.props.insert_raw(
                    function::MAIN_KEY,
                    0,
                    seized_core::value::Value::Bool(false),
                );
                for d in seized_core::device_selection::overlay_one(&o.clone(), t, true) {
                    if let Change::SetProp {
                        key,
                        slot,
                        value: Some(v),
                        ..
                    } = d
                    {
                        o.props.insert_raw(&key, slot, v);
                    }
                }
                out.push(o);
            }
        }
        Ok(Some((main.id, out)))
    }

    /// The schematic macro of the part at the device of functions `ids` (FUN-029: placing
    /// a device whose part has a macro places it through the macro), when its file exists.
    pub fn device_part_macro(&self, ids: &[ObjectId]) -> Option<(PathBuf, Option<char>)> {
        let doc = &self.session()?.doc;
        let completion = self.completion();
        let device = seized_core::function::device_of(doc, *ids.first()?, &completion);
        let row = device
            .iter()
            .flat_map(|f| seized_core::part_reference::rows(doc, *f))
            .next()?;
        self.part_macro(&row.number, &row.variant)
            .filter(|(file, _)| file.is_file())
    }

    /// The project's symbol libraries in their order (DEV-019).
    fn project_library_names(&self) -> Vec<String> {
        self.session()
            .map(|s| {
                seized_core::project_symbols::libraries(&s.doc)
                    .into_iter()
                    .map(|l| l.name)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Points a loaded macro's components at the project's libraries (DEV-019); the ones
    /// that cannot be resolved.
    fn remap_macro_libraries(&self, loaded: &mut seized_core::macros::Loaded) -> Vec<String> {
        let names = self.project_library_names();
        seized_core::macros::remap_libraries(&mut loaded.objects, &loaded.variant.libraries, &names)
    }

    /// Exchange macro variant (MAC-010) for the selected element's placed macro: its file's
    /// variants to choose from; at least two are needed.
    pub fn ask_exchange_macro_variant(&mut self) -> Result<(), String> {
        let element = *self
            .element_selection
            .ids
            .first()
            .ok_or("Select an element of a placed macro")?;
        let placed = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let o = doc.get(element).ok_or("the element is gone")?;
            seized_core::macros::placed_of(doc, o)
                .ok_or("The element was not inserted from a macro")?
        };
        let variants = macro_file::variants(Path::new(&placed.file))?;
        if variants.len() < 2 {
            return Err("The macro has only one variant".into());
        }
        self.dialog = Some(Dialog::ExchangeMacro(ExchangeMacroDialog {
            element,
            letter: placed.letter,
            variants: variants
                .iter()
                .map(|v| (v.letter, v.description.clone()))
                .collect(),
            error: None,
        }));
        Ok(())
    }

    /// Update macro (MAC-010): the selected element's placed macro again from its file.
    pub fn update_selected_macro(&mut self) -> Result<(), String> {
        let element = *self
            .element_selection
            .ids
            .first()
            .ok_or("Select an element of a placed macro")?;
        self.exchange_macro_variant(element, None)
    }

    /// The macro box among a placed macro's objects, if it came with one (MAC-010).
    fn placed_box(&self, placed: &seized_core::macros::Placed) -> Option<Object> {
        let doc = &self.session()?.doc;
        placed
            .objects
            .iter()
            .filter_map(|id| doc.get(*id))
            .find(|o| seized_core::macro_box::is(o))
            .cloned()
    }

    /// The options of Update macros and Exchange macro variant (MAC-010): the project's
    /// scheme.
    pub fn macro_update_options(&self) -> seized_core::macros::UpdateOptions {
        let name = self.settings.text(MACRO_UPDATE_SCHEME_SETTING);
        self.macro_update_schemes
            .get(&name)
            .map(|s| seized_core::macros::UpdateOptions::from_values(&s.values))
            .unwrap_or_default()
    }

    /// Exchanges the placed macro `element` belongs to for variant `letter` of its file, or
    /// updates it from the file with its own variant (MAC-010). Only a macro whose box is
    /// referencing or not specified (or that has none) is updated; one with a subordinate
    /// box asks first, one with a defining box is refused.
    pub fn exchange_macro_variant(
        &mut self,
        element: ObjectId,
        letter: Option<char>,
    ) -> Result<(), String> {
        use seized_core::macro_box::Usage;
        let placed = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let o = doc.get(element).ok_or("the element is gone")?;
            seized_core::macros::placed_of(doc, o)
                .ok_or("The element was not inserted from a macro")?
        };
        match self
            .placed_box(&placed)
            .map(|b| seized_core::macro_box::usage(&b))
        {
            Some(Usage::Defining) => {
                Err("A macro with a defining box is the original: it is not updated".into())
            }
            Some(Usage::Subordinate) => {
                self.dialog = Some(Dialog::ConfirmSubordinateUpdate { element, letter });
                Ok(())
            }
            _ => self.replace_placed_macro(element, letter),
        }
    }

    /// Replaces the placed macro `element` belongs to by variant `letter` of its file, or its
    /// own variant again (MAC-010): the old objects go, the variant's come at the same handle
    /// with fresh ids; the new functions are paired with the old ones (by Macro ID, then
    /// graphically or by definition, as the scheme says) and keep their DT and, unless the
    /// scheme keeps only the DT, their logical data; the connection point designations come
    /// from the file when the box says so (else the user setting).
    pub fn replace_placed_macro(
        &mut self,
        element: ObjectId,
        letter: Option<char>,
    ) -> Result<(), String> {
        self.replace_placed_macro_with(element, letter, self.macro_update_options())
    }

    /// [`Self::replace_placed_macro`] with `options` instead of the settings scheme's.
    pub fn replace_placed_macro_with(
        &mut self,
        element: ObjectId,
        letter: Option<char>,
        options: seized_core::macros::UpdateOptions,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(element).ok_or("the element is gone")?;
        let placed = seized_core::macros::placed_of(doc, o)
            .ok_or("The element was not inserted from a macro")?;
        let file = PathBuf::from(&placed.file);
        // What was chosen for a paste before says nothing about this macro's segments.
        self.sorting = None;
        self.exchange_placed_macro(element, &file, letter.unwrap_or(placed.letter), options)
    }

    /// Replaces the placed macro `element` belongs to by variant `letter` of macro `path`,
    /// which may be another one (PRE-024), as [`Self::replace_placed_macro`] does.
    pub(crate) fn exchange_placed_macro(
        &mut self,
        element: ObjectId,
        path: &Path,
        letter: char,
        options: seized_core::macros::UpdateOptions,
    ) -> Result<(), String> {
        use seized_core::command::Change;
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let (placed, page, old_functions) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let o = doc.get(element).ok_or("the element is gone")?;
            let placed = seized_core::macros::placed_of(doc, o)
                .ok_or("The element was not inserted from a macro")?;
            let page = placed
                .objects
                .iter()
                .filter_map(|id| doc.get(*id))
                .find_map(|o| {
                    o.parent.filter(|p| {
                        doc.get(*p)
                            .is_some_and(|p| p.class == seized_core::props::class::PAGE)
                    })
                })
                .ok_or("The macro is not placed on a page")?;
            let old_functions: Vec<Object> = placed
                .objects
                .iter()
                .filter_map(|id| doc.get(*id))
                .filter(|o| o.class == seized_core::function::CLASS)
                .cloned()
                .collect();
            (placed, page, old_functions)
        };
        // MAC-010: the value sets last selected on the old placeholders, by name.
        let old_sets: Vec<(String, String)> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            placed
                .objects
                .iter()
                .filter_map(|id| doc.get(*id))
                .filter(|o| seized_core::placeholder::is(o))
                .map(|o| {
                    (
                        o.text(seized_core::placeholder::NAME_KEY).to_string(),
                        o.text(seized_core::placeholder::LAST_SET_KEY).to_string(),
                    )
                })
                .filter(|(_, set)| !set.is_empty())
                .collect()
        };
        // DEV-063: device-protected functions are never deleted, so their macro is not
        // replaced while the protection holds.
        if old_functions.iter().any(seized_core::protection::device) {
            return Err(
                "The macro holds device-protected functions: lift the device protection first"
                    .into(),
            );
        }
        let (name, _) = seized_core::macros::header(&macro_file::read(path)?)
            .ok_or_else(|| format!("{} is no macro file", path.display()))?;
        let mut loaded = macro_file::load(path, letter)?;
        self.complete_symbol_libraries(&loaded.objects)?;
        let missing = self.remap_macro_libraries(&mut loaded);
        // PRE-054: segments keep their identity; where new ones go is asked on P&I pages.
        let sorting = match &self.sorting {
            Some(s @ crate::element_edit::Sorting::Chosen { .. }) => s.clone(),
            _ => {
                let to = self.exchanged_structure(page, &loaded.objects, &placed)?;
                if self.asks_structure(page, &loaded.objects, &to) {
                    let resume = crate::structure_sort_ui::Resume::Exchange {
                        element,
                        path: path.to_path_buf(),
                        letter,
                        options,
                    };
                    self.structure_sort = Some(crate::structure_sort_ui::StructureSort::new(
                        resume,
                        loaded.objects,
                        to,
                    ));
                    return Ok(());
                }
                crate::element_edit::Sorting::Chosen { to, number: true }
            }
        };
        let t = Transform::translate(placed.handle);
        let (_, mut changes, copied) = self.copies(&loaded.objects, &loaded.dts, page, |o| {
            Some((graphics::shape_of(o)?.transform(&t), Vec::new()))
        })?;
        seized_core::macros::mark_inserted(
            &mut changes,
            &name,
            &path.display().to_string(),
            letter,
            &placed.instance,
            placed.handle,
            self.settings
                .bool(seized_core::macro_box::NESTED_BOXES_SETTING),
        );
        seized_core::macros::mark_objects(&mut changes, &copied.map);
        // PRE-024: it stays the macro of the planning object it was placed for.
        let segment = self
            .session()
            .and_then(|s| s.doc.get(element))
            .and_then(seized_core::planning_place::macro_of);
        if let Some(seg) = segment {
            seized_core::planning_place::mark(&mut changes, seg);
        }
        // MAC-002…004: the boxes as an insertion has them (an updated macro stays
        // referencing).
        seized_core::macro_box::apply_on_insertion(
            &mut changes,
            page,
            seized_core::macro_box::is_macro_project(&self.settings),
            self.settings
                .bool(seized_core::macro_box::INSERT_BOXES_SETTING),
            self.settings
                .bool(seized_core::macro_box::INSERT_REFERENCING_SETTING),
            &loaded.variant.source_project,
        );
        // MAC-010: the new functions keep the old ones' DTs (and logical data).
        let macro_designations = self
            .placed_box(&placed)
            .map(|b| seized_core::macro_box::settings(&b).designations)
            .unwrap_or_default()
            .or(self
                .settings
                .bool(seized_core::function::CONSIDER_DESIGNATIONS_SETTING));
        let pairs = {
            let new: Vec<&Object> = changes
                .iter()
                .filter_map(|c| match c {
                    Change::Insert(o) if o.class == seized_core::function::CLASS => Some(o),
                    _ => None,
                })
                .collect();
            seized_core::macros::pair_for_update(&old_functions, &new, options)
                .into_iter()
                .map(|(n, k)| (new[n].id, k))
                .collect::<Vec<_>>()
        };
        for (id, k) in pairs {
            if let Some(Change::Insert(n)) = changes
                .iter_mut()
                .find(|c| matches!(c, Change::Insert(o) if o.id == id))
            {
                seized_core::macros::transfer(&old_functions[k], n, options, macro_designations);
            }
        }
        let removal: Vec<Change> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let mut seen = std::collections::BTreeSet::new();
            let order: Vec<ObjectId> = placed
                .objects
                .iter()
                .filter(|id| doc.get(**id).is_some())
                .flat_map(|id| doc.subtree(*id))
                .filter(|x| seen.insert(*x))
                .collect();
            // Children before their parents.
            order.into_iter().rev().map(Change::Remove).collect()
        };
        let new_placeholders: Vec<(ObjectId, String)> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o) if seized_core::placeholder::is(o) => {
                    Some((o.id, o.text(seized_core::placeholder::NAME_KEY).to_string()))
                }
                _ => None,
            })
            .collect();
        let mut all = removal;
        all.extend(changes);
        // The DTs were set above: no renumbering of these copies.
        let mode = self
            .paste_mode
            .replace(seized_core::numbering::CopyMode::Keep);
        let label = self.i18n.tr("Exchange macro variant").to_string();
        // PRE-054: the segments the old variant placed, for the delete planning objects
        // dialog once the new variant is in.
        let placed_before = self
            .session()
            .map(|s| seized_core::segment_graphics::placed_segments(&s.doc, &placed.objects))
            .unwrap_or_default();
        let sorting = self.sorting.replace(sorting);
        let result = self.commit_copies_on_page(page, label, all, Vec::new(), copied);
        self.paste_mode = mode;
        self.sorting = sorting;
        result?;
        if let Some(s) = self.session() {
            let rows = seized_core::segment_graphics::superfluous(&s.doc, &placed_before);
            if !rows.is_empty() {
                self.planning_deletion = Some(rows);
            }
        }
        if options.reassign_sets {
            self.reassign_value_sets(&old_sets, &new_placeholders)?;
        }
        if !missing.is_empty() {
            self.report_error(format!(
                "{} {}",
                self.i18n.tr("Symbol libraries of the macro are missing:"),
                missing.join(", ")
            ));
        }
        Ok(())
    }

    /// Where the segments of a variant's `objects` go that replaces the one `placed` on
    /// `page` (PRE-054): matching ones stay, new ones go beside them.
    fn exchanged_structure(
        &self,
        page: ObjectId,
        objects: &[Object],
        placed: &seized_core::macros::Placed,
    ) -> Result<std::collections::BTreeMap<ObjectId, seized_core::segment_tree::Destination>, String>
    {
        use seized_core::segment_carry as carry;
        use seized_core::segment_tree::Destination;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut to = carry::exchanged(doc, objects, &placed.objects, placed.handle);
        let beside = to
            .values()
            .filter_map(|d| match d {
                Destination::Same(id) => doc.get(*id)?.parent,
                Destination::Below(_) => None,
            })
            .find(|p| {
                doc.get(*p)
                    .is_some_and(|p| p.class == seized_core::segments::CLASS)
            })
            .or_else(|| seized_core::segment_graphics::page_segment(doc, page));
        for (id, d) in carry::propose(doc, objects, beside) {
            to.entry(id).or_insert(d);
        }
        Ok(to)
    }

    /// MAC-010 "Assign value sets again": each new placeholder whose same-named
    /// predecessor had a value set selected gets that set again, when it still holds it.
    /// Returns how many placeholders were assigned.
    fn reassign_value_sets(
        &mut self,
        old: &[(String, String)],
        new: &[(ObjectId, String)],
    ) -> Result<usize, String> {
        let mut n = 0;
        for (name, set) in old {
            let ids: Vec<ObjectId> = {
                let doc = &self.session().ok_or("no project is open")?.doc;
                new.iter()
                    .filter(|(id, nm)| {
                        nm == name
                            && doc.get(*id).is_some_and(|o| {
                                seized_core::placeholder::Data::of(o).set(set).is_some()
                            })
                    })
                    .map(|(id, _)| *id)
                    .collect()
            };
            if !ids.is_empty() {
                n += self.assign_value_set(&ids, set, None, &[])?;
            }
        }
        Ok(n)
    }

    /// Stores the symbol libraries `objects` name that the project lacks, from the pool
    /// (ADR-0085, ADR-0086).
    fn complete_symbol_libraries(&mut self, objects: &[Object]) -> Result<(), String> {
        use seized_core::master_data::Category;
        let changes = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let have: Vec<String> = seized_core::project_symbols::libraries(doc)
                .into_iter()
                .map(|l| l.name.to_lowercase())
                .collect();
            let mut wanted: Vec<String> = objects
                .iter()
                .map(|o| o.text(seized_core::component::LIBRARY_KEY).to_string())
                .filter(|l| !l.is_empty() && !have.contains(&l.to_lowercase()))
                .collect();
            wanted.sort();
            wanted.dedup();
            let mut changes = Vec::new();
            for l in wanted {
                if let Some(item) = self
                    .master_data_folders()
                    .load(Category::SymbolLibrary, &l)?
                {
                    changes.extend(self.store_item(doc, &item)?);
                }
            }
            changes
        };
        if changes.is_empty() {
            return Ok(());
        }
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit("Complete master data", changes)
            .map_err(|e| e.to_string())
    }
}

/// The Save as dialog's contents (MAC-013); true when it closes.
pub fn save_macro_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SaveMacroDialog,
) -> bool {
    egui::Grid::new("save_macro").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Directory"));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut d.dir).desired_width(300.0))
                .labelled_by(l.id);
            if ui.button("…").clicked()
                && let Some(p) = state.picker.pick_folder(Path::new(d.dir.trim()))
            {
                d.dir = p.display().to_string();
            }
        });
        ui.end_row();
        let l = ui.label(i.tr("File name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
        ui.end_row();
        let page = d.kind == Kind::Page;
        if page {
            ui.label(i.tr("Macro type"));
            ui.label(i.tr(Kind::Page.name()));
            ui.end_row();
        } else {
            let in_space = d.space.is_some();
            let l = ui.label(i.tr("Macro type"));
            if in_space {
                ui.label(i.tr(d.kind.name()));
            } else {
                egui::ComboBox::from_id_salt("save_macro_kind")
                    .selected_text(i.tr(d.kind.name()))
                    .show_ui(ui, |ui| {
                        for k in [Kind::Window, Kind::Symbol] {
                            ui.selectable_value(&mut d.kind, k, i.tr(k.name()));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            }
            ui.end_row();
            let l = ui.label(i.tr("Representation type"));
            let mut r = seized_core::function::Representation::from_code(d.representation)
                .unwrap_or(seized_core::function::Representation::MultiLine);
            if in_space {
                ui.label(i.tr(r.label()));
            } else {
                egui::ComboBox::from_id_salt("save_macro_representation")
                    .selected_text(i.tr(r.label()))
                    .show_ui(ui, |ui| {
                        for x in seized_core::function::Representation::ALL {
                            ui.selectable_value(&mut r, x, i.tr(x.label()));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            }
            d.representation = r.code();
            ui.end_row();
            let l = ui.label(i.tr("Variant"));
            egui::ComboBox::from_id_salt("save_macro_variant")
                .selected_text(d.letter.to_string())
                .show_ui(ui, |ui| {
                    for c in seized_core::macros::LETTERS {
                        ui.selectable_value(&mut d.letter, c, c.to_string());
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
        }
        let l = ui.label(i.tr("Description"));
        ui.text_edit_singleline(&mut d.description)
            .labelled_by(l.id);
        ui.end_row();
        if page {
            // MAC-013: with one page chosen, that many consecutive pages from it.
            let l = ui.label(i.tr("Number of pages"));
            ui.add_enabled(
                d.pages.len() <= 1,
                egui::DragValue::new(&mut d.page_count).range(1..=999),
            )
            .labelled_by(l.id);
            ui.end_row();
        } else if let Some(from) = &mut d.space {
            let l = ui.label(i.tr("Handle"));
            let mut define = false;
            ui.horizontal(|ui| {
                let h = &mut from.handle;
                for (v, name) in [(&mut h.x, "X "), (&mut h.y, "Y "), (&mut h.z, "Z ")] {
                    ui.add(egui::DragValue::new(v).speed(1.0).prefix(name))
                        .labelled_by(l.id);
                }
                define = ui
                    .button(i.tr("Define handle"))
                    .on_hover_text(i.tr("Pick the handle in the layout space; it is projected onto the area the macro is placed on"))
                    .clicked();
            });
            ui.end_row();
            if define {
                state.define_macro_handle(d.clone());
            }
        } else {
            ui.label("");
            ui.checkbox(&mut d.to_page_scale, i.tr("To page scale"));
            ui.end_row();
            let l = ui.label(i.tr("Handle"));
            let mut define = false;
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut d.handle.x)
                        .speed(1.0)
                        .prefix("X "),
                )
                .labelled_by(l.id);
                ui.add(
                    egui::DragValue::new(&mut d.handle.y)
                        .speed(1.0)
                        .prefix("Y "),
                );
                define = ui
                    .button(i.tr("Define handle"))
                    .on_hover_text(i.tr("Pick the handle on the page"))
                    .clicked();
            });
            ui.end_row();
            if define {
                state.define_macro_handle(d.clone());
            }
            ui.label(i.tr("Extras"));
            if ui
                .button(i.tr("Assign parts data…"))
                .on_hover_text(i.tr(
                    "Bind properties of the macro's objects to the data of the part it is inserted for",
                ))
                .clicked()
            {
                d.assigning = Some(Default::default());
            }
            ui.end_row();
        }
    });
    if let Some(mut a) = d.assigning.take()
        && crate::parts_data_ui::window(
            state,
            ui.ctx(),
            i,
            &mut a,
            &mut d.parts_data,
            &state.parts_data_objects(),
        )
    {
        d.assigning = Some(a);
    }
    if state.macro_dialog_pending.is_some() {
        return true;
    }
    crate::backstage::show_error(ui, &d.error);
    if d.confirm {
        ui.label(format!(
            "{} {} {}",
            i.tr("Variant"),
            d.letter,
            i.tr("exists. Overwrite it?")
        ));
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(i.tr("Overwrite")).clicked() {
                match state.save_macro(d, true) {
                    Ok(()) => close = true,
                    Err(e) => d.error = Some(e.to_string()),
                }
                d.confirm = false;
            }
            if ui.button(i.tr("Cancel")).clicked() {
                d.confirm = false;
            }
        });
        return close;
    }
    match crate::app::ok_cancel(ui, i, "Save") {
        Some(true) => match state.save_macro(d, false) {
            Ok(()) => true,
            Err(SaveError::Exists(_)) => {
                d.confirm = true;
                false
            }
            Err(e) => {
                d.error = Some(e.to_string());
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// Exchange macro variant (MAC-010); true when it closes.
pub fn exchange_macro_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ExchangeMacroDialog,
) -> bool {
    let l = ui.label(i.tr("Variant"));
    egui::ComboBox::from_id_salt("exchange_macro_variant")
        .selected_text(d.letter.to_string())
        .show_ui(ui, |ui| {
            for (letter, description) in &d.variants {
                ui.selectable_value(&mut d.letter, *letter, format!("{letter}  {description}"));
            }
        })
        .response
        .labelled_by(l.id);
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.exchange_macro_variant(d.element, Some(d.letter)) {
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

/// Choosing the variant to insert; true when it closes.
pub fn insert_macro_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut InsertMacroDialog,
) -> bool {
    ui.label(d.path.display().to_string());
    for (letter, description) in &d.variants {
        ui.radio_value(&mut d.letter, *letter, format!("{letter}  {description}"));
    }
    match crate::app::ok_cancel(ui, i, "Insert") {
        Some(true) => {
            if let Err(e) = state.insert_macro(&d.path.clone(), d.letter) {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// The insert center's macros of `kind` in folder `dir` (MAC-015, DEV-013): its sub-folders,
/// then each macro with its variants as tiles (preview and letter); a click starts placing
/// that variant. The macro used last is marked.
pub fn macro_folder(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, kind: Kind, dir: &str) {
    let entries = state.macro_entries().to_vec();
    let (subs, here) = seized_store::macro_collection::folder(&entries, kind, dir);
    let mut open = None;
    for s in &subs {
        if crate::insert_center::folder_row(ui, s).clicked() {
            open = Some(if dir.is_empty() {
                s.clone()
            } else {
                format!("{dir}/{s}")
            });
        }
    }
    if let Some(d) = open {
        state
            .insert_center
            .open(crate::insert_center::Folder::MacroDir(kind, d));
        return;
    }
    if subs.is_empty() && here.is_empty() {
        ui.weak(i.tr("Nothing here"));
    }
    let needle = state.insert_center.find.trim().to_lowercase();
    let mut chosen = None;
    let ctx = ui.ctx().clone();
    egui::ScrollArea::vertical()
        .id_salt(("insert_center_macros", dir))
        .show(ui, |ui| {
            for e in here
                .into_iter()
                .filter(|e| needle.is_empty() || e.name.to_lowercase().contains(&needle))
            {
                let last = state.last_macro_of(kind) == Some(e.path.as_path());
                ui.horizontal(|ui| {
                    // MAC-016: a macro converted from a drawing names its format.
                    let label = if e.source_format.is_empty() {
                        e.name.clone()
                    } else {
                        format!("{} ({})", e.name, e.source_format)
                    };
                    let name = ui.selectable_label(last, label);
                    if name.double_clicked()
                        && let Some((letter, _)) = e.variants.first()
                    {
                        chosen = Some((e.path.clone(), *letter));
                    }
                    for (letter, description) in &e.variants {
                        let preview = state.macro_preview(&ctx, &e.path, *letter);
                        let r = match preview {
                            Some(t) => ui.add(egui::Button::image(egui::Image::new(
                                egui::load::SizedTexture::new(t, egui::vec2(48.0, 34.0)),
                            ))),
                            None => ui.button(letter.to_string()),
                        };
                        let r = r.on_hover_text(if description.is_empty() {
                            format!("{} {letter}", i.tr("Variant"))
                        } else {
                            format!("{} {letter}: {description}", i.tr("Variant"))
                        });
                        if r.clicked() {
                            chosen = Some((e.path.clone(), *letter));
                        }
                    }
                });
            }
        });
    if let Some((path, letter)) = chosen
        && let Err(e) = state.insert_macro(&path, letter)
    {
        state.status = e;
    }
}

/// The variants of macro file `file` with their previews, for the graphical preview.
pub(crate) fn variant_tiles(state: &mut AppState, ui: &mut egui::Ui, file: &Path) {
    let i = state.i18n.clone();
    ui.label(egui::RichText::new(file.display().to_string()).small());
    let variants = match macro_file::variants(file) {
        Ok(v) => v,
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
            return;
        }
    };
    let tile = state.settings.int("user.gui.preview_tile_width") as f32;
    let several = variants.len() > 1;
    let mut delete = None;
    ui.horizontal_wrapped(|ui| {
        for v in variants {
            let shown = ui.vertical(|ui| {
                ui.set_width(tile);
                match state.macro_preview(ui.ctx(), file, v.letter) {
                    Some(t) => {
                        ui.add(egui::Image::from_texture((
                            t,
                            egui::vec2(tile, tile * 0.71),
                        )));
                    }
                    None => {
                        ui.weak(i.tr("No preview"));
                    }
                }
                ui.label(format!("{} {}", i.tr("Variant"), v.letter));
            });
            if several {
                shown
                    .response
                    .interact(egui::Sense::click())
                    .context_menu(|ui| {
                        // The second menu is the question: the file has no undo.
                        ui.menu_button(i.tr("Delete variant"), |ui| {
                            if ui
                                .button(i.tr("Delete it from the file for good"))
                                .clicked()
                            {
                                delete = Some(v.letter);
                                ui.close();
                            }
                        });
                    });
            }
        }
    });
    if let Some(letter) = delete
        && let Err(e) = state.delete_macro_variant(file, letter)
    {
        state.status = e;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::identifier::Block;
    use seized_core::value::Value;
    use seized_geom::pt;

    #[test]
    fn a_saved_macro_is_inserted_with_new_dts_and_its_variants_ask_before_overwriting() {
        // MAC-001 AC: variants A and B under one name; re-saving A asks to overwrite. T6.1
        // AC: an inserted macro gets new DTs; each click inserts it again (ADR-0086).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let coil = s
            .place_symbol(
                page,
                pt(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [coil].into_iter().collect();
        s.macros_dir = tmp.path().join("macros");
        s.ask_save_macro().unwrap();
        let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
            panic!("the Save as dialog")
        };
        assert_eq!((d.kind, d.letter), (Kind::Window, 'A'));
        d.name = "Coil".into();
        s.save_macro(&d, false).unwrap();
        d.letter = 'B';
        d.description = "second".into();
        s.save_macro(&d, false).unwrap();
        d.letter = 'A';
        assert_eq!(s.save_macro(&d, false), Err(SaveError::Exists('A')));
        s.save_macro(&d, true).unwrap();
        let path = macro_file::path_of(&s.macros_dir, "Coil", Kind::Window);
        let letters: Vec<char> = macro_file::variants(&path)
            .unwrap()
            .iter()
            .map(|v| v.letter)
            .collect();
        assert_eq!(letters, ['A', 'B']);
        // The next Save as presets the folder, name and kind used last.
        s.ask_save_macro().unwrap();
        let Some(Dialog::SaveMacro(again)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(again.name, "Coil");
        // Inserted twice: new objects with new DTs, marked with their insertion.
        s.insert_macro(&path, 'A').unwrap();
        assert!(matches!(s.tools.active, crate::tools::Tool::Place { .. }));
        let functions = |s: &AppState| -> Vec<Object> {
            s.session()
                .unwrap()
                .doc
                .of_class(seized_core::function::CLASS)
                .filter(|o| o.parent == Some(page))
                .cloned()
                .collect()
        };
        // Clicks: the handle goes to each point; the tool stays for the next.
        s.pick_point(page, pt(150.0, 200.0), false).unwrap();
        assert!(
            matches!(s.tools.active, crate::tools::Tool::Place { anchor, .. } if anchor == pt(150.0, 200.0)),
            "a macro is placed until cancelled, from the last insertion"
        );
        s.pick_point(page, pt(250.0, 200.0), false).unwrap();
        assert!(s.inserting.is_some());
        let all = functions(&s);
        assert_eq!(all.len(), 3);
        let mut dts: Vec<String> = all
            .iter()
            .map(|o| o.text(Block::Device.key()).to_string())
            .collect();
        dts.sort();
        assert_eq!(dts, ["K1", "K2", "K3"]);
        let ids: Vec<&str> = all
            .iter()
            .filter(|o| o.id != coil)
            .map(|o| o.text(seized_core::macros::FUNCTION_MACRO_KEY))
            .collect();
        assert!(ids.iter().all(|i| !i.is_empty()));
        assert_ne!(ids[0], ids[1], "each insertion its own macro ID");
        // At the picked point: the handle (the coil's lower left) goes there.
        let placed = all
            .iter()
            .find(|o| o.text(Block::Device.key()) == "K2")
            .and_then(|o| graphics::shape_of(o))
            .map(Shape::bounds)
            .unwrap();
        assert!((placed.min.x - 150.0).abs() < 1e-6, "{placed:?}");
        s.tools.cancel();
        // MAC-013: Define handle picks a point; the dialog returns with it.
        s.element_selection.page = Some(page);
        s.element_selection.ids = [coil].into_iter().collect();
        s.ask_save_macro().unwrap();
        let Some(Dialog::SaveMacro(d)) = s.dialog.take() else {
            panic!()
        };
        s.define_macro_handle(*d);
        assert!(matches!(s.tools.active, crate::tools::Tool::BasePoint));
        s.pick_point(page, pt(10.0, 20.0), false).unwrap();
        let Some(Dialog::SaveMacro(d)) = s.dialog.take() else {
            panic!("the dialog returns")
        };
        assert_eq!(d.handle, pt(10.0, 20.0));
        assert!(s.base_point.is_none(), "not the page's base point");
        // To page scale: a 10 mm line saved from a 1:1 page keeps its apparent size on a
        // graphics page at 1:2, so it is 20 mm there.
        let (_, line) = graphics::new_element(
            page,
            Shape::Line {
                a: pt(0.0, 0.0),
                b: pt(10.0, 0.0),
            },
        );
        let seized_core::command::Change::Insert(l) = &line else {
            panic!()
        };
        let line_id = l.id;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("line", vec![line])
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [line_id].into_iter().collect();
        s.ask_save_macro().unwrap();
        let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.name = "Line".into();
        assert!(d.to_page_scale);
        s.save_macro(&d, false).unwrap();
        let big = s
            .create_page("2", seized_core::PageType::Graphics, "", "", "")
            .unwrap();
        s.set_property(
            &[big],
            "scale",
            0,
            Some(seized_core::value::Value::Dec(2.0)),
        )
        .unwrap();
        s.open_page(big);
        let line_macro = macro_file::path_of(&s.macros_dir, "Line", Kind::Window);
        s.insert_macro(&line_macro, 'A').unwrap();
        s.pick_point(big, pt(100.0, 100.0), false).unwrap();
        let doc = &s.session().unwrap().doc;
        let shape = graphics::elements(doc, big)
            .into_iter()
            .find_map(|o| graphics::shape_of(o).cloned())
            .unwrap();
        assert_eq!(
            shape,
            Shape::Line {
                a: pt(100.0, 100.0),
                b: pt(120.0, 100.0)
            }
        );
    }

    #[test]
    fn the_collection_follows_its_exceptions_and_a_macros_part_stays_out_of_the_store() {
        // DEV-013 AC: an excluded subfolder's macros leave the Window macros folder. MD-010
        // AC: a macro with a part brings the device's part reference, not the part: the
        // project's parts store lacks it until Update.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(&tmp.path().join("a"), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let coil = s
            .place_symbol(
                page,
                pt(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let mut central = seized_core::object::Document::new();
        let db = seized_core::parts::new_database("C");
        let root = db.id;
        central.insert(db);
        let (_, seized_core::command::Change::Insert(p)) =
            seized_core::parts::new_part(&central, root, "P1", "").unwrap()
        else {
            panic!()
        };
        central.insert(p);
        let doc = &s.session().unwrap().doc;
        let mut c = seized_core::part_reference::store_parts(
            doc,
            &central,
            &[("P1".to_string(), String::new())],
        )
        .unwrap();
        c.extend(
            seized_core::part_reference::set_rows(
                doc,
                coil,
                &[seized_core::part_reference::Row::new("P1", "")],
            )
            .unwrap(),
        );
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("part", c)
            .unwrap();
        // Through its setting: changing any setting reads the folders from them again.
        s.set_setting(
            DIR_SETTING,
            Value::Text(tmp.path().join("macros").display().to_string()),
        )
        .unwrap();
        assert_eq!(s.macros_dir, tmp.path().join("macros"));
        let save = |s: &mut AppState, name: &str, dir: &Path| {
            s.element_selection.page = Some(page);
            s.element_selection.ids = [coil].into_iter().collect();
            s.ask_save_macro().unwrap();
            let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
                panic!()
            };
            d.name = name.into();
            d.dir = dir.display().to_string();
            s.save_macro(&d, false).unwrap();
        };
        let macros = s.macros_dir.clone();
        save(&mut s, "Coil", &macros);
        save(&mut s, "Generated", &macros.join("generated"));
        let names = |s: &mut AppState| -> Vec<String> {
            let mut v: Vec<String> = s.macro_entries().iter().map(|e| e.name.clone()).collect();
            v.sort();
            v
        };
        assert_eq!(names(&mut s), ["Coil", "Generated"]);
        s.set_setting(
            "user.macros.collection.exclude",
            Value::Text("generated".into()),
        )
        .unwrap();
        s.update_macro_collection();
        assert_eq!(names(&mut s), ["Coil"]);
        // Inserted into another project: the part reference comes along, the part does not.
        s.create_project(&tmp.path().join("b"), "Q").unwrap();
        let other = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let path = macro_file::path_of(&macros, "Coil", Kind::Window);
        s.insert_macro(&path, 'A').unwrap();
        s.pick_point(other, pt(100.0, 100.0), false).unwrap();
        let doc = &s.session().unwrap().doc;
        let inserted = doc
            .of_class(seized_core::function::CLASS)
            .find(|o| o.parent == Some(other))
            .unwrap();
        let rows = seized_core::part_reference::rows(doc, inserted.id);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].number, "P1");
        assert!(
            seized_core::part_reference::stored(doc, "P1", "").is_none(),
            "not stored until Update"
        );
    }

    #[test]
    fn a_full_circle_with_ctrl_cycles_the_variant() {
        // MAC-015: holding Ctrl and circling the cursor cycles the variants.
        let mut c = Circling::default();
        assert!(!c.step(pt(0.0, 0.0)), "where Ctrl went down");
        let mut turns = 0;
        // Two turns and a bit: a turn summed of steps may fall a rounding short of 360°.
        for k in 0..=52 {
            let a = f64::from(k) * std::f64::consts::TAU / 24.0;
            if c.step(pt(10.0 * a.cos(), 10.0 * a.sin())) {
                turns += 1;
            }
        }
        assert_eq!(turns, 2, "two turns, two steps");
        // Moving to and fro is no circle.
        let mut c = Circling::default();
        c.step(pt(0.0, 0.0));
        assert!((0..50).all(|k| !c.step(pt(10.0, if k % 2 == 0 { 1.0 } else { -1.0 }))));
    }

    #[test]
    fn the_macro_being_placed_switches_to_its_next_variant() {
        // MAC-015: the variant cycles in place, A to B and back.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let coil = s
            .place_symbol(
                page,
                pt(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [coil].into_iter().collect();
        s.macros_dir = tmp.path().join("macros");
        s.ask_save_macro().unwrap();
        let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.name = "Coil".into();
        s.save_macro(&d, false).unwrap();
        d.letter = 'B';
        s.save_macro(&d, false).unwrap();
        let path = macro_file::path_of(&s.macros_dir, "Coil", Kind::Window);
        s.insert_macro(&path, 'A').unwrap();
        let letter = |s: &AppState| match &s.inserting.as_ref().unwrap().kind {
            InsertKind::Macro { letter, .. } => *letter,
            InsertKind::Drawing => panic!(),
        };
        s.cycle_macro_variant().unwrap();
        assert_eq!(letter(&s), 'B');
        s.cycle_macro_variant().unwrap();
        assert_eq!(letter(&s), 'A');
    }

    #[test]
    fn page_macros_insert_their_pages_one_dialog_each() {
        // T6.3 AC (MAC-013): pages 1–3 saved as a page macro insert as three pages; three
        // page macros give three structure adaptation dialogs and three page sets.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut first = None;
        for name in ["1", "2", "3"] {
            let p = s
                .create_page(name, seized_core::PageType::SchematicMultiLine, "", "", "")
                .unwrap();
            first.get_or_insert(p);
        }
        let first = first.unwrap();
        s.place_symbol(
            first,
            pt(60.0, 200.0),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        s.macros_dir = tmp.path().join("macros");
        s.selected_page = Some(first);
        s.extra_selection.clear();
        s.ask_save_page_macro().unwrap();
        let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(d.kind, Kind::Page);
        d.name = "Motor pages".into();
        d.page_count = 3;
        s.save_macro(&d, false).unwrap();
        let path = macro_file::path_of(&s.macros_dir, "Motor pages", Kind::Page);
        let pages = |s: &AppState| {
            s.session()
                .unwrap()
                .doc
                .of_class(seized_core::props::class::PAGE)
                .count()
        };
        assert_eq!(pages(&s), 3);
        s.insert_page_macros(vec![path.clone(), path.clone(), path])
            .unwrap();
        for set in 0..3 {
            let Some(Dialog::PastePages(mut d)) = s.dialog.take() else {
                panic!("a dialog for macro {set}")
            };
            assert_eq!(d.rows.len(), 3, "three pages each");
            for (k, r) in d.rows.iter_mut().enumerate() {
                r.name = format!("{}", 10 * (set + 1) + k);
            }
            d.overwrite = false;
            s.paste_pages(&d).unwrap();
        }
        assert!(s.dialog.is_none(), "no more macros waiting");
        assert_eq!(pages(&s), 3 + 9);
        // The pages name the macro they came from; the component came along with a new DT.
        let doc = &s.session().unwrap().doc;
        let ten = doc
            .of_class(seized_core::props::class::PAGE)
            .find(|p| seized_core::page::PageRef(p).name() == "10")
            .unwrap();
        assert_eq!(
            ten.text(seized_core::macros::PAGE_MACRO_NAME_KEY),
            "Motor pages"
        );
        assert_eq!(
            doc.of_class(seized_core::function::CLASS)
                .filter(|f| f.parent == Some(ten.id))
                .count(),
            1
        );
    }

    #[test]
    fn exchanging_a_placed_macros_variant_keeps_its_dts() {
        // T6.4 AC (MAC-010): a placed macro switched from variant A to B keeps its device
        // tags while its symbols follow B; Update brings the file's content again.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.macros_dir = tmp.path().join("macros");
        let save = |s: &mut AppState, variant: seized_core::symbol::VariantName, letter: char| {
            let coil = s
                .place_symbol(page, pt(60.0, 200.0), "IEC_Symbol", 1, variant)
                .unwrap();
            s.element_selection.page = Some(page);
            s.element_selection.ids = [coil].into_iter().collect();
            s.ask_save_macro().unwrap();
            let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
                panic!()
            };
            d.name = "Coil".into();
            d.letter = letter;
            s.save_macro(&d, false).unwrap();
            s.element_selection.ids = [coil].into_iter().collect();
            s.delete_elements().unwrap();
        };
        save(&mut s, seized_core::symbol::VariantName::A, 'A');
        save(&mut s, seized_core::symbol::VariantName::B, 'B');
        let path = macro_file::path_of(&s.macros_dir, "Coil", Kind::Window);
        s.insert_macro(&path, 'A').unwrap();
        s.pick_point(page, pt(150.0, 150.0), false).unwrap();
        s.tools.cancel();
        let placed = |s: &AppState| -> Vec<Object> {
            s.session()
                .unwrap()
                .doc
                .of_class(seized_core::function::CLASS)
                .filter(|o| o.parent == Some(page))
                .cloned()
                .collect()
        };
        let before = placed(&s);
        assert_eq!(before.len(), 1);
        let dt = before[0].text(Block::Device.key()).to_string();
        assert!(!dt.is_empty());
        let variant = |o: &Object| o.text(seized_core::component::VARIANT_KEY).to_string();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [before[0].id].into_iter().collect();
        s.ask_exchange_macro_variant().unwrap();
        let Some(Dialog::ExchangeMacro(d)) = s.dialog.take() else {
            panic!("two variants: the dialog")
        };
        assert_eq!(d.letter, 'A');
        s.exchange_macro_variant(d.element, Some('B')).unwrap();
        let after = placed(&s);
        assert_eq!(after.len(), 1, "replaced, not added");
        assert_ne!(after[0].id, before[0].id);
        assert_eq!(after[0].text(Block::Device.key()), dt, "the DT stays");
        assert_eq!(variant(&after[0]), "B", "the symbol follows B");
        assert_eq!(
            seized_core::component::insertion_point(&after[0]),
            seized_core::component::insertion_point(&before[0]),
            "at the same place"
        );
        // Update from the file: the variant it has now, again.
        s.exchange_macro_variant(after[0].id, None).unwrap();
        let updated = placed(&s);
        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].text(Block::Device.key()), dt);
        assert_eq!(variant(&updated[0]), "B");
    }

    #[test]
    fn a_macros_missing_library_is_taken_by_position_or_reported() {
        // DEV-019: a library the project lacks by name comes from the same position of the
        // target's list; with none there, the component keeps the name (a red X) and the
        // libraries are reported with their positions.
        let mut objects = vec![Object::new(seized_core::function::CLASS)];
        objects[0].props.insert_raw(
            seized_core::component::LIBRARY_KEY,
            0,
            Value::Text("Old_Lib".into()),
        );
        let mut first = objects.clone();
        let missing = seized_core::macros::remap_libraries(
            &mut first,
            &["Base".into(), "Old_Lib".into()],
            &["Base".into(), "New_Lib".into()],
        );
        assert!(missing.is_empty());
        assert_eq!(
            first[0].text(seized_core::component::LIBRARY_KEY),
            "New_Lib"
        );
        let missing = seized_core::macros::remap_libraries(
            &mut objects,
            &["Base".into(), "Old_Lib".into()],
            &["Base".into()],
        );
        assert_eq!(missing, ["Old_Lib (2)"]);
        assert_eq!(
            objects[0].text(seized_core::component::LIBRARY_KEY),
            "Old_Lib"
        );
    }

    #[test]
    fn a_component_without_its_symbol_shows_a_red_x() {
        // DEV-019 AC: a symbol macro in a project missing its library: a red X.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let coil = s
            .place_symbol(
                page,
                pt(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let red = |s: &AppState| {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .filter(|it| {
                    it.id == coil && it.format.color == seized_io::scene::MISSING_SYMBOL_COLOR
                })
                .count()
        };
        assert_eq!(red(&s), 0);
        // As a macro brings it: the library is read-only in the editor.
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system(
                "library",
                vec![seized_core::command::Change::set(
                    coil,
                    seized_core::component::LIBRARY_KEY,
                    Value::Text("Missing_Library".into()),
                )],
            )
            .unwrap();
        assert_eq!(red(&s), 2, "two strokes of an X");
    }

    fn exact_definition(group: &str) -> String {
        seized_core::function_definitions::library()
            .definitions
            .iter()
            .find(|d| !d.general && !d.deprecated && d.key.contains(group))
            .unwrap()
            .key
            .clone()
    }

    /// A project with a parts database holding part K (no templates) whose schematic macro
    /// "Dev" is one device: a coil (main) and a NO contact 13/14 under one DT; part Q has
    /// no macro. Returns the state, K and Q.
    fn part_with_macro(tmp: &Path) -> (crate::actions::tests::Checked, ObjectId, ObjectId) {
        part_with_assigned_macro(tmp, &seized_core::parts_data::Assignments::default())
    }

    /// [`part_with_macro`] with `assign` as the macro's parts data assignment, its objects
    /// named by the placed coil's id (`OBJ_COIL`) and contact's (`OBJ_CONTACT`), which this
    /// replaces.
    fn part_with_assigned_macro(
        tmp: &Path,
        assign: &seized_core::parts_data::Assignments,
    ) -> (crate::actions::tests::Checked, ObjectId, ObjectId) {
        use seized_core::command::Change;
        use seized_core::function;
        let mut s = test_state(tmp);
        s.create_project(tmp, "P").unwrap();
        s.create_parts_database(&tmp.join("Parts")).unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.selected_page = Some(page);
        s.set_setting(
            DIR_SETTING,
            Value::Text(tmp.join("macros").display().to_string()),
        )
        .unwrap();
        let a = seized_core::symbol::VariantName::A;
        let coil = s
            .place_symbol(page, pt(60.0, 200.0), "IEC_Symbol", 1, a)
            .unwrap();
        let contact = s
            .place_symbol(page, pt(120.0, 200.0), "IEC_Symbol", 4, a)
            .unwrap();
        // The symbols' definitions may be general ones, which make no template.
        let mut changes = vec![
            Change::set(
                coil,
                function::DEFINITION_KEY,
                Value::Text(exact_definition("/coil/coil_2")),
            ),
            Change::set(
                contact,
                function::DEFINITION_KEY,
                Value::Text(exact_definition("/no_contact/no_contact_2")),
            ),
            Change::set(contact, function::MAIN_KEY, Value::Bool(false)),
            // PART-023: the DT ID positions of an assembly name.
            Change::set(contact, "dt_id", Value::Text("C".into())),
        ];
        let doc = &s.session().unwrap().doc;
        assert!(function::Function(doc.get(coil).unwrap()).is_main());
        for b in seized_core::identifier::DEVICE_BLOCKS {
            changes.push(Change::set(
                contact,
                b.key(),
                Value::Text(doc.get(coil).unwrap().text(b.key()).to_string()),
            ));
        }
        for (slot, d) in [(1, "13"), (2, "14")] {
            changes.push(Change::SetProp {
                id: contact,
                key: seized_core::symbol::POINT_DESIGNATION.into(),
                slot,
                value: Some(Value::Text(d.into())),
            });
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("device", changes)
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [coil, contact].into_iter().collect();
        s.ask_save_macro().unwrap();
        let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.name = "Dev".into();
        d.dir = s.macros_dir.display().to_string();
        let stand_in = std::collections::HashMap::from([(OBJ_COIL, coil), (OBJ_CONTACT, contact)]);
        d.parts_data = assign.remapped(&stand_in);
        s.save_macro(&d, false).unwrap();
        s.element_selection.ids = [coil, contact].into_iter().collect();
        s.delete_elements().unwrap();
        let db = s.parts.as_mut().unwrap();
        let root = db.root;
        let (with, c) = seized_core::parts::new_part(&db.session.doc, root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let (without, c) = seized_core::parts::new_part(&db.session.doc, root, "Q", "").unwrap();
        db.session.commit("q", vec![c]).unwrap();
        db.session
            .commit(
                "macro",
                vec![Change::set(
                    with,
                    seized_core::part_macro::SCHEMATIC_KEY,
                    Value::Text("Dev.sschwm".into()),
                )],
            )
            .unwrap();
        (s, with, without)
    }

    const OBJ_COIL: ObjectId = ObjectId(uuid::Uuid::from_u128(1));
    const OBJ_CONTACT: ObjectId = ObjectId(uuid::Uuid::from_u128(2));

    #[test]
    fn the_parts_data_assignment_fills_the_inserted_device() {
        // MAC-014 AC: the part description assigned to a function's text: inserting the
        // device fills the text from the part. The contact's technical characteristics
        // take the part's free property padded to three digits.
        use seized_core::parts_data::{Assignments, Element};
        let mut a = Assignments::default();
        a.set(
            OBJ_COIL,
            seized_core::function::FUNCTION_TEXT_KEY,
            0,
            vec![Element::part("part.description")],
        );
        a.set(
            OBJ_CONTACT,
            seized_core::function::FUNCTION_TEXT_KEY,
            0,
            vec![
                Element::Text {
                    text: "No. ".into(),
                },
                Element::Part {
                    key: seized_core::parts::NUMBER_KEY.into(),
                    slot: 0,
                    digits: 4,
                    filler: '_',
                },
            ],
        );
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, part, _) = part_with_assigned_macro(tmp.path(), &a);
        let page = s.selected_page.unwrap();
        let db = s.parts.as_mut().unwrap();
        db.session
            .commit(
                "description",
                vec![seized_core::command::Change::set(
                    part,
                    "part.description",
                    Value::MlText(seized_core::value::MlText::single(
                        seized_core::value::Lang::new("en"),
                        "Contactor",
                    )),
                )],
            )
            .unwrap();
        s.insert_device("K", "").unwrap();
        s.pick_point(page, pt(100.0, 100.0), false).unwrap();
        let doc = &s.session().unwrap().doc;
        let text = |main: bool| {
            let f = doc
                .of_class(seized_core::function::CLASS)
                .filter(|o| o.parent == Some(page))
                .find(|o| seized_core::function::Function(o).is_main() == main)
                .unwrap();
            f.get(seized_core::function::FUNCTION_TEXT_KEY)
                .and_then(Value::as_ml)
                .and_then(|m| m.get_exact(&seized_core::value::Lang::new("en")))
                .unwrap_or("")
                .to_string()
        };
        assert_eq!(text(true), "Contactor");
        assert_eq!(text(false), "No. ___K");
    }

    #[test]
    fn assign_function_templates_reads_the_parts_macro() {
        // PART-021 AC: Assign on a part whose macro has one main function creates its
        // templates, the main function first, then the following ones; a part without a
        // macro is refused with a system message and keeps its templates.
        use seized_core::function_template as ft;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, with, without) = part_with_macro(tmp.path());
        assert_eq!(s.assign_function_templates(&[with, without]).unwrap(), 1);
        let doc = &s.parts.as_ref().unwrap().session.doc;
        let list = ft::templates(doc, with);
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0].text(ft::DEFINITION_KEY),
            exact_definition("/coil/coil_2")
        );
        assert_eq!(ft::designations(list[1]), vec![(1, "13"), (2, "14")]);
        assert!(ft::templates(doc, without).is_empty());
        let logged = s
            .system_log
            .as_ref()
            .unwrap()
            .entries(None)
            .unwrap()
            .into_iter()
            .any(|e| e.text.starts_with("Q") && e.text.contains("No schematic macro"));
        assert!(logged);
    }

    #[test]
    fn generating_a_device_considers_its_macro() {
        // DEV-060: New device in a navigator. A part without templates gets its macro's
        // main function only; with "Consider macro when generating devices" on, every
        // function of the macro's device, unplaced, independent of the templates.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, _) = part_with_macro(tmp.path());
        let unplaced = |s: &AppState, ids: &[ObjectId]| {
            let doc = &s.session().unwrap().doc;
            ids.iter()
                .all(|f| seized_core::device_insert::unplaced(doc, *f))
        };
        let off = s.generate_device("K", "", &[], false).unwrap();
        assert_eq!(off.len(), 1);
        s.set_setting(
            crate::device_insert_ui::CONSIDER_MACRO_SETTING,
            Value::Bool(true),
        )
        .unwrap();
        let on = s.generate_device("K", "", &[], false).unwrap();
        assert_eq!(on.len(), 2);
        assert!(unplaced(&s, &on));
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.get(on[1])
                .unwrap()
                .props
                .get(seized_core::symbol::POINT_DESIGNATION, 1),
            Some(&Value::Text("13".into()))
        );
    }

    #[test]
    fn a_new_plc_card_takes_its_macros_functions_over_its_templates() {
        // PLC-016: New device of a card whose part has a multi-line macro: the templates
        // the macro matches become unplaced functions with its data, the macro's other
        // functions too; a template it does not match stays free.
        use seized_core::command::Change;
        use seized_core::function_template as ft;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, card, _) = part_with_macro(tmp.path());
        let plc_box = seized_core::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == seized_core::function_definitions::ReportRole::PlcBox
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone();
        let contact = exact_definition("/no_contact/no_contact_2");
        let db = s.parts.as_mut().unwrap();
        for (key, points) in [
            (&plc_box, &[][..]),
            (&contact, &["13", "14"][..]),
            (&contact, &["23", "24"][..]),
        ] {
            let (t, c) = ft::add(&db.session.doc, card, key).unwrap();
            db.session.commit("t", vec![c]).unwrap();
            let c: Vec<Change> = points
                .iter()
                .enumerate()
                .map(|(n, d)| Change::SetProp {
                    id: t,
                    key: ft::DESIGNATIONS_KEY.into(),
                    slot: n as u16 + 1,
                    value: Some(Value::Text((*d).into())),
                })
                .collect();
            if !c.is_empty() {
                db.session.commit("d", c).unwrap();
            }
        }
        let made = s.generate_device("K", "", &[], false).unwrap();
        let doc = &s.session().unwrap().doc;
        let definitions: Vec<&str> = made
            .iter()
            .map(|f| seized_core::function::Function(doc.get(*f).unwrap()).definition_key())
            .collect();
        assert_eq!(
            definitions,
            [
                plc_box.as_str(),
                contact.as_str(),
                exact_definition("/coil/coil_2").as_str()
            ]
        );
        assert_eq!(
            doc.get(made[1])
                .unwrap()
                .props
                .get(seized_core::symbol::POINT_DESIGNATION, 1),
            Some(&Value::Text("13".into()))
        );
    }

    #[test]
    fn an_assembly_through_its_macro_puts_its_positions_on_the_devices() {
        // PART-023: inserted through its macro, an assembly goes on the main function and
        // its position with DT ID C on the macro's device with that DT ID.
        use seized_core::command::Change;
        use seized_core::format::Choice;
        use seized_core::part_structure as ps;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, _) = part_with_macro(tmp.path());
        let page = s.selected_page.unwrap();
        let db = s.parts.as_mut().unwrap();
        let root = db.root;
        let (lamp, c) = seized_core::parts::new_part(&db.session.doc, root, "LAMP", "").unwrap();
        db.session.commit("lamp", vec![c]).unwrap();
        let (asm, c) = seized_core::parts::new_part(&db.session.doc, root, "ASM", "").unwrap();
        db.session.commit("asm", vec![c]).unwrap();
        let (_, c) = ps::POSITIONS.add(
            &db.session.doc,
            asm,
            &[
                (ps::POS_PART_KEY, Value::Text("LAMP".into())),
                (ps::POS_DT_ID_KEY, Value::Text("C".into())),
            ],
        );
        db.session
            .commit(
                "assembly",
                vec![
                    c,
                    Change::set(
                        asm,
                        seized_core::parts::RECORD_TYPE_KEY,
                        Value::Int(seized_core::parts::RecordType::Assembly.code()),
                    ),
                    Change::set(
                        asm,
                        seized_core::part_macro::SCHEMATIC_KEY,
                        Value::Text("Dev.sschwm".into()),
                    ),
                ],
            )
            .unwrap();
        assert!(db.session.doc.get(lamp).is_some());
        s.insert_device("ASM", "").unwrap();
        s.pick_point(page, pt(100.0, 100.0), false).unwrap();
        let doc = &s.session().unwrap().doc;
        let numbers = |dt_id: Option<&str>| {
            let f = doc
                .of_class(seized_core::function::CLASS)
                .filter(|o| o.parent == Some(page))
                .find(|o| match dt_id {
                    Some(id) => o.text("dt_id") == id,
                    None => seized_core::function::Function(o).is_main(),
                })
                .unwrap();
            seized_core::part_reference::rows(doc, f.id)
                .into_iter()
                .map(|r| r.number)
                .collect::<Vec<_>>()
        };
        assert_eq!(numbers(None), ["ASM"]);
        assert_eq!(numbers(Some("C")), ["LAMP"]);
        assert!(seized_core::part_reference::stored(doc, "LAMP", "").is_some());
    }

    #[test]
    fn a_part_goes_in_as_the_macro_of_the_preferred_standard() {
        // MAC-012 AC: a part with a general and an NFPA (inch) macro, preferred standard
        // NFPA inch: placing the part inserts the NFPA macro; with none set, the general
        // one. PART-014: the inserted device carries the part.
        use seized_core::part_macro as pm;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.selected_page = Some(page);
        // Through its setting: applying settings reads the folders from them again.
        s.set_setting(
            DIR_SETTING,
            Value::Text(tmp.path().join("macros").display().to_string()),
        )
        .unwrap();
        for (name, variant) in [
            ("General", seized_core::symbol::VariantName::A),
            ("Nfpa", seized_core::symbol::VariantName::B),
        ] {
            let coil = s
                .place_symbol(page, pt(60.0, 200.0), "IEC_Symbol", 1, variant)
                .unwrap();
            s.element_selection.page = Some(page);
            s.element_selection.ids = [coil].into_iter().collect();
            s.ask_save_macro().unwrap();
            let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
                panic!()
            };
            d.name = name.into();
            d.dir = s.macros_dir.display().to_string();
            s.save_macro(&d, false).unwrap();
            s.element_selection.ids = [coil].into_iter().collect();
            s.delete_elements().unwrap();
        }
        let db = s.parts.as_mut().unwrap();
        let root = db.root;
        let (part, c) = seized_core::parts::new_part(&db.session.doc, root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let (nfpa_key, _) = pm::Standard::NfpaInch.keys();
        db.session
            .commit(
                "macros",
                vec![
                    seized_core::command::Change::set(
                        part,
                        pm::SCHEMATIC_KEY,
                        Value::Text("General.sschwm".into()),
                    ),
                    seized_core::command::Change::set(
                        part,
                        &nfpa_key,
                        Value::Text("Nfpa.sschwm".into()),
                    ),
                ],
            )
            .unwrap();
        let chosen = |s: &AppState| {
            s.part_macro("K", "")
                .map(|(f, _)| f.file_stem().unwrap().to_string_lossy().to_string())
        };
        assert_eq!(chosen(&s).as_deref(), Some("General"));
        s.set_setting(pm::STANDARD_SETTING, Value::Text("nfpa_inch".into()))
            .unwrap();
        assert_eq!(chosen(&s).as_deref(), Some("Nfpa"));
        assert!(s.part_macro("K", "").unwrap().0.is_file());
        s.insert_device("K", "").unwrap();
        assert!(s.inserting.as_ref().is_some_and(|i| i.part.is_some()));
        s.pick_point(page, pt(100.0, 100.0), false).unwrap();
        let doc = &s.session().unwrap().doc;
        let f = doc
            .of_class(seized_core::function::CLASS)
            .find(|o| o.parent == Some(page))
            .unwrap();
        assert_eq!(
            f.text(seized_core::component::VARIANT_KEY),
            "B",
            "the NFPA macro"
        );
        let rows = seized_core::part_reference::rows(doc, f.id);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].number, "K");
        assert!(seized_core::part_reference::stored(doc, "K", "").is_some());
    }
    #[test]
    fn placing_one_contact_of_a_template_group_places_the_group() {
        // FUN-028 AC: placing one contact of a template group through the macro places
        // all group members; they keep their data, no copies are added, the command ends.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.selected_page = Some(page);
        s.set_setting(
            DIR_SETTING,
            Value::Text(tmp.path().join("macros").display().to_string()),
        )
        .unwrap();
        let contacts: Vec<ObjectId> = [60.0, 120.0]
            .into_iter()
            .map(|x| {
                s.place_symbol(
                    page,
                    pt(x, 200.0),
                    "IEC_Symbol",
                    4,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap()
            })
            .collect();
        s.set_property(
            &contacts,
            seized_core::identifier::Block::Device.key(),
            0,
            Some(Value::Text("K1".into())),
        )
        .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = contacts.iter().copied().collect();
        s.ask_save_macro().unwrap();
        let Some(Dialog::SaveMacro(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.name = "Contacts".into();
        d.dir = s.macros_dir.display().to_string();
        s.save_macro(&d, false).unwrap();
        s.delete_placements(&contacts).unwrap();
        let group: Vec<seized_core::command::Change> = contacts
            .iter()
            .map(|id| {
                seized_core::command::Change::set(
                    *id,
                    seized_core::macro_placement::TEMPLATE_GROUP_KEY,
                    Value::Text("1".into()),
                )
            })
            .collect();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("group", group)
            .unwrap();
        let file = s.macros_dir.join("Contacts.sschwm");
        let dialog = s.place_device_dialog(vec![contacts[0]]);
        assert_eq!(dialog.macro_file, None, "no part, no part macro");
        s.place_by_macro(vec![contacts[0]], &file, None).unwrap();
        s.pick_point(page, pt(100.0, 100.0), false).unwrap();
        let doc = &s.session().unwrap().doc;
        for id in &contacts {
            let o = doc.get(*id).unwrap();
            assert_eq!(o.parent, Some(page), "placed");
            assert_eq!(o.text(seized_core::identifier::Block::Device.key()), "K1");
        }
        assert_eq!(
            doc.of_class(seized_core::function::CLASS).count(),
            2,
            "no copies"
        );
        assert!(s.inserting.is_none(), "the command ended");
    }

    /// Templates for part `part`: a coil and the contacts 13/14, 23/24 and 33/34; and macro
    /// "Dev" with a variant B holding contact 23/24 and a variant C holding 33/34 and 43/44.
    /// `b_fits` false draws B's contact as 93/94, which no template has.
    fn templates_and_variants(s: &mut AppState, part: ObjectId, b_fits: bool) {
        use seized_core::command::Change;
        use seized_core::function_template as ft;
        let contact = exact_definition("/no_contact/no_contact_2");
        let db = s.parts.as_mut().unwrap();
        for (key, points) in [
            (exact_definition("/coil/coil_2"), ["", ""]),
            (contact.clone(), ["13", "14"]),
            (contact.clone(), ["23", "24"]),
            (contact.clone(), ["33", "34"]),
        ] {
            let (t, c) = ft::add(&db.session.doc, part, &key).unwrap();
            db.session.commit("t", vec![c]).unwrap();
            for (n, d) in points.iter().enumerate().filter(|(_, d)| !d.is_empty()) {
                db.session
                    .commit(
                        "d",
                        vec![Change::SetProp {
                            id: t,
                            key: ft::DESIGNATIONS_KEY.into(),
                            slot: n as u16 + 1,
                            value: Some(Value::Text((*d).into())),
                        }],
                    )
                    .unwrap();
            }
        }
        let path = s.macros_dir.join("Dev.sschwm");
        let a = macro_file::load(&path, 'A').unwrap();
        let drawn = a
            .objects
            .iter()
            .find(|o| o.text(seized_core::function::DEFINITION_KEY) == contact)
            .unwrap();
        let b = if b_fits { ["23", "24"] } else { ["93", "94"] };
        for (letter, contacts) in [('B', vec![b]), ('C', vec![["33", "34"], ["43", "44"]])] {
            let elements = contacts
                .iter()
                .map(|points| {
                    let mut o = drawn.clone();
                    o.id = ObjectId::new();
                    for (n, d) in points.iter().enumerate() {
                        o.props.insert_raw(
                            seized_core::symbol::POINT_DESIGNATION,
                            n as u16 + 1,
                            Value::Text((*d).into()),
                        );
                    }
                    o
                })
                .collect();
            let mut variant = Variant::new(letter);
            variant.representation = Some(seized_core::function::Representation::MultiLine.code());
            macro_file::save(
                &path,
                NewVariant {
                    name: "Dev",
                    kind: Kind::Window,
                    variant: &variant,
                    elements,
                    dts: &Default::default(),
                    page: None,
                    preview: None,
                },
                false,
            )
            .unwrap();
        }
    }

    /// The first designations of the project's functions except the coils', placed or not.
    fn contacts(s: &AppState, placed: bool) -> Vec<String> {
        let doc = &s.session().unwrap().doc;
        let mut out: Vec<String> = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| seized_core::function::Function(o).is_logical())
            .filter(|o| !seized_core::function::Function(o).is_part_definition())
            .filter(|o| !seized_core::function::Function(o).is_main())
            .filter(|o| seized_core::device_insert::unplaced(doc, o.id) != placed)
            .filter_map(|o| o.props.get(seized_core::symbol::POINT_DESIGNATION, 1))
            .filter_map(Value::as_text)
            .map(str::to_string)
            .collect();
        out.sort();
        out
    }

    #[test]
    fn inserting_a_part_brings_its_other_variants_functions() {
        // FUN-026, DEV-060: with "Consider macro when generating devices" on, variant A is
        // placed and what B and C hold besides comes unplaced, one DT and one undo step;
        // off, the device has what is drawn.
        for on in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let (mut s, part, _) = part_with_macro(tmp.path());
            templates_and_variants(&mut s, part, true);
            s.set_setting(
                crate::device_insert_ui::CONSIDER_MACRO_SETTING,
                Value::Bool(on),
            )
            .unwrap();
            let page = s.selected_page.unwrap();
            s.insert_device("K", "").unwrap();
            assert!(s.inserting.is_some(), "the macro is in hand");
            s.pick_point(page, pt(100.0, 100.0), false).unwrap();
            assert_eq!(contacts(&s, true), ["13"]);
            let more: &[&str] = if on { &["23", "33", "43"] } else { &[] };
            assert_eq!(contacts(&s, false), more);
            let doc = &s.session().unwrap().doc;
            let mut dts: Vec<String> = doc
                .of_class(seized_core::function::CLASS)
                .map(|o| seized_core::function::Function(o).device_key(&s.completion()))
                .map(|k| format!("{k:?}"))
                .collect();
            dts.dedup();
            assert_eq!(dts.len(), 1, "one device: {dts:?}");
            s.tools.cancel();
            s.undo(1).unwrap();
            assert!(contacts(&s, true).is_empty() && contacts(&s, false).is_empty());
        }
    }

    #[test]
    fn a_variant_that_does_not_overlay_the_templates_ends_the_walk() {
        // FUN-026 AC: variants A, B and C where B fails the overlay: A is placed, the
        // extras of B and C are absent.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, part, _) = part_with_macro(tmp.path());
        templates_and_variants(&mut s, part, false);
        s.set_setting(
            crate::device_insert_ui::CONSIDER_MACRO_SETTING,
            Value::Bool(true),
        )
        .unwrap();
        let page = s.selected_page.unwrap();
        s.insert_device("K", "").unwrap();
        s.pick_point(page, pt(100.0, 100.0), false).unwrap();
        assert_eq!(contacts(&s, true), ["13"]);
        assert!(contacts(&s, false).is_empty(), "{:?}", contacts(&s, false));
    }

    #[test]
    fn functions_go_through_the_best_macro_of_their_device() {
        // FUN-028: of the variants of the device's part macros, the one holding most of the
        // functions chosen comes first; FUN-029: N takes the next function, Space starts
        // over.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, part, _) = part_with_macro(tmp.path());
        templates_and_variants(&mut s, part, true);
        s.set_setting(
            crate::device_insert_ui::CONSIDER_MACRO_SETTING,
            Value::Bool(true),
        )
        .unwrap();
        s.set_setting(
            seized_core::function::CONSIDER_DESIGNATIONS_SETTING,
            Value::Bool(true),
        )
        .unwrap();
        let ids = s.generate_device("K", "", &[], false).unwrap();
        let of = |s: &AppState, d: &str| {
            let doc = &s.session().unwrap().doc;
            *ids.iter()
                .find(|f| {
                    doc.get(**f)
                        .unwrap()
                        .props
                        .get(seized_core::symbol::POINT_DESIGNATION, 1)
                        .and_then(Value::as_text)
                        == Some(d)
                })
                .unwrap()
        };
        let (c33, c43) = (of(&s, "33"), of(&s, "43"));
        let dialog = s.place_device_dialog(vec![c33, c43]);
        assert_eq!(dialog.macros[0].letter, 'C');
        assert_eq!(dialog.macros[0].covered, 2);
        s.place_device(&dialog).unwrap();
        let in_hand = |s: &AppState| s.inserting.as_ref().unwrap().targets.clone();
        assert_eq!(in_hand(&s), [c33, c43]);
        s.next_macro_target();
        assert_eq!(in_hand(&s), [c43, c33]);
        s.restart_macro_targets();
        assert_eq!(in_hand(&s), [c33, c43]);
        let page = s.selected_page.unwrap();
        s.pick_point(page, pt(100.0, 100.0), false).unwrap();
        assert_eq!(contacts(&s, true), ["33", "43"]);
        assert!(s.inserting.is_none());
    }

    #[test]
    fn a_device_being_inserted_changes_between_its_macro_and_its_functions() {
        // FUN-029: Backspace with the part's macro in hand offers "Individual functions";
        // Backspace again offers the macro, which then places the functions generated.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, part, _) = part_with_macro(tmp.path());
        templates_and_variants(&mut s, part, true);
        let page = s.selected_page.unwrap();
        s.insert_device("K", "").unwrap();
        let mut d = s.insert_device_options().expect("the macro is in hand");
        assert!(d.macro_file.is_some() && !d.individual && d.ids.is_empty());
        d.individual = true;
        s.place_device(&d).unwrap();
        assert!(s.inserting.is_none());
        assert!(s.inserting_device.is_some() && s.inserting_functions);
        // The library draws only coils in general: its symbol shows the contactor's coil.
        let mut d = s
            .insert_device_options()
            .expect("its functions are in hand");
        assert!(d.individual && d.ids.len() == 4, "{d:?}");
        d.individual = false;
        s.place_device(&d).unwrap();
        s.pick_point(page, pt(100.0, 100.0), false).unwrap();
        assert_eq!(contacts(&s, true), ["13"]);
        assert_eq!(contacts(&s, false), ["23", "33"], "no copies");
    }

    #[test]
    fn a_device_shows_what_will_hang_on_the_cursor() {
        // NEWS-007 AC: a device with a macro previews the section that is attached to the
        // cursor; one with function templates only its DT and connection point designations.
        use crate::device_insert_ui::DevicePreview;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, without) = part_with_macro(tmp.path());
        templates_and_variants(&mut s, without, true);
        let Some(DevicePreview::Macro(file, letter)) = s.device_preview("K", "") else {
            panic!("the part's macro");
        };
        s.insert_device("K", "").unwrap();
        let InsertKind::Macro {
            file: path,
            letter: inserted,
            ..
        } = &s.inserting.as_ref().unwrap().kind
        else {
            panic!("the macro is in hand");
        };
        assert_eq!((path, *inserted), (&file, letter));
        s.tools.cancel();
        let Some(DevicePreview::Functions { dt, functions }) = s.device_preview("Q", "") else {
            panic!("the part's functions");
        };
        assert_eq!(functions.len(), 4);
        assert!(functions[1].1.ends_with("13¦14"), "{}", functions[1].1);
        assert!(functions.iter().all(|(symbol, _)| symbol.is_some()));
        let main = s.generate_device("Q", "", &[], true).unwrap()[0];
        let doc = &s.session().unwrap().doc;
        let made = seized_core::device_tag::shown(doc, doc.get(main).unwrap(), &s.completion());
        assert_eq!(dt, made, "the DT the device gets");
    }
}
