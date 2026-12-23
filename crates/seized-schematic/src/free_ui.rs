//! The free-properties grid shared by harness parts (HPRT-006) and harness project nodes
//! (HPRJ-017): name, type and value per row; Yes/no as a checkbox, a new Date starting as
//! today, names chosen from those used before.

use crate::widgets::text_field;
use eframe::egui;
use seized_core::harness_part_extras::{Free, FreeType};
use seized_core::units::UnitGroup;

/// The new row being typed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FreeDraft {
    pub name: String,
    pub kind: Option<FreeType>,
    /// The quantity of a property with unit: its base unit completes a bare number.
    pub quantity: Option<UnitGroup>,
}

/// The colour names offered (IEC 60757); any other name or `#rrggbb` can be typed.
const COLORS: [&str; 14] = [
    "black",
    "brown",
    "red",
    "orange",
    "yellow",
    "green",
    "blue",
    "violet",
    "grey",
    "white",
    "pink",
    "gold",
    "turquoise",
    "silver",
];

/// Shows `free` and, unless `read_only`, lets the user change values, remove rows and add a
/// row named in `draft` (or picked from `names`). The whole list as it should become when
/// the user changed something.
pub fn editor(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    free: &[Free],
    draft: &mut FreeDraft,
    names: &[String],
    read_only: bool,
) -> Option<Vec<Free>> {
    let mut out = None;
    egui::Grid::new(("free_properties", salt)).show(ui, |ui| {
        for (k, p) in free.iter().enumerate() {
            ui.label(&p.name);
            ui.label(i.tr(p.kind.label()));
            ui.add_enabled_ui(!read_only, |ui| {
                if p.kind == FreeType::YesNo {
                    let mut on = p.value == "yes";
                    if ui
                        .checkbox(&mut on, "")
                        .accessible_name(p.name.as_str())
                        .changed()
                    {
                        let mut all = free.to_vec();
                        all[k].value = if on { "yes" } else { "no" }.into();
                        out = Some(all);
                    }
                } else {
                    // Typed text is kept until the field is left: the value itself changes
                    // only then.
                    let mem = egui::Id::unique(("free_value", salt, k));
                    let typed: Option<String> = ui.data(|d| d.get_temp(mem));
                    let mut v = typed.unwrap_or_else(|| p.value.clone());
                    let mut set = None;
                    ui.horizontal(|ui| {
                        let r = ui
                            .add(text_field(&mut v, 180.0))
                            .accessible_name(p.name.as_str());
                        if r.changed() {
                            ui.data_mut(|d| d.insert_temp(mem, v.clone()));
                        }
                        if r.lost_focus() {
                            ui.data_mut(|d| d.remove::<String>(mem));
                            set = (v != p.value).then(|| v.clone());
                        }
                        if let Some(x) = match p.kind {
                            FreeType::Color => color_choice(ui, i, &p.value),
                            FreeType::Date => calendar(ui, i, &p.value),
                            _ => None,
                        } {
                            set = Some(x);
                        }
                    });
                    if let Some(v) = set {
                        let mut all = free.to_vec();
                        all[k].value = v;
                        out = Some(all);
                    }
                }
            });
            if !read_only && ui.small_button(i.tr("Remove")).clicked() {
                let mut all = free.to_vec();
                all.remove(k);
                out = Some(all);
            }
            ui.end_row();
        }
    });
    if read_only {
        return None;
    }
    ui.horizontal(|ui| {
        ui.add(
            text_field(&mut draft.name, 180.0)
                .hint_text(i.tr("Free property"))
                .desired_width(110.0),
        );
        if !names.is_empty() {
            egui::ComboBox::from_id_salt(("free_names", salt))
                .selected_text("…")
                .width(24.0)
                .show_ui(ui, |ui| {
                    for n in names {
                        if ui.selectable_label(*n == draft.name, n).clicked() {
                            draft.name = n.clone();
                        }
                    }
                })
                .response
                .accessible_name(i.tr("Free property"));
        }
        let kind = draft.kind.unwrap_or(FreeType::Text);
        egui::ComboBox::from_id_salt(("free_kind", salt))
            .selected_text(i.tr(kind.label()))
            .show_ui(ui, |ui| {
                for t in FreeType::ALL {
                    if ui.selectable_label(t == kind, i.tr(t.label())).clicked() {
                        draft.kind = Some(t);
                    }
                }
            })
            .response
            .accessible_name(i.tr("Type"));
        if kind == FreeType::WithUnit {
            egui::ComboBox::from_id_salt(("free_quantity", salt))
                .selected_text(
                    draft
                        .quantity
                        .map_or(i.tr("Quantity"), |g| i.tr(g.display_name())),
                )
                .show_ui(ui, |ui| {
                    for g in UnitGroup::ALL {
                        ui.selectable_value(&mut draft.quantity, Some(*g), i.tr(g.display_name()));
                    }
                })
                .response
                .accessible_name(i.tr("Quantity"));
        }
        if ui.button(i.tr("Add")).clicked() {
            let mut all = free.to_vec();
            let mut row = new_row(&draft.name, kind);
            if let Some(g) = draft.quantity.filter(|_| kind == FreeType::WithUnit) {
                row.unit = g.base().symbol.to_string();
            }
            all.push(row);
            out = Some(all);
        }
    });
    out
}

