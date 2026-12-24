//! Choosing macro files with a preview (T14.14, MAC-015): what Insert > Macro and Insert
//! page macro open instead of the system's file dialog, which cannot show what a macro
//! holds. It lists the macro collection; a file elsewhere still comes from the file dialog.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::macros::{self, Kind};
use seized_store::macro_collection::Entry;
use seized_store::macro_file;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// What a macro file holds, as the preview shows it (MAC-015).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Details {
    pub source_project: String,
    /// The variant's description; a page macro without one: its first page's.
    pub description: String,
    /// Page macros: how many pages it inserts.
    pub pages: Option<usize>,
    pub letter: Option<char>,
}

impl Details {
    /// What the macro at `path` holds: its first variant's data.
    pub fn read(path: &Path, lang: &seized_core::value::Lang) -> Result<Details, String> {
        let doc = macro_file::read(path)?;
        let variants = macros::variants(&doc);
        let Some(v) = variants.first() else {
            return Err(format!("{} holds no variant", path.display()));
        };
        let mut d = Details {
            source_project: v.source_project.clone(),
            description: v.description.clone(),
            pages: None,
            letter: Some(v.letter),
        };
        if Kind::of_path(path) == Some(Kind::Page) {
            let copies = macros::load_variant(&doc, v.letter)
                .map(|l| macros::page_copies(&l.objects))
                .unwrap_or_default();
            if d.description.trim().is_empty()
                && let Some(first) = copies.first()
            {
                d.description = first
                    .page()
                    .0
                    .get("page_description")
                    .and_then(seized_core::value::Value::as_ml)
                    .and_then(|t| t.get(lang, lang))
                    .unwrap_or_default()
                    .to_string();
            }
            d.pages = Some(copies.len());
        }
        Ok(d)
    }
}

/// The dialog: the kinds of macro offered, those chosen, and the one previewed.
#[derive(Debug, Clone, PartialEq)]
pub struct MacroChoice {
    /// The kinds offered, each with whether it is listed.
    pub kinds: Vec<(Kind, bool)>,
    pub find: String,
    /// In the order they were chosen; page macros are inserted in it.
    pub chosen: Vec<PathBuf>,
    /// The last one clicked.
    pub shown: Option<(PathBuf, Result<Details, String>)>,
    pub error: Option<String>,
}

impl MacroChoice {
    fn new(kinds: &[Kind]) -> MacroChoice {
        MacroChoice {
            kinds: kinds.iter().map(|k| (*k, true)).collect(),
            find: String::new(),
            chosen: Vec::new(),
            shown: None,
            error: None,
        }
    }

    /// Whether several macros can be chosen: pages follow one another, while only one
    /// window or symbol macro hangs on the cursor.
    fn several(&self) -> bool {
        self.kinds.iter().all(|(k, _)| *k == Kind::Page)
    }

    /// Whether `e` is listed: of a kind ticked, its name or folder holding the search text.
    fn lists(&self, e: &Entry) -> bool {
        let needle = self.find.trim().to_lowercase();
        self.kinds.iter().any(|(k, on)| *on && *k == e.kind)
            && (needle.is_empty()
                || e.name.to_lowercase().contains(&needle)
                || e.dir.to_lowercase().contains(&needle))
    }

    /// Chooses `path` and previews it; with `add` it joins or leaves the others.
    pub fn choose(&mut self, path: &Path, add: bool, lang: &seized_core::value::Lang) {
        if add && self.several() {
            match self.chosen.iter().position(|p| p == path) {
                Some(k) => drop(self.chosen.remove(k)),
                None => self.chosen.push(path.to_path_buf()),
            }
        } else {
            self.chosen = vec![path.to_path_buf()];
        }
        if self.shown.as_ref().is_none_or(|(p, _)| p != path) {
            self.shown = Some((path.to_path_buf(), Details::read(path, lang)));
        }
    }
}

impl AppState {
    /// Opens the choice of a window or symbol macro (MAC-001, MAC-015), the last one used
    /// preselected.
    pub fn ask_insert_macro(&mut self) {
        self.open_macro_choice(&[Kind::Window, Kind::Symbol]);
    }

    /// Opens the choice of page macros (MAC-015).
    pub fn ask_insert_page_macros(&mut self) {
        self.open_macro_choice(&[Kind::Page]);
    }

    /// Opens the choice of 3D macros (P3D-044).
    pub fn ask_insert_3d_macro(&mut self) {
        self.open_macro_choice(&[Kind::Layout3d]);
    }

