//! Wire fabrication machine settings in the application (T8.21, ADR-0137; spec RTE-036…039,
//! RTE-041, RPT-045): a machine scheme's processing, machine commands, Komax termination
//! rows, wire master data and labeling edited in the wiring manager and saved as a user
//! scheme; the label format element chooser with its preview; the removal list.

use std::path::Path;

use eframe::egui;
use seized_core::scheme::{DEFAULT_SCHEME, SchemeOrigin};
use seized_core::wirefab::{self as wf, Machine, Scheme};
use seized_core::wirefab_machine as wm;

use crate::i18n::I18n;
use crate::state::AppState;

/// Which label text the format element chooser edits (RPT-045).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelTarget {
    /// Rittal WT: source, target, centre.
    Wt(usize),
    /// Komax: the start or end texts, by index.
    Start(usize),
    End(usize),
}

/// The machine settings' working state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MachineUi {
    /// The scheme edited, by name; the copy is saved under it.
    pub scheme_name: String,
    pub scheme: Option<Scheme>,
    pub target: Option<LabelTarget>,
    /// Literal text for the chooser's text element.
    pub literal: String,
    /// Komax rows' validation messages, by row.
    pub messages: Vec<(usize, String)>,
    /// The removal list's file and its option (RTE-041).
    pub removal_path: String,
    pub only_deleted: bool,
}

/// A command of the machine settings.
#[derive(Debug, Clone, PartialEq)]
pub enum MachineAsk {
    Load(Machine),
    Save,
    AddProcessing,
    AddCommand,
    AddKomax,
    UpdateKomax,
    AddWire,
    UpdateWires,
    ChoosePart(usize),
    Delete(Table, usize),
    MoveKomax(usize, bool),
    /// RPT-045: add an element to the targeted text, remove one, or move it.
    AddElement(wm::Element),
    RemoveElement(usize),
    MoveElement(usize, bool),
    RemovalList,
}

/// A table of the machine settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Table {
    Processing,
    Commands,
    Komax,
    Wires,
}

impl AppState {
    /// The project's dual-sleeve policy (RTE-005).
    pub fn dual_sleeves(&self) -> wm::DualSleeves {
        wm::DualSleeves::from_key(&self.settings.text(wm::DUAL_SLEEVE_SETTING))
    }

    /// The targeted label text's elements, mutably.
    fn label_elements(&mut self) -> Option<&mut Vec<wm::Element>> {
        let target = self.machine_ui.target?;
        let l = &mut self.machine_ui.scheme.as_mut()?.labeling;
        Some(match target {
            LabelTarget::Wt(k) => l.wt.get_mut(k)?,
            LabelTarget::Start(k) => {
                while l.start.len() <= k {
                    l.start.push(wm::EndText::default());
                }
                &mut l.start[k].elements
            }
            LabelTarget::End(k) => {
                while l.end.len() <= k {
                    l.end.push(wm::EndText::default());
                }
                &mut l.end[k].elements
            }
        })
    }

