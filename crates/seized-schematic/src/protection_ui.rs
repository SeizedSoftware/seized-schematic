//! Change and device protection in the application (T3.21; spec DEV-062…064, DEV-066,
//! DEV-067; ADR-0034): the commands activating and deactivating device protection, and the
//! protection dialog for the selected functions, pages, structure identifiers and connection
//! objects.

use seized_core::object::ObjectId;
use seized_core::protection::{self as p, Source};

use crate::state::AppState;

/// The protection dialog's state (DEV-067), for the objects it was opened on.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProtectionDialog {
    pub ids: Vec<ObjectId>,
    /// The automatic protection kinds active on them (read-only list).
    pub automatic: Vec<Source>,
    /// "Deactivate automatic protection temporarily" (objects with automatic protection).
    pub suspend: bool,
    /// "Manual protection" (objects without automatic protection).
    pub manual: bool,
    /// "Device protection" (functions without change protection).
    pub device: bool,
    pub error: Option<String>,
}

impl AppState {
    /// What protection applies to: the functions selected on the page or in the device
    /// navigator, else the selected pages (DEV-067: a hierarchy level covers what is below).
    pub fn protection_targets(&self) -> Vec<ObjectId> {
        let functions = self.table_edit_source();
        if functions.is_empty() {
            self.selection()
        } else {
            functions
        }
    }

    /// Activates or deactivates device protection of the devices of `functions` (DEV-066).
    pub fn set_device_protection(
        &mut self,
        functions: &[ObjectId],
        on: bool,
    ) -> Result<(), String> {
        if functions.is_empty() {
            return Err("Select functions or devices to protect".into());
        }
        let c = self.completion();
        let s = self.session().ok_or("no project is open")?;
        let changes = p::set_devices(&s.doc, functions, on, &c);
        let label = self
            .i18n
            .tr(if on {
                "Activate device protection"
            } else {
                "Deactivate device protection"
            })
            .to_string();
        let proj = self.project.as_mut().ok_or("no project is open")?;
        proj.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Opens the protection dialog on `ids` (DEV-067).
    pub fn open_protection(&mut self, ids: Vec<ObjectId>) -> Result<(), String> {
        if ids.is_empty() {
            return Err("Select functions, pages or structure identifiers".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        // Only what can be protected: lines and texts take their page's protection.
        let ids: Vec<ObjectId> = ids
            .into_iter()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| p::PROTECTABLE.contains(&o.class.as_str()))
            })
            .collect();
        if ids.is_empty() {
            return Err("None of the selected objects can be protected".into());
        }
        let objs: Vec<_> = ids.iter().filter_map(|id| doc.get(*id)).collect();
        let mut automatic: Vec<Source> = objs
            .iter()
            .flat_map(|o| p::sources(o))
            .filter(|s| s.automatic())
            .collect();
        automatic.sort_by_key(|s| s.key());
        automatic.dedup();
        let all = |f: &dyn Fn(&seized_core::object::Object) -> bool| {
            !objs.is_empty() && objs.iter().all(|o| f(o))
        };
        self.protection = Some(ProtectionDialog {
            suspend: all(&|o| p::suspended(o)),
            manual: all(&|o| p::sources(o).contains(&Source::Manual)),
            device: all(&|o| p::device(o)),
            automatic,
            ids,
            error: None,
        });
        Ok(())
    }

    /// Applies the dialog to its objects as one step (DEV-067).
    pub fn apply_protection(&mut self, d: &ProtectionDialog) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        for o in d.ids.iter().filter_map(|id| doc.get(*id)) {
            let automatic = p::sources(o).iter().any(|s| s.automatic());
            if automatic {
                if p::suspended(o) != d.suspend {
                    changes.push(p::set_suspended(o.id, d.suspend));
                }
            } else if p::sources(o).contains(&Source::Manual) != d.manual {
                changes.push(p::set_source(o, Source::Manual, d.manual));
            }
            // Device protection only where no change protection applies.
            if p::DEVICE_PROTECTABLE.contains(&o.class.as_str())
                && !p::protected(doc, o)
                && !d.manual
                && p::device(o) != d.device
            {
                changes.push(p::set_device(o.id, d.device));
            }
        }
        let label = self.i18n.tr("Protection").to_string();
        let proj = self.project.as_mut().ok_or("no project is open")?;
        proj.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }
}

