//! Project and document settings of harness projects (T10.77; spec HDOC-068, HDOC-073,
//! HDOC-074, HDOC-075) in the structure tab and on the document's page of the settings: the
//! project's length rounding, the settings of `harness_doc_prefs`, and those that are no
//! single value: a 3D document's extra length by ranges and name templates, a drawing's or
//! report's translation.

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_doc_prefs::{self as prefs, Kind, Pref};
use seized_core::harness_library::ItemType;
use seized_core::harness_names as names;
use seized_core::harness_project::{self as hpj, DocKind, Node};
use seized_core::harness_reports as rep;
use seized_core::harness_routing as hr;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::harness_project_ui::now;
use crate::state::AppState;

/// What is being typed, for the node it was read from.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub node: Option<ObjectId>,
    pub rounding: String,
    pub ranges: String,
    pub item: ItemType,
    pub pattern: String,
    pub start: String,
    /// A report's or drawing's translation language (HDOC-075).
    pub language: String,
}

impl Default for Draft {
    fn default() -> Self {
        Draft {
            node: None,
            rounding: String::new(),
            ranges: String::new(),
            item: ItemType::Connector,
            pattern: String::new(),
            start: String::new(),
            language: String::new(),
        }
    }
}

impl AppState {
    fn harness_settings_commit(&mut self, id: ObjectId, c: Change) -> Result<(), String> {
        self.harness_project_commit(
            "Settings",
            vec![
                c,
                Change::set(id, hpj::MODIFIED_KEY, Value::DateTime(now())),
            ],
        )
    }

    /// The project's length rounding step (HDOC-068); 0 rounds nothing.
    pub fn set_harness_rounding(&mut self, step: f64) -> Result<(), String> {
        if step.is_nan() || step < 0.0 {
            return Err("The rounding step is a length of 0 or more".into());
        }
        let root = self
            .project_doc()?
            .of_class(seized_core::props::class::PROJECT)
            .find(|o| o.parent.is_none())
            .map(|o| o.id)
            .ok_or("No project")?;
        // The project root keeps no change stamp of its own.
        self.harness_project_commit(
            "Settings",
            vec![Change::set(root, rep::ROUNDING_KEY, Value::Dec(step))],
        )
    }

    /// Sets document `document`'s setting `key` (HDOC-073 to HDOC-075).
    pub fn set_harness_doc_setting(
        &mut self,
        document: ObjectId,
        key: &str,
        value: Value,
    ) -> Result<(), String> {
        let c = prefs::set(document, prefs::of(key), value)?;
        let drawing = [prefs::TYPE_PREFIX_KEY, prefs::PREFIX_DELIMITER_KEY].contains(&key)
            && self
                .project_doc()?
                .get(document)
                .is_some_and(hpj::is_drawing);
        if drawing {
            // The headers of its tables are part of the page.
            return self.board_step(document, "Settings", |_, _| Ok(vec![c]));
        }
        self.harness_settings_commit(document, c)
    }

    /// 3D document `document`'s global extra length by ranges (HDOC-074), as typed: a line
    /// `upper-bound-mm=percent` per range; a line that is no range is refused.
    pub fn set_harness_extra_ranges(
        &mut self,
        document: ObjectId,
        text: &str,
    ) -> Result<(), String> {
        let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
        if hr::extra_ranges(text).len() != lines {
            return Err("A range is typed as length in mm = percent, such as 1000=1".into());
        }
        let c = Change::set(
            document,
            hr::EXTRA_RANGES_KEY,
            Value::Text(text.trim().into()),
        );
        self.harness_settings_commit(document, c)
    }

    /// Type `t`'s name template of `document` (HDOC-075); an empty pattern removes it.
    pub fn set_harness_name_template(
        &mut self,
        document: ObjectId,
        t: ItemType,
        pattern: &str,
        start: &str,
    ) -> Result<(), String> {
        let c = names::set_template(self.project_doc()?, document, t, pattern, start)?;
        self.harness_settings_commit(document, c)
    }

    /// Reset (HDOC-075): type `t`'s counter of `document` back to its start.
    pub fn reset_harness_name_counter(
        &mut self,
        document: ObjectId,
        t: ItemType,
    ) -> Result<(), String> {
        let c = names::reset(self.project_doc()?, document, t)
            .ok_or("The type has no name template")?;
        self.harness_settings_commit(document, c)
    }
}

