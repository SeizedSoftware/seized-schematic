//! Drilling pattern frames in the application (T8.23, ADR-0139; spec MFG-037, MFG-038,
//! EDT-026~): frames drawn with the box tools in macro projects, their properties window
//! with object assignment and the origin, and Generate drilling patterns writing the
//! patterns into the parts database and their outlines into the macros folder.

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::command::Change;
use seized_core::drilling_frame as df;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::{Point, Shape};

use crate::state::AppState;

/// The frame properties window (MFG-037).
#[derive(Debug, Clone, PartialEq)]
pub struct FrameDialog {
    pub id: ObjectId,
    pub name: String,
    pub description: String,
    pub directory: String,
    pub origin_active: bool,
    pub origin: (f64, f64),
    display_tab: bool,
    display: crate::arrangement_ui::Display,
    /// It waits for its origin to be picked on the page.
    picking: bool,
}

impl FrameDialog {
    fn of(o: &seized_core::object::Object, display: crate::arrangement_ui::Display) -> FrameDialog {
        let at = df::origin(o);
        FrameDialog {
            id: o.id,
            name: o.text(df::NAME_KEY).to_string(),
            description: o.text(df::DESCRIPTION_KEY).to_string(),
            directory: o.text(df::DIRECTORY_KEY).to_string(),
            origin_active: matches!(o.get(df::ORIGIN_ACTIVE_KEY), Some(Value::Bool(true))),
            origin: (at.x, at.y),
            display_tab: false,
            display,
            picking: false,
        }
    }
}

impl AppState {
    /// A drilling pattern frame of `shape` on `page` (MFG-037): named after the next free
    /// number; its window opens.
    pub fn insert_drilling_frame(
        &mut self,
        page: ObjectId,
        shape: Shape,
    ) -> Result<ObjectId, String> {
        let macro_project = self.is_macro_project();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let names: Vec<String> = doc
            .of_class(df::CLASS)
            .map(|o| o.text(df::NAME_KEY).to_string())
            .collect();
        let name = (1..)
            .map(|n| format!("Drilling pattern {n}"))
            .find(|n| !names.contains(n))
            .expect("a free name");
        let (id, change) = df::new(page, shape, &name, macro_project)?;
        let label = self.i18n.tr("Insert drilling pattern frame").to_string();
        self.commit_on_page(page, label, vec![change])?;
        self.open_drilling_frame(id);
        Ok(id)
    }

    /// Opens frame `id`'s window.
    pub fn open_drilling_frame(&mut self, id: ObjectId) {
        if let Some(o) = self
            .session()
            .and_then(|s| s.doc.get(id))
            .filter(|o| df::is(o))
            && let Some(display) = self.element_display(o, df::CLASS)
        {
            self.frame_dialog = Some(FrameDialog::of(o, display));
        }
    }

    /// The point picked for the origin of the frame whose window waits for one (MFG-037 Move
    /// origin). False when none does.
    pub(crate) fn frame_origin_picked(&mut self, p: Point) -> bool {
        let Some(d) = self.frame_dialog.as_mut().filter(|d| d.picking) else {
            return false;
        };
        (d.origin, d.origin_active, d.picking) = ((p.x, p.y), true, false);
        let d = d.clone();
        if let Err(e) = self.apply_drilling_frame(&d) {
            self.status = e;
        }
        true
    }

