//! The Properties tab of the document panel (HPRJ-034, T14.23): what is selected in a harness
//! 3D document, section by section. Attached documents and part properties look the same on
//! a drawing (`harness_board_props_ui`), which shows them with the functions here.

use eframe::egui;
use seized_core::harness_doc::{self as hd, Section};
use seized_core::harness_doc_exchange as hx;
use seized_core::harness_manipulate as hm;
use seized_core::harness_part::{NumberType, external_numbers};
use seized_core::harness_part_extras::{self as px, LinkKind};
use seized_core::harness_paths as hpa;
use seized_core::harness_route_class as rc;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::parts;
use seized_core::{harness_cable_units as cu, harness_project as hpj};

use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;
use crate::widgets::{kept, text_field};

/// Which part properties are listed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartFilter {
    /// Those without a value too.
    pub all: bool,
    pub text: String,
}

/// What the tab keeps between frames.
#[derive(Debug, Clone, Default)]
pub struct ObjectView {
    free: crate::free_ui::FreeDraft,
    part: PartFilter,
}

impl AppState {
    /// Puts coordinate `axis` of object `id` at `to` mm; its slaves come along, and what is
    /// anchored stays (HPRJ-034, HPRJ-071).
    pub fn put_harness_object(&mut self, id: ObjectId, axis: usize, to: f64) -> Result<(), String> {
        let doc = self.project_doc()?;
        let o = doc.get(id).ok_or("No such object")?;
        let mut by = [0.0; 3];
        by[axis] = to - hm::origin(doc, o)[axis];
        self.move_harness_objects(&[id], by, false)
    }

    /// Turns placed part `id` so that it stands at `angles`, degrees about X, then Y, then Z.
    pub fn turn_harness_object(&mut self, id: ObjectId, angles: [f64; 3]) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let o = doc.get(id).ok_or("No such object")?;
        let changes = hm::set_angles(doc, document, o, angles)?;
        self.harness_project_commit("Rotate", changes)
    }

    /// Object `id`'s cable unit: into `unit`, or out of the one it is in.
    pub fn assign_harness_cable_unit(
        &mut self,
        id: ObjectId,
        unit: Option<ObjectId>,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let mut work = self.project_doc()?.clone();
        let mut changes = Vec::new();
        if let Some(old) = cu::unit_of(&work, document, id) {
            changes.push(cu::remove(&work, old, &[id])?);
            seized_core::command::apply_raw(&mut work, changes.clone());
        }
        if let Some(u) = unit {
            changes.push(cu::add(&work, document, u, &[id])?);
        }
        self.harness_project_commit("Cable unit", changes)
    }

    /// The free properties of object `id` (HPRJ-034).
    pub fn set_harness_object_free(
        &mut self,
        id: ObjectId,
        all: &[px::Free],
    ) -> Result<(), String> {
        let change = px::set_free(id, hpj::FREE_KEY, all)?;
        self.harness_project_commit("Free properties", vec![change])
    }
}

/// The Properties tab.
pub fn show(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    view: &mut ObjectView,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(o) = state.selection3d.first().and_then(|id| doc.get(*id)) else {
        ui.label(i.tr("Select an object."));
        return;
    };
    let part = hd::stored_part(doc, o);
    let documents = part.map(|p| px::documents(doc, p.id)).unwrap_or_default();
    for section in hd::sections(o) {
        let empty = match section {
            Section::AttachedDocuments => documents.is_empty(),
            Section::PartProperties => part.is_none(),
            _ => false,
        };
        if empty {
            continue;
        }
        let open = matches!(
            section,
            Section::General | Section::Position | Section::Path | Section::Harness
        );
        egui::CollapsingHeader::new(i.tr(label(section)))
            .id_salt(("harness_object", section))
            .default_open(open)
            .show(ui, |ui| match section {
                Section::General => {
                    egui::Grid::new("harness_obj_general")
                        .show(ui, |ui| general(state, ui, doc, o, part, asks));
                }
                Section::Advanced => advanced(state, ui, doc, o, part, asks),
                Section::Position => position(ui, i, doc, o, asks),
                Section::Constraints => constraints(ui, i, doc, o, asks),
                Section::Routing => crate::harness_route_ui::classes_section(ui, state, o, asks),
                Section::AttachedDocuments => attached(ui, i, &documents, asks),
                Section::FreeProperties => free(state, ui, doc, o, part, view, asks),
                Section::PartProperties => {
                    if let Some(p) = part {
                        part_properties(ui, state, p, &mut view.part);
                    }
                }
                Section::Harness => {
                    crate::harness_group_ui::harness_section(ui, i, doc, o, asks);
                }
                Section::Path => crate::harness_draw_ui::path_section(ui, i, doc, o, asks),
            });
    }
}

