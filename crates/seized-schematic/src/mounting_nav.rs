//! The 3D mounting layout navigator (P3D-006): the project's devices with their placement
//! in the layout spaces, as a tree by structure identifiers or as a list with the user's
//! columns. The selected ones are placed into the open layout space with clicks or by
//! dragging them there.

use eframe::egui;
use seized_core::devices3d::{self as d3, Mounted, MountedGroup, Unit};
use seized_core::object::ObjectId;
use seized_core::part_reference as pr;
use seized_core::placement3d as p3;

use crate::filter_ui::NavList;
use crate::i18n::I18n;
use crate::nav_commands::{Click, Common, ListMode};
use crate::state::AppState;

/// The navigator's state; its rows are devices by [`Mounted::id`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MountingNav {
    pub mode: ListMode,
    pub find: String,
    pub selected: Vec<ObjectId>,
    /// Where a Shift+click range begins.
    anchor: Option<ObjectId>,
    /// The devices whose placements are deleted once the question is answered.
    pub confirm_delete: Option<Vec<ObjectId>>,
}

/// The list view's columns, then the configured ones.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "mounting_layout_3d_list",
    class: seized_core::function::CLASS,
    titles: &["Device tag", "Part number", "Layout space"],
};

/// What a device is called where its structure is not shown beside it.
fn full_name(d: &Mounted) -> &str {
    if d.tag.is_empty() { &d.name } else { &d.tag }
}

impl AppState {
    /// Every device of the project as the navigator groups them.
    pub fn mounting_devices(&self) -> Vec<MountedGroup> {
        let Some(ctx) = self.derived() else {
            return Vec::new();
        };
        d3::mounted(ctx.doc, &seized_core::device_tree::tree(&ctx, None))
    }

    /// The devices functions `ids` belong to, each once, as the navigator lists them.
    pub fn devices_of(&self, ids: &[ObjectId]) -> Vec<ObjectId> {
        let groups = self.mounting_devices();
        let devices = groups.iter().flat_map(|g| &g.devices);
        devices
            .filter(|d| d.functions.iter().any(|f| ids.contains(f)))
            .map(|d| d.id)
            .collect()
    }

    /// What of the devices `ids` is in no layout space yet, in their order.
    pub(crate) fn devices_to_place(&self, ids: &[ObjectId]) -> Vec<Unit> {
        let groups = self.mounting_devices();
        let devices: std::collections::HashMap<ObjectId, &Mounted> = groups
            .iter()
            .flat_map(|g| &g.devices)
            .map(|d| (d.id, d))
            .collect();
        ids.iter()
            .filter_map(|id| devices.get(id))
            .flat_map(|d| d.units.iter().filter(|u| !u.1).map(|u| u.0))
            .collect()
    }

    /// The navigator's devices past its Find and its filter: a device shows when one of its
    /// functions passes.
    fn mounting_shown(&self) -> Vec<MountedGroup> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let find = self.mounting_nav.find.to_lowercase();
        let mut groups = self.mounting_devices();
        for g in &mut groups {
            g.devices.retain(|d| {
                full_name(d).to_lowercase().contains(&find)
                    && d.functions
                        .iter()
                        .filter_map(|id| doc.get(*id))
                        .any(|o| self.nav_passes(NavList::MountingLayout, o))
            });
        }
        groups.retain(|g| !g.devices.is_empty());
        groups
    }

    /// Go to (graphic) (P3D-006) of devices `ids`: the first one's layout space with those
    /// standing in it selected; with none placed, the first one's function in the schematic.
    pub fn go_to_mounted(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let groups = self.mounting_devices();
        let all = groups.iter().flat_map(|g| &g.devices);
        let devices: Vec<&Mounted> = all.filter(|d| ids.contains(&d.id)).collect();
        let items: Vec<ObjectId> = devices.iter().flat_map(|d| d.items.clone()).collect();
        if items.is_empty() {
            let first = devices.first().ok_or("No such element")?.id;
            return self.go_to_function(first);
        }
        self.go_to_items_3d(&items)
    }

    /// Delete (P3D-006): the placements of devices `ids` in the layout spaces, with what
    /// stands on them; the devices keep their parts and functions.
    pub fn delete_mounted(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let groups = self.mounting_devices();
        let items: Vec<ObjectId> = groups
            .iter()
            .flat_map(|g| &g.devices)
            .filter(|d| ids.contains(&d.id))
            .flat_map(|d| d.items.iter().copied())
            .collect();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let roots = seized_core::arrange3d::roots(doc, &items);
        if roots.is_empty() {
            return Err("None of the selected devices is placed".into());
        }
        self.delete_items_3d(&roots)
    }
}