    /// Runs a command of the machine settings.
    pub fn run_machine(&mut self, ask: MachineAsk) -> Result<(), String> {
        if let MachineAsk::Load(machine) = ask {
            let set = self.wire_fabrication_schemes(machine);
            let name = if self.machine_ui.scheme_name.trim().is_empty() {
                DEFAULT_SCHEME.to_string()
            } else {
                self.machine_ui.scheme_name.trim().to_string()
            };
            let scheme = set
                .get(&name)
                .and_then(|s| Scheme::from_values(&s.values))
                .filter(|s| s.machine == machine)
                .unwrap_or_else(|| Scheme::shipped(machine));
            self.machine_ui.scheme_name = name;
            self.machine_ui.scheme = Some(scheme);
            return Ok(());
        }
        if ask == MachineAsk::RemovalList {
            let path = self.machine_ui.removal_path.trim().to_string();
            let only = self.machine_ui.only_deleted;
            return self.export_removal_list(Path::new(&path), only).map(|n| {
                self.status = format!("{n} {}", self.i18n.tr("connections in the removal list"));
            });
        }
        let routed = |s: &AppState| -> Result<Vec<wf::Wire>, String> {
            let doc = &s.session().ok_or("no project is open")?.doc;
            Ok(wf::wires(doc, None, s.dual_sleeves(), &s.completion()))
        };
        match ask {
            MachineAsk::Save => {
                let scheme = self
                    .machine_ui
                    .scheme
                    .clone()
                    .ok_or("Load a machine scheme")?;
                let name = self.machine_ui.scheme_name.trim().to_string();
                if name.is_empty() || name == DEFAULT_SCHEME {
                    return Err("Save the scheme under a name of your own".into());
                }
                let invalid: Vec<String> = scheme
                    .komax
                    .iter()
                    .flat_map(|r| r.validate())
                    .chain(scheme.wires.iter().flat_map(|w| w.validate()))
                    .collect();
                if let Some(m) = invalid.first() {
                    return Err(m.clone());
                }
                let mut set = self.wire_fabrication_schemes(scheme.machine);
                let values = scheme.to_values();
                if set.get(&name).is_some() {
                    set.save(&name, values).map_err(|e| e.to_string())?;
                } else {
                    set.create(&name, "", SchemeOrigin::User, values)
                        .map_err(|e| e.to_string())?;
                }
                self.save_user_schemes(&set)
            }
            MachineAsk::UpdateKomax => {
                let mut terminations: Vec<String> = routed(self)?
                    .iter()
                    .flat_map(|w| [w.termination_source.clone(), w.termination_target.clone()])
                    .collect();
                terminations.sort();
                terminations.dedup();
                let s = self
                    .machine_ui
                    .scheme
                    .as_mut()
                    .ok_or("Load a machine scheme")?;
                wm::update_komax_rows(&mut s.komax, &terminations);
                Ok(())
            }
            MachineAsk::UpdateWires => {
                let wires = routed(self)?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let with_parts: Vec<(wf::Wire, String)> = wires
                    .into_iter()
                    .map(|w| {
                        let part = doc
                            .get(w.connection)
                            .map(|k| {
                                k.text(seized_core::connection_data::PART_NUMBER_KEY)
                                    .to_string()
                            })
                            .unwrap_or_default();
                        (w, part)
                    })
                    .collect();
                let s = self
                    .machine_ui
                    .scheme
                    .as_mut()
                    .ok_or("Load a machine scheme")?;
                wm::update_wire_rows(&mut s.wires, &with_parts);
                Ok(())
            }
            MachineAsk::ChoosePart(k) => {
                let number = self
                    .machine_ui
                    .scheme
                    .as_ref()
                    .and_then(|s| s.wires.get(k))
                    .map(|r| r.part.trim().to_string())
                    .ok_or("No such row")?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                let part = seized_core::part_reference::stored(doc, &number, "")
                    .cloned()
                    .ok_or_else(|| format!("{number}: no such part in the project"))?;
                if let Some(r) = self
                    .machine_ui
                    .scheme
                    .as_mut()
                    .and_then(|s| s.wires.get_mut(k))
                {
                    r.choose_part(&part, &number);
                }
                Ok(())
            }
            MachineAsk::AddElement(e) => {
                self.label_elements().ok_or("Choose a label text")?.push(e);
                Ok(())
            }
            MachineAsk::RemoveElement(k) => {
                let v = self.label_elements().ok_or("Choose a label text")?;
                if k < v.len() {
                    v.remove(k);
                }
                Ok(())
            }
            MachineAsk::MoveElement(k, up) => {
                let v = self.label_elements().ok_or("Choose a label text")?;
                swap(v, k, up);
                Ok(())
            }
            other => {
                let s = self
                    .machine_ui
                    .scheme
                    .as_mut()
                    .ok_or("Load a machine scheme")?;
                match other {
                    MachineAsk::AddProcessing => s.processing.push(Default::default()),
                    MachineAsk::AddCommand => s.commands.push(Default::default()),
                    MachineAsk::AddKomax => s.komax.push(Default::default()),
                    MachineAsk::AddWire => s.wires.push(wm::WireRow {
                        tube_text_size: 2,
                        ..Default::default()
                    }),
                    MachineAsk::Delete(t, k) => match t {
                        Table::Processing if k < s.processing.len() => {
                            s.processing.remove(k);
                        }
                        Table::Commands if k < s.commands.len() => {
                            s.commands.remove(k);
                        }
                        Table::Komax if k < s.komax.len() => {
                            s.komax.remove(k);
                        }
                        Table::Wires if k < s.wires.len() => {
                            s.wires.remove(k);
                        }
                        _ => {}
                    },
                    MachineAsk::MoveKomax(k, up) => swap(&mut s.komax, k, up),
                    _ => {}
                }
                self.machine_ui.messages = s
                    .komax
                    .iter()
                    .enumerate()
                    .flat_map(|(k, r)| r.validate().into_iter().map(move |m| (k, m)))
                    .collect();
                Ok(())
            }
        }
    }