fn label(s: Section) -> &'static str {
    match s {
        Section::General => "General",
        Section::Advanced => "Advanced",
        Section::Position => "Position",
        Section::Constraints => "Constraints",
        Section::Routing => "Routing",
        Section::AttachedDocuments => "Attached documents",
        Section::FreeProperties => "Free properties",
        Section::PartProperties => "Part properties",
        Section::Path => "Path",
        Section::Harness => "Wire harness",
    }
}

fn general(
    state: &AppState,
    ui: &mut egui::Ui,
    doc: &Document,
    o: &Object,
    part: Option<&Object>,
    asks: &mut Vec<Ask>,
) {
    let i = &state.i18n;
    let id = o.id;
    if o.class != hpa::CONTROL_POINT_CLASS {
        let l = ui.label(i.tr("Name"));
        let mut text = o.text(hd::NAME_KEY).to_string();
        if kept(ui, id, &mut text, |ui, t| {
            ui.text_edit_singleline(t).labelled_by(l.id)
        }) {
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_harness_object_text(id, hd::NAME_KEY, &text)
            }));
        }
        ui.end_row();
    }
    if let Some((path, k)) = point(state, doc, o) {
        let radius = hpa::evaluate(doc, path).actual_radius;
        ui.label(i.tr("Actual bending radius"));
        ui.label(format!("{:.1} mm", radius.get(k).copied().unwrap_or(0.0)));
        ui.end_row();
    }
    let placed = o.class == hd::PLACEMENT_CLASS;
    if placed || o.class == hd::PATH_CLASS {
        crate::harness_group_ui::harness_row(ui, i, doc, o, asks);
        cable_unit(ui, i, doc, o, asks);
        let (number, variant) = hd::part_of(o);
        let number_of = |kind| {
            let all = part
                .map(|p| external_numbers(doc, p.id))
                .unwrap_or_default();
            all.into_iter().find(|n| n.kind == kind).map(|n| n.number)
        };
        for (name, value) in [
            ("Part number", Some(number.to_string())),
            ("Part variant", Some(variant.to_string())),
            ("Internal number", number_of(NumberType::Internal)),
            (
                "Project BOM ID",
                seized_core::harness_bom::id_of(doc, number, variant),
            ),
        ] {
            if let Some(v) = value.filter(|v| !v.is_empty()) {
                ui.label(i.tr(name));
                ui.label(v);
                ui.end_row();
            }
        }
        if let Some(p) = part {
            alternatives(ui, i, doc, id, p, asks);
        }
    }
    for (name, key, on) in [
        ("Selectable", hd::UNSELECTABLE_KEY, hd::selectable(o)),
        (
            "Highlighted permanently",
            hd::HIGHLIGHTED_KEY,
            hd::highlighted(o),
        ),
    ] {
        let mut v = on;
        if ui.checkbox(&mut v, i.tr(name)).changed() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.toggle_harness_state(id, key)
            }));
        }
        ui.end_row();
    }
}

/// The path point meant, and its place along its path: `o` itself, or the one chosen on it.
fn point<'a>(state: &AppState, doc: &'a Document, o: &'a Object) -> Option<(&'a Object, usize)> {
    if o.class == hpa::CONTROL_POINT_CLASS {
        let path = doc.get(o.parent?)?;
        let k = hpa::control_points(doc, path.id)
            .iter()
            .position(|c| c.id == o.id)?;
        // The path's start is point 0.
        return Some((path, k + 1));
    }
    let p = state.harness_mouse.point.filter(|p| p.path == o.id)?;
    (1..=hpa::control_points(doc, o.id).len())
        .contains(&p.k)
        .then_some((o, p.k))
}