/// What the navigator asks for once drawn; `Vec<ObjectId>` are devices of it.
enum Do {
    Place(Vec<ObjectId>),
    /// One of the parts of a device placed separately.
    PlacePart(Unit),
    NewDevice,
    Import(seized_core::list_import::Kind),
    GoTo(Vec<ObjectId>),
    Delete(Vec<ObjectId>),
    Properties(ObjectId),
    SelectAll,
    Common(Common),
}

/// The menu of the devices `these`.
fn menu(ui: &mut egui::Ui, i: &I18n, state: &AppState, these: &[&Mounted], ask: &mut Option<Do>) {
    let ids: Vec<ObjectId> = these.iter().map(|d| d.id).collect();
    let edit = state.can_edit();
    let open = state.view3d.layout_space.is_some();
    let any = |f: fn(&Mounted) -> bool| these.iter().any(|d| f(d));
    for (enabled, label, a) in [
        (
            edit && open && any(Mounted::to_place),
            "Place devices",
            Do::Place(ids.clone()),
        ),
        (edit && open, "New device…", Do::NewDevice),
        (
            any(|d| d.in_schematic || d.is_placed()),
            "Go to (graphic)",
            Do::GoTo(ids.clone()),
        ),
        (
            edit && any(Mounted::is_placed),
            "Delete placement",
            Do::Delete(ids.clone()),
        ),
        (true, "Properties", Do::Properties(ids[0])),
        (true, "Select all", Do::SelectAll),
    ] {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(label)))
            .clicked()
        {
            *ask = Some(a);
            ui.close();
        }
    }
    ui.separator();
    if let Some(c) = crate::nav_commands::menu(
        ui,
        i,
        &ids,
        crate::nav_commands::Rows::Functions,
        Some(&state.mounting_nav.mode),
    ) {
        *ask = Some(Do::Common(c));
    }
}

/// One device: its state in the layout spaces, selecting, dragging, going to it, its menu.
fn row(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    all: &[&Mounted],
    d: &Mounted,
    label: &str,
    out: &mut (Click, Option<Do>),
) {
    use crate::icons::{badge, ui as icon};
    let selected = &state.mounting_nav.selected;
    let r = ui
        .horizontal(|ui| {
            badge(ui, icon::DEVICE, i.tr("Device"));
            if d.is_placed() {
                let (key, tip) = if d.in_schematic {
                    (icon::IN_LAYOUT_SPACE, "Placed in a layout space")
                } else {
                    (
                        icon::ONLY_IN_LAYOUT_SPACE,
                        "Placed in a layout space, not in the schematic",
                    )
                };
                badge(ui, key, i.tr(tip));
            }
            ui.selectable_label(selected.contains(&d.id), label)
                .interact(egui::Sense::drag())
        })
        .inner;
    let these: Vec<&Mounted> = if selected.contains(&d.id) {
        let ours = all.iter().filter(|x| selected.contains(&x.id));
        ours.copied().collect()
    } else {
        vec![d]
    };
    // Dragged onto a surface of the 3D view, with the other selected ones.
    if r.drag_started() && these.iter().any(|d| d.to_place()) {
        r.dnd_set_drag_payload(crate::device_nav::DraggedFunctions(
            these.iter().map(|d| d.id).collect(),
        ));
    }
    if r.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if r.clicked() {
        out.0 = Some((d.id, ui.input(|inp| inp.modifiers)));
    }
    if r.double_clicked() {
        out.1 = Some(Do::GoTo(vec![d.id]));
    }
    r.context_menu(|ui| menu(ui, i, state, &these, &mut out.1));
}