/// Draws the protection dialog opened by [`AppState::open_protection`].
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.protection.take() else {
        return;
    };
    let i = state.i18n.clone();
    let has_functions = state.session().is_some_and(|s| {
        d.ids
            .iter()
            .filter_map(|id| s.doc.get(*id))
            .any(|o| p::DEVICE_PROTECTABLE.contains(&o.class.as_str()))
    });
    let mut answer = None;
    egui::Window::new(i.tr("Protection"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(format!("{} {}", d.ids.len(), i.tr("object(s)")));
            ui.group(|ui| {
                ui.strong(i.tr("Change protection"));
                if d.automatic.is_empty() {
                    ui.checkbox(&mut d.manual, i.tr("Manual protection"))
                        .on_hover_text(i.tr(
                            "Protected objects and everything on them cannot be changed or deleted",
                        ));
                } else {
                    ui.label(i.tr("Currently activated for:"));
                    for s in &d.automatic {
                        ui.label(format!("  {}", i.tr(s.label())));
                    }
                    ui.checkbox(
                        &mut d.suspend,
                        i.tr("Deactivate automatic protection temporarily"),
                    );
                    if d.suspend {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            i.tr("Changes can break what the protection keeps consistent; activate it again after the corrections"),
                        );
                    }
                }
            });
            if has_functions {
                ui.add_enabled(
                    !d.manual,
                    egui::Checkbox::new(&mut d.device, i.tr("Device protection")),
                )
                .on_hover_text(i.tr(
                    "The objects stay in the project: deleting only unplaces functions and is refused for connections",
                ));
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    match answer {
        Some(true) => {
            if let Err(e) = state.apply_protection(&d) {
                d.error = Some(e);
                state.protection = Some(d);
            }
        }
        Some(false) => {}
        None => state.protection = Some(d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    #[test]
    fn manual_protection_on_a_page_locks_it_and_device_protection_follows_devices() {
        // DEV-067 acceptance: manual protection on a page; its functions become read-only.
        // DEV-066: device protection covers whole devices.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let page = s.open_pages()[0];
        let coil = s
            .place_symbol(
                page,
                seized_geom::pt(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.open_protection(vec![page]).unwrap();
        let mut d = s.protection.take().unwrap();
        assert!(!d.manual && d.automatic.is_empty());
        d.manual = true;
        s.apply_protection(&d).unwrap();
        let lang = s.lang.clone();
        let err = s
            .set_property(
                &[coil],
                "engraving_text",
                0,
                Some(Value::MlText(seized_core::value::MlText::single(lang, "x"))),
            )
            .unwrap_err();
        assert!(err.contains("change-protected"), "{err}");
        // Lifting it again from the dialog.
        s.open_protection(vec![page]).unwrap();
        let mut d = s.protection.take().unwrap();
        assert!(d.manual);
        d.manual = false;
        s.apply_protection(&d).unwrap();
        // Device protection of the coil's device; deleting it then only unplaces.
        s.set_device_protection(&[coil], true).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(p::device(doc.get(coil).unwrap()));
        s.element_selection.page = Some(page);
        s.element_selection.ids = [coil].into_iter().collect();
        s.delete_elements().unwrap();
        let o = s.session().unwrap().doc.get(coil).expect("kept, unplaced");
        assert!(!seized_core::function::Function(o).is_placed(&s.session().unwrap().doc));
        // The navigator refuses deleting it.
        assert!(s.delete_functions(&[coil]).is_err());
    }
}