fn cable_unit(ui: &mut egui::Ui, i: &I18n, doc: &Document, o: &Object, asks: &mut Vec<Ask>) {
    let Some(document) = o.parent else { return };
    let units = cu::units(doc, document);
    let now = cu::unit_of(doc, document, o.id);
    if units.is_empty() {
        return;
    }
    let name = |u: Option<ObjectId>| {
        let u = u.and_then(|u| doc.get(u));
        u.map_or(i.tr("(none)"), |u| u.text(hd::NAME_KEY))
            .to_string()
    };
    let l = ui.label(i.tr("Cable unit"));
    let mut chosen = now;
    egui::ComboBox::from_id_salt(("harness_object_unit", o.id))
        .selected_text(name(now))
        .show_ui(ui, |ui| {
            for u in std::iter::once(None).chain(units.iter().map(|u| Some(u.id))) {
                ui.selectable_value(&mut chosen, u, name(u));
            }
        })
        .response
        .labelled_by(l.id);
    if chosen != now {
        let id = o.id;
        asks.push(Box::new(move |s: &mut AppState| {
            s.assign_harness_cable_unit(id, chosen)
        }));
    }
    ui.end_row();
}

/// The alternatives of the part, each to put in its place.
fn alternatives(
    ui: &mut egui::Ui,
    i: &I18n,
    doc: &Document,
    id: ObjectId,
    part: &Object,
    asks: &mut Vec<Ask>,
) {
    let links = px::links(doc, part.id, LinkKind::Alternative);
    if links.is_empty() {
        return;
    }
    let of = |l: &Object| {
        let text = |k| l.text(k).to_string();
        (text(px::LINK_NUMBER_KEY), text(px::LINK_VARIANT_KEY))
    };
    let salt = egui::Id::unique(("harness_alternative", id));
    let mut chosen: (String, String) = ui
        .data(|d| d.get_temp(salt))
        .unwrap_or_else(|| of(links[0]));
    let l = ui.label(i.tr("Alternative parts"));
    ui.horizontal(|ui| {
        let name = |(n, v): &(String, String)| format!("{n} {v}").trim().to_string();
        egui::ComboBox::from_id_salt(salt)
            .selected_text(name(&chosen))
            .show_ui(ui, |ui| {
                for link in &links {
                    let to = of(link);
                    let text = name(&to);
                    ui.selectable_value(&mut chosen, to, text);
                }
            })
            .response
            .labelled_by(l.id);
        if ui.button(i.tr("Replace")).clicked() {
            let (n, v) = chosen.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.store_harness_part(&n, &v)?;
                s.replace_harness_objects(&[id], &n, &v)
            }));
        }
    });
    ui.end_row();
    ui.data_mut(|d| d.insert_temp(salt, chosen));
}

