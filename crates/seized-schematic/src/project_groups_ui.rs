//! Project groups in the UI (T2.27; spec UI-046): the definitions table, the project's group,
//! the coloured edges of a group's projects, and the additional navigators.

use eframe::egui;
use seized_core::project_groups::{
    self, FIXED, GROUPS, NAVIGATORS, Navigator, NavigatorType, ProjectGroups,
};

use crate::i18n::I18n;
use crate::state::AppState;

/// Width of a project's coloured edge.
pub const EDGE: f32 = 3.0;

/// The definitions table (User > Display > Project groups): the groups with their colours,
/// then the additional navigators. Returns whether anything changed.
pub fn editor(
    ui: &mut egui::Ui,
    i: &I18n,
    g: &mut ProjectGroups,
    bg: seized_core::color::Background,
) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        egui::Grid::new("project_groups")
            .num_columns(4)
            .striped(true)
            .show(ui, |ui| {
                ui.strong(i.tr("Row"));
                ui.strong(i.tr("Name"));
                ui.strong(i.tr("Colour"));
                ui.strong(i.tr("Colour activated"));
                ui.end_row();
                for (k, group) in g.groups.iter_mut().enumerate() {
                    let row = ui.label((k + 1).to_string());
                    if k < FIXED.len() {
                        ui.label(i.tr(&group.name));
                    } else {
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut group.name).desired_width(180.0))
                            .labelled_by(row.id)
                            .changed();
                    }
                    // The first half of the reduced palette (UI-039), enough to tell groups apart.
                    ui.horizontal(|ui| {
                        for c in 0..16u8 {
                            let name = format!("{} {} {c}", i.tr("Colour"), k + 1);
                            if crate::color_ui::swatch(ui, c, bg, group.color == c, &name).clicked()
                            {
                                group.color = c;
                                changed = true;
                            }
                        }
                    });
                    let name = format!("{} {}", i.tr("Colour activated"), k + 1);
                    let r = ui.add(egui::Checkbox::without_text(&mut group.colored));
                    let on = group.colored;
                    r.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &name)
                    });
                    changed |= r.changed();
                    ui.end_row();
                }
            });
        ui.add_space(8.0);
        ui.strong(i.tr("Additional navigators"));
        let labels: Vec<String> = (1..=GROUPS as i64).map(|n| label(i, g, n)).collect();
        let mut remove = None;
        egui::Grid::new("project_group_navigators")
            .num_columns(4)
            .striped(true)
            .show(ui, |ui| {
                ui.strong(i.tr("Row"));
                ui.strong(i.tr("Type"));
                ui.strong(i.tr("Project group"));
                ui.label("");
                ui.end_row();
                for (k, nav) in g.navigators.iter_mut().enumerate() {
                    ui.label((k + 1).to_string());
                    ui.label(i.tr(match nav.kind {
                        NavigatorType::Pages => "Pages",
                    }));
                    egui::ComboBox::from_id_salt(("navigator_group", k))
                        .selected_text(labels[usize::from(nav.group.max(1)) - 1].as_str())
                        .show_ui(ui, |ui| {
                            for (n, l) in labels.iter().enumerate() {
                                let n = n as u8 + 1;
                                if ui.selectable_label(nav.group == n, l).clicked() {
                                    nav.group = n;
                                    changed = true;
                                }
                            }
                        });
                    if crate::icons::icon_button(ui, crate::icons::ui::REMOVE, i.tr("Remove"))
                        .clicked()
                    {
                        remove = Some(k);
                    }
                    ui.end_row();
                }
            });
        if let Some(k) = remove {
            g.navigators.remove(k);
            changed = true;
        }
        if g.navigators.len() < NAVIGATORS && ui.button(i.tr("Add navigator")).clicked() {
            g.navigators.push(Navigator {
                kind: NavigatorType::Pages,
                group: 1,
            });
            changed = true;
        }
    });
    changed
}

