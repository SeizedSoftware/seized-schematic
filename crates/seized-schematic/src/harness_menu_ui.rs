//! The commands of an object of a harness 3D document (HPRJ-005, HPRJ-026, HPRJ-065,
//! HPRJ-079): one menu for its row in the tree and for the right button in the view, and the
//! actions with their keys.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_visibility as vis;
use seized_core::object::{Object, ObjectId};

use crate::handles3d::Handles;
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

impl AppState {
    /// The selection with `id`: a command on a row outside it is for that row alone.
    fn harness_menu_on(&mut self, id: ObjectId) {
        if !self.selection3d.contains(&id) {
            self.selection3d = vec![id];
        }
    }

    /// Hide or Show (HPRJ-065) the selection.
    pub fn hide_harness_selection(&mut self, on: bool) -> Result<(), String> {
        if self.selection3d.is_empty() {
            return Err("Select an object first".into());
        }
        let doc = self.project_doc()?;
        let cs = self
            .selection3d
            .iter()
            .filter(|id| doc.get(**id).is_some_and(|o| hd::hidden(o) != on))
            .map(|id| {
                let v = seized_core::value::Value::Bool(on);
                seized_core::command::Change::set(*id, hd::HIDDEN_KEY, v)
            })
            .collect();
        self.harness_project_commit(if on { "Hide" } else { "Show" }, cs)
    }

    /// The handles of `h` on the selection, or off again.
    pub fn toggle_harness_handles(&mut self, h: Handles) -> Result<(), String> {
        self.required_harness_document()?;
        if h == Handles::Scale && self.harness_scalable().is_none() {
            return Err("Select an imported model to scale".into());
        }
        let now = &mut self.harness_mouse.handles;
        *now = (*now != Some(h)).then_some(h);
        Ok(())
    }

    /// Select all: every selectable object that is drawn.
    pub fn select_all_harness(&mut self) -> Result<(), String> {
        self.required_harness_document()?;
        let shapes = self.harness_shapes().ok_or("Open a 3D document")?;
        let doc = self.project_doc()?;
        let mut all: Vec<ObjectId> = Vec::new();
        for s in &shapes.all {
            if doc.get(s.id).is_some_and(hd::selectable) && !all.contains(&s.id) {
                all.push(s.id);
            }
        }
        self.selection3d = all;
        Ok(())
    }

    pub(crate) fn harness_panel_mut(
        &mut self,
    ) -> Result<&mut crate::harness_workspace_ui::Panel, String> {
        self.harness_panel
            .as_mut()
            .ok_or_else(|| "Open a workspace or workdesk first".into())
    }
}

type Command = fn(&mut AppState) -> Result<(), String>;