/// The settings section of node `n`, its changes asked through `asks`; `open` at first where
/// it is the whole page.
pub fn section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    n: &Node,
    d: &mut Draft,
    asks: &mut Vec<Ask>,
    open: bool,
) {
    let id = match n {
        Node::Project => doc
            .of_class(seized_core::props::class::PROJECT)
            .find(|o| o.parent.is_none())
            .map(|o| o.id),
        Node::Document(id)
            if doc.get(*id).and_then(hpj::kind).is_some_and(|k| {
                k.is_3d()
                    || matches!(
                        k,
                        DocKind::Report | DocKind::Nailboard | DocKind::CableDrawing
                    )
            }) && !seized_core::harness_revisions::in_revision(doc, *id) =>
        {
            Some(*id)
        }
        _ => None,
    };
    let Some(id) = id else { return };
    let Some(o) = doc.get(id) else { return };
    if d.node != Some(id) {
        *d = Draft {
            node: Some(id),
            rounding: o
                .get(rep::ROUNDING_KEY)
                .and_then(Value::as_dec)
                .map(|v| v.to_string())
                .unwrap_or_default(),
            ranges: o.text(hr::EXTRA_RANGES_KEY).to_string(),
            language: o
                .text(seized_core::harness_translation::LANGUAGE_KEY)
                .to_string(),
            ..Draft::default()
        };
    }
    egui::CollapsingHeader::new(i.tr("Settings"))
        .id_salt("harness_node_settings")
        .default_open(open)
        .show(ui, |ui| {
            if *n == Node::Project {
                // HDOC-011: the display configurations are opened from here.
                if ui.button(i.tr("Display configurations…")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.open_display_configurations()));
                }
                ui.horizontal(|ui| {
                    ui.label(i.tr("Round lengths up to (mm)"));
                    ui.text_edit_singleline(&mut d.rounding);
                    if ui.button(i.tr("Apply")).clicked() {
                        let step = d.rounding.trim().replace(',', ".");
                        asks.push(Box::new(move |s: &mut AppState| {
                            let v = if step.is_empty() {
                                0.0
                            } else {
                                step.parse::<f64>().map_err(|_| "Type a length in mm")?
                            };
                            s.set_harness_rounding(v)
                        }));
                    }
                });
                return;
            }
            let Some(kind) = hpj::kind(o) else { return };
            table(ui, i, o, kind, asks);
            if !kind.is_3d() {
                translation(ui, i, o, d, asks);
                return;
            }
            ui.label(i.tr("Global extra length by ranges (length in mm = percent, one per line)"));
            ui.add(crate::widgets::multiline(&mut d.ranges));
            if ui.button(i.tr("Apply ranges")).clicked() {
                let text = d.ranges.clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    s.set_harness_extra_ranges(id, &text)
                }));
            }
            ui.separator();
            ui.label(i.tr("Name templates"));
            let all = names::templates(o);
            for (k, tpl) in &all {
                ui.label(format!(
                    "{}: {} ({} {})",
                    ItemType::of(k).map_or(k.as_str(), |t| t.label()),
                    tpl.pattern,
                    i.tr("next"),
                    tpl.next
                ));
            }
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("harness_name_template_type")
                    .selected_text(i.tr(d.item.label()))
                    .show_ui(ui, |ui| {
                        for t in ItemType::ALL.iter().copied() {
                            ui.selectable_value(&mut d.item, t, i.tr(t.label()));
                        }
                    });
                ui.label(i.tr("Pattern"));
                ui.text_edit_singleline(&mut d.pattern);
                ui.label(i.tr("Start"));
                ui.text_edit_singleline(&mut d.start);
            });
            ui.horizontal(|ui| {
                let (t, p, st) = (d.item, d.pattern.clone(), d.start.clone());
                if ui.button(i.tr("Set")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_harness_name_template(id, t, &p, &st)
                    }));
                }
                if ui
                    .add_enabled(all.contains_key(t.key()), egui::Button::new(i.tr("Reset")))
                    .clicked()
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.reset_harness_name_counter(id, t)
                    }));
                }
            });
        });
}

