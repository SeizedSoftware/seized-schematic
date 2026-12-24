//! Check runs in the app (T5.29, ADR-0070; spec RPT-001…005, PRJ-036): the Run check dialog
//! over the project or the selected pages, the Messages-and-checks scheme editor and the
//! Status tab of the latest runs.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::check::{self, Category};
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// The Run check dialog (RPT-005), with the scheme editor (RPT-002) when open.
#[derive(Debug, Clone, PartialEq)]
pub struct RunDialog {
    pub scheme: String,
    /// The whole project, whatever is selected.
    pub whole: bool,
    /// Check only completed messages (RPT-009): scheme and scope do not apply.
    pub only_completed: bool,
    /// A check of part master data (PART-019): the parts selected in the parts editor, the
    /// scheme restricted to their class; none checks the project.
    pub parts: Option<Vec<ObjectId>>,
    pub editing: Option<SchemeEdit>,
    pub error: Option<String>,
    /// The messages stored by the run, once it ran.
    pub ran: Option<usize>,
}

/// A check scheme being edited: its settings per message, the class shown.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemeEdit {
    pub scheme: String,
    pub name: String,
    pub values: BTreeMap<String, Value>,
    pub class: u32,
}

impl AppState {
    /// The Run check dialog on the project's scheme (RPT-005).
    pub fn run_check_dialog(&self) -> RunDialog {
        RunDialog {
            scheme: self.check_scheme(),
            whole: false,
            only_completed: false,
            parts: None,
            editing: None,
            error: None,
            ran: None,
        }
    }

    /// The Run check dialog of the parts management (PART-019) over the parts `selected`
    /// there, the whole database when none is.
    pub fn part_check_dialog(&self, selected: Vec<ObjectId>) -> RunDialog {
        RunDialog {
            whole: selected.is_empty(),
            parts: Some(selected),
            ..self.run_check_dialog()
        }
    }

    /// The project's check scheme in use (RPT-003), Default when it is gone.
    pub fn check_scheme(&self) -> String {
        let name = self.settings.text(check::SCHEME_SETTING);
        if self.check_schemes.get(&name).is_some() {
            name.to_string()
        } else {
            seized_core::scheme::DEFAULT_SCHEME.to_string()
        }
    }