/// The name shown for group `n`: a predefined group's own, else "Project group 3: Pumps"
/// (UI-046: names shown after "Project group n:").
pub fn label(i: &I18n, g: &ProjectGroups, n: i64) -> String {
    match g.group(n) {
        Some(x) if usize::try_from(n).is_ok_and(|n| n <= FIXED.len()) => i.tr(&x.name).to_string(),
        Some(x) if x.name.trim().is_empty() => format!("{} {n}", i.tr("Project group")),
        Some(x) => format!("{} {n}: {}", i.tr("Project group"), x.name.trim()),
        None => String::new(),
    }
}

/// The project's group (Projects > project > Display): none or one of the five.
pub fn group_combo(
    ui: &mut egui::Ui,
    i: &I18n,
    g: &ProjectGroups,
    id: &str,
    n: &mut i64,
) -> egui::Response {
    let label = |n: i64| {
        if n == 0 {
            i.tr("None").to_string()
        } else {
            label(i, g, n)
        }
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(label(*n))
        .show_ui(ui, |ui| {
            for k in 0..=GROUPS as i64 {
                ui.selectable_value(n, k, label(k));
            }
        })
        .response
}

impl AppState {
    /// The group definitions.
    pub fn project_groups(&self) -> ProjectGroups {
        ProjectGroups::parse(&self.settings.text(project_groups::SETTING))
    }

    /// The colour marking the current project, when its group has one activated (UI-046).
    pub fn project_color(&self) -> Option<egui::Color32> {
        self.project.as_ref()?;
        let n = self.settings.int(project_groups::PROJECT_SETTING);
        let bg = seized_core::color::Background::from_key(
            &self.settings.text("user.graphics.background"),
        );
        self.project_groups()
            .color_of(n)
            .map(|c| crate::color_ui::color32(c, bg))
    }
}

/// A coloured edge left of `rect` (a project's mark, UI-046).
pub fn paint_edge(ui: &egui::Ui, rect: egui::Rect, color: egui::Color32) {
    let edge = egui::Rect::from_min_max(
        egui::pos2(rect.left() - EDGE - 2.0, rect.top()),
        egui::pos2(rect.left() - 2.0, rect.bottom()),
    );
    ui.painter().rect_filled(edge, 0.0, color);
}

/// Additional navigator `n` (UI-046): the page navigator with a view and filter of its own,
/// for the open projects of its group.
pub fn navigator(state: &mut AppState, ui: &mut egui::Ui, n: u8) {
    let i = state.i18n.clone();
    let Some(nav) = state
        .project_groups()
        .navigators
        .get(usize::from(n))
        .copied()
    else {
        ui.weak(i.tr("This navigator is no longer defined (Settings > Display > Project groups)."));
        return;
    };
    let (mut view, mut filter) = state.extra_navs.remove(&n).unwrap_or_else(|| {
        (
            Default::default(),
            crate::filter_ui::FilterChoice::new("filter.pages"),
        )
    });
    std::mem::swap(&mut state.nav, &mut view);
    std::mem::swap(&mut state.page_filter, &mut filter);
    state.nav_group = Some(i64::from(nav.group));
    crate::navigator::show(state, ui);
    state.nav_group = None;
    std::mem::swap(&mut state.nav, &mut view);
    std::mem::swap(&mut state.page_filter, &mut filter);
    state.extra_navs.insert(n, (view, filter));
}

impl AppState {
    /// Opens the additional navigators in their order, or closes them when all are open
    /// (View > Navigators > further navigators, UI-046).
    pub fn toggle_further_navigators(&mut self) -> Result<(), String> {
        let count = self.project_groups().navigators.len() as u8;
        if count == 0 {
            return Err(self
                .i18n
                .tr("No additional navigators are defined (Settings > Display > Project groups)")
                .to_string());
        }
        let all_open =
            (0..count).all(|n| crate::dock::contains(&self.dock, crate::dock::Tab::Navigator(n)));
        for n in 0..count {
            let tab = crate::dock::Tab::Navigator(n);
            if all_open == crate::dock::contains(&self.dock, tab) {
                crate::dock::toggle(&mut self.dock, tab);
            }
        }
        Ok(())
    }
}