/// The parts of device `d` that are placed separately (PART-023), below it.
fn parts(ui: &mut egui::Ui, i: &I18n, state: &AppState, d: &Mounted, ask: &mut Option<Do>) {
    use crate::icons::{badge, ui as icon};
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    if d.units.len() < 2 {
        return;
    }
    let edit = state.can_edit() && state.view3d.layout_space.is_some();
    ui.indent(("parts3d", d.id), |ui| {
        for (unit, placed) in &d.units {
            let number = unit
                .part(doc)
                .map_or("", |p| p.text(seized_core::parts::NUMBER_KEY));
            ui.horizontal(|ui| {
                if *placed {
                    let tip = i.tr("Placed in a layout space");
                    badge(ui, icon::IN_LAYOUT_SPACE, tip);
                    ui.label(number);
                } else {
                    ui.label(number);
                    let place = egui::Button::new(i.tr("Place")).small();
                    if ui.add_enabled(edit, place).clicked() {
                        *ask = Some(Do::PlacePart(*unit));
                    }
                }
            });
        }
    });
}

/// The commands above the devices.
fn commands(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, ask: &mut Option<Do>) {
    let edit = state.can_edit();
    ui.horizontal(|ui| {
        // MFG-034: devices and connections from lists, for placing here afterwards.
        for (kind, label) in [
            (
                seized_core::list_import::Kind::Devices,
                "Import device data",
            ),
            (
                seized_core::list_import::Kind::Connections,
                "Import connection data",
            ),
        ] {
            if ui
                .add_enabled(edit, egui::Button::new(i.tr(label)))
                .clicked()
            {
                *ask = Some(Do::Import(kind));
            }
        }
    });
    if state.view3d.layout_space.is_none() {
        ui.weak(i.tr("Open a layout space in the layout space navigator"));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        let selected = &state.mounting_nav.selected;
        if ui
            .add_enabled(
                edit && !selected.is_empty(),
                egui::Button::new(i.tr("Place devices")),
            )
            .clicked()
        {
            *ask = Some(Do::Place(selected.clone()));
        }
        if ui
            .add_enabled(edit, egui::Button::new(i.tr("New device…")))
            .on_hover_text(i.tr("Choose a part and place its device with the next click"))
            .clicked()
        {
            *ask = Some(Do::NewDevice);
        }
    });
}

/// The question before placements are deleted.
fn question(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, all: &[&Mounted]) {
    let Some(ids) = state.mounting_nav.confirm_delete.clone() else {
        return;
    };
    let placed: Vec<&&Mounted> = all
        .iter()
        .filter(|d| ids.contains(&d.id) && d.is_placed())
        .collect();
    let count: usize = placed.iter().map(|d| d.items.len()).sum();
    ui.label(
        i.tr("Delete {0} placements? The devices keep their parts.")
            .replace("{0}", &count.to_string()),
    );
    // A device made of nothing but its 3D items goes with them.
    let only: Vec<&str> = placed
        .iter()
        .filter(|d| d.items.contains(&d.id))
        .map(|d| full_name(d))
        .collect();
    if !only.is_empty() {
        ui.label(
            i.tr("Only in the layout space, so deleted altogether: {0}")
                .replace("{0}", &only.join(", ")),
        );
    }
    if let Some(yes) = crate::panel_layout_nav::yes_no(ui, i) {
        state.mounting_nav.confirm_delete = None;
        if yes && let Err(e) = state.delete_mounted(&ids) {
            state.status = e;
        }
    }
}

fn run(state: &mut AppState, a: Do, order: &[ObjectId]) {
    let r = match a {
        Do::Place(ids) => {
            state.mounting_nav.selected = ids;
            state.start_tool3d(crate::tools3d_ui::Command::Devices)
        }
        Do::PlacePart(unit) => state.place_unit_3d(unit),
        Do::NewDevice => state.new_device_dialog(Vec::new()).map(|d| {
            state.dialog = Some(crate::state::Dialog::NewDevice(Box::new(
                crate::device_insert_ui::NewDevice {
                    place_3d: true,
                    ..d
                },
            )));
        }),
        Do::Import(kind) => {
            state.open_list_import(kind);
            Ok(())
        }
        Do::GoTo(ids) => state.go_to_mounted(&ids),
        Do::Delete(ids) => {
            state.mounting_nav.confirm_delete = Some(ids);
            Ok(())
        }
        Do::Properties(id) => {
            state.layout_space_properties(id);
            Ok(())
        }
        Do::SelectAll => {
            state.mounting_nav.selected = order.to_vec();
            Ok(())
        }
        Do::Common(c) => {
            crate::nav_commands::run(
                state,
                c,
                Some(|s| (&mut s.mounting_nav.mode, &mut s.mounting_nav.selected)),
            );
            Ok(())
        }
    };
    if let Err(e) = r {
        state.status = e;
    }
}