    /// Runs an offline check (RPT-005) with scheme `scheme` over the selected pages, or the
    /// whole project; returns how many messages were stored.
    pub fn run_check(&mut self, scheme: &str, whole: bool) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let pages = check::scope_pages(doc, &self.selection(), whole);
        self.run_check_over(scheme, pages, None)
    }

    /// Runs an offline check over layout spaces `spaces` and everything in them (API-037);
    /// the messages of other objects stay. Returns how many messages the project holds.
    pub fn run_check_on_layout_spaces(
        &mut self,
        scheme: &str,
        spaces: &[ObjectId],
    ) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let objects = spaces.iter().flat_map(|s| doc.subtree(*s)).collect();
        self.run_check_over(scheme, None, Some(objects))
    }

    fn run_check_over(
        &mut self,
        scheme: &str,
        pages: Option<Vec<ObjectId>>,
        objects: Option<Vec<ObjectId>>,
    ) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let values = self
            .check_schemes
            .get(scheme)
            .ok_or_else(|| format!("no check scheme named {scheme}"))?
            .values
            .clone();
        let limit = self.settings.int(check::LIMIT_SETTING).max(1) as usize;
        let contributed =
            self.plugin_verifications(&values, pages.as_deref(), objects.as_deref())?;
        let started = std::time::Instant::now();
        let clock = move || started.elapsed().as_millis() as u64;
        let completion = self.completion();
        let ran = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let ctx = check::CheckContext {
                doc,
                completion: &completion,
                settings: &self.settings,
                pages,
                objects,
            };
            check::run(
                &ctx,
                &check::Run {
                    scheme_name: scheme,
                    scheme: &values,
                    limit,
                    now: self.env.now(),
                    version: env!("CARGO_PKG_VERSION"),
                    clock: Some(&clock),
                    contributed: &contributed,
                },
            )?
        };
        self.log_failed_checks(&ran.failed);
        let label = self.i18n.tr("Check project data").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, ran.changes)
            .map_err(|e| e.to_string())?;
        Ok(self
            .session()
            .map_or(0, |s| s.doc.of_class(check::MESSAGE_CLASS).count()))
    }

    /// RPT-005: checks that could not run go to the system message log.
    fn log_failed_checks(&mut self, failed: &[u32]) {
        for n in failed {
            let text = format!("{} {n:06}", self.i18n.tr("The check could not run:"));
            self.log_message(
                seized_store::system_log::modules::CHECK_RUN,
                1,
                seized_store::system_log::Severity::Error,
                &text,
                None,
            );
            self.status = text;
        }
    }

    /// Runs the part master data checks (PART-019) with scheme `scheme` over parts
    /// `objects`, or every part; the results replace the earlier ones of those parts in the
    /// parts database. Returns how many messages the database holds.
    pub fn check_parts(
        &mut self,
        scheme: &str,
        objects: Option<Vec<ObjectId>>,
    ) -> Result<usize, String> {
        self.parts_database()?;
        let ran = {
            let doc = &self.parts.as_ref().ok_or("no parts database")?.session.doc;
            self.run_part_rules(doc, scheme, objects, seized_core::part_check::rules())?
        };
        self.log_failed_checks(&ran.failed);
        self.store_part_messages(ran.changes)
    }

    /// Stores the message changes of a part check in the parts database; how many messages it
    /// holds then.
    pub(crate) fn store_part_messages(
        &mut self,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<usize, String> {
        let label = self.i18n.tr("Check parts").to_string();
        let db = self.parts_database()?;
        db.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(db.session.doc.of_class(check::MESSAGE_CLASS).count())
    }

    /// What must be right before parts go up (PART-038): duplicates, faulty properties and
    /// duplicate ERP/PDM numbers of `objects`, or of every part, in the parts database `doc`.
    /// Returns the number of messages and the changes that store them.
    pub(crate) fn upload_faults(
        &self,
        doc: &seized_core::object::Document,
        objects: Option<Vec<ObjectId>>,
    ) -> Result<(usize, Vec<seized_core::command::Change>), String> {
        let rules: Vec<_> = seized_core::part_check::rules()
            .iter()
            .copied()
            .filter(|r| seized_core::part_check::BEFORE_UPLOAD.contains(&r.number()))
            .collect();
        let ran = self.run_part_rules(doc, seized_core::scheme::DEFAULT_SCHEME, objects, &rules)?;
        if let Some(n) = ran.failed.first() {
            return Err(format!(
                "{} {n:06}",
                self.i18n.tr("The check could not run:")
            ));
        }
        let found = ran
            .changes
            .iter()
            .filter(|c| {
                matches!(c, seized_core::command::Change::Insert(o) if o.class == check::MESSAGE_CLASS)
            })
            .count();
        Ok((found, ran.changes))
    }

    fn run_part_rules(
        &self,
        doc: &seized_core::object::Document,
        scheme: &str,
        objects: Option<Vec<ObjectId>>,
        rules: &[&'static dyn check::Rule],
    ) -> Result<check::Ran, String> {
        let values = self
            .check_schemes
            .get(scheme)
            .ok_or_else(|| format!("no check scheme named {scheme}"))?
            .values
            .clone();
        let limit = self.settings.int(check::LIMIT_SETTING).max(1) as usize;
        let now = self.env.now();
        let completion = seized_core::device_tag::Completion::default();
        check::run_rules(
            &check::CheckContext {
                doc,
                completion: &completion,
                settings: &self.settings,
                pages: None,
                objects,
            },
            &check::Run {
                scheme_name: scheme,
                scheme: &values,
                limit,
                now,
                version: env!("CARGO_PKG_VERSION"),
                clock: None,
                contributed: &[],
            },
            rules,
        )
    }

    /// Saves the edited scheme (RPT-002) into the project's check schemes.
    pub fn save_check_scheme(&mut self, e: &SchemeEdit) -> Result<(), String> {
        self.check_schemes
            .save(&e.scheme, e.values.clone())
            .map_err(|x| x.to_string())?;
        let set = self.check_schemes.clone();
        self.save_scheme_set(&set)?;
        // RPT-004: the scheme's online messages take effect at once.
        self.install_rules();
        Ok(())
    }
}

/// The Run check dialog (RPT-005); true when it closes.
pub fn run_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RunDialog) -> bool {
    // RPT-009: checking only completed messages ignores the scheme and the scope.
    if d.parts.is_none() {
        ui.checkbox(&mut d.only_completed, i.tr("Check only completed messages"));
    }
    ui.add_enabled_ui(!d.only_completed, |ui| scheme_and_scope(state, ui, i, d));
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    match crate::app::ok_cancel(ui, i, "Check") {
        Some(true) => {
            let r = if let Some(selected) = &d.parts {
                let objects = (!d.whole).then(|| selected.clone());
                state.check_parts(&d.scheme.clone(), objects)
            } else if d.only_completed {
                state.check_only_completed()
            } else {
                state.run_check(&d.scheme.clone(), d.whole)
            };
            match r {
                Ok(n) => {
                    state.status = format!("{n} {}", i.tr("messages"));
                    d.ran = Some(n);
                    true
                }
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

/// The scheme with its editor and the scope of a check run (RPT-005).
fn scheme_and_scope(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RunDialog) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Check scheme"));
        egui::ComboBox::from_id_salt("check_scheme")
            .selected_text(d.scheme.clone())
            .show_ui(ui, |ui| {
                for n in state.check_schemes.names() {
                    ui.selectable_value(&mut d.scheme, n.to_string(), n);
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .button("…")
            .on_hover_text(i.tr("Messages and checks"))
            .clicked()
        {
            d.editing = state.check_schemes.get(&d.scheme).map(|s| SchemeEdit {
                scheme: d.scheme.clone(),
                name: String::new(),
                values: s.values.clone(),
                class: match d.parts {
                    Some(_) => seized_core::part_check::CLASS,
                    None => check::class_of(check::rules()[0].number()).0,
                },
            });
        }
    });
    // PART-019: the parts selected, or the whole database.
    let (selected, whole) = match &d.parts {
        Some(p) => (p.len(), "Apply to entire database"),
        None => (state.selection().len(), "Apply to entire project"),
    };
    ui.add_enabled(selected > 0, egui::Checkbox::new(&mut d.whole, i.tr(whole)));
    if selected == 0 {
        d.whole = true;
    }
    // RPT-002: from the parts management, only the part master data class.
    let only = d.parts.as_ref().map(|_| seized_core::part_check::CLASS);
    if let Some(e) = d.editing.as_mut() {
        ui.separator();
        if scheme_editor(state, ui, i, e, only) {
            d.editing = None;
        }
    }
}

/// The Messages-and-checks editor (RPT-002): classes on the left, each message's category
/// and type of check; true when it closes.
/// `only`: the one class shown (RPT-002: opened from the parts management).
fn scheme_editor(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    e: &mut SchemeEdit,
    only: Option<u32>,
) -> bool {
    let cmd = crate::widgets::scheme_bar(ui, i, "check_schemes", &state.check_schemes, &e.scheme);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut e.name).labelled_by(l.id);
    });
    if let Some(cmd) = cmd {
        let config_root = state.config.root.clone();
        let values = e.values.clone();
        let origin = if state.can_edit() {
            seized_core::scheme::SchemeOrigin::Project
        } else {
            seized_core::scheme::SchemeOrigin::User
        };
        match crate::widgets::run_scheme_cmd(
            cmd,
            crate::widgets::SchemeTarget {
                set: &mut state.check_schemes,
                selected: &e.scheme,
                origin,
                config_root: &config_root,
            },
            &mut e.name,
            || values,
            i,
        ) {
            Ok(out) => {
                if out.changed {
                    let set = state.check_schemes.clone();
                    if let Err(x) = state.save_scheme_set(&set) {
                        state.status = x;
                    }
                }
                if let Some(n) = out.selected
                    && let Some(s) = state.check_schemes.get(&n)
                {
                    e.values = s.values.clone();
                    e.scheme = n;
                }
            }
            Err(x) => state.status = x,
        }
    }
    let mut classes: Vec<u32> = check::rules()
        .iter()
        .map(|r| check::class_of(r.number()).0)
        .filter(|c| only.is_none_or(|o| o == *c))
        .collect();
    classes.sort_unstable();
    classes.dedup();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            for c in &classes {
                let (n, name) = check::class_of(c * 1000 + 1);
                ui.selectable_value(&mut e.class, n, format!("{n:03} {}", i.tr(name)));
            }
        });
        ui.separator();
        egui::Grid::new("check_scheme_messages")
            .striped(true)
            .show(ui, |ui| {
                ui.strong(i.tr("Number"));
                ui.strong(i.tr("Message"));
                ui.strong(i.tr("Category"));
                ui.strong(i.tr("Type of check"));
                ui.strong(i.tr("Filter"));
                ui.strong(i.tr("Generated by"));
                ui.strong(i.tr("Licensed"));
                ui.end_row();
                for r in check::rules()
                    .iter()
                    .filter(|r| check::class_of(r.number()).0 == e.class)
                {
                    let mut s = check::settings_of(&e.values, *r);
                    ui.label(format!("{:06}", r.number()));
                    ui.label(i.tr(r.text())).on_hover_text(i.tr(r.help()));
                    let before = s;
                    egui::ComboBox::from_id_salt(("check_category", r.number()))
                        .selected_text(i.tr(s.category.name()))
                        .show_ui(ui, |ui| {
                            for c in Category::ALL {
                                ui.selectable_value(&mut s.category, *c, i.tr(c.name()));
                            }
                        });
                    egui::ComboBox::from_id_salt(("check_type", r.number()))
                        .selected_text(i.tr(s.check_type.name()))
                        .show_ui(ui, |ui| {
                            for t in r.allowed() {
                                ui.selectable_value(&mut s.check_type, *t, i.tr(t.name()));
                            }
                        });
                    // RPT-002: the trades the message reports for.
                    let summary = if s.trades == 0 {
                        i.tr("All trades").to_string()
                    } else {
                        check::Trade::ALL
                            .iter()
                            .filter(|t| s.reports(**t))
                            .map(|t| i.tr(t.label()).to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    ui.menu_button(summary, |ui| {
                        for t in check::Trade::ALL {
                            let mut on = s.reports(t);
                            if ui.checkbox(&mut on, i.tr(t.label())).changed() {
                                let all = check::Trade::ALL
                                    .iter()
                                    .fold(0u8, |m, x| m | check::trade_bit(*x));
                                let current = if s.trades == 0 { all } else { s.trades };
                                let next = if on {
                                    current | check::trade_bit(t)
                                } else {
                                    current & !check::trade_bit(t)
                                };
                                // At least one trade stays; all of them is no filter.
                                s.trades = match next {
                                    0 => current,
                                    n if n == all => 0,
                                    n => n,
                                };
                            }
                        }
                    });
                    // The built-in checks: generated by the program, all licensed.
                    ui.label("Seized Schematic");
                    ui.label("x");
                    if s != before {
                        e.values
                            .insert(format!("{:06}", r.number()), check::scheme_value(s));
                    }
                    ui.end_row();
                }
            });
    });
    let mut close = false;
    ui.horizontal(|ui| match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.save_check_scheme(e) {
            Ok(()) => close = true,
            Err(x) => state.status = x,
        },
        Some(false) => close = true,
        None => {}
    });
    close
}

