//! The function definitions dialog (T3.1; spec FUN-012): the delivered tree with a find
//! field, and the highlighted definition's attributes and connection point data, read-only.

use crate::i18n::I18n;
use seized_core::function_definitions::{Definition, Library, Node, Points, library};
use seized_core::plc::PointType;
use seized_core::point_logic::{Field, PointLogic};

/// The dialog's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DefinitionsDialog {
    /// Filters every name of the tree as typed; empty shows the whole tree.
    pub find: String,
    /// Index of the highlighted definition in the library.
    pub selected: Option<usize>,
    pub tab: InfoTab,
    /// The find field has had its initial focus.
    pub focused: bool,
    /// Opened to choose a function's definition: OK and Cancel instead of Close, and the
    /// keep-logic check box (FUN-012).
    pub choosing: bool,
    /// The function keeps its connection point logic with the new definition.
    pub keep_logic: bool,
    pub offer: Offer,
}

/// Which definitions the dialog offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Offer {
    /// Choosing for a component: only definitions with at least this many connection
    /// points (or a variable count) are offered, so its symbol's points stay assigned
    /// (FUN-010).
    pub min_points: Option<usize>,
    /// Choosing a function template's definition: general definitions, which stand for a
    /// group, are not offered (PART-021).
    pub exact_only: bool,
    /// Choosing for a bus port or a normal PLC connection point: definitions of its own
    /// type only (NEWS-015).
    pub point_type: Option<PointType>,
}

impl Offer {
    fn includes(&self, def: &Definition) -> bool {
        !(self.exact_only && def.general)
            && self
                .min_points
                .is_none_or(|m| def.point_count().is_none_or(|n| n >= m))
            && self
                .point_type
                .is_none_or(|t| seized_core::plc::point_type(def) == Some(t))
    }
}

/// What a frame of the dialog ended with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Open,
    Closed,
    /// The definition with this key was chosen.
    Chosen(String),
}

/// The tabs on the right.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum InfoTab {
    #[default]
    Attributes,
    PointData,
}

/// Show the dialog; true when it closes.
pub fn dialog_ui(ui: &mut egui::Ui, i: &I18n, d: &mut DefinitionsDialog) -> Answer {
    let lib = library();
    let needle = d.find.trim().to_lowercase();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        let r = ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
        if !std::mem::replace(&mut d.focused, true) {
            r.request_focus();
        }
    });
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(380.0);
            egui::ScrollArea::vertical()
                .id_salt("fdef_tree")
                .max_height(400.0)
                .auto_shrink([false, false])
                .show(ui, |ui| tree(ui, i, lib, &needle, d));
        });
        // No vertical separator: in a row it takes the whole available height, and an
        // auto-sized window then grows every frame.
        ui.add_space(12.0);
        ui.vertical(|ui| {
            // A fixed width: long paths wrap and wide point tables scroll, so the
            // window keeps its size while definitions are browsed.
            ui.set_width(480.0);
            match d.selected.and_then(|s| lib.definitions.get(s)) {
                Some(def) => info(ui, i, def, &mut d.tab),
                None => {
                    ui.weak(i.tr("Select a function definition."));
                }
            }
        });
    });
    ui.separator();
    if !d.choosing {
        return if ui.button(i.tr("Close")).clicked() {
            Answer::Closed
        } else {
            Answer::Open
        };
    }
    ui.checkbox(
        &mut d.keep_logic,
        i.tr("Keep connection point logic of the function"),
    );
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match d.selected.and_then(|s| lib.definitions.get(s)) {
            Some(def) => Answer::Chosen(def.key.clone()),
            None => Answer::Open,
        },
        Some(false) => Answer::Closed,
        None => Answer::Open,
    }
}

/// Whether an offered definition shows under a filter: any name on its path contains it.
fn visible(def: &Definition, needle: &str, offer: &Offer) -> bool {
    offer.includes(def)
        && (needle.is_empty() || def.path.iter().any(|n| n.to_lowercase().contains(needle)))
}