/// The menu on object `id`; a command acts on the selection when the object is part of it.
pub fn menu(state: &AppState, ui: &mut egui::Ui, i: &I18n, id: ObjectId, asks: &mut Vec<Ask>) {
    let Some(o) = state.project_doc().ok().and_then(|d| d.get(id)) else {
        return;
    };
    let mut item = |ui: &mut egui::Ui, on: bool, label: &str, f: Command| {
        if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.harness_menu_on(id);
                f(s)
            }));
            ui.close();
        }
    };
    let movable = seized_core::harness_manipulate::movable(o);
    let imported = seized_core::harness_doc_exchange::is_imported(o);
    item(ui, true, "Zoom to", |s| {
        let ids = s.selection3d.clone();
        s.zoom_to_harness(&ids)
    });
    item(ui, movable, "Move", |s| {
        s.harness_mouse.handles = Some(Handles::Move);
        Ok(())
    });
    item(ui, movable, "Rotate", |s| {
        s.harness_mouse.handles = Some(Handles::Rotate);
        Ok(())
    });
    if imported {
        item(ui, true, "Scale", |s| {
            s.harness_mouse.handles = Some(Handles::Scale);
            Ok(())
        });
    }
    if o.class == hd::PATH_CLASS {
        item(ui, true, "Add control point", |s| {
            s.harness_add_point = s.selection3d.first().copied();
            Ok(())
        });
        item(ui, true, "Unroute", |s| s.unroute_harness());
    }
    if o.class == hd::PLACEMENT_CLASS || o.class == hd::PATH_CLASS {
        item(ui, true, "Replace", |s| s.replace_harness_selection());
    }
    // HWS-053: one more on a rapid prototype; the document panel adds several.
    let doc = state.project_doc().ok();
    let part = doc.and_then(|d| hd::stored_part(d, o));
    if part.is_some_and(seized_core::harness_prototypes::is_prototype) {
        use seized_core::harness_paths::PathKind;
        if o.class == hd::PLACEMENT_CLASS {
            item(ui, true, "Add pin", |s| {
                let id = *s.selection3d.first().ok_or("Nothing is selected")?;
                s.add_harness_prototype_pins(id, 1)
            });
        } else if o.text(hd::PATH_KIND_KEY) == PathKind::Cable.key() {
            item(ui, true, "Add wire", |s| {
                let id = *s.selection3d.first().ok_or("Nothing is selected")?;
                s.add_harness_prototype_wires(id, 1)
            });
        }
    }
    if seized_core::harness_path_parts::sits(o) {
        item(ui, true, "Remove special component from bundle", |s| {
            s.start_harness_points(crate::harness_points_ui::Command::Remove)
        });
    }
    item(ui, true, "Delete", |s| s.delete_harness_selection());
    ui.separator();
    if cable_items(state, ui, i, o, asks) | group_items(state, ui, i, o, asks) {
        ui.separator();
    }
    let mut item = |ui: &mut egui::Ui, on: bool, label: &str, f: Command| {
        if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.harness_menu_on(id);
                f(s)
            }));
            ui.close();
        }
    };
    if hd::hidden(o) {
        item(ui, true, "Show", |s| s.hide_harness_selection(false));
    } else {
        item(ui, true, "Hide", |s| s.hide_harness_selection(true));
    }
    item(ui, true, "Hide all but selected", |s| {
        s.hide_all_harness_but_selected()
    });
    item(ui, true, "Show all", |s| s.show_all_harness());
    ui.separator();
    if hd::highlighted(o) {
        item(ui, true, "Remove permanent highlight", |s| {
            s.highlight_harness_selection(false, None)
        });
    } else {
        item(ui, true, "Highlight permanently", |s| {
            s.highlight_harness_selection(true, None)
        });
    }
    item(ui, true, "Remove all permanent highlights", |s| {
        s.remove_harness_highlights()
    });
    // HPRJ-079: in one of the project's colours.
    let colors = state.project_doc().map(vis::colors).unwrap_or_default();
    if !colors.is_empty() {
        ui.menu_button(i.tr("Highlight in colour"), |ui| {
            for (name, _) in colors {
                if ui.button(&name).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.harness_menu_on(id);
                        s.highlight_harness_selection(true, Some(&name))
                    }));
                    ui.close();
                }
            }
        });
    }
    ui.separator();
    if ui.button(i.tr("Properties")).clicked() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.harness_menu_on(id);
            s.harness_panel_mut()?.tab = crate::harness_workspace_ui::Tab::Properties;
            Ok(())
        }));
        ui.close();
    }
}

/// The commands of a cable's wires and shields (HPRJ-026, HWS-006). `true` with any.
fn cable_items(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    o: &Object,
    asks: &mut Vec<Ask>,
) -> bool {
    use seized_core::harness_cable_map as cm;
    use seized_core::harness_cable_place as cp;
    use seized_core::harness_paths::{self as hpa, End, EndSide};
    let Ok(doc) = state.project_doc() else {
        return false;
    };
    let id = o.id;
    if o.class != hd::PATH_CLASS {
        return false;
    }
    let items: Vec<(&str, Ask)> = match cp::shield(doc, o) {
        // HWS-004: a cable's ends come off the objects they are bound to.
        _ if cm::has_cable_ends(o) => [
            ("Release cable start", EndSide::A),
            ("Release cable end", EndSide::B),
        ]
        .into_iter()
        .filter(|(_, side)| matches!(hpa::end(o, *side), End::Pin { .. }))
        .map(|(label, side)| {
            let ask: Ask = Box::new(move |s: &mut AppState| s.release_harness_cable_end(id, side));
            (label, ask)
        })
        .collect(),
        _ if o.text(cp::CABLE_KEY).is_empty() => Vec::new(),
        Some(true) => [("Connect shield", true), ("Disconnect shield", false)]
            .into_iter()
            .map(|(label, on)| {
                let sides = [EndSide::A, EndSide::B];
                let ask: Ask =
                    Box::new(move |s: &mut AppState| s.connect_harness_shield(id, &sides, on));
                (label, ask)
            })
            .collect(),
        Some(false) => Vec::new(),
        None if cp::latent(o) => vec![(
            "Activate wire",
            Box::new(move |s: &mut AppState| s.activate_harness_wire(id)),
        )],
        None if cp::conductor(doc, o) => vec![(
            "Deactivate wire",
            Box::new(move |s: &mut AppState| s.deactivate_harness_wire(id)),
        )],
        None => Vec::new(),
    };
    let any = !items.is_empty();
    for (label, ask) in items {
        if ui.button(i.tr(label)).clicked() {
            asks.push(ask);
            ui.close();
        }
    }
    any
}

