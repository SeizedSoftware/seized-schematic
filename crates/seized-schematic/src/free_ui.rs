//! The free-properties grid shared by harness parts (HPRT-006) and harness project nodes
//! (HPRJ-017): name, type and value per row; Yes/no as a checkbox, a new Date starting as
//! today, names chosen from those used before.

use eframe::egui;
use seized_core::harness_part_extras::{Free, FreeType};

/// The new row being typed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FreeDraft {
    pub name: String,
    pub kind: Option<FreeType>,
}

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
                    if ui.checkbox(&mut on, "").changed() {
                        let mut all = free.to_vec();
                        all[k].value = if on { "yes" } else { "no" }.into();
                        out = Some(all);
                    }
                } else {
                    let mut v = p.value.clone();
                    if crate::widgets::kept(ui, (salt, k), &mut v, |ui, t| {
                        ui.text_edit_singleline(t)
                    }) {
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
            egui::TextEdit::singleline(&mut draft.name)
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
                });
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
            });
        if ui.button(i.tr("Add")).clicked() {
            let mut all = free.to_vec();
            all.push(new_row(&draft.name, kind));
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
    }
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
    fn a_new_date_starts_as_today_and_others_empty() {
        assert_eq!(today().len(), 10);
        assert_eq!(new_row(" Due ", FreeType::Date).value, today());
        assert_eq!(new_row("Due", FreeType::Date).name, "Due");
        assert!(new_row("Note", FreeType::Text).value.is_empty());
    }
}
