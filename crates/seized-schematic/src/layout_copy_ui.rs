//! Copying layout spaces in the application (T8.13, ADR-0129; spec P3D-007).

use std::sync::Arc;

use eframe::egui;
use seized_core::identifier::Block;
use seized_core::layout_space::{self as ls, LayoutSpaceCopy, PasteRow};
use seized_core::object::ObjectId;
use seized_geom::model3d::Model;

use crate::element_edit::Copying;
use crate::state::AppState;

/// Cut or copied layout spaces with the models they draw, so they paste into another project
/// too (ADR-0129).
#[derive(Debug, Clone)]
pub struct LayoutClipboard {
    pub copies: Vec<LayoutSpaceCopy>,
    pub models: Vec<(String, Arc<Model>)>,
}

/// What the dialog for pasting asks: a row for each layout space of the clipboard.
#[derive(Debug, Clone, PartialEq)]
pub struct PasteLayouts {
    pub rows: Vec<PasteRow>,
    /// The names count on from the highest one; else as typed.
    pub automatic: bool,
    pub overwrite: bool,
    pub error: Option<String>,
}

/// The layout space navigator's own state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutCopyUi {
    /// The dialog for pasting, open.
    pub pasting: Option<PasteLayouts>,
    /// The navigator's items as a sorted list rather than the tree (P3D-003), with its
    /// preselection (P3D-004).
    pub mode: crate::nav_commands::ListMode,
}

impl AppState {
    fn layout_clipboard_of(&self, ids: &[ObjectId]) -> Result<LayoutClipboard, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let copies: Option<Vec<LayoutSpaceCopy>> = ls::layout_spaces(&p.session.doc)
            .iter()
            .filter(|o| ids.contains(&o.id))
            .map(|o| ls::copy(&p.session.doc, o.id))
            .collect();
        let copies = copies
            .filter(|c| !c.is_empty())
            .ok_or("the layout space no longer exists")?;
        let hashes: std::collections::BTreeSet<String> =
            copies.iter().flat_map(LayoutSpaceCopy::models).collect();
        let mut models = Vec::new();
        for hash in hashes {
            let m = match self.models3d.get(&hash) {
                Some(m) => m.clone(),
                None => Arc::new(seized_store::models::load(&p.path, &hash)?),
            };
            models.push((hash, m));
        }
        Ok(LayoutClipboard { copies, models })
    }

    /// Copy (P3D-007): layout spaces `ids` onto the layout space clipboard.
    pub fn copy_layout_spaces(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        self.layout_clipboard = Some(self.layout_clipboard_of(ids)?);
        Ok(())
    }

    /// Cut (P3D-007): copied, then deleted.
    pub fn cut_layout_spaces(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let clip = self.layout_clipboard_of(ids)?;
        self.delete_layout_spaces(ids)?;
        self.layout_clipboard = Some(clip);
        Ok(())
    }

    /// The rows the dialog starts with, and goes back to with Reset: the names and structure
    /// identifiers of the sources, in the project's structure.
    fn proposed_layouts(&self) -> Result<Vec<PasteRow>, String> {
        let clip = self
            .layout_clipboard
            .as_ref()
            .ok_or("Copy a layout space first")?;
        let shown = &self.page_structure.shown;
        let blocks: Vec<Block> = shown.iter().map(|(b, _)| *b).collect();
        Ok(ls::paste_rows(&clip.copies, &blocks))
    }

    /// Paste (P3D-007): asks for the names and structure identifiers of the copies.
    pub fn ask_paste_layout_spaces(&mut self) -> Result<(), String> {
        self.layout_copy_ui.pasting = Some(PasteLayouts {
            rows: self.proposed_layouts()?,
            automatic: true,
            overwrite: false,
            error: None,
        });
        Ok(())
    }

    /// Pastes the clipboard's layout spaces into the open project as `d` says, their models
    /// stored there first.
    pub fn paste_layout_spaces(&mut self, d: &PasteLayouts) -> Result<Vec<ObjectId>, String> {
        let clip = self
            .layout_clipboard
            .clone()
            .ok_or("Copy a layout space first")?;
        let mode = self.copy_mode();
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let mut rows = d.rows.clone();
        if d.automatic {
            ls::automatic_names(doc, &mut rows);
        }
        let (ids, changes) = ls::paste(doc, p.root, &clip.copies, &rows, d.overwrite, mode)?;
        for (hash, m) in &clip.models {
            seized_store::models::store(&p.path, m)?;
            self.models3d.insert(hash.clone(), m.clone());
        }
        let label = self.i18n.tr("Paste layout space").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        // Overwriting may have replaced the layout space the view showed.
        if let Some(open) = self.view3d.layout_space
            && self.session().is_some_and(|s| s.doc.get(open).is_none())
        {
            self.view3d.close();
        }
        Ok(ids)
    }

    /// OK in the dialog: refused rows keep it open; otherwise the copies are made, after the
    /// insertion mode is asked for where the project wants that.
    fn paste_layouts_as(&mut self, mut d: PasteLayouts) {
        let checked = self.project.as_ref().map(|p| {
            let doc = &p.session.doc;
            let mut rows = d.rows.clone();
            if d.automatic {
                ls::automatic_names(doc, &mut rows);
            }
            ls::check_names(doc, &rows, d.overwrite).map(|_| ())
        });
        let done = match checked {
            Some(Ok(())) => self.duplicate(Copying::LayoutSpaces(d.clone())),
            Some(Err(e)) => Err(e),
            None => Ok(()),
        };
        if let Err(e) = done {
            d.error = Some(e);
            self.layout_copy_ui.pasting = Some(d);
        }
    }
}