/// The commands for cable units and terminal strips, and a complex entity's own (HPRJ-026,
/// HWS-033, HWS-034, HWS-035). `true` with any.
fn group_items(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    o: &Object,
    asks: &mut Vec<Ask>,
) -> bool {
    use crate::harness_add_to_ui::Group;
    use seized_core::{harness_cable_units as cu, harness_terminal_strips as ts};
    let (Ok(doc), Some(document)) = (state.project_doc(), state.open_harness_document_id()) else {
        return false;
    };
    let id = o.id;
    let mut any = false;
    let mut item = |ui: &mut egui::Ui, label: &str, ask: Ask| {
        any = true;
        if ui.button(label).clicked() {
            asks.push(ask);
            ui.close();
        }
    };
    if o.class == seized_core::harness_complex::CLASS {
        item(
            ui,
            i.tr("Export…"),
            Box::new(move |s| s.save_harness_entity(id)),
        );
    }
    if o.class == hd::PLACEMENT_CLASS || o.class == hd::PATH_CLASS {
        match cu::unit_of(doc, document, id) {
            Some(u) => item(
                ui,
                i.tr("Remove from cable unit"),
                Box::new(move |s| {
                    s.harness_menu_on(id);
                    let ids = s.selection3d.clone();
                    s.remove_from_harness_cable_unit(u, &ids)
                }),
            ),
            None => item(
                ui,
                i.tr("Add to cable unit"),
                Box::new(move |s| {
                    s.harness_menu_on(id);
                    s.start_harness_cable_unit()
                }),
            ),
        }
    }
    if o.class == cu::CLASS {
        item(
            ui,
            i.tr("Modify cable unit"),
            Box::new(move |s| {
                s.harness_menu_on(id);
                s.start_harness_cable_unit()
            }),
        );
    }
    if hd::item_type(o) == Some(seized_core::harness_library::ItemType::Terminal)
        && ObjectId::parse(o.text(ts::STRIP_KEY)).is_some()
    {
        item(
            ui,
            i.tr("Remove from terminal strip"),
            Box::new(move |s| {
                s.harness_menu_on(id);
                let ids = s.selection3d.clone();
                s.remove_from_harness_strip(&ids)
            }),
        );
    }
    for g in Group::ALL {
        if g.takes(o) && !g.targets(doc, document, &[id]).is_empty() {
            item(
                ui,
                i.tr(g.label()),
                Box::new(move |s| {
                    s.harness_menu_on(id);
                    s.add_to_harness_group(g)
                }),
            );
        }
    }
    any
}

/// The menu beside every object.
pub fn empty_menu(ui: &mut egui::Ui, i: &I18n, asks: &mut Vec<Ask>) {
    let items: [(&str, Command); 4] = [
        ("Fit", |s| {
            s.view3d.fit_all();
            Ok(())
        }),
        ("Select all", |s| s.select_all_harness()),
        ("Show all", |s| s.show_all_harness()),
        ("Remove all permanent highlights", |s| {
            s.remove_harness_highlights()
        }),
    ];
    for (label, f) in items {
        if ui.button(i.tr(label)).clicked() {
            asks.push(Box::new(f));
            ui.close();
        }
    }
}