    /// The macro of `kind` used last.
    pub(crate) fn last_macro_of(&self, kind: Kind) -> Option<&Path> {
        let last = match kind {
            Kind::Layout3d => self.last_macro3d.as_ref().map(|(path, _)| path),
            _ => self.last_macro.as_ref(),
        };
        last.map(PathBuf::as_path)
            .filter(|p| Kind::of_path(p) == Some(kind))
    }

    fn open_macro_choice(&mut self, kinds: &[Kind]) {
        let d = self.macro_choice(kinds);
        self.dialog = Some(Dialog::ChooseMacro(Box::new(d)));
    }

    /// A choice of macros of `kinds`, the last one used preselected.
    pub fn macro_choice(&mut self, kinds: &[Kind]) -> MacroChoice {
        // A macro saved a moment ago is offered: the folder is read again.
        self.macro_collection = None;
        let mut d = MacroChoice::new(kinds);
        let last = kinds.iter().find_map(|k| self.last_macro_of(*k));
        if let Some(last) = last.map(Path::to_path_buf).filter(|p| p.is_file()) {
            d.choose(&last, false, &self.lang);
        }
        d
    }

    /// Inserts the macros chosen in `d`: page macros one after another, else the one macro.
    pub fn insert_chosen_macros(&mut self, d: &MacroChoice) -> Result<(), String> {
        if d.several() {
            return self.insert_page_macros(d.chosen.clone());
        }
        let path = d.chosen.first().ok_or("Choose a macro")?;
        self.insert_macro_from(path.clone())
    }
}

/// The dialog; true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut MacroChoice) -> bool {
    match choice_ui(state, ui, i, d, "Insert") {
        Some(true) => match state.insert_chosen_macros(d) {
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

/// The list with its preview, and the button `ok` beside Cancel: `Some(true)` once a macro
/// is chosen, `Some(false)` on Cancel.
pub fn choice_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut MacroChoice,
    ok: &str,
) -> Option<bool> {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find:"));
        ui.add(egui::TextEdit::singleline(&mut d.find).desired_width(180.0))
            .labelled_by(l.id);
        if d.kinds.len() > 1 {
            for (k, on) in &mut d.kinds {
                ui.checkbox(on, i.tr(k.name()));
            }
        }
    });
    let entries: Vec<Entry> = state
        .macro_entries()
        .iter()
        .filter(|e| d.lists(e))
        .cloned()
        .collect();
    let lang = state.lang.clone();
    let mut insert = false;
    ui.horizontal_top(|ui| {
        egui::ScrollArea::vertical()
            .id_salt("macro_choice_list")
            .min_scrolled_height(280.0)
            .max_height(280.0)
            .show(ui, |ui| {
                // The surrounding row would put the entries side by side.
                ui.vertical(|ui| {
                    ui.set_width(420.0);
                    if entries.is_empty() {
                        ui.weak(i.tr("Nothing here"));
                    }
                    for e in &entries {
                        let label = if e.dir.is_empty() {
                            e.name.clone()
                        } else {
                            format!("{}/{}", e.dir, e.name)
                        };
                        let r = ui.selectable_label(d.chosen.contains(&e.path), label);
                        if r.clicked() {
                            let add = ui.input(|x| x.modifiers.command);
                            d.choose(&e.path, add, &lang);
                        }
                        if r.double_clicked() {
                            d.choose(&e.path, false, &lang);
                            insert = true;
                        }
                    }
                });
            });
        // No separator: in a window it takes the height left, which grows with it.
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.set_width(300.0);
            preview(state, ui, i, d);
        });
    });
    if d.several() {
        ui.weak(i.tr("Ctrl and a click chooses several macros."));
    }
    crate::backstage::show_error(ui, &d.error);
    ui.horizontal(|ui| {
        if ui.button(i.tr("Other file…")).clicked() {
            let kind = crate::picker::FileKind::Macro;
            let files = if d.several() {
                state.picker.open_files(&state.macros_dir, kind)
            } else {
                state
                    .picker
                    .open_file(&state.macros_dir, kind)
                    .into_iter()
                    .collect()
            };
            let (fit, other): (Vec<PathBuf>, Vec<PathBuf>) = files.into_iter().partition(|p| {
                Kind::of_path(p).is_some_and(|k| d.kinds.iter().any(|(x, _)| *x == k))
            });
            for (n, p) in fit.iter().enumerate() {
                d.choose(p, n > 0, &lang);
            }
            d.error = (!other.is_empty())
                .then(|| i.tr("The file holds another kind of macro").to_string());
        }
    });
    let answer = match crate::app::ok_cancel(ui, i, ok) {
        None if insert => Some(true),
        a => a,
    };
    if answer == Some(true) && d.chosen.is_empty() {
        d.error = Some(i.tr("Choose a macro").to_string());
        return None;
    }
    answer
}