fn tree(ui: &mut egui::Ui, i: &I18n, lib: &Library, needle: &str, d: &mut DefinitionsDialog) {
    let filtering = !needle.is_empty();
    // Branches the offer empties go too (FUN-010), without opening the others.
    let offer = d.offer;
    let hiding = filtering || offer != Offer::default();
    let mut any = false;
    for disc in &lib.disciplines {
        let defs = |n: &Node| -> Vec<usize> {
            let mut out = Vec::new();
            collect(n, &mut out);
            out.retain(|x| visible(&lib.definitions[*x], needle, &offer));
            out
        };
        if hiding && defs(disc).is_empty() {
            continue;
        }
        any = true;
        // While filtering every branch is open; the filter's open state is kept apart from
        // the tree's, so clearing the field brings the tree back as it was.
        let header = |name: &str, key: &str| {
            egui::CollapsingHeader::new(name)
                .id_salt((key.to_string(), filtering))
                .default_open(filtering)
        };
        header(&disc.name, &disc.key).show(ui, |ui| {
            if disc.children.is_empty() {
                ui.weak(i.tr("Not delivered yet"));
            }
            for area in &disc.children {
                if defs(area).is_empty() {
                    continue;
                }
                let k = format!("{}/{}", disc.key, area.key);
                header(&area.name, &k).show(ui, |ui| {
                    for cat in &area.children {
                        if defs(cat).is_empty() {
                            continue;
                        }
                        let k = format!("{k}/{}", cat.key);
                        header(&cat.name, &k).show(ui, |ui| {
                            for group in &cat.children {
                                let shown = defs(group);
                                if shown.is_empty() {
                                    continue;
                                }
                                let k = format!("{k}/{}", group.key);
                                header(&group.name, &k).show(ui, |ui| {
                                    for x in shown {
                                        leaf(ui, i, &lib.definitions[x], x, d);
                                    }
                                });
                            }
                        });
                    }
                });
            }
        });
    }
    if !any {
        ui.weak(i.tr("No function definition matches."));
    }
}

fn collect(n: &Node, out: &mut Vec<usize>) {
    out.extend(&n.definitions);
    for c in &n.children {
        collect(c, out);
    }
}

fn leaf(ui: &mut egui::Ui, i: &I18n, def: &Definition, x: usize, d: &mut DefinitionsDialog) {
    let mut text = egui::RichText::new(def.name());
    if def.deprecated {
        text = egui::RichText::new(format!("{} ({})", def.name(), i.tr("deprecated"))).weak();
    }
    if ui.selectable_label(d.selected == Some(x), text).clicked() {
        d.selected = Some(x);
    }
}

fn info(ui: &mut egui::Ui, i: &I18n, def: &Definition, tab: &mut InfoTab) {
    ui.strong(def.name());
    ui.weak(def.path[..4].join(" › "));
    ui.horizontal(|ui| {
        ui.selectable_value(tab, InfoTab::Attributes, i.tr("Attributes"));
        ui.selectable_value(tab, InfoTab::PointData, i.tr("Connection point data"));
    });
    ui.separator();
    match tab {
        InfoTab::Attributes => attributes(ui, i, def),
        InfoTab::PointData => point_data(ui, i, def),
    }
}

fn attributes(ui: &mut egui::Ui, i: &I18n, def: &Definition) {
    let flags = [
        ("Main function", def.main),
        ("Safety function", def.safety),
        ("With signal isolation", def.signal_isolation),
        ("Net-connecting", def.net_connecting),
        ("General definition", def.general),
        ("Deprecated", def.deprecated),
    ];
    for (label, mut v) in flags {
        ui.add_enabled(false, egui::Checkbox::new(&mut v, i.tr(label)));
    }
    egui::Grid::new("fdef_attributes")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(i.tr("Description"));
            ui.add(egui::Label::new(def.path.join(" › ")).wrap());
            ui.end_row();
            ui.label(i.tr("Report"));
            ui.label(i.tr(def.report.title()));
            ui.end_row();
            ui.label(i.tr("Connection points"));
            ui.label(match def.point_count() {
                Some(n) => n.to_string(),
                None => i.tr("variable (n)").to_string(),
            });
            ui.end_row();
            let extra = def.report.extra_properties();
            if !extra.is_empty() {
                ui.label(i.tr("Additional properties"));
                let reg = seized_core::props::PropertyRegistry::shared();
                ui.label(
                    extra
                        .iter()
                        .map(|k| {
                            let name = reg
                                .get(seized_core::function::CLASS, k)
                                .map_or(*k, |d| d.name.as_str());
                            i.tr(name).to_string()
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                );
                ui.end_row();
            }
        });
}