/// Registers the commands with the keys of HPRJ-003 and HPRJ-005.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Effect, KeyScope};
    // Those that change the project.
    let edits: [(&str, &str, &str, &str, Command); 7] = [
        (
            "harness.hide",
            "Hide",
            "Hide the selected objects of the open harness 3D document",
            "H",
            |s| s.hide_harness_selection(true),
        ),
        (
            "harness.show",
            "Show",
            "Show the selected objects of the open harness 3D document",
            "S",
            |s| s.hide_harness_selection(false),
        ),
        (
            "harness.hide_others",
            "Hide all but selected",
            "Hide every object of the open harness 3D document but the selected ones",
            "Ctrl+H",
            |s| s.hide_all_harness_but_selected(),
        ),
        (
            "harness.show_all",
            "Show all",
            "Show every object of the open harness 3D document",
            "Alt+H",
            |s| s.show_all_harness(),
        ),
        (
            "harness.highlight",
            "Highlight permanently",
            "Highlight the selected objects of the open harness 3D document",
            "Ctrl+P",
            |s| s.highlight_harness_selection(true, None),
        ),
        (
            "harness.remove_highlight",
            "Remove permanent highlight",
            "Take the highlight off the selected objects of the open harness 3D document",
            "Shift+P",
            |s| s.highlight_harness_selection(false, None),
        ),
        (
            "harness.remove_highlights",
            "Remove all permanent highlights",
            "Take the highlight off every object of the open harness 3D document",
            "Ctrl+Shift+P",
            |s| s.remove_harness_highlights(),
        ),
    ];
    for (id, name, text, key, f) in edits {
        r.register(
            ActionDef::new(id, name, text)
                .shortcut(Some(key))
                .scope(KeyScope::Harness3d)
                .effect(Effect::Edit),
            move |s: &mut AppState, _| f(s).map_err(ActionError::Failed),
        );
    }
    // Those of the view and the mouse in it.
    let view: [(&str, &str, &str, &str, Command); 13] = [
        (
            "harness.interactive_visibility",
            "Interactive visibility",
            "Show hidden objects see-through and hide or show them with a click",
            "A",
            |s| {
                let v = &mut s.harness_panel_mut()?.view;
                v.interactive = !v.interactive;
                Ok(())
            },
        ),
        (
            "harness.isolate",
            "Isolation mode",
            "Draw only the selected objects, or all again",
            "Ctrl+I",
            |s| s.toggle_harness_isolation(),
        ),
        (
            "harness.select_all",
            "Select all",
            "Select every object drawn in the open harness 3D document",
            "Ctrl+A",
            |s| s.select_all_harness(),
        ),
        (
            "harness.zoom_area",
            "Zoom to area",
            "Zoom to the frame drawn next",
            "Z",
            |s| {
                s.harness_mouse.zoom_area = !s.harness_mouse.zoom_area;
                Ok(())
            },
        ),
        (
            "harness.move",
            "Move",
            "Move the selection with handles",
            "M",
            |s| s.toggle_harness_handles(Handles::Move),
        ),
        (
            "harness.rotate",
            "Rotate",
            "Turn the selection with handles",
            "R",
            |s| s.toggle_harness_handles(Handles::Rotate),
        ),
        (
            "harness.scale",
            "Scale",
            "Scale the selected imported model with a handle",
            "Ctrl+Alt+S",
            |s| s.toggle_harness_handles(Handles::Scale),
        ),
        (
            "harness.control_point",
            "Place control point",
            "Add a control point to the selected path where the next click aims",
            ".",
            |s| {
                let id = s.selection3d.first().copied();
                let doc = s.project_doc()?;
                let path = id
                    .filter(|id| doc.get(*id).is_some_and(|o| o.class == hd::PATH_CLASS))
                    .ok_or("Select a path first")?;
                s.harness_add_point = Some(path);
                Ok(())
            },
        ),
        (
            "harness.show_auxiliary",
            "Show auxiliary objects",
            "Show or hide auxiliary objects, annotations and the coordinate systems of parts",
            "V",
            |s| {
                let f = &mut s.harness_panel_mut()?.find;
                let shown = !f.hide_auxiliary || f.show_frames;
                f.hide_auxiliary = shown;
                f.show_frames = !shown;
                Ok(())
            },
        ),
        (
            "harness.aim_surface",
            "On surfaces",
            "Whether points are taken on the surfaces of parts",
            "L",
            |s| {
                s.harness_mouse.aids.surface = !s.harness_mouse.aids.surface;
                Ok(())
            },
        ),
        (
            "harness.aim_free",
            "In free space",
            "Whether points are taken in free space",
            "J",
            |s| {
                s.harness_mouse.aids.free = !s.harness_mouse.aids.free;
                Ok(())
            },
        ),
        (
            "harness.aim_key_point",
            "On key points",
            "Whether points are taken on pins, mounting points and other key points",
            "K",
            |s| {
                s.harness_mouse.aids.key_point = !s.harness_mouse.aids.key_point;
                Ok(())
            },
        ),
        (
            "harness.manual_route",
            "Manual route",
            "Route the selected path through the segments clicked next",
            "Ctrl+M",
            |s| {
                s.required_harness_document()?;
                if s.selection3d.is_empty() {
                    return Err("Select the path to route".into());
                }
                s.harness_clicks_anew();
                s.harness_route_clicks = Some(crate::harness_route_ui::RouteClicks {
                    paths: s.selection3d.clone(),
                    step: crate::harness_route_ui::Step::Manual(Vec::new()),
                });
                Ok(())
            },
        ),
    ];
    for (id, name, text, key, f) in view {
        r.register(
            ActionDef::new(id, name, text)
                .shortcut(Some(key))
                .scope(KeyScope::Harness3d)
                .ui_only(),
            move |s: &mut AppState, _| f(s).map_err(ActionError::Failed),
        );
    }
}