/// The macro clicked last: its picture, description, source project and number of pages.
fn preview(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &MacroChoice) {
    let Some((path, details)) = &d.shown else {
        ui.weak(i.tr("No preview"));
        return;
    };
    let details = match details {
        Ok(x) => x,
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
            return;
        }
    };
    match details
        .letter
        .and_then(|l| state.macro_preview(ui.ctx(), path, l))
    {
        Some(t) => {
            ui.add(egui::Image::from_texture((t, egui::vec2(280.0, 198.0))));
        }
        None => {
            ui.weak(i.tr("No preview"));
        }
    }
    egui::Grid::new("macro_choice_details")
        .num_columns(2)
        .show(ui, |ui| {
            let mut row = |name: &str, value: String| {
                ui.label(i.tr(name));
                ui.add(egui::Label::new(value).wrap());
                ui.end_row();
            };
            row("Description", details.description.clone());
            row("Source project", details.source_project.clone());
            if let Some(n) = details.pages {
                row("Number of pages", n.to_string());
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn page_macros_are_chosen_with_their_source_and_page_count() {
        // MAC-015: the preview shows source project, description and page count; several
        // macros are inserted one after another, each page naming who inserted it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.macros_dir = tmp.path().join("Macros");
        std::fs::create_dir_all(&s.macros_dir).unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        let t = seized_core::PageType::SchematicMultiLine;
        let ids: Vec<_> = ["1", "2"]
            .iter()
            .map(|n| s.create_page(n, t, "Infeed", "", "").unwrap())
            .collect();
        let mut files = Vec::new();
        for name in ["one", "two"] {
            let path = macro_file::path_of(&s.macros_dir, name, Kind::Page);
            let v = macros::Variant::new('A');
            s.write_page_macro(&ids, &path, name, v, false).unwrap();
            files.push(path);
        }
        s.ask_insert_page_macros();
        let Some(Dialog::ChooseMacro(mut d)) = s.dialog.take() else {
            panic!("the choice opens");
        };
        assert_eq!(s.macro_entries().iter().filter(|e| d.lists(e)).count(), 2);
        d.find = "tw".into();
        assert_eq!(s.macro_entries().iter().filter(|e| d.lists(e)).count(), 1);
        let lang = s.lang.clone();
        d.choose(&files[1], false, &lang);
        d.choose(&files[0], true, &lang);
        let (_, details) = d.shown.clone().unwrap();
        let details = details.unwrap();
        assert_eq!(details.pages, Some(2));
        assert_eq!(details.description, "Infeed");
        assert!(details.source_project.contains('P'));
        assert_eq!(d.chosen, [files[1].clone(), files[0].clone()]);
        s.insert_chosen_macros(&d).unwrap();
        for turn in 3..5 {
            let Some(Dialog::PastePages(mut p)) = s.dialog.take() else {
                panic!("each macro asks for its structure");
            };
            p.overwrite = false;
            for (k, r) in p.rows.iter_mut().enumerate() {
                r.name = format!("{turn}{k}");
            }
            s.paste_pages(&p).unwrap();
            s.next_page_macro().unwrap();
        }
        let user = s.editor();
        let doc = &s.session().unwrap().doc;
        let by: Vec<&str> = doc
            .of_class(seized_core::props::class::PAGE)
            .filter(|p| !ids.contains(&p.id))
            .map(|p| p.text(macros::PAGE_MACRO_INSERTED_BY_KEY))
            .collect();
        assert_eq!(by, vec![user.as_str(); 4]);
        assert!(ids.iter().all(|p| {
            doc.get(*p)
                .unwrap()
                .text(macros::PAGE_MACRO_INSERTED_BY_KEY)
                .is_empty()
        }));
    }

    #[test]
    fn only_one_macro_hangs_on_the_cursor() {
        let mut d = MacroChoice::new(&[Kind::Window, Kind::Symbol]);
        let lang = seized_core::value::Lang::new("en");
        d.choose(Path::new("a.sschwm"), false, &lang);
        d.choose(Path::new("b.sschsm"), true, &lang);
        assert_eq!(d.chosen, [PathBuf::from("b.sschsm")]);
        assert!(d.shown.unwrap().1.is_err(), "a missing file says so");
    }
}