/// The settings of the table that document `o` of kind `kind` has, section by section.
fn table(ui: &mut egui::Ui, i: &crate::i18n::I18n, o: &Object, kind: DocKind, asks: &mut Vec<Ask>) {
    let mine: Vec<&Pref> = prefs::ALL.iter().filter(|p| p.docs.has(kind)).collect();
    for part in mine.chunk_by(|a, b| a.section == b.section) {
        ui.strong(i.tr(part[0].section));
        egui::Grid::new(("harness_doc_settings", part[0].section))
            .num_columns(2)
            .show(ui, |ui| {
                for p in part {
                    one(ui, i, o, p.key, asks);
                    ui.end_row();
                }
            });
        if part[0].key == prefs::PREVIEW_KEY
            && ui
                .button(i.tr("Keep the view as it is now"))
                .on_hover_text(i.tr("The preview shows what the 3D view shows at this moment"))
                .clicked()
        {
            asks.push(Box::new(|s: &mut AppState| s.keep_harness_preview_view()));
        }
        ui.add_space(6.0);
    }
}

/// Setting `key` of document `o` beside other fields.
pub(crate) fn one(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &Object,
    key: &'static str,
    asks: &mut Vec<Ask>,
) {
    if let Some(v) = field(ui, i, o, prefs::of(key)) {
        let id = o.id;
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_harness_doc_setting(id, key, v)
        }));
    }
}

/// Setting `p` of document `o`: its label and editor in a grid's row; what was entered.
fn field(ui: &mut egui::Ui, i: &crate::i18n::I18n, o: &Object, p: &Pref) -> Option<Value> {
    let name = i.tr(p.label).to_string();
    let l = ui.label(&name);
    let id = ("harness_doc_setting", o.id, p.key);
    let mut out = None;
    let r = match p.kind {
        Kind::Bool(_) => {
            let mut on = prefs::on(o, p.key);
            let r = ui.checkbox(&mut on, "").labelled_by(l.id);
            if r.changed() {
                out = Some(Value::Bool(on));
            }
            r
        }
        Kind::Dec { min, max, unit, .. } => {
            let was = prefs::dec(o, p.key);
            // Kept while it is dragged or typed: every stored value is an undo step.
            let key = egui::Id::unique(id);
            let mut v = ui.data(|d| d.get_temp::<f64>(key)).unwrap_or(was);
            let r = ui
                .add(
                    egui::DragValue::new(&mut v)
                        .range(min..=max)
                        .speed(((max - min) / 1000.0).min(1.0))
                        .suffix(if unit.is_empty() {
                            String::new()
                        } else {
                            format!(" {unit}")
                        }),
                )
                .labelled_by(l.id);
            if r.drag_stopped() || r.lost_focus() {
                ui.data_mut(|d| d.remove::<f64>(key));
                out = (v != was).then_some(Value::Dec(v));
            } else if r.changed() {
                ui.data_mut(|d| d.insert_temp(key, v));
            }
            r
        }
        Kind::Text(_) => {
            let mut t = prefs::text(o, p.key);
            let mut inner = None;
            if crate::widgets::kept(ui, id, &mut t, |ui, t| {
                let r = ui
                    .add(egui::TextEdit::singleline(t).desired_width(140.0))
                    .labelled_by(l.id);
                inner = Some(r.clone());
                r
            }) {
                out = Some(Value::Text(t));
            }
            inner.expect("the field was just drawn")
        }
        Kind::Choice(all) => {
            let now = prefs::text(o, p.key);
            let label = all
                .iter()
                .find(|(k, _)| *k == now)
                .map_or(all[0].1, |(_, l)| *l);
            egui::ComboBox::from_id_salt(id)
                .selected_text(i.tr(label))
                .show_ui(ui, |ui| {
                    for (k, l) in all {
                        if ui.selectable_label(*k == now, i.tr(l)).clicked() && *k != now {
                            out = Some(Value::Text((*k).into()));
                        }
                    }
                })
                .response
                .labelled_by(l.id)
        }
        Kind::Color => {
            ui.horizontal(|ui| {
                let own = prefs::color(o, p.key);
                let mut on = own.is_some();
                let r = ui
                    .checkbox(&mut on, "")
                    .labelled_by(l.id)
                    .on_hover_text(i.tr("Off, the program's own colour"));
                if r.changed() {
                    out = Some(Value::Text(if on {
                        "#808080".into()
                    } else {
                        String::new()
                    }));
                }
                if let Some(c) = own {
                    let key = egui::Id::unique(id);
                    let stored = [c[0], c[1], c[2]].map(|x| (x * 255.0).round() as u8);
                    let kept = ui.data(|d| d.get_temp::<[u8; 3]>(key));
                    let mut rgb = kept.unwrap_or(stored);
                    let r = ui.color_edit_button_srgb(&mut rgb).accessible_name(&name);
                    if r.changed() {
                        ui.data_mut(|d| d.insert_temp(key, rgb));
                    } else if kept.is_some() && !ui.input(|i| i.pointer.any_down()) {
                        // The mouse went up: one undo step for the whole drag.
                        ui.data_mut(|d| d.remove::<[u8; 3]>(key));
                        let [r, g, b] = rgb;
                        out = Some(Value::Text(format!("#{r:02x}{g:02x}{b:02x}")));
                    }
                }
                r
            })
            .inner
        }
    };
    if !p.help.is_empty() {
        r.on_hover_text(i.tr(p.help));
    }
    out
}