/// The dialog for pasting layout spaces (P3D-007): the sources, and what they become.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.layout_copy_ui.pasting.take() else {
        return;
    };
    let Ok(source) = state.proposed_layouts() else {
        return;
    };
    let i = state.i18n.clone();
    if d.automatic
        && let Some(s) = state.session()
    {
        ls::automatic_names(&s.doc, &mut d.rows);
    }
    let mut answer = None;
    egui::Window::new(i.tr("Paste layout spaces"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| table(ui, &i, state, &mut d, &source));
            ui.horizontal(|ui| {
                ui.checkbox(&mut d.automatic, i.tr("Automatic layout space name"));
                ui.checkbox(&mut d.overwrite, i.tr("Overwrite"))
                    .on_hover_text(i.tr("Replace layout spaces of the same name"));
                if ui
                    .button(i.tr("Reset"))
                    .on_hover_text(i.tr("Restore the source values"))
                    .clicked()
                {
                    for (row, was) in d.rows.iter_mut().zip(&source) {
                        row.structure.clone_from(&was.structure);
                    }
                }
            });
            crate::backstage::show_error(ui, &d.error);
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    match answer {
        Some(true) => state.paste_layouts_as(d),
        Some(false) => {}
        None => state.layout_copy_ui.pasting = Some(d),
    }
}

fn table(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    state: &AppState,
    d: &mut PasteLayouts,
    source: &[PasteRow],
) {
    let changed = ui.visuals().warn_fg_color.gamma_multiply(0.25);
    let syntax = &state.page_structure.syntax;
    egui::Grid::new("paste_layout_spaces")
        .striped(true)
        .show(ui, |ui| {
            ui.weak(i.tr("Source"));
            let blocks = d.rows.first().map(|r| r.structure.as_slice());
            let mut heads = Vec::new();
            for (b, _) in blocks.unwrap_or_default() {
                let text = format!("{} ({})", i.tr(b.label()), syntax.sign(*b));
                heads.push(ui.strong(text).id);
            }
            let target = ui.strong(i.tr("Target")).id;
            ui.end_row();
            for (row, was) in d.rows.iter_mut().zip(source) {
                let used = was.structure.iter().filter(|(_, v)| !v.is_empty());
                let prefix = syntax.format_blocks(used.map(|(b, v)| (*b, v.as_str())));
                ui.label(match prefix.is_empty() {
                    true => row.source.clone(),
                    false => format!("{prefix}/{}", row.source),
                });
                // What differs from the source is marked, as when pages are pasted.
                let field = |text: &mut String, differs: bool, enabled: bool, ui: &mut egui::Ui| {
                    let mut edit = egui::TextEdit::singleline(text).desired_width(90.0);
                    if differs {
                        edit = edit.background_color(changed);
                    }
                    ui.add_enabled(enabled, edit)
                };
                for ((head, (_, value)), (_, was)) in
                    heads.iter().zip(&mut row.structure).zip(&was.structure)
                {
                    let differs = value != was;
                    field(value, differs, true, ui).labelled_by(*head);
                }
                let differs = row.target != row.source;
                field(&mut row.target, differs, !d.automatic, ui).labelled_by(target);
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::layout_space as ls;
    use seized_core::mechanics3d::EnclosureType;
    use seized_core::placement3d as p3;

    #[test]
    fn a_layout_space_copied_into_another_project_draws_there() {
        // P3D-007 through the application: copied with its models, pasted as the next number.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let a = tmp.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        s.create_project(&a, "A").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
            .unwrap();
        s.copy_layout_spaces(&[space]).unwrap();
        // Pasted into the same project: "2".
        s.ask_paste_layout_spaces().unwrap();
        let mut d = s.layout_copy_ui.pasting.take().unwrap();
        let same = s.paste_layout_spaces(&d).unwrap()[0];
        assert_eq!(
            s.session()
                .unwrap()
                .doc
                .get(same)
                .unwrap()
                .text(ls::NAME_KEY),
            "2"
        );
        let b = tmp.path().join("b");
        std::fs::create_dir_all(&b).unwrap();
        s.create_project(&b, "B").unwrap();
        s.models3d.clear();
        d.automatic = false;
        d.rows[0].target = "Cabinet".into();
        let other = s.paste_layout_spaces(&d).unwrap()[0];
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(other).unwrap().text(ls::NAME_KEY), "Cabinet");
        let project = s.project.as_ref().unwrap().path.clone();
        let hashes: Vec<&str> = p3::items_in(doc, other)
            .iter()
            .map(|o| o.text(p3::MODEL_KEY))
            .filter(|h| !h.is_empty())
            .collect();
        assert!(!hashes.is_empty());
        for h in hashes {
            let r = seized_store::models::load(&project, h);
            assert!(r.is_ok(), "{h} stored in B: {r:?}");
        }
        s.open_layout_space(other).unwrap();
        s.sync_view3d();
        // Body, door, panel.
        assert_eq!(s.view3d.scene.models.len(), 3);
        // Cut: gone from the project, still pasteable.
        s.cut_layout_spaces(&[other]).unwrap();
        assert!(s.session().unwrap().doc.get(other).is_none());
        s.paste_layout_spaces(&d).unwrap();
    }
}