/// A new row: a date starts as today (HPRT-006, HPRJ-017), anything else empty.
pub fn new_row(name: &str, kind: FreeType) -> Free {
    Free {
        name: name.trim().to_string(),
        kind,
        value: if kind == FreeType::Date {
            today()
        } else {
            String::new()
        },
        unit: String::new(),
        edited: false,
    }
}

/// The colour drop-down: a chosen name.
fn color_choice(ui: &mut egui::Ui, i: &crate::i18n::I18n, now: &str) -> Option<String> {
    let mut chosen = None;
    ui.menu_button("🎨", |ui| {
        for c in COLORS {
            if ui.selectable_label(c == now, i.tr(c)).clicked() {
                chosen = Some(c.to_string());
                ui.close();
            }
        }
    })
    .response
    .on_hover_text(i.tr("Choose a color"));
    chosen
}

/// The calendar button: a chosen day as `YYYY-MM-DD`.
fn calendar(ui: &mut egui::Ui, i: &crate::i18n::I18n, now: &str) -> Option<String> {
    let mut chosen = None;
    ui.menu_button("📅", |ui| {
        let id = ui.scope_id().with("month");
        let month_of = |t: &str| -> Option<(i64, u32)> {
            Some((t.get(..4)?.parse().ok()?, t.get(5..7)?.parse().ok()?))
        };
        let shown: Option<(i64, u32)> = ui.data(|d| d.get_temp(id));
        let (mut y, mut m) = shown
            .or_else(|| month_of(now))
            .or_else(|| month_of(&today()))
            .unwrap_or((2026, 1));
        ui.horizontal(|ui| {
            if ui.small_button("◀").clicked() {
                (y, m) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
            }
            ui.strong(format!("{y:04}-{m:02}"));
            if ui.small_button("▶").clicked() {
                (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            }
        });
        ui.data_mut(|d| d.insert_temp(id, (y, m)));
        egui::Grid::new("free_calendar").show(ui, |ui| {
            for d in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
                ui.weak(i.tr(d));
            }
            ui.end_row();
            let (first, days) = month(y, m);
            for _ in 0..first {
                ui.label("");
            }
            for d in 1..=days {
                let day = format!("{y:04}-{m:02}-{d:02}");
                if ui.selectable_label(day == now, d.to_string()).clicked() {
                    chosen = Some(day);
                    ui.close();
                }
                if (first + d).is_multiple_of(7) {
                    ui.end_row();
                }
            }
        });
    })
    .response
    .on_hover_text(i.tr("Choose the date"));
    chosen
}

/// The weekday of the month's first day (0 = Monday) and its number of days.
fn month(y: i64, m: u32) -> (u32, u32) {
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    // Zeller's congruence, for the first day; January and February belong to the year before.
    let (zy, zm) = if m < 3 { (y - 1, m + 12) } else { (y, m) };
    let h = (1 + 13 * (i64::from(zm) + 1) / 5 + zy + zy / 4 - zy / 100 + zy / 400).rem_euclid(7);
    // Its week starts on Saturday.
    (((h + 5) % 7) as u32, days)
}

/// Today as `YYYY-MM-DD` (UTC).
pub fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Civil from days (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{d:02}", if m <= 2 { y + 1 } else { y })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_start_on_their_weekday() {
        // 1 December 2026 is a Tuesday, 1 February 2024 a Thursday in a leap year.
        assert_eq!(month(2026, 12), (1, 31));
        assert_eq!(month(2024, 2), (3, 29));
        assert_eq!(month(1900, 2).1, 28);
    }

    #[test]
    fn a_new_date_starts_as_today_and_others_empty() {
        assert_eq!(today().len(), 10);
        assert_eq!(new_row(" Due ", FreeType::Date).value, today());
        assert_eq!(new_row("Due", FreeType::Date).name, "Due");
        assert!(new_row("Note", FreeType::Text).value.is_empty());
    }
}