fn advanced(
    state: &AppState,
    ui: &mut egui::Ui,
    doc: &Document,
    o: &Object,
    part: Option<&Object>,
    asks: &mut Vec<Ask>,
) {
    let i = &state.i18n;
    let id = o.id;
    if o.class == hd::PLACEMENT_CLASS {
        crate::harness_group_ui::separator_row(ui, i, o, asks);
    } else {
        let classes = rc::classes(doc, o).join(", ");
        ui.label(format!("{}: {classes}", i.tr("Electrical classes")));
    }
    crate::harness_options_ui::object_options(ui, i, doc, o, asks);
    // The suppliers the part can be ordered from; the one preferred stands in the reports.
    let mut offered: Vec<String> = part
        .map(|p| external_numbers(doc, p.id))
        .unwrap_or_default()
        .into_iter()
        .filter(|n| n.kind == NumberType::Supplier)
        .map(|n| n.company)
        .collect();
    let own = part.map_or("", |p| p.text(parts::SUPPLIER_KEY));
    if !offered.iter().any(|s| s == own) {
        offered.push(own.to_string());
    }
    offered.retain(|s| !s.is_empty());
    let mut supplier = hd::supplier(doc, o);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Supplier"));
        let mut changed = kept(ui, (id, hd::SUPPLIER_KEY), &mut supplier, |ui, t| {
            ui.add(text_field(t, 140.0)).labelled_by(l.id)
        });
        ui.add_enabled_ui(!offered.is_empty(), |ui| {
            let menu = ui.menu_button("⏷", |ui| {
                for s in &offered {
                    if ui.button(s).clicked() {
                        supplier.clone_from(s);
                        changed = true;
                        ui.close();
                    }
                }
            });
            menu.response.accessible_name(i.tr("Choose supplier"));
        });
        if changed {
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_harness_object_text(id, hd::SUPPLIER_KEY, supplier.trim())
            }));
        }
    });
}

fn position(ui: &mut egui::Ui, i: &I18n, doc: &Document, o: &Object, asks: &mut Vec<Ask>) {
    let id = o.id;
    let number = |t: &str| {
        let t = t.trim().replace(',', ".");
        t.parse::<f64>().map_err(|_| format!("{t} is not a number"))
    };
    let shown = |v: f64| seized_core::harness_report_cells::plain(v);
    let row = |ui: &mut egui::Ui, name: &str, v: f64, unit: &str| -> Option<String> {
        let l = ui.label(name);
        let mut t = shown(v);
        let typed = ui
            .horizontal(|ui| {
                let typed = kept(ui, (id, name), &mut t, |ui, t| {
                    ui.add(text_field(t, 80.0)).labelled_by(l.id)
                });
                ui.label(unit);
                typed
            })
            .inner;
        ui.end_row();
        typed.then_some(t)
    };
    egui::Grid::new("harness_obj_position").show(ui, |ui| {
        let at = hm::origin(doc, o);
        for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
            if let Some(t) = row(ui, name, at[axis], "mm") {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.put_harness_object(id, axis, number(&t)?)
                }));
            }
        }
        if o.class == hd::PLACEMENT_CLASS {
            let angles = hm::orientation(o).to_xyz();
            for (axis, name) in ["Rot X", "Rot Y", "Rot Z"].into_iter().enumerate() {
                if let Some(t) = row(ui, i.tr(name), angles[axis], "°") {
                    asks.push(Box::new(move |s: &mut AppState| {
                        let mut to = angles;
                        to[axis] = number(&t)?;
                        s.turn_harness_object(id, to)
                    }));
                }
            }
        }
        if hx::is_imported(o)
            && let Some(t) = row(ui, i.tr("Scale"), hx::scale(o), "")
        {
            asks.push(Box::new(move |s: &mut AppState| {
                s.scale_harness_model(id, number(&t)?)
            }));
        }
    });
    let mut on = hm::anchored(o);
    if ui.checkbox(&mut on, i.tr("Anchored")).changed() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.anchor_harness_objects(&[id], on)
        }));
    }
}

fn constraints(ui: &mut egui::Ui, i: &I18n, doc: &Document, o: &Object, asks: &mut Vec<Ask>) {
    let Some(document) = o.parent else { return };
    let all = hm::constraints_of(doc, document, o.id);
    if all.is_empty() {
        ui.weak(i.tr("None"));
        return;
    }
    let name = |id| doc.get(id).map_or("", |o: &Object| o.text(hd::NAME_KEY));
    egui::Grid::new("harness_obj_constraints").show(ui, |ui| {
        for c in all {
            let Some((master, slave)) = hm::ends(c) else {
                continue;
            };
            let id = c.id;
            ui.label(format!("{} > {}", name(master), name(slave)));
            crate::harness_manipulate_ui::offset_field(ui, i, c, asks);
            // Selected, its menu turns it round.
            if ui.small_button(i.tr("Edit constraint")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.selection3d = vec![id];
                    Ok(())
                }));
            }
            if ui.small_button(i.tr("Delete constraint")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.delete_harness_constraint(id)
                }));
            }
            ui.end_row();
        }
    });
}

