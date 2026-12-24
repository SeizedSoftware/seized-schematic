//! The filter builder (T14.24; spec HDOC-019): a filter of a drawing table or a report as a
//! tree of groups joined by And or Or, with conditions and groups added to each, or written
//! as text.

use eframe::egui;
use seized_core::table_filter::{self as tf, Filter, Op};

use crate::i18n::I18n;

/// A column a condition can name: its caption, and whether it holds numbers, none when that
/// is not known (a default for tables still to be placed).
pub type Column = (String, Option<bool>);

/// The builder for `filter` over the visible `columns`; whether it changed. A text that does
/// not read is given to `error`.
pub fn builder(
    ui: &mut egui::Ui,
    i: &I18n,
    salt: egui::Id,
    columns: &[Column],
    filter: &mut Option<Filter>,
    error: &mut Option<String>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Filter as text"));
        let mut text = filter.as_ref().map(Filter::text).unwrap_or_default();
        if crate::widgets::kept_line(ui, (salt, "text"), &l, &mut text) {
            match tf::parse(&text) {
                Ok(f) => {
                    *filter = f;
                    changed = true;
                }
                Err(e) => *error = Some(e),
            }
        }
        if filter.is_some() && ui.button(i.tr("Clear")).clicked() {
            *filter = None;
            changed = true;
        }
    });
    // The root is a group, And until it is changed.
    let mut root = match filter.take() {
        Some(f @ Filter::Condition { .. }) => Filter::And(vec![f]),
        Some(f) => f,
        None => Filter::And(Vec::new()),
    };
    changed |= group(ui, i, salt, columns, &mut root);
    *filter = match &root {
        Filter::And(v) | Filter::Or(v) if v.is_empty() => None,
        _ => Some(root),
    };
    changed
}

fn group(ui: &mut egui::Ui, i: &I18n, salt: egui::Id, columns: &[Column], f: &mut Filter) -> bool {
    let mut changed = false;
    let mut all = matches!(f, Filter::And(_));
    let (Filter::And(v) | Filter::Or(v)) = f else {
        return false;
    };
    let mut list = std::mem::take(v);
    ui.horizontal(|ui| {
        let r = egui::ComboBox::from_id_salt((salt, "join"))
            .width(60.0)
            .selected_text(i.tr(if all { "And" } else { "Or" }))
            .show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut all, true, i.tr("And")).changed();
                changed |= ui.selectable_value(&mut all, false, i.tr("Or")).changed();
            });
        named(
            &r.response,
            i.tr("Join"),
            i.tr(if all { "And" } else { "Or" }),
        );
        if ui.button(i.tr("Add condition")).clicked()
            && let Some((c, _)) = columns.first()
        {
            list.push(Filter::Condition {
                column: c.clone(),
                op: Op::NotBlank,
                value: String::new(),
            });
            changed = true;
        }
        if ui.button(i.tr("Add group")).clicked() {
            // The other operator: a group joined as the one it is in would change nothing.
            let c = columns.first().map(|(c, _)| Filter::Condition {
                column: c.clone(),
                op: Op::NotBlank,
                value: String::new(),
            });
            let inner = c.into_iter().collect();
            list.push(if all {
                Filter::Or(inner)
            } else {
                Filter::And(inner)
            });
            changed = true;
        }
    });
    let mut gone = None;
    ui.indent((salt, "group"), |ui| {
        for (k, f) in list.iter_mut().enumerate() {
            let salt = salt.with(k);
            ui.horizontal_top(|ui| {
                if ui.small_button("×").on_hover_text(i.tr("Remove")).clicked() {
                    gone = Some(k);
                }
                changed |= match f {
                    Filter::Condition { column, op, value } => {
                        condition(ui, i, salt, columns, column, op, value)
                    }
                    f => ui.vertical(|ui| group(ui, i, salt, columns, f)).inner,
                };
            });
        }
    });
    if let Some(k) = gone {
        list.remove(k);
        changed = true;
    }
    *f = if all {
        Filter::And(list)
    } else {
        Filter::Or(list)
    };
    changed
}

/// The list boxes stand in a row without room for labels: their names are for screen readers.
pub(crate) fn named(r: &egui::Response, name: &str, value: &str) {
    r.widget_info(|| egui::WidgetInfo {
        current_text_value: Some(value.into()),
        ..egui::WidgetInfo::labeled(egui::Role::ComboBox, true, name)
    });
}

fn condition(
    ui: &mut egui::Ui,
    i: &I18n,
    salt: egui::Id,
    columns: &[Column],
    column: &mut String,
    op: &mut Op,
    value: &mut String,
) -> bool {
    let mut changed = false;
    let r = egui::ComboBox::from_id_salt((salt, "column"))
        .selected_text(i.tr(column))
        .show_ui(ui, |ui| {
            for (c, _) in columns {
                changed |= ui.selectable_value(column, c.clone(), i.tr(c)).changed();
            }
        });
    named(&r.response, i.tr("Column"), i.tr(column));
    let numbers = columns.iter().find(|(c, _)| c == column).and_then(|c| c.1);
    let name = Op::ALL.iter().find(|(o, _)| o == op).map_or("", |(_, n)| n);
    let r = egui::ComboBox::from_id_salt((salt, "op"))
        .selected_text(i.tr(name))
        .show_ui(ui, |ui| {
            for (o, n) in Op::ALL {
                if numbers.is_none_or(|x| o.fits(x)) {
                    changed |= ui.selectable_value(op, o, i.tr(n)).changed();
                }
            }
        });
    named(&r.response, i.tr("Operator"), i.tr(name));
    if op.takes_value() {
        let l = ui.label(i.tr("Value"));
        changed |= crate::widgets::kept_line(ui, (salt, "value"), &l, value);
    }
    changed
}