/// The Status tab (PRJ-036) of the open project.
pub fn status_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n) {
    if let Some(doc) = state.session().map(|s| &s.doc) {
        status_view(ui, i, &state.display_format(), doc);
    }
}

/// The Status tab (PRJ-036) of `doc`: per message class the date, program version, scheme,
/// counts by category and duration of the latest check.
pub fn status_view(
    ui: &mut egui::Ui,
    i: &I18n,
    fmt: &seized_core::value::DisplayFormat,
    doc: &seized_core::object::Document,
) {
    let mut rows: Vec<&seized_core::object::Object> = doc.of_class(check::STATUS_CLASS).collect();
    if rows.is_empty() {
        ui.weak(i.tr("No project check has run yet."));
        return;
    }
    rows.sort_by_key(|o| o.get(check::STATUS_CLASS_KEY).and_then(Value::as_int));
    egui::Grid::new("check_status")
        .striped(true)
        .show(ui, |ui| {
            for h in [
                "Project checks",
                "Date of project check",
                "Version",
                "Test scheme",
                "Errors",
                "Warnings",
                "Notes",
                "Duration (ms)",
            ] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for o in rows {
                let class = o
                    .get(check::STATUS_CLASS_KEY)
                    .and_then(Value::as_int)
                    .unwrap_or(0) as u32;
                let (_, name) = check::class_of(class * 1000 + 1);
                ui.label(format!("{class:03} {}", i.tr(name)));
                ui.label(
                    o.get(check::STATUS_DATE_KEY)
                        .map(|v| v.display(fmt))
                        .unwrap_or_default(),
                );
                ui.label(o.text(check::STATUS_VERSION_KEY));
                ui.label(o.text(check::STATUS_SCHEME_KEY));
                for n in o.text(check::STATUS_COUNTS_KEY).split(',') {
                    ui.label(n);
                }
                ui.label(
                    o.get(check::STATUS_DURATION_KEY)
                        .map(|v| v.display(fmt))
                        .unwrap_or_default(),
                );
                ui.end_row();
            }
        });
}