fn free(
    state: &AppState,
    ui: &mut egui::Ui,
    doc: &Document,
    o: &Object,
    part: Option<&Object>,
    view: &mut ObjectView,
    asks: &mut Vec<Ask>,
) {
    // The part's own, as the library gives them.
    for f in part.map(px::free_properties).unwrap_or_default() {
        ui.label(format!("{}: {}", f.name, f.value));
    }
    let id = o.id;
    let own = px::free_list(o.text(hpj::FREE_KEY));
    let names = hpj::used_free_names(doc);
    let read_only = !state.settings.bool(px::EDIT_FREE_SETTING);
    let salt = ("harness_object_free", id);
    let i = &state.i18n;
    if let Some(all) = crate::free_ui::editor(ui, i, salt, &own, &mut view.free, &names, read_only)
    {
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_harness_object_free(id, &all)
        }));
    }
}

/// The documents attached to a part, each to open.
pub(crate) fn attached(ui: &mut egui::Ui, i: &I18n, docs: &[&Object], asks: &mut Vec<Ask>) {
    for d in docs {
        let id = d.id;
        ui.horizontal(|ui| {
            if ui
                .link(crate::harness_part_extras_ui::document_name(d))
                .on_hover_text(i.tr("Open"))
                .clicked()
            {
                asks.push(Box::new(move |s: &mut AppState| {
                    crate::harness_part_extras_ui::open_document_of(s.project_doc()?, id)
                }));
            }
            ui.weak(d.text(px::DOC_DESCRIPTION_KEY));
        });
    }
}