/// The navigator panel.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state.session().is_none() {
        ui.weak(i.tr("No project is open."));
        return;
    }
    crate::filter_ui::nav_selector(state, ui, NavList::MountingLayout);
    ui.horizontal(|ui| {
        let nav = &mut state.mounting_nav;
        nav.mode.bar(ui, &i);
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut nav.find).labelled_by(l.id);
    });
    let mut out: (Click, Option<Do>) = (None, None);
    commands(state, ui, &i, &mut out.1);
    let groups = state.mounting_shown();
    let all: Vec<&Mounted> = groups.iter().flat_map(|g| &g.devices).collect();
    // What the filter hides is not placed or deleted unseen.
    state
        .mounting_nav
        .selected
        .retain(|id| all.iter().any(|d| d.id == *id));
    question(state, ui, &i, &all);
    ui.separator();
    let order = if state.mounting_nav.mode.list {
        list_ui(state, ui, &i, &all, &mut out)
    } else {
        egui::ScrollArea::both().show(ui, |ui| {
            if all.is_empty() {
                ui.label(i.tr("No devices"));
            }
            for g in &groups {
                let rows = |ui: &mut egui::Ui, out: &mut _| {
                    for d in &g.devices {
                        row(ui, &i, state, &all, d, &d.name, out);
                        parts(ui, &i, state, d, &mut out.1);
                    }
                };
                let title = match g.name.as_deref() {
                    Some("") => {
                        rows(ui, &mut out);
                        continue;
                    }
                    Some(name) => name,
                    None => i.tr("Without DT"),
                };
                egui::CollapsingHeader::new(title)
                    .id_salt(("mounting_layout_3d", &g.name))
                    .default_open(true)
                    .show(ui, |ui| rows(ui, &mut out));
            }
        });
        all.iter().map(|d| d.id).collect()
    };
    if let Some((id, keys)) = out.0 {
        let nav = &mut state.mounting_nav;
        crate::nav_commands::select(&mut nav.selected, &mut nav.anchor, id, keys, &order);
    }
    if let Some(a) = out.1 {
        run(state, a, &order);
    }
}

/// The list view; returns the devices in the order shown.
fn list_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    all: &[&Mounted],
    out: &mut (Click, Option<Do>),
) -> Vec<ObjectId> {
    let mode = state.mounting_nav.mode.clone();
    let listed: Vec<&Mounted> = all.iter().filter(|d| mode.shows(d.id)).copied().collect();
    let by_id: std::collections::HashMap<ObjectId, &Mounted> =
        listed.iter().map(|d| (d.id, *d)).collect();
    let ids: Vec<ObjectId> = listed.iter().map(|d| d.id).collect();
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return ids;
    };
    let cell = |id: ObjectId, c: usize| {
        let d = by_id[&id];
        let mut texts: Vec<String> = match c {
            0 => vec![full_name(d).to_string()],
            1 => d
                .functions
                .iter()
                .flat_map(|f| pr::references(doc, *f))
                .map(|r| r.text(pr::NUMBER_KEY).to_string())
                .collect(),
            _ => d
                .items
                .iter()
                .filter_map(|x| doc.get(p3::layout_space_of(doc, doc.get(*x)?)?))
                .map(seized_core::layout_space::label)
                .collect(),
        };
        // A placement carries the parts of its device again.
        let mut seen = std::collections::HashSet::new();
        texts.retain(|t| seen.insert(t.clone()));
        texts.join(", ")
    };
    let drawn = LIST.show_about(
        state,
        ui,
        i,
        &mode,
        &ids,
        |id| by_id[&id].functions.clone(),
        cell,
        |ui, id, text| row(ui, i, state, all, by_id[&id], &text, out),
    );
    let shown = drawn.shown.clone();
    drawn.apply(state, &LIST, |s| &mut s.mounting_nav.mode);
    shown
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "data.mounting_layout_3d_navigator",
            "3D mounting layout",
            "Open the 3D mounting layout navigator: the project's devices, placed onto a mounting surface one after another",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(
                &mut s.dock,
                &mut s.flyouts,
                crate::dock::Tab::MountingLayout3d,
            );
            Ok(())
        },
    );
    r.enabled_when("data.mounting_layout_3d_navigator", AppState::has_project);
}