impl AppState {
    /// The objects of the open project a check message is about (RPT-007, NEWS-003): the
    /// navigators mark them.
    pub fn faulty_devices(&self) -> std::collections::BTreeSet<seized_core::object::ObjectId> {
        self.session()
            .map(|s| {
                seized_core::check::messages(&s.doc)
                    .into_iter()
                    .filter_map(|m| m.object)
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::check::{CheckType, Setting};

    #[test]
    fn an_online_message_appears_with_the_edit() {
        // RPT-006 acceptance: a scheme with an online check; placing a device raises its
        // message without a check run.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut values = s.check_schemes.get("Default").unwrap().values.clone();
        values.insert(
            "011001".into(),
            check::scheme_value(check::Setting {
                category: Category::Warning,
                check_type: check::CheckType::OnlineOffline,
                trades: 0,
            }),
        );
        s.check_schemes
            .create(
                "Online",
                "",
                seized_core::scheme::SchemeOrigin::Project,
                values.clone(),
            )
            .unwrap();
        s.save_check_scheme(&SchemeEdit {
            scheme: "Online".into(),
            name: String::new(),
            values,
            class: 11,
        })
        .unwrap();
        s.set_setting(check::SCHEME_SETTING, Value::Text("Online".into()))
            .unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.place_symbol(
            page,
            seized_geom::Point::new(100.0, 200.0),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        let raised: Vec<check::Message> = check::messages(&s.session().unwrap().doc);
        assert!(
            raised
                .iter()
                .any(|m| m.number == 11001 && m.check_type == check::CheckType::OnlineOffline),
            "{raised:?}"
        );
    }

    #[test]
    fn the_check_action_fills_message_management_through_its_scheme() {
        // AUTO-021 acceptance: check /TYPE:PROJECT /VERIFICATIONSCHEME:Offline fills
        // message management with that scheme's results.
        use seized_core::action::{ActionContext, Channel};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.place_symbol(
            page,
            seized_geom::Point::new(100.0, 200.0),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        s.check_schemes
            .copy(
                "Default",
                "Offline",
                "",
                seized_core::scheme::SchemeOrigin::Project,
            )
            .unwrap();
        let mut c = ActionContext::from([("TYPE", "PROJECT"), ("VERIFICATIONSCHEME", "Offline")]);
        s.run_action(Some(Channel::CommandLine), "check", &mut c)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(
            doc.of_class(check::MESSAGE_CLASS)
                .any(|o| check::message_of(o).0 == 11001)
        );
        let mut c = ActionContext::from([("TYPE", "PROJECT"), ("VERIFICATIONSCHEME", "Nobody")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "check", &mut c)
                .is_err()
        );
    }

    #[test]
    fn a_check_run_from_the_app_stores_messages_and_status() {
        // RPT-005: run over the project with the project's scheme; RPT-002: a message set to
        // "no" in a saved scheme is never produced; PRJ-036: the status per class.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.place_symbol(
            page,
            seized_geom::Point::new(100.0, 200.0),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        let scheme = s.check_scheme();
        assert_eq!(scheme, "Default");
        let n = s.run_check(&scheme, true).unwrap();
        assert!(n > 0);
        let doc = &s.session().unwrap().doc;
        assert!(doc.of_class(check::STATUS_CLASS).count() > 0);
        let has = |s: &AppState, num: u32| {
            s.session()
                .unwrap()
                .doc
                .of_class(check::MESSAGE_CLASS)
                .any(|o| check::message_of(o).0 == num)
        };
        assert!(has(&s, 11001), "the coil has no part");
        // The shipped Default stays; a scheme of the project's own changes.
        s.check_schemes
            .copy(
                "Default",
                "Mine",
                "",
                seized_core::scheme::SchemeOrigin::Project,
            )
            .unwrap();
        let mut e = SchemeEdit {
            scheme: "Mine".into(),
            name: String::new(),
            values: s.check_schemes.get("Default").unwrap().values.clone(),
            class: 11,
        };
        e.values.insert(
            "011001".into(),
            check::scheme_value(Setting {
                category: Category::Warning,
                check_type: CheckType::No,
                trades: 0,
            }),
        );
        assert!(
            s.save_check_scheme(&SchemeEdit {
                scheme: "Default".into(),
                ..e.clone()
            })
            .is_err()
        );
        s.save_check_scheme(&e).unwrap();
        s.run_check("Mine", true).unwrap();
        assert!(!has(&s, 11001));
    }
}