    fn commit_frame(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// The window's values written to its frame (MFG-037: editable only in macro projects).
    pub fn apply_drilling_frame(&mut self, d: &FrameDialog) -> Result<(), String> {
        if !self.is_macro_project() {
            return Err("A drilling pattern frame is edited in its macro project".into());
        }
        if d.name.trim().is_empty() {
            return Err("A drilling pattern frame needs a name".into());
        }
        let mut changes = vec![
            Change::set(d.id, df::NAME_KEY, Value::Text(d.name.trim().into())),
            Change::set(
                d.id,
                df::DESCRIPTION_KEY,
                Value::Text(d.description.clone()),
            ),
            Change::set(
                d.id,
                df::DIRECTORY_KEY,
                Value::Text(d.directory.trim().into()),
            ),
        ];
        if d.origin_active {
            changes.extend(df::move_origin(d.id, Point::new(d.origin.0, d.origin.1)));
        } else {
            changes.push(Change::set(d.id, df::ORIGIN_ACTIVE_KEY, Value::Bool(false)));
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(d.id).ok_or("the frame no longer exists")?;
        changes.extend(d.display.changes(o));
        self.commit_frame("Drilling pattern frame", changes)
    }

    /// Assign objects (MFG-037): the selection becomes frame `id`'s members; none restores
    /// automatic membership.
    pub fn assign_to_drilling_frame(&mut self, id: ObjectId, selected: bool) -> Result<(), String> {
        let ids: Vec<ObjectId> = self.selection().into_iter().filter(|x| *x != id).collect();
        let changes = if selected {
            if ids.is_empty() {
                return Err("Select the objects to assign".into());
            }
            df::assign(id, Some(&ids))
        } else {
            df::assign(id, None)
        };
        self.commit_frame("Assign objects", changes)
    }

    /// Generate drilling patterns (MFG-038): from frames `ids` (every frame of the project
    /// when empty), each pattern into the parts database and its user outlines as NC outline
    /// files into the frame's subdirectory of the macros folder. How many patterns, and the
    /// messages raised.
    pub fn generate_drilling_patterns(
        &mut self,
        ids: &[ObjectId],
    ) -> Result<(usize, Vec<String>), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let layers = df::layer_ids(doc, &self.settings);
        let frames: Vec<seized_core::object::Object> = doc
            .of_class(df::CLASS)
            .filter(|o| ids.is_empty() || ids.contains(&o.id))
            .cloned()
            .collect();
        if frames.is_empty() {
            return Err("The project has no drilling pattern frames".into());
        }
        let mut generated = Vec::new();
        let mut messages = Vec::new();
        for f in &frames {
            let g = df::generate(doc, f, layers)?;
            messages.extend(g.messages.iter().map(|m| format!("{}: {m}", g.name)));
            let dir = match f.text(df::DIRECTORY_KEY).trim() {
                "" => self.macros_dir.clone(),
                sub => self.macros_dir.join(sub),
            };
            for (name, o) in &g.outlines {
                let path = seized_store::outline_file::path_of(&dir, name, o.kind());
                seized_store::outline_file::save(&path, o, true)?;
            }
            generated.push(g);
        }
        // Frames of one name would replace each other's pattern.
        for (k, g) in generated.iter().enumerate() {
            if generated[..k]
                .iter()
                .any(|x| x.name.eq_ignore_ascii_case(&g.name))
            {
                return Err(format!("Two drilling pattern frames are named {}", g.name));
            }
        }
        let db = self.parts_database()?;
        let root = db.root;
        let changes: Vec<Change> = generated
            .iter()
            .flat_map(|g| df::pattern_changes(&db.session.doc, root, g))
            .collect();
        db.session
            .commit("Generate drilling patterns", changes)
            .map_err(|e| e.to_string())?;
        Ok((generated.len(), messages))
    }
}

/// What the frame window asks for.
enum Ask {
    Apply,
    Assign(bool),
    Generate,
    PickOrigin,
}

/// The frame window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.frame_dialog.take() else {
        return;
    };
    if d.picking {
        // Given up: the window returns as it was.
        if !matches!(state.tools.active, crate::tools::Tool::BasePoint) {
            d.picking = false;
        }
        state.frame_dialog = Some(d);
        return;
    }
    let i = state.i18n.clone();
    let edit = state.can_edit() && state.is_macro_project();
    let mut open = true;
    let mut ask = None;
    egui::Window::new(i.tr("Drilling pattern frame"))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut d.display_tab, false, i.tr("Data"));
                ui.selectable_value(&mut d.display_tab, true, i.tr("Display"));
            });
            if d.display_tab {
                let lang = state.lang.clone();
                let languages = state.translation_languages();
                let asked =
                    crate::arrangement_ui::tab_ui(ui, &i, &lang, &languages, &mut d.display, 0);
                if let Some(crate::arrangement_ui::Request::Save(name, default)) = asked
                    && let Err(e) = state.save_named_arrangement(&mut d.display, &name, default)
                {
                    state.status = e;
                }
            }
            egui::Grid::new("drilling_frame").show(ui, |ui| {
                if d.display_tab {
                    return;
                }
                for (label, v) in [
                    ("Name", &mut d.name),
                    ("Description", &mut d.description),
                    ("Subdirectory for outline (NC data)", &mut d.directory),
                ] {
                    ui.label(i.tr(label));
                    ui.add_enabled(edit, egui::TextEdit::singleline(v));
                    ui.end_row();
                }
            });
            if !d.display_tab {
                ui.add_enabled(
                    edit,
                    egui::Checkbox::new(&mut d.origin_active, i.tr("Point of origin active")),
                );
            }
            ui.horizontal(|ui| {
                if d.display_tab {
                    return;
                }
                ui.label(i.tr("Point of origin"));
                ui.add_enabled(
                    edit && d.origin_active,
                    egui::DragValue::new(&mut d.origin.0),
                );
                ui.add_enabled(
                    edit && d.origin_active,
                    egui::DragValue::new(&mut d.origin.1),
                );
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Move origin")))
                    .clicked()
                {
                    ask = Some(Ask::PickOrigin);
                }
            });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Apply")))
                    .clicked()
                {
                    ask = Some(Ask::Apply);
                }
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Assign objects")))
                    .clicked()
                {
                    ask = Some(Ask::Assign(true));
                }
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Automatic object assignment")))
                    .clicked()
                {
                    ask = Some(Ask::Assign(false));
                }
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Generate drilling patterns")))
                    .clicked()
                {
                    ask = Some(Ask::Generate);
                }
            });
        });
    let id = d.id;
    let result = match ask {
        Some(Ask::Apply) => state.apply_drilling_frame(&d),
        Some(Ask::Assign(selected)) => state.assign_to_drilling_frame(id, selected),
        Some(Ask::Generate) => state.apply_drilling_frame(&d).and_then(|_| {
            state.generate_drilling_patterns(&[id]).map(|(n, m)| {
                state.status = format!("{n} {}", state.i18n.tr("drilling patterns generated"));
                if let Some(first) = m.first() {
                    state.status = first.clone();
                }
            })
        }),
        Some(Ask::PickOrigin) => {
            d.picking = true;
            state.start_tool(crate::tools::Tool::BasePoint);
            Ok(())
        }
        None => Ok(()),
    };
    if let Err(e) = result {
        state.status = e;
    }
    if open {
        state.frame_dialog = Some(d);
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "edit.generate_drilling_patterns",
            "Generate drilling patterns from macro project",
            "Generate a drilling pattern from every drilling pattern frame of the macro project",
        ),
        |s: &mut AppState, _| {
            let (n, m) = s
                .generate_drilling_patterns(&[])
                .map_err(seized_core::action::ActionError::Failed)?;
            s.status = format!("{n} {}", s.i18n.tr("drilling patterns generated"));
            if let Some(first) = m.first() {
                s.status = first.clone();
            }
            Ok(())
        },
    );
    r.enabled_when("edit.generate_drilling_patterns", |s| s.is_macro_project());
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::pt;

    #[test]
    fn a_frame_generates_its_pattern_into_the_parts_database() {
        // MFG-037, MFG-038 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "M").unwrap();
        s.set_setting(
            seized_core::macro_box::PROJECT_TYPE_SETTING,
            Value::Text(seized_core::macro_box::MACRO_PROJECT.into()),
        )
        .unwrap();
        s.macros_dir = tmp.path().join("macros");
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        s.create_page(
            "1",
            seized_core::page::PageType::SchematicMultiLine,
            "",
            "A1",
            "",
        )
        .unwrap();
        let page = s.open_pages()[0];
        // The drill layer, with a circle on it.
        let root = s.project.as_ref().unwrap().root;
        let doc = &s.session().unwrap().doc;
        let layers = seized_core::layers::Layers::of(doc);
        let from = layers.iter().next().unwrap().clone();
        let (layer, mut ch) = seized_core::layers::create(&layers, root, &from);
        if let Some(Change::Insert(o)) = ch.first_mut() {
            o.props.insert_raw(
                seized_core::layers::NAME_KEY,
                0,
                Value::Text("NC_DRILL".into()),
            );
        }
        let (circle, c) = seized_core::graphics::new_element(
            page,
            Shape::Circle {
                center: pt(30.0, 30.0),
                radius: 2.0,
            },
        );
        ch.push(c);
        ch.push(Change::set(
            circle,
            seized_core::layers::LAYER_KEY,
            Value::Int(layer),
        ));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("setup", ch)
            .unwrap();
        let id = s
            .insert_drilling_frame(
                page,
                Shape::Rectangle {
                    corner: pt(10.0, 10.0),
                    width: 100.0,
                    height: 60.0,
                    angle: 0.0,
                },
            )
            .unwrap();
        let mut d = s.frame_dialog.clone().unwrap();
        assert_eq!(d.name, "Drilling pattern 1");
        d.name = "DP-1".into();
        s.apply_drilling_frame(&d).unwrap();
        // MFG-037 AC: an origin picked elsewhere shifts what is generated; back again.
        s.frame_dialog.as_mut().unwrap().name = "DP-1".into();
        s.frame_dialog.as_mut().unwrap().picking = true;
        assert!(s.frame_origin_picked(pt(20.0, 20.0)));
        let frame = |s: &AppState| s.session().unwrap().doc.get(id).unwrap().clone();
        assert_eq!(df::origin(&frame(&s)), pt(20.0, 20.0));
        s.apply_drilling_frame(&d).unwrap();
        assert_eq!(df::origin(&frame(&s)), pt(10.0, 10.0));
        let (n, messages) = s.generate_drilling_patterns(&[id]).unwrap();
        assert_eq!(n, 1);
        assert!(
            messages.iter().any(|m| m.contains("item outline")),
            "{messages:?}"
        );
        let db = s.parts_database().unwrap();
        let p = seized_core::drilling::pattern(&db.session.doc, "DP-1").unwrap();
        let holes = seized_core::drilling::holes(&db.session.doc, p, (0.0, 0.0), None);
        assert_eq!(holes.len(), 1);
        assert_eq!((holes[0].at, holes[0].dimensions[0]), ((20.0, 20.0), 4.0));
    }
}