/// The part's own properties and those the user defined, filled ones or all, with a filter
/// on their names and values.
pub(crate) fn part_properties(
    ui: &mut egui::Ui,
    state: &AppState,
    part: &Object,
    filter: &mut PartFilter,
) {
    let i = &state.i18n;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Filter"));
        ui.add(egui::TextEdit::singleline(&mut filter.text).desired_width(120.0))
            .labelled_by(l.id);
        ui.checkbox(&mut filter.all, i.tr("Show empty ones"));
    });
    let fmt = state.display_format();
    let want = filter.text.trim().to_lowercase();
    let Some(s) = state.session() else { return };
    egui::ScrollArea::vertical()
        .id_salt("harness_part_properties_scroll")
        .max_height(200.0)
        .show(ui, |ui| {
            egui::Grid::new("harness_part_properties_grid")
                .striped(true)
                .show(ui, |ui| {
                    for d in s.registry.listed(&part.class) {
                        let value = part.get(&d.key).map(|v| v.display(&fmt));
                        let value = value.unwrap_or_default();
                        if value.is_empty() && !filter.all {
                            continue;
                        }
                        let name = i.tr(&d.name);
                        let found = |t: &str| t.to_lowercase().contains(&want);
                        if !want.is_empty() && !found(name) && !found(&value) {
                            continue;
                        }
                        ui.label(name);
                        ui.label(value);
                        ui.end_row();
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_navigator::At;
    use seized_core::harness_paths::{End, PathKind};
    use seized_core::value::Value;

    fn number(s: &AppState, id: ObjectId) -> String {
        let o = s.project_doc().unwrap().get(id).unwrap();
        o.text(hd::PART_KEY).to_string()
    }

    #[test]
    fn a_connector_is_put_turned_ordered_elsewhere_and_replaced_by_its_alternative() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        for n in ["C-1", "C-2"] {
            crate::harness_place_ui::tests::library_connector(&mut s, n);
        }
        let of = |s: &AppState, n: &str| {
            let doc = s.library_doc().unwrap();
            doc.of_class(parts::CLASS)
                .find(|p| parts::Part(p).number() == n)
                .unwrap()
                .id
        };
        let c1 = of(&s, "C-1");
        let link = px::add_alternative(s.library_doc().unwrap(), c1, "C-2", "").unwrap();
        let l = s.harness_library.as_mut().unwrap();
        l.db.session.commit("alternative", vec![link.1]).unwrap();
        let doc = s.project_doc().unwrap();
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let source = crate::harness_place_ui::Source::Library;
        let x = s
            .place_harness_part(ws, source, "C-1", "", At::Free([0.0; 3]))
            .unwrap();
        s.put_harness_object(x, 0, 12.5).unwrap();
        s.turn_harness_object(x, [0.0, 0.0, 90.0]).unwrap();
        s.turn_harness_object(x, [0.0, 30.0, 90.0]).unwrap();
        let o = s.project_doc().unwrap().get(x).unwrap();
        assert_eq!(hd::position(o), [12.5, 0.0, 0.0]);
        let angles = hm::orientation(o).to_xyz();
        assert!((angles[1] - 30.0).abs() < 1e-6 && (angles[2] - 90.0).abs() < 1e-6);
        // HPRJ-071: anchored, it stays however it is moved.
        s.anchor_harness_objects(&[x], true).unwrap();
        assert!(s.put_harness_object(x, 0, 0.0).is_err());
        assert!(s.turn_harness_object(x, [0.0; 3]).is_err());
        s.set_harness_object_text(x, hd::SUPPLIER_KEY, "Acme")
            .unwrap();
        let (unit, c) = cu::create(s.project_doc().unwrap(), ws, None).unwrap();
        s.harness_project_commit("unit", vec![c]).unwrap();
        s.assign_harness_cable_unit(x, Some(unit)).unwrap();
        // The library's alternative came along with the part.
        let doc = s.project_doc().unwrap();
        let part = hd::stored_part(doc, doc.get(x).unwrap()).unwrap();
        assert_eq!(px::links(doc, part.id, LinkKind::Alternative).len(), 1);
        assert_eq!(hd::supplier(doc, doc.get(x).unwrap()), "Acme");
        assert_eq!(cu::unit_of(doc, ws, x), Some(unit));
        s.store_harness_part("C-2", "").unwrap();
        s.replace_harness_objects(&[x], "C-2", "").unwrap();
        assert_eq!(number(&s, x), "C-2");
        s.assign_harness_cable_unit(x, None).unwrap();
        assert_eq!(cu::unit_of(s.project_doc().unwrap(), ws, x), None);
        let free = crate::free_ui::new_row("Bag", px::FreeType::Text);
        s.set_harness_object_free(x, &[free]).unwrap();
        let o = s.project_doc().unwrap().get(x).unwrap();
        assert_eq!(px::free_list(o.text(hpj::FREE_KEY)).len(), 1);
    }

    #[test]
    fn a_wire_shows_its_routing_and_a_control_point_its_radius() {
        // HPRJ-034 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            tmp.path(),
            "P",
            &["V".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = s.project_doc().unwrap();
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        s.start_harness_path(PathKind::Bundle).unwrap();
        for p in [[0.0; 3], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0]] {
            s.harness_path_point(p).unwrap();
        }
        let bundle = s.finish_harness_path(None::<End>).unwrap();
        s.set_harness_object_text(bundle, hpa::RADIUS_KEY, "20")
            .unwrap();
        s.set_harness_object_text(bundle, hpa::INTERPOLATION_KEY, "rounded")
            .unwrap();
        let doc = s.project_doc().unwrap();
        let corner = hpa::control_points(doc, bundle)[0];
        assert_eq!(point(&s, doc, corner).map(|p| p.1), Some(1));
        let radius = hpa::evaluate(doc, doc.get(bundle).unwrap()).actual_radius;
        assert!((radius[1] - 20.0).abs() < 1e-6, "{radius:?}");
        let sections = |o: &Object| hd::sections(o).contains(&Section::Routing);
        assert!(sections(doc.get(bundle).unwrap()));
        assert!(!sections(corner));
        let mut wire = Object::new(hd::PATH_CLASS);
        let kind = Value::Text(PathKind::Wire.key().into());
        wire.props.insert_raw(hd::PATH_KIND_KEY, 0, kind);
        assert!(sections(&wire));
    }
}