/// One column per connection point, one row per logic field (FUN-007 without the symbol
/// mapping and source/target), then the designation and description sets.
fn point_data(ui: &mut egui::Ui, i: &I18n, def: &Definition) {
    let columns: Vec<(String, &PointLogic)> = match &def.points {
        Points::Fixed(p) => p
            .iter()
            .enumerate()
            .map(|(k, l)| ((k + 1).to_string(), l))
            .collect(),
        // The common points and the last one (FUN-004).
        Points::Variable { common, last } => vec![("n".into(), common), ("z".into(), last)],
    };
    if columns.is_empty() {
        ui.weak(i.tr("This function definition has no connection points."));
        return;
    }
    egui::ScrollArea::both()
        .id_salt("fdef_points")
        .max_height(400.0)
        .show(ui, |ui| {
            egui::Grid::new("fdef_points_grid")
                .num_columns(columns.len() + 1)
                .striped(true)
                .show(ui, |ui| {
                    ui.label("");
                    for (title, _) in &columns {
                        ui.strong(title);
                    }
                    ui.end_row();
                    for f in Field::of_definition() {
                        ui.label(i.tr(f.title()));
                        for (_, l) in &columns {
                            ui.label(i.tr(&l.text(f)));
                        }
                        ui.end_row();
                    }
                    let sets = [
                        ("Designation", &def.designations),
                        ("Description", &def.descriptions),
                    ];
                    for (title, sets) in sets {
                        for (k, set) in sets.iter().enumerate() {
                            ui.label(format!("{} {}", i.tr(title), k + 1));
                            for v in set {
                                ui.label(v);
                            }
                            ui.end_row();
                        }
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::{Offer, visible};
    use seized_core::function_definitions::library;
    use seized_core::plc::{PointType, point_type};

    #[test]
    fn the_point_filter_hides_definitions_with_fewer_points() {
        // FUN-010 acceptance: for a 6-point symbol, 2-point definitions are not offered;
        // definitions with a variable number of points are.
        let lib = library();
        let of = |min_points| Offer {
            min_points,
            ..Offer::default()
        };
        let count = |m| {
            let offer = of(m);
            lib.definitions
                .iter()
                .filter(|d| visible(d, "", &offer))
                .count()
        };
        assert_eq!(count(None), lib.definitions.len());
        assert!(count(Some(6)) < count(None));
        for d in &lib.definitions {
            let shown = visible(d, "", &of(Some(6)));
            match d.point_count() {
                Some(n) => assert_eq!(shown, n >= 6, "{}", d.key),
                None => assert!(shown, "{}", d.key),
            }
        }
    }

    #[test]
    fn choosing_a_template_offers_exact_definitions_only() {
        // PART-021: a function template needs an exact definition.
        let lib = library();
        assert!(lib.definitions.iter().any(|d| d.general));
        let offer = Offer {
            exact_only: true,
            ..Offer::default()
        };
        for d in &lib.definitions {
            assert_eq!(visible(d, "", &offer), !d.general, "{}", d.key);
        }
    }

    #[test]
    fn bus_ports_and_plc_points_are_offered_their_own_definitions() {
        // NEWS-015: an input becomes an output, never a network / bus cable point.
        for t in [PointType::Point, PointType::BusPort] {
            let offer = Offer {
                point_type: Some(t),
                ..Offer::default()
            };
            let shown: Vec<_> = library()
                .definitions
                .iter()
                .filter(|d| visible(d, "", &offer))
                .collect();
            assert!(shown.len() > 1);
            assert!(shown.iter().all(|d| point_type(d) == Some(t)));
        }
    }
}