/// A report's or drawing's user-defined translation (HDOC-049, HDOC-075): on, into the
/// typed language, or off.
fn translation(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &Object,
    d: &mut Draft,
    asks: &mut Vec<Ask>,
) {
    use seized_core::harness_translation as ht;
    let id = o.id;
    let mut on = ht::language_of(o).is_some();
    let changed = ui
        .checkbox(&mut on, i.tr("User-defined translation"))
        .changed();
    ui.horizontal(|ui| {
        ui.label(i.tr("Language"));
        ui.text_edit_singleline(&mut d.language);
        if ui.button(i.tr("Apply")).clicked() || (changed && on) {
            let l = d.language.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_harness_translation(id, Some(&l))
            }));
        }
    });
    if changed && !on {
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_harness_translation(id, None)
        }));
    }
    ui.weak(i.tr("The translation file is set in the settings, Harness projects."));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_navigator as hn;

    #[test]
    fn settings_of_the_project_and_its_documents_from_the_structure_tab() {
        // T10.77 (HDOC-068, HDOC-073, HDOC-074, HDOC-075).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            &tmp.path().join("w"),
            "Car",
            &["A".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = s.project_doc().unwrap();
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, DocKind::Workspace)[0].id;
        s.set_harness_rounding(5.0).unwrap();
        assert!(s.set_harness_rounding(-1.0).is_err());
        assert_eq!(rep::rounded(s.project_doc().unwrap(), 123.0), 125.0);
        s.set_harness_doc_setting(ws, hr::DIAMETER_METHOD_KEY, Value::Text(hr::VIRTUAL.into()))
            .unwrap();
        assert!(s.set_harness_extra_ranges(ws, "1000=1\nlots").is_err());
        s.set_harness_extra_ranges(ws, "1000=1\n5000=2").unwrap();
        let doc = s.project_doc().unwrap();
        let o = doc.get(ws).unwrap();
        assert_eq!(o.text(hr::DIAMETER_METHOD_KEY), hr::VIRTUAL);
        assert_eq!(hr::range_percent(o.text(hr::EXTRA_RANGES_KEY), 3000.0), 2.0);
        // HDOC-075 AC: connectors named cn_00000 count on; Reset returns the counter.
        s.set_harness_name_template(ws, ItemType::Connector, "cn_?????", "cn_00000")
            .unwrap();
        let mut names = Vec::new();
        for k in 0..2 {
            let doc = s.project_doc().unwrap();
            let (name, counter) = hn::next_designation(doc, ws, ItemType::Connector);
            let (_, c) = seized_core::harness_doc::new_placement(
                ws,
                "C",
                "",
                ItemType::Connector,
                &name,
                [f64::from(k) * 50.0, 0.0, 0.0],
            );
            let mut cs = vec![c];
            cs.extend(counter);
            s.harness_project_commit("place", cs).unwrap();
            names.push(name);
        }
        assert_eq!(names, ["cn_00000", "cn_00001"]);
        s.reset_harness_name_counter(ws, ItemType::Connector)
            .unwrap();
        let doc = s.project_doc().unwrap();
        // The start is taken: the counter goes on past the names in use.
        assert_eq!(
            hn::next_designation(doc, ws, ItemType::Connector).0,
            "cn_00002"
        );
        assert_eq!(hn::next_designation(doc, ws, ItemType::Fuse).0, "F1");
    }
}