    /// The removal list (RTE-041) written to `path`: the number of lines.
    pub fn export_removal_list(
        &mut self,
        path: &Path,
        only_deleted: bool,
    ) -> Result<usize, String> {
        if path.as_os_str().is_empty() {
            return Err("Choose the target file".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let current = wf::wires(doc, None, self.dual_sleeves(), &self.completion());
        let rows = wf::removal_list(doc, &current, only_deleted);
        let path = if path.extension().is_none() {
            path.with_extension("txt")
        } else {
            path.to_path_buf()
        };
        std::fs::write(&path, seized_io::wirefab::removal_list(&rows))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(rows.len())
    }
}

fn swap<T>(v: &mut [T], k: usize, up: bool) {
    let other = if up { k.checked_sub(1) } else { Some(k + 1) };
    if let Some(o) = other.filter(|o| *o < v.len())
        && k < v.len()
    {
        v.swap(k, o);
    }
}

fn text(ui: &mut egui::Ui, v: &mut String, width: f32) {
    ui.add(egui::TextEdit::singleline(v).desired_width(width));
}

/// The machine settings section of the wiring manager: what it asks for.
pub fn section(
    ui: &mut egui::Ui,
    m: &mut MachineUi,
    machine: Machine,
    i: &I18n,
) -> Option<MachineAsk> {
    let ask = std::cell::Cell::new(None);
    let button = |ui: &mut egui::Ui, label: &str, a: MachineAsk| {
        if ui.button(i.tr(label)).clicked() {
            ask.set(Some(a));
        }
    };
    egui::CollapsingHeader::new(i.tr("Machine settings")).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(i.tr("Scheme"));
            text(ui, &mut m.scheme_name, 120.0);
            button(ui, "Load", MachineAsk::Load(machine));
            button(ui, "Save", MachineAsk::Save);
        });
        let Some(s) = m.scheme.as_mut() else {
            return;
        };
        // RTE-036.
        ui.label(i.tr("Conductor termination processing"));
        for (k, r) in s.processing.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                text(ui, &mut r.termination, 90.0);
                text(ui, &mut r.single, 90.0);
                text(ui, &mut r.twin, 90.0);
                button(ui, "Delete", MachineAsk::Delete(Table::Processing, k));
            });
        }
        button(ui, "New", MachineAsk::AddProcessing);
        ui.label(i.tr("Machine command"));
        for (k, r) in s.commands.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                text(ui, &mut r.processing, 90.0);
                ui.add(egui::DragValue::new(&mut r.to_cross_section).range(0.0..=500.0));
                text(ui, &mut r.command, 140.0);
                button(ui, "Delete", MachineAsk::Delete(Table::Commands, k));
            });
        }
        button(ui, "New", MachineAsk::AddCommand);
        // RTE-037.
        if machine == Machine::KomaxZeta {
            ui.separator();
            ui.label(i.tr("Wire termination processing"));
            for (k, r) in s.komax.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    text(ui, &mut r.termination, 70.0);
                    text(ui, &mut r.part, 70.0);
                    egui::ComboBox::from_id_salt(("komax_command", k))
                        .selected_text(i.tr(r.command.label()))
                        .show_ui(ui, |ui| {
                            for c in wm::KomaxCommand::ALL {
                                ui.selectable_value(&mut r.command, c, i.tr(c.label()));
                            }
                        });
                    for (v, hint) in [
                        (&mut r.to_cross_section, "mm²"),
                        (&mut r.terminal_key, "TerminalKey"),
                        (&mut r.stripping, "Strip"),
                        (&mut r.pulloff, "Pull-off"),
                        (&mut r.compaction, "Compact"),
                        (&mut r.tinning, "Tin"),
                    ] {
                        ui.add(
                            egui::TextEdit::singleline(v)
                                .hint_text(hint)
                                .desired_width(50.0),
                        );
                    }
                    ui.checkbox(&mut r.twist, i.tr("Twist"));
                    button(ui, "Up", MachineAsk::MoveKomax(k, true));
                    button(ui, "Down", MachineAsk::MoveKomax(k, false));
                    button(ui, "Delete", MachineAsk::Delete(Table::Komax, k));
                });
                for (_, msg) in m.messages.iter().filter(|(row, _)| *row == k) {
                    ui.colored_label(egui::Color32::from_rgb(200, 120, 0), msg);
                }
            }
            ui.horizontal(|ui| {
                button(ui, "New", MachineAsk::AddKomax);
                button(ui, "Update", MachineAsk::UpdateKomax);
            });
        }
        // RTE-038.
        if matches!(machine, Machine::CadCabel | Machine::KomaxZeta) {
            ui.separator();
            ui.label(i.tr(if machine == Machine::CadCabel {
                "Wires"
            } else {
                "Single conductors"
            }));
            for (k, r) in s.wires.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    text(ui, &mut r.part, 90.0);
                    button(ui, "Part selection", MachineAsk::ChoosePart(k));
                    text(ui, &mut r.color, 40.0);
                    text(ui, &mut r.cross_section, 40.0);
                    if machine == Machine::CadCabel {
                        text(ui, &mut r.wire_type, 70.0);
                        text(ui, &mut r.cable_code, 70.0);
                    } else {
                        for (v, hint) in [
                            (&mut r.wire_key, "WireKey"),
                            (&mut r.font_key, "FontKey"),
                            (&mut r.tube_key, "TubeKey"),
                            (&mut r.layout, "Layout"),
                        ] {
                            ui.add(
                                egui::TextEdit::singleline(v)
                                    .hint_text(hint)
                                    .desired_width(60.0),
                            );
                        }
                        ui.add(egui::DragValue::new(&mut r.tube_text_size).range(1..=10));
                    }
                    button(ui, "Delete", MachineAsk::Delete(Table::Wires, k));
                });
            }
            ui.horizontal(|ui| {
                button(ui, "New", MachineAsk::AddWire);
                button(ui, "Update", MachineAsk::UpdateWires);
            });
        }
        // RTE-039, RPT-045.
        if matches!(machine, Machine::RittalWt | Machine::KomaxZeta) {
            ui.separator();
            ui.label(i.tr("Labeling"));
            let l = &mut s.labeling;
            let mut targets: Vec<(LabelTarget, String)> = Vec::new();
            if machine == Machine::RittalWt {
                for (k, name) in ["Source", "Target", "Center"].into_iter().enumerate() {
                    targets.push((LabelTarget::Wt(k), i.tr(name).to_string()));
                }
            } else {
                ui.checkbox(&mut l.print, i.tr("Print labeling"));
                for k in 0..3 {
                    targets.push((
                        LabelTarget::Start(k),
                        format!("{} {}", i.tr("Connection start"), k + 1),
                    ));
                    targets.push((
                        LabelTarget::End(k),
                        format!("{} {}", i.tr("Connection end"), k + 1),
                    ));
                }
                for (texts, name) in [
                    (&mut l.start, "Connection start"),
                    (&mut l.end, "Connection end"),
                ] {
                    for (k, t) in texts.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("{} {}: {}", i.tr(name), k + 1, i.tr("Distance")));
                            text(ui, &mut t.distance, 50.0);
                        });
                    }
                }
                ui.checkbox(&mut l.invert, i.tr("Invert rotation of text"));
            }
            ui.horizontal(|ui| {
                ui.label(i.tr("Maximum number of characters per text"));
                ui.add(egui::DragValue::new(&mut l.max_characters).range(1..=100));
            });
            ui.horizontal_wrapped(|ui| {
                for (t, name) in &targets {
                    if ui.selectable_label(m.target == Some(*t), name).clicked() {
                        m.target = Some(*t);
                    }
                }
            });
            let selected: Option<&Vec<wm::Element>> = m.target.and_then(|t| match t {
                LabelTarget::Wt(k) => l.wt.get(k),
                LabelTarget::Start(k) => l.start.get(k).map(|e| &e.elements),
                LabelTarget::End(k) => l.end.get(k).map(|e| &e.elements),
            });
            if m.target.is_some() {
                // RPT-045: available and selected format elements, with the preview.
                ui.columns(2, |cols| {
                    cols[0].label(i.tr("Available format elements"));
                    for e in wm::Element::AVAILABLE {
                        if cols[0].button(i.tr(&e.label())).clicked() {
                            ask.set(Some(MachineAsk::AddElement(e)));
                        }
                    }
                    cols[0].horizontal(|ui| {
                        text(ui, &mut m.literal, 60.0);
                        if ui.button(i.tr("Text")).clicked() {
                            ask.set(Some(MachineAsk::AddElement(wm::Element::Text(
                                m.literal.clone(),
                            ))));
                        }
                    });
                    cols[1].label(i.tr("Selected format elements"));
                    for (k, e) in selected.into_iter().flatten().enumerate() {
                        cols[1].horizontal(|ui| {
                            ui.label(i.tr(&e.label()));
                            if ui.small_button(i.tr("Up")).clicked() {
                                ask.set(Some(MachineAsk::MoveElement(k, true)));
                            }
                            if ui.small_button(i.tr("Down")).clicked() {
                                ask.set(Some(MachineAsk::MoveElement(k, false)));
                            }
                            if ui.small_button(i.tr("Delete")).clicked() {
                                ask.set(Some(MachineAsk::RemoveElement(k)));
                            }
                        });
                    }
                    cols[1].label(format!(
                        "{}: {}",
                        i.tr("Preview"),
                        wm::preview(selected.map_or(&[][..], |v| v.as_slice()))
                    ));
                });
            }
        }
    });
    // RTE-041.
    egui::CollapsingHeader::new(i.tr("Removal list")).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(i.tr("Target file"));
            text(ui, &mut m.removal_path, 200.0);
        });
        ui.checkbox(&mut m.only_deleted, i.tr("Only deleted connections"));
        button(ui, "Removal list", MachineAsk::RemovalList);
    });
    ask.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::command::Change;

    #[test]
    fn machine_settings_are_edited_saved_and_the_removal_list_written() {
        // RTE-036…039, RPT-045, RTE-041 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, k) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        s.route_connections_3d(&[k]).unwrap();
        s.run_machine(MachineAsk::Load(Machine::KomaxZeta)).unwrap();
        assert_eq!(s.machine_ui.scheme_name, DEFAULT_SCHEME);
        // Komax rows: pull-off over stripping is reported.
        s.run_machine(MachineAsk::AddKomax).unwrap();
        if let Some(r) = s
            .machine_ui
            .scheme
            .as_mut()
            .and_then(|x| x.komax.first_mut())
        {
            r.command = wm::KomaxCommand::Strip;
            r.stripping = "5".into();
            r.pulloff = "6".into();
        }
        s.run_machine(MachineAsk::MoveKomax(0, false)).unwrap();
        assert!(
            s.machine_ui
                .messages
                .iter()
                .any(|(_, m)| m.contains("smaller"))
        );
        assert!(
            s.run_machine(MachineAsk::Save).is_err(),
            "the shipped scheme"
        );
        s.machine_ui.scheme_name = "Line 2".into();
        assert!(s.run_machine(MachineAsk::Save).is_err(), "invalid rows");
        s.run_machine(MachineAsk::Delete(Table::Komax, 0)).unwrap();
        // Wires from the routed connections; a part that is not in the project.
        s.run_machine(MachineAsk::UpdateWires).unwrap();
        assert_eq!(s.machine_ui.scheme.as_ref().unwrap().wires.len(), 1);
        assert!(s.run_machine(MachineAsk::ChoosePart(0)).is_err());
        // RPT-045: two elements moved; the preview shows them combined.
        s.machine_ui.target = Some(LabelTarget::Start(0));
        s.run_machine(MachineAsk::AddElement(wm::Element::SourceDt))
            .unwrap();
        s.run_machine(MachineAsk::AddElement(wm::Element::Color))
            .unwrap();
        s.run_machine(MachineAsk::MoveElement(1, true)).unwrap();
        let start = &s.machine_ui.scheme.as_ref().unwrap().labeling.start[0].elements;
        assert_eq!(wm::preview(start), "<Colour/number><DT (source)>");
        s.run_machine(MachineAsk::Save).unwrap();
        s.machine_ui = MachineUi {
            scheme_name: "Line 2".into(),
            ..MachineUi::default()
        };
        s.run_machine(MachineAsk::Load(Machine::KomaxZeta)).unwrap();
        assert_eq!(
            s.machine_ui.scheme.as_ref().unwrap().labeling.start.len(),
            1
        );
        // RTE-041: exported, then deleted: on the removal list.
        s.export_wire_fabrication(&crate::wirefab_ui::WireExport {
            machine: Machine::Generic,
            scheme: String::new(),
            directory: Some(tmp.path().join("out")),
            file_name: None,
            reexport: false,
            only: None,
        })
        .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("delete", vec![Change::Remove(k)])
            .unwrap();
        s.machine_ui.removal_path = tmp.path().join("removed").display().to_string();
        s.machine_ui.only_deleted = true;
        s.run_machine(MachineAsk::RemovalList).unwrap();
        let bytes = std::fs::read(tmp.path().join("removed.txt")).unwrap();
        assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
        assert!(s.status.starts_with("1 "), "{}", s.status);
    }
}
