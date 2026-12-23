//! The engineering actions of automation (T6.30): generating connections and cables, and
//! the other project-wide operations scripts and the command line run without dialogs.

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_store::project_file::OpenMode;

use crate::action_params::{coded, counter, failed, flag, given, invalid, number};
use crate::filter_ui::FilterTarget;
use crate::state::AppState;

/// The scheme `name` of `schemes` chosen, when given; an unknown one is refused.
fn choose<T: Clone + Default>(
    edit: &mut crate::cable_nav::SchemeEdit<T>,
    c: &ActionContext,
    name: &str,
) -> Result<(), ActionError> {
    if let Some(scheme) = c.get(name).filter(|s| !s.is_empty()) {
        if !edit.schemes.contains_key(scheme) {
            return Err(failed(format!("There is no scheme '{scheme}' ({name})")));
        }
        edit.chosen = Some(scheme.to_string());
    }
    Ok(())
}

impl AppState {
    /// The Generate cables dialog the parameters of `generate /TYPE:CABLES` describe
    /// (AUTO-037): the schemes used last unless named, numbered from STARTVALUE by
    /// STEPVALUE, keeping the names given unless KEEPOLDNAMES is 0.
    fn cable_generation(
        &self,
        c: &ActionContext,
    ) -> Result<crate::cable_nav::GenerateDialog, ActionError> {
        let mut d = self.generate_dialog();
        choose(&mut d.generation, c, "CREATIONSCHEME")?;
        choose(&mut d.numbering, c, "NUMBERINGSCHEME")?;
        if let Some(scheme) = c.get("AUTOSELECTSCHEME").filter(|s| !s.is_empty()) {
            d.select = true;
            d.selection.scheme = scheme.to_string();
        }
        d.selection.only_automatic = flag(c, "ONLYAUTOCABLES", true)?;
        d.options.start = counter(c, "STARTVALUE")?;
        d.options.increment = counter(c, "STEPVALUE")?;
        let keep = flag(c, "KEEPOLDNAMES", true)?;
        d.options.keep_existing = keep;
        d.options.keep_identifier = keep;
        d.number = true;
        d.preview = false;
        Ok(d)
    }

    /// generate (AUTO-037): connections updated (all of them regenerated with
    /// REBUILDALLCONNECTIONS) or cables generated and numbered.
    fn generate_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        self.require_project()?;
        match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
            Some("CONNECTIONS") => self
                .update_connections(flag(c, "REBUILDALLCONNECTIONS", false)?)
                .map(drop)
                .map_err(failed),
            Some("CABLES") => {
                if flag(c, "REGENERATECONNS", true)? {
                    self.update_connections(true).map_err(failed)?;
                }
                let d = self.cable_generation(c)?;
                self.run_generate_cables(&d).map(drop).map_err(failed)
            }
            _ => Err(invalid("TYPE is CONNECTIONS or CABLES")),
        }
    }
}

impl AppState {
    /// translate (AUTO-040): translating the project or pages, removing languages, and the
    /// missing-word list and dictionary exchange. LANGUAGE names the target languages,
    /// comma-separated; without it the project's translation languages.
    fn translate_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use crate::dictionary_ui::Scope;
        use seized_core::translation as tr;
        self.require_project()?;
        let given = tr::list(c.get("LANGUAGE").unwrap_or(""));
        let languages = if given.is_empty() {
            self.translation_languages()
        } else {
            given.clone()
        };
        let file = |name: &str| {
            c.get(name)
                .filter(|f| !f.is_empty())
                .map(std::path::PathBuf::from)
                .ok_or_else(|| invalid(format!("{name} is needed")))
        };
        let ty = c
            .get("TYPE")
            .ok_or_else(|| invalid("TYPE is needed"))?
            .to_ascii_uppercase();
        match ty.as_str() {
            "TRANSLATEPROJECT" | "TRANSLATEPAGES" => {
                let scope = if ty == "TRANSLATEPAGES" {
                    let pages = self.output_pages(c, false)?;
                    self.select_output(pages);
                    Scope::SelectedPages
                } else {
                    Scope::Project
                };
                // LANGUAGE: these targets for this run; the settings keep their own.
                let kept = self.settings.text(tr::LANGUAGES_SETTING);
                if !given.is_empty() {
                    self.settings
                        .set(
                            tr::LANGUAGES_SETTING,
                            seized_core::value::Value::Text(given.join(",")),
                        )
                        .map_err(|e| failed(e.to_string()))?;
                }
                let result = self.translate(scope);
                if !given.is_empty() {
                    self.settings
                        .set(tr::LANGUAGES_SETTING, seized_core::value::Value::Text(kept))
                        .map_err(|e| failed(e.to_string()))?;
                }
                result.map(drop).map_err(failed)
            }
            "REMOVELANGUAGE" => {
                if given.is_empty() {
                    return Err(invalid("LANGUAGE is needed"));
                }
                self.remove_translation(&given).map(drop).map_err(failed)
            }
            "EXPORTMISSINGTRANSLATIONS" => {
                let source = self.settings.text(tr::SOURCE_SETTING);
                self.export_missing_words(&file("EXPORTFILE")?, Scope::Project, &source, &languages)
                    .map(drop)
                    .map_err(failed)
            }
            "EXPORTFROMTRANSDB" => self
                .export_dictionary(&file("EXPORTFILE")?, &languages)
                .map(drop)
                .map_err(failed),
            "IMPORTTOTRANSDB" => {
                let x =
                    crate::dictionary_ui::read_exchange(&file("IMPORTFILE")?).map_err(failed)?;
                let project_source = self.settings.text(tr::SOURCE_SETTING);
                let source = x
                    .languages
                    .iter()
                    .find(|l| **l == project_source)
                    .or(x.languages.first())
                    .cloned()
                    .ok_or_else(|| failed("The file names no language".into()))?;
                self.import_exchange(&x, &source).map(drop).map_err(failed)
            }
            other => Err(invalid(format!("unknown TYPE '{other}'"))),
        }
    }

    /// SetProjectLanguage (AUTO-026): the display languages (`;` between them), the
    /// language of monolingual texts (a code, or `nn_nn` for display language nn) and the
    /// source language. Nothing is translated. In a write-protected project the change
    /// holds for the session only.
    fn set_project_language(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use seized_core::translation as tr;
        use seized_core::value::Value;
        self.require_project()?;
        let mut writes: Vec<(&str, String)> = Vec::new();
        if let Some(d) = c.get("DISPLAY").filter(|d| !d.is_empty()) {
            let langs: Vec<&str> = d
                .split(';')
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            if langs.len() > tr::MAX_DISPLAYED {
                return Err(invalid(format!(
                    "at most {} display languages",
                    tr::MAX_DISPLAYED
                )));
            }
            writes.push((tr::DISPLAY_LANGUAGES_SETTING, langs.join(",")));
        }
        if let Some(v) = c.get("VARIABLE").filter(|v| !v.is_empty()) {
            // `04_04`: the fourth display language.
            let value = match v.split_once('_') {
                Some((a, b)) if a == b && a.chars().all(|ch| ch.is_ascii_digit()) => {
                    let n: usize = a.parse().map_err(|_| invalid("VARIABLE"))?;
                    if !(1..=tr::MAX_DISPLAYED).contains(&n) {
                        return Err(invalid(format!(
                            "VARIABLE names display language 1 to {}",
                            tr::MAX_DISPLAYED
                        )));
                    }
                    format!("display{n}")
                }
                _ => v.to_string(),
            };
            writes.push((tr::VARIABLE_LANGUAGE_SETTING, value));
        }
        if let Some(src) = c.get("SOURCE").filter(|s| !s.is_empty()) {
            writes.push((tr::SOURCE_SETTING, src.to_string()));
        }
        let store = self.can_edit();
        for (path, value) in writes {
            if store {
                self.set_setting(path, Value::Text(value)).map_err(failed)?;
            } else {
                self.settings
                    .set(path, Value::Text(value))
                    .map_err(|e| failed(e.to_string()))?;
            }
        }
        self.apply_settings();
        Ok(())
    }
}

impl AppState {
    /// check (AUTO-021): a check scheme run over the project or pages (the messages go to
    /// message management), over layout spaces (INSTALLATIONSPACE), again over the messages
    /// marked completed (ONLYCOMPLETED), or over the parts database (PARTS).
    fn check_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let ty = c
            .get("TYPE")
            .ok_or_else(|| invalid("TYPE is needed"))?
            .to_ascii_uppercase();
        let scheme = match c.get("VERIFICATIONSCHEME").filter(|s| !s.is_empty()) {
            Some(s) if self.check_schemes.get(s).is_none() => {
                return Err(failed(format!("There is no check scheme '{s}'")));
            }
            Some(s) => s.to_string(),
            None => self.check_scheme(),
        };
        if ty == "PARTS" {
            return self.check_parts(&scheme, None).map(drop).map_err(failed);
        }
        self.require_project()?;
        let whole = match ty.as_str() {
            "PROJECT" => true,
            "PAGES" => {
                let pages = self.output_pages(c, false)?;
                self.select_output(pages)
            }
            "INSTALLATIONSPACE" => {
                let spaces = self.installation_spaces(c)?;
                return self
                    .run_check_on_layout_spaces(&scheme, &spaces)
                    .map(drop)
                    .map_err(failed);
            }
            "ONLYCOMPLETED" => {
                return self.check_only_completed().map(drop).map_err(failed);
            }
            other => return Err(invalid(format!("unknown TYPE '{other}'"))),
        };
        self.run_check(&scheme, whole).map(drop).map_err(failed)
    }
}

impl AppState {
    /// search (AUTO-041): one kind of data searched for SEARCHITEM; the hits go into the
    /// search results. The page-type options narrow it to logic, graphic and report pages.
    fn search_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        use seized_core::PageType;
        self.require_project()?;
        let mut d = crate::find_ui::FindDialog {
            term: c
                .get("SEARCHITEM")
                .filter(|t| !t.is_empty())
                .ok_or_else(|| invalid("SEARCHITEM is needed"))?
                .to_string(),
            match_case: flag(c, "CASESENSITIVE", false)?,
            whole: flag(c, "WHOLETEXT", false)?,
            ..Default::default()
        };
        let only = |dt, properties, texts, pages, project| seized_core::find::Scope {
            dt,
            properties,
            texts,
            pages,
            project,
            ..Default::default()
        };
        d.scope = match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
            Some("DEVICETAG") => only(true, false, false, false, false),
            Some("ALLPROPERTIES") => only(true, true, false, false, false),
            Some("TEXTS") => only(false, false, true, false, false),
            Some("PAGEDATA") => only(false, false, false, true, false),
            Some("PROJECTDATA") => only(false, false, false, false, true),
            _ => {
                return Err(invalid(
                    "TYPE is DEVICETAG, ALLPROPERTIES, TEXTS, PAGEDATA or PROJECTDATA",
                ));
            }
        };
        d.scope.unplaced = flag(c, "NOTPLACEDFUNCTIONS", true)?;
        let (logic, graphic, report) = (
            flag(c, "LOGICPAGES", true)?,
            flag(c, "GRAPHICPAGES", true)?,
            flag(c, "EVALUATIONPAGES", true)?,
        );
        d.page_types = PageType::ALL
            .into_iter()
            .filter(|t| match t {
                PageType::Report => report,
                t if t.is_logical() => logic,
                _ => graphic,
            })
            .collect();
        d.filter_functions = given(c, "FILTERSCHEME").is_some();
        let n = self.with_filter(FilterTarget::Functions, c, "FILTERSCHEME", |s| {
            s.run_find(&d).map_err(failed)
        })?;
        c.set(seized_core::action::RESULT, n.to_string());
        Ok(())
    }
}

impl AppState {
    /// Renumber (AUTO-039): devices, pages, terminals, cables or connections, as their
    /// numbering commands do; the whole project unless USESELECTION (or, for pages, the
    /// pages named).
    fn renumber_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        self.require_project()?;
        let selection = flag(c, "USESELECTION", false)?;
        let (start, step) = (counter(c, "STARTVALUE")?, counter(c, "STEPVALUE")?);
        match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
            Some("PAGES") => {
                use seized_core::page::{self, SubpageMode};
                let ids: Vec<seized_core::object::ObjectId> =
                    match self.output_pages(c, !selection)? {
                        crate::output_actions::Pages::Chosen(ids) => ids,
                        crate::output_actions::Pages::Selected => self.selection(),
                        crate::output_actions::Pages::Project => {
                            let doc = &self
                                .session()
                                .ok_or_else(|| failed("No project is open".into()))?
                                .doc;
                            page::pages(doc, &self.page_structure)
                                .iter()
                                .map(|p| p.id())
                                .collect()
                        }
                    };
                let opts = page::RenumberOptions {
                    start,
                    increment: step,
                    keep_interval: flag(c, "KEEPINTERVAL", false)?,
                    keep_text: flag(c, "KEEPTEXT", false)?,
                    per_structure: flag(c, "STRUCTUREORIENTED", false)?,
                    subpages: coded(
                        c,
                        "SUBPAGES",
                        SubpageMode::Retain,
                        &[
                            ("0", SubpageMode::Retain),
                            ("1", SubpageMode::Consecutive(self.subpage_style())),
                            ("2", SubpageMode::Drop),
                        ],
                    )?,
                };
                let rows = {
                    let doc = &self
                        .session()
                        .ok_or_else(|| failed("No project is open".into()))?
                        .doc;
                    page::plan_renumber(doc, &ids, &opts, &self.page_structure)
                };
                if let Some(r) = rows.iter().find(|r| r.collision) {
                    return Err(failed(format!(
                        "page {} exists already: renumbering would overwrite it",
                        r.new_name
                    )));
                }
                self.apply_renumber(&rows).map_err(failed)
            }
            Some("CABLES") => {
                let mut d = self.number_cables_dialog(Vec::new());
                choose(&mut d.numbering, c, "CONFIGSCHEME")?;
                d.options.start = start;
                d.options.increment = step;
                d.options.keep_existing = flag(c, "KEEPEXISTING", false)?;
                d.options.keep_identifier = flag(c, "KEEPIDENTIFIER", false)?;
                let cables: Vec<String> = if selection {
                    self.selected_cables().into_iter().map(|x| x.dt).collect()
                } else {
                    Vec::new()
                };
                let p = self.cable_proposals(&cables, &d.numbering.value(), &d.options);
                self.apply_cable_numbers(&p).map(drop).map_err(failed)
            }
            Some("DEVICES") => self.with_filter(FilterTarget::Functions, c, "FILTERSCHEME", |s| {
                s.renumber_devices(c, selection, start, step)
            }),
            Some("TERMINALS") => self.renumber_terminals(c, selection, start, step),
            Some("CONNECTIONS") => self.renumber_connections(c, selection),
            _ => Err(invalid(
                "TYPE is DEVICES, PAGES, TERMINALS, CABLES or CONNECTIONS",
            )),
        }
    }
}

/// Renumbering one kind of object as its numbering dialog does (AUTO-039).
impl AppState {
    fn renumber_devices(
        &mut self,
        c: &ActionContext,
        selection: bool,
        start: u64,
        step: u64,
    ) -> Result<(), ActionError> {
        let range = if selection {
            self.numbering_range()
        } else {
            Vec::new()
        };
        let mut d = self.device_numbering_dialog(range).map_err(failed)?;
        d.entire_project = !selection;
        d.skip_plc = !flag(c, "ALSONUMERATEDBYPLC", false)?;
        // IDENTIFIER: every device of that identifier, whatever is selected.
        let only = given(c, "IDENTIFIER").map(|i| i.trim_end_matches('*').to_string());
        if only.is_some() {
            d.entire_project = true;
        }
        // The rows are the identifiers of the devices the range now covers.
        self.numbering_rows(&mut d).map_err(failed)?;
        let marked = flag(c, "POSTNUMERATE", false)?;
        let format = given(c, "CONFIGSCHEME");
        if let Some(f) = format.filter(|f| !d.formats.contains_key(*f)) {
            return Err(failed(format!("There is no scheme '{f}' (CONFIGSCHEME)")));
        }
        for r in &mut d.rows {
            r.start = start;
            r.increment = step;
            r.only_marked = marked;
            if let Some(f) = format {
                r.format = f.to_string();
            }
            if let Some(prefix) = &only {
                r.enabled = r.identifier.starts_with(prefix.as_str());
            }
        }
        let proposals = self.numbering_preview(&d).map_err(failed)?;
        let cables = if flag(c, "NUMERATECABLES", false)? {
            self.cables_named_by_ends()
        } else {
            Vec::new()
        };
        self.apply_device_numbering(&d, &proposals)
            .map_err(failed)?;
        if cables.is_empty() {
            return Ok(());
        }
        let numbering = self.number_cables_dialog(Vec::new()).numbering.value();
        let p = self.cable_proposals(&cables, &numbering, &crate::cable_nav::RENUMBER_ALL);
        self.apply_cable_numbers(&p).map(drop).map_err(failed)
    }

    fn renumber_terminals(
        &mut self,
        c: &ActionContext,
        selection: bool,
        start: u64,
        step: u64,
    ) -> Result<(), ActionError> {
        use seized_core::terminal_numbering::{
            Alphabetic, Extent, Multiple, NonFloating, Sequence,
        };
        let selected = if selection {
            self.selection()
        } else {
            Vec::new()
        };
        let mut d = self.number_dialog(selected);
        if let Some(scheme) = given(c, "CONFIGSCHEME") {
            d.scheme = scheme.to_string();
        }
        // 0 is no prefix or suffix; any other value is the text itself.
        let affix = |name: &str| {
            given(c, name)
                .filter(|v| *v != "0")
                .unwrap_or_default()
                .to_string()
        };
        let o = &mut d.options;
        o.start = start;
        o.increment = step;
        o.prefix = affix("PREFIX");
        o.suffix = affix("SUFFIX");
        o.only_marked = flag(c, "POSTNUMERATE", true)?;
        o.skip_plc = !flag(c, "ALSONUMERATEDBYPLC", false)?;
        o.allow_sort_change = flag(c, "PERMITSORTCHANGE", false)?;
        o.fill_gaps = flag(c, "FILLGAPS", false)?;
        o.sequence = coded(
            c,
            "SEQUENCE",
            o.sequence,
            &[
                ("0", Sequence::LikeSorting),
                ("1", Sequence::PageBased),
                ("2", Sequence::CableBased),
                ("3", Sequence::LevelBased),
            ],
        )?;
        if selection {
            o.extent = coded(
                c,
                "EXTENT",
                o.extent,
                &[("0", Extent::Selected), ("1", Extent::SelectedStrips)],
            )?;
        }
        let potential = |name: &str, default: NonFloating| {
            coded(
                c,
                name,
                default,
                &[
                    ("0", NonFloating::Keep),
                    ("1", NonFloating::KeepInSequence),
                    ("2", NonFloating::Number),
                ],
            )
        };
        o.n = potential("POTENTIAL_N", o.n)?;
        o.pe = potential("POTENTIAL_PE", o.pe)?;
        o.sh = potential("POTENTIAL_SH", o.sh)?;
        o.multiple = coded(
            c,
            "MULTIPLETERMINALS",
            o.multiple,
            &[
                ("0", Multiple::Keep),
                ("1", Multiple::Same),
                ("2", Multiple::Individually),
            ],
        )?;
        o.alphabetic = coded(
            c,
            "KEEPALPHA",
            o.alphabetic,
            &[
                ("0", Alphabetic::Keep),
                ("1", Alphabetic::KeepLetters),
                ("2", Alphabetic::Number),
            ],
        )?;
        self.number_terminals(&d).map(drop).map_err(failed)
    }

    fn renumber_connections(
        &mut self,
        c: &ActionContext,
        selection: bool,
    ) -> Result<(), ActionError> {
        use seized_core::connection_numbering::{self as cn, Overwrite, Unique, Visibility};
        let mut d =
            self.connection_numbering_dialog(crate::connection_numbering_ui::Command::Designate);
        if !selection {
            d.pages.clear();
            d.connections.clear();
        }
        if let Some(scheme) = given(c, "CONFIGSCHEME") {
            if !cn::schemes(&self.settings).contains_key(scheme) {
                return Err(failed(format!(
                    "There is no scheme '{scheme}' (CONFIGSCHEME)"
                )));
            }
            d.scheme = scheme.to_string();
        }
        let groups = cn::scheme(&self.settings, Some(&d.scheme)).1.groups.len();
        d.steps = vec![cn::Steps::default(); groups];
        for n in 1u32.. {
            let [group, first, step] =
                ["GROUP", "STARTVALUE", "STEPVALUE"].map(|p| format!("{p}_{n}"));
            if [&group, &first, &step]
                .iter()
                .all(|p| given(c, p).is_none())
            {
                break;
            }
            let k = number::<usize>(c, &group)?.unwrap_or(n as usize);
            let at = k
                .checked_sub(1)
                .and_then(|k| d.steps.get_mut(k))
                .ok_or_else(|| {
                    invalid(format!(
                        "{group}: the scheme has the format groups 1 to {groups}, not {k}"
                    ))
                })?;
            at.start = counter(c, &first)?;
            at.increment = counter(c, &step)?;
        }
        d.overwrite = coded(
            c,
            "OVERWRITE",
            d.overwrite,
            &[
                ("0", Overwrite::All),
                ("1", Overwrite::ExceptManual),
                ("2", Overwrite::None),
            ],
        )?;
        d.unique = coded(
            c,
            "AVOIDIDENTICALDESIGNATIONS",
            d.unique,
            &[
                ("0", Unique::InProject),
                ("1", Unique::InSelection),
                ("2", Unique::No),
                ("3", Unique::PerResetRange),
            ],
        )?;
        d.visibility = coded(
            c,
            "VISIBILITY",
            d.visibility,
            &[
                ("0", Visibility::All),
                ("1", Visibility::Keep),
                ("2", Visibility::OncePerPageAndExtent),
            ],
        )?;
        d.mark_manual = flag(c, "MARKASMANUAL", false)?;
        self.run_connection_numbering(&d, None)
            .map(drop)
            .map_err(failed)
    }
}

impl AppState {
    /// The macro boxes and pages the page parameters of the macro actions name (AUTO-044);
    /// `None` for all of them.
    fn macro_scope(
        &self,
        c: &ActionContext,
    ) -> Result<Option<Vec<seized_core::object::ObjectId>>, ActionError> {
        match self.output_pages(c, true)? {
            crate::output_actions::Pages::Chosen(pages) => {
                let doc = &self
                    .session()
                    .ok_or_else(|| failed("No project is open".into()))?
                    .doc;
                let mut ids = pages.clone();
                for p in pages {
                    ids.extend(
                        seized_core::macro_box::on_page(doc, p)
                            .into_iter()
                            .map(|b| b.id),
                    );
                }
                Ok(Some(ids))
            }
            _ => Ok(None),
        }
    }

    /// The macro boxes macro filter `name` lets through (AUTO-044: FILTERSCHEME), of those
    /// among `only`. A filter tests boxes, so page macros are left out.
    fn filtered_macro_boxes(
        &self,
        name: &str,
        only: Option<Vec<seized_core::object::ObjectId>>,
    ) -> Result<Vec<seized_core::object::ObjectId>, ActionError> {
        let list = crate::filter_ui::NavList::Macros;
        let filter = self.filter_named(FilterTarget::Nav(list), name)?;
        let fmt = self.display_format();
        let doc = &self
            .session()
            .ok_or_else(|| failed("No project is open".into()))?
            .doc;
        Ok(doc
            .of_class(seized_core::macro_box::CLASS)
            .filter(|b| filter.matches(&list.tested(b), &fmt))
            .map(|b| b.id)
            .filter(|b| only.as_ref().is_none_or(|o| o.contains(b)))
            .collect())
    }

    /// RemoveRepresentationType (AUTO-044): copies of the macro files Source names, without
    /// their variants of one representation type, into Destination. A macro that has no
    /// other variant would be empty and is not written. `result` is how many were written.
    fn remove_representation_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        use seized_core::function::Representation;
        let types: Vec<(&str, Representation)> = Representation::ALL
            .into_iter()
            .map(|r| (r.label(), r))
            .collect();
        given(c, "RepresentationType").ok_or_else(|| invalid("RepresentationType is needed"))?;
        let gone = coded(c, "RepresentationType", Representation::MultiLine, &types)?;
        let needed = |name: &str| {
            given(c, name)
                .map(std::path::PathBuf::from)
                .ok_or_else(|| invalid(format!("{name} is needed")))
        };
        let (source, destination) = (needed("Source")?, needed("Destination")?);
        // A name without a folder is one of the macros folder.
        let folder = source
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map_or_else(|| self.macros_dir.clone(), std::path::Path::to_path_buf);
        let pattern = source
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&folder)
            .map_err(|e| failed(format!("{}: {e}", folder.display())))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| seized_core::macros::Kind::of_path(p).is_some())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| seized_core::filter::wildcard(&pattern, &n.to_string_lossy()))
            })
            .collect();
        files.sort();
        if files.is_empty() {
            return Err(failed(format!("No macro matches {}", source.display())));
        }
        let mut written = 0;
        for f in files {
            let keeps = seized_store::macro_file::copy_without(&f, &destination, gone.code())
                .map_err(failed)?;
            written += usize::from(keeps);
        }
        c.set(seized_core::action::RESULT, written.to_string());
        Ok(())
    }

    /// CorrectConnections, RemoveSuperfluousNetPoints and UniteNetPoints (AUTO-043), then the
    /// connection update the new points take effect with.
    fn tidy_points_action(&mut self, id: &str, c: &mut ActionContext) -> Result<(), ActionError> {
        use seized_core::connection_tidy as tidy;
        self.require_project()?;
        let s = self
            .session()
            .ok_or_else(|| failed("No project is open".into()))?;
        let options = &s.connections;
        let (label, (changes, n)) = match id {
            "CorrectConnections" => (
                "Correct connections",
                tidy::correct_connections(&s.doc, options).map_err(failed)?,
            ),
            "UniteNetPoints" => (
                "Unite net definition points",
                tidy::unite_net_points(&s.doc, options),
            ),
            _ => (
                "Remove superfluous net definition points",
                tidy::remove_superfluous_net_points(&s.doc, options).map_err(failed)?,
            ),
        };
        c.set(seized_core::action::RESULT, n.to_string());
        if changes.is_empty() {
            return Ok(());
        }
        self.commit_connections(label, changes).map_err(failed)?;
        self.update_connections(true).map(drop).map_err(failed)
    }

    fn macro_action(&mut self, id: &str, c: &mut ActionContext) -> Result<(), ActionError> {
        self.require_project()?;
        match id {
            "generatemacros" => {
                let mut only = self.macro_scope(c)?;
                if let Some(name) = given(c, "FILTERSCHEME") {
                    only = Some(self.filtered_macro_boxes(name, only)?);
                }
                let folder = |name: &str| given(c, name).map(std::path::PathBuf::from);
                let folders = crate::macro_generation_ui::Folders {
                    windows: folder("WINDOWMACRODIR"),
                    pages: folder("PAGEMACRODIR"),
                };
                self.generate_macros(only.as_deref(), flag(c, "OVERWRITE", false)?, &folders)
                    .map(drop)
                    .map_err(failed)
            }
            "preparemacros" => {
                let only = self.macro_scope(c)?;
                let what = crate::macro_generation_ui::Preparation {
                    group_boxes: flag(c, "GroupMacroBoxes", true)?,
                    group_pages: flag(c, "GroupPageMacros", false)?,
                    handles: flag(c, "SetHandleActive", false)?,
                };
                self.prepare_macros(only.as_deref(), what)
                    .map(drop)
                    .map_err(failed)
            }
            _ => {
                let selected = self.selected_macro_instances();
                let only = (given(c, "ProjectName").is_none() && !selected.is_empty())
                    .then_some(&selected[..]);
                let mut options = self.macro_update_options();
                if given(c, "AutoAssignLastUsedRecord").is_some() {
                    options.reassign_sets = flag(c, "AutoAssignLastUsedRecord", false)?;
                }
                let n = self.update_macros(only, options).map_err(failed)?;
                c.set(seized_core::action::RESULT, n.to_string());
                Ok(())
            }
        }
    }

    /// OpenWorkspace, SaveWorkspace, CleanWorkspace (AUTO-050): a named workspace applied,
    /// saved from the current layout, or deleted (the one used last without a name).
    fn workspace_action(&mut self, id: &str, c: &mut ActionContext) -> Result<(), ActionError> {
        let name = c
            .get("Workspacename")
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        match id {
            "OpenWorkspace" => {
                let name = name.ok_or_else(|| invalid("Workspacename is needed"))?;
                // API-056: `?` lists the workspaces, as the result.
                if name == "?" {
                    let names: Vec<&str> = self.workspaces.names().collect();
                    c.set(seized_core::action::RESULT, names.join(";"));
                    return Ok(());
                }
                self.apply_workspace(&name).map_err(failed)
            }
            "SaveWorkspace" => {
                let name = name.ok_or_else(|| invalid("Workspacename is needed"))?;
                self.save_workspace(&name).map_err(failed)
            }
            _ => {
                let name = name.unwrap_or_else(|| self.selected_workspace.clone());
                self.workspaces
                    .delete(&name)
                    .map_err(|e| failed(e.to_string()))?;
                self.save_user_schemes(&self.workspaces).map_err(failed)
            }
        }
    }

    /// ExportRibbon, ImportRibbon (AUTO-050): the ribbon customization written to or read
    /// from a file (TOML, UI-028), applied at once.
    fn ribbon_action(&mut self, id: &str, c: &ActionContext) -> Result<(), ActionError> {
        let file = c.get("FileName").filter(|f| !f.is_empty());
        if id == "ExportRibbon" {
            let path = match file {
                Some(f) => std::path::PathBuf::from(f),
                None => self.projects_dir.join("ribbon.toml"),
            };
            let text = crate::ribbon_ui::customization_of(
                &self.ribbon,
                &self.ribbon.layout,
                &self.ribbon.quick_access,
            )
            .to_toml();
            return std::fs::write(&path, text)
                .map_err(|e| failed(format!("{}: {e}", path.display())));
        }
        let path = file.ok_or_else(|| invalid("FileName is needed"))?;
        let text = std::fs::read_to_string(path).map_err(|e| failed(format!("{path}: {e}")))?;
        seized_core::ribbon::Customization::from_toml(&text).map_err(|e| failed(e.to_string()))?;
        self.set_setting(
            "user.ribbon.customization",
            seized_core::value::Value::Text(text),
        )
        .map_err(failed)
    }
}

impl AppState {
    /// The part InsertDevice names (AUTO-052): the project part at `PropertyIndex`, in the
    /// order the bill of materials lists them, else `PartNr` and `PartVariant`.
    fn insert_device_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        const LAST: usize = 50;
        let index = match c.get("PropertyIndex").map(str::trim) {
            None | Some("") => 0,
            Some(n) => n
                .parse::<usize>()
                .ok()
                .filter(|n| *n <= LAST)
                .ok_or_else(|| invalid("PropertyIndex is a number from 0 to 50"))?,
        };
        let number = c.get("PartNr").unwrap_or("").to_string();
        if index == 0 && number.is_empty() {
            return Err(invalid("PartNr or PropertyIndex is needed"));
        }
        self.resolve_project(c.get("ProjectId"), OpenMode::Default)
            .map_err(failed)?;
        let (number, variant) = if index == 0 {
            (number, c.get("PartVariant").unwrap_or("").to_string())
        } else {
            self.bom_entries()
                .into_iter()
                .filter(|e| e.project_part)
                .nth(index - 1)
                .map(|e| (e.number, e.variant))
                .ok_or_else(|| failed(format!("The project has no project part {index}")))?
        };
        self.insert_device(&number, &variant).map_err(failed)
    }

    /// InsertSymbol (AUTO-052): placing starts with the symbol named; one that is not
    /// found opens the symbol selection instead.
    fn insert_symbol_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let library = c.get("SymbolLibName").unwrap_or("").to_string();
        let number: Option<u32> = c.get("SymbolId").and_then(|n| n.trim().parse().ok());
        let variant = match c.get("VariantId").filter(|v| !v.is_empty()) {
            None => seized_core::symbol::VariantName::A,
            Some(v) => *v
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|n| seized_core::symbol::VariantName::ALL.get(n))
                .ok_or_else(|| invalid(format!("there is no variant {v}")))?,
        };
        let found = number.is_some_and(|n| {
            self.session()
                .is_some_and(|s| seized_core::component::symbol(&s.doc, &library, n).is_some())
        });
        match (found, number) {
            (true, Some(number)) => {
                self.start_tool(crate::tools::Tool::PlaceSymbol {
                    library,
                    number,
                    variant,
                    ctrl_travel: 0.0,
                    first: None,
                    existing: Vec::new(),
                });
            }
            _ => self.dialog = Some(crate::state::Dialog::SymbolSelect(Default::default())),
        }
        Ok(())
    }

    /// The full name of the CPU that PLCCPU, PLCSTATION and CONFIGURATIONPROJECT name
    /// (API-055): PLCCPU is a full name, or the CPU's own name within the station and project
    /// given. With none of them it is empty: the addresses without a CPU.
    fn plc_cpu_of(&self, c: &ActionContext) -> Result<String, ActionError> {
        use seized_core::plc;
        let given = |k: &str| c.get(k).unwrap_or_default().trim().to_string();
        let (project, station, cpu) = (
            given("CONFIGURATIONPROJECT"),
            given("PLCSTATION"),
            given("PLCCPU"),
        );
        if station.is_empty() && cpu.is_empty() {
            return Ok(String::new());
        }
        let doc = &self
            .session()
            .ok_or_else(|| failed("no project is open".to_string()))?
            .doc;
        let completion = self.completion();
        let all: std::collections::BTreeSet<String> = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| plc::is_box(o))
            .flat_map(|o| plc::cpus(doc, o, &completion))
            .collect();
        if all.contains(&cpu) {
            return Ok(cpu);
        }
        let matching: Vec<&String> = all
            .iter()
            .filter(|full| {
                let parts: Vec<&str> = full.split('.').collect();
                let [p, s, n] = parts[..] else { return false };
                (project.is_empty() || p == project)
                    && (station.is_empty() || s == station)
                    && (cpu.is_empty() || n == cpu)
            })
            .collect();
        match matching[..] {
            [one] => Ok(one.clone()),
            [] => Err(failed(format!(
                "The project has no CPU {}",
                [project, station, cpu]
                    .iter()
                    .filter(|p| !p.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(".")
            ))),
            _ => Err(failed(format!(
                "PLCCPU and PLCSTATION fit several CPUs: {}",
                matching
                    .iter()
                    .map(|m| m.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    /// plcservice (AUTO-034, API-055): GENERATEPLCSCHEMATIC generates the schematic of every
    /// PLC device of the project as the dialog would (PLC-050), its configuration read from
    /// CONFIGFILE (PLC-053) and the page types the flags ask for; EXPORTASSIGNMENTLIST writes
    /// a CPU's assignment list (PLC-031), EXPORTADDRESSOVERVIEW its address space assignment
    /// (PLC-033); BUSDATAEXPORT and BUSDATAIMPORT exchange a configuration project as
    /// AutomationML (PLC-041, PLC-042).
    fn plc_service_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        self.require_project()?;
        let kind = c.get("TYPE").unwrap_or_default().to_uppercase();
        match kind.as_str() {
            "GENERATEPLCSCHEMATIC" => {
                let devices = self.all_plc_devices();
                if devices.is_empty() {
                    return Err(failed("The project has no PLC device".to_string()));
                }
                let mut d = self.plc_generation_dialog(devices);
                if let Some(file) = c.get("CONFIGFILE").filter(|f| !f.is_empty()) {
                    self.import_plc_generation(&mut d, std::path::Path::new(file))
                        .map_err(failed)?;
                }
                // The flags, given, win over the configuration's page types.
                for (k, name) in [
                    "SINGLELINEPAGES",
                    "MULTILINEPAGES",
                    "OVERVIEWS",
                    "RACKOVERVIEWS",
                ]
                .into_iter()
                .enumerate()
                {
                    if c.get(name).is_some() {
                        d.wanted[k] = flag(c, name, false)?;
                    }
                }
                if !d.wanted.iter().any(|w| *w) {
                    return Err(invalid("Choose the pages to generate"));
                }
                Self::refresh_plc_generation(&mut d);
                let g = self.generate_plc_schematic(&d).map_err(failed)?;
                self.status = format!("{} {}", g.pages.len(), self.i18n.tr("page(s) generated"));
                Ok(())
            }
            "EXPORTASSIGNMENTLIST" => {
                let cpu = self.plc_cpu_of(c)?;
                let file = c
                    .get("ASSIGNMENTLISTFILE")
                    .or(c.get("DESTINATIONFILE"))
                    .filter(|f| !f.is_empty())
                    .ok_or_else(|| invalid("ASSIGNMENTLISTFILE is needed"))?;
                self.export_assignment_list(&cpu, file)
                    .map(drop)
                    .map_err(failed)
            }
            "BUSDATAEXPORT" => {
                use seized_core::plc_exchange as ex;
                let converter = c.get("CONVERTERID").unwrap_or_default();
                let program = ex::program(converter).ok_or_else(|| {
                    invalid(format!(
                        "No converter {converter}: the PLC data exchange writes AutomationML ({})",
                        ex::PROGRAMS.map(|p| p.id).join(", ")
                    ))
                })?;
                let version = match c.get("FORMAT").filter(|f| !f.trim().is_empty()) {
                    Some(f) => ex::version(f).ok_or_else(|| invalid(format!("No format {f}")))?,
                    None => *program.versions.last().unwrap_or(&ex::Version::V1_4),
                };
                let mut options = ex::Options::default();
                for (name, field) in [
                    (
                        "EXPORTPORTSPECIFICINTERCONNECTION",
                        &mut options.port_interconnection,
                    ),
                    ("EXPORTACCESSORIES", &mut options.accessories),
                    ("EXPORTDRIVES", &mut options.drives),
                    (
                        "EXPORTDEVICESPECIFICCONFIGURATIONVALUES",
                        &mut options.configuration_values,
                    ),
                ] {
                    if c.get(name).is_some() {
                        *field = flag(c, name, *field)?;
                    }
                }
                let project = c
                    .get("CONFIGURATIONPROJECT")
                    .filter(|p| !p.trim().is_empty())
                    .ok_or_else(|| invalid("CONFIGURATIONPROJECT is needed"))?;
                let file = c
                    .get("DESTINATIONFILE")
                    .filter(|f| !f.trim().is_empty())
                    .ok_or_else(|| invalid("DESTINATIONFILE is needed"))?;
                let path = std::path::PathBuf::from(file);
                if path.is_file() && !flag(c, "OVERWRITE", false)? {
                    return Err(failed(format!("{file} exists; OVERWRITE:1 replaces it")));
                }
                let language = c
                    .get("LANGUAGE")
                    .filter(|l| !l.trim().is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| self.plc_export_language());
                let files = self
                    .export_plc(project, program, version, options, &language, &path)
                    .map_err(failed)?;
                self.status = format!("{} {}", files.len(), self.i18n.tr("files written"));
                Ok(())
            }
            "BUSDATAIMPORT" => {
                use seized_core::plc_import::Match;
                let file = c
                    .get("SOURCEFILE")
                    .filter(|f| !f.trim().is_empty())
                    .ok_or_else(|| invalid("SOURCEFILE is needed"))?;
                let matching = match c.get("IMPORTMATCH").unwrap_or("0").trim() {
                    "0" => Match::Ids,
                    "1" => Match::Names,
                    "2" => Match::None,
                    other => return Err(invalid(format!("No IMPORTMATCH {other}"))),
                };
                let language = c
                    .get("LANGUAGE")
                    .filter(|l| !l.trim().is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| self.plc_export_language());
                let project = c
                    .get("CONFIGURATIONPROJECT")
                    .unwrap_or_default()
                    .to_string();
                let r = self
                    .import_plc(
                        std::path::Path::new(file),
                        &project,
                        &language,
                        false,
                        matching,
                    )
                    .map_err(failed)?;
                self.status = format!(
                    "{} {}, {} {}",
                    r.created,
                    self.i18n.tr("created"),
                    r.updated,
                    self.i18n.tr("updated")
                );
                for m in &r.messages {
                    self.status.push('\n');
                    self.status.push_str(m);
                }
                Ok(())
            }
            "EXPORTADDRESSOVERVIEW" => {
                let file = c
                    .get("DESTINATIONFILE")
                    .filter(|f| !f.trim().is_empty())
                    .ok_or_else(|| invalid("DESTINATIONFILE is needed"))?;
                if std::path::Path::new(file).is_file() && !flag(c, "OVERWRITE", false)? {
                    return Err(failed(format!("{file} exists; OVERWRITE:1 replaces it")));
                }
                let cpu = self.plc_cpu_of(c)?;
                self.export_address_space(&cpu, file)
                    .map(drop)
                    .map_err(failed)
            }
            other => Err(invalid(format!("plcservice has no TYPE {other}"))),
        }
    }

    /// DeviceSelection (AUTO-053, API-035): with MODE updateDevice the devices take their
    /// first part's data again, part numbers and part reference data kept (PDAT-028 update
    /// device data); with selectDevice (the default) part reference data are cleared and a
    /// device gets the one part that suits it.
    fn device_selection_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        self.require_project()?;
        match c
            .get("MODE")
            .filter(|m| !m.is_empty())
            .unwrap_or("selectDevice")
        {
            m if m.eq_ignore_ascii_case("updateDevice") => {
                // Every entry of the bill of materials: the whole project's devices.
                let keys: Vec<seized_core::object::ObjectId> = self
                    .bom_entries()
                    .iter()
                    .filter_map(crate::bom_nav::key)
                    .collect();
                let n = self.bom_update_device_data(&keys).map_err(failed)?;
                self.status = format!("{n} {}", self.i18n.tr("device(s) updated"));
                Ok(())
            }
            m if m.eq_ignore_ascii_case("selectDevice") => {
                let (cleared, assigned) = self
                    .reselect_devices(c.get("KeepSwappedConnPointInformation") == Some("1"))
                    .map_err(failed)?;
                self.status = format!(
                    "{cleared} {}, {assigned} {}",
                    self.i18n.tr("device(s) cleared"),
                    self.i18n.tr("assigned")
                );
                Ok(())
            }
            other => Err(invalid(format!(
                "MODE is selectDevice or updateDevice, not {other}"
            ))),
        }
    }

    /// ExportUserProperties, ImportUserProperties (AUTO-054, API-031): the project's
    /// user-defined properties written to or read from XML (EDT-057); same-named ones are
    /// kept, or with Overwrite take the file's definition.
    fn user_properties_action(&mut self, id: &str, c: &ActionContext) -> Result<(), ActionError> {
        use crate::property_panel::GridDoc;
        self.resolve_project(c.get("Project"), OpenMode::Default)
            .map_err(failed)?;
        let file = c
            .get("XMLFile")
            .filter(|f| !f.is_empty())
            .map(std::path::PathBuf::from)
            .ok_or_else(|| invalid("XMLFile is needed"))?;
        if id == "ExportUserProperties" {
            return self
                .export_user_properties(GridDoc::Project, &file)
                .map_err(failed);
        }
        let (_, skipped) = self
            .import_user_properties(GridDoc::Project, &file, flag(c, "Overwrite", false)?)
            .map_err(failed)?;
        if !skipped.is_empty() {
            self.status = format!("Kept: {}", skipped.join(", "));
        }
        Ok(())
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const INSERT_DEVICE: &[Param] = &[
        Param::optional(
            "PartNr",
            "The part number; needed without PropertyIndex",
            "",
        ),
        Param::optional("PartVariant", "The part variant", ""),
        Param::optional(
            "ProjectId",
            "The project to insert into, as edit finds it; empty: the current one",
            "",
        ),
        Param::optional(
            "PropertyIndex",
            "1 to 50: the project part at this place of the bill of materials; 0: none, PartNr counts",
            "0",
        ),
    ];
    r.register(
        ActionDef::new(
            "InsertDevice",
            "Insert device",
            "Start inserting a device by its part",
        )
        .params(INSERT_DEVICE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.insert_device_action(c),
    );
    const INSERT_SYMBOL: &[Param] = &[
        Param::required("SymbolLibName", "The symbol library"),
        Param::required("SymbolId", "The symbol's number"),
        Param::optional("VariantId", "The variant, 0 for A", "0"),
    ];
    r.register(
        ActionDef::new(
            "InsertSymbol",
            "Insert symbol",
            "Start placing a symbol; one not found opens the symbol selection",
        )
        .params(INSERT_SYMBOL)
        .channels(seized_core::action::Channels {
            command_line: false,
            script: false,
            ribbon: true,
        }),
        |s: &mut AppState, c| s.insert_symbol_action(c),
    );
    r.enabled_when("InsertSymbol", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    const USER_PROPERTIES: &[Param] = &[
        Param::required("XMLFile", "The XML file"),
        Param::optional("Project", "The project, as edit finds it", ""),
        Param::optional(
            "Overwrite",
            "1: same-named properties take the file's definition (import)",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    for (id, label, description) in [
        (
            "ExportUserProperties",
            "Export user-defined properties",
            "Write the project's user-defined properties to XML",
        ),
        (
            "ImportUserProperties",
            "Import user-defined properties",
            "Add the user-defined properties of an XML file; same-named ones are kept unless Overwrite",
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description)
                .params(USER_PROPERTIES)
                .channels(crate::actions::NOT_ON_RIBBON),
            move |s: &mut AppState, c| s.user_properties_action(id, c),
        );
    }
    const PLC_SERVICE: &[Param] = &[
        Param::required(
            "TYPE",
            "GENERATEPLCSCHEMATIC, EXPORTASSIGNMENTLIST, EXPORTADDRESSOVERVIEW, BUSDATAEXPORT or BUSDATAIMPORT",
        ),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional("CONFIGFILE", "A saved generation configuration", ""),
        Param::optional("SINGLELINEPAGES", "1: single-line pages", "0").one_of(&["0", "1"]),
        Param::optional("MULTILINEPAGES", "1: multi-line pages", "0").one_of(&["0", "1"]),
        Param::optional("OVERVIEWS", "1: I/O overviews", "0").one_of(&["0", "1"]),
        Param::optional("RACKOVERVIEWS", "1: rack overviews", "0").one_of(&["0", "1"]),
        Param::optional(
            "PLCSTATION",
            "EXPORTASSIGNMENTLIST, EXPORTADDRESSOVERVIEW: the CPU's station ID",
            "",
        ),
        Param::optional(
            "PLCCPU",
            "EXPORTASSIGNMENTLIST, EXPORTADDRESSOVERVIEW: the CPU, by its full name or its own; addresses without a CPU when empty",
            "",
        ),
        Param::optional(
            "CONVERTERID",
            "BUSDATAEXPORT: aml (default), twincat3, nexeed, logicad3, iqworks, plcnext, studio5000, tia, tiaselection or step7classic; all write AutomationML",
            "",
        ),
        Param::optional("CONFIGURATIONPROJECT", "The configuration project", ""),
        Param::optional(
            "DESTINATIONFILE",
            "BUSDATAEXPORT: the file, or the directory for step7classic; EXPORTADDRESSOVERVIEW: the file, .csv or text",
            "",
        ),
        Param::optional("OVERWRITE", "1 replaces an existing file", "0").one_of(&["0", "1"]),
        Param::optional(
            "FORMAT",
            "The AutomationML version, 1.0 to 1.4; the program's latest when empty",
            "",
        ),
        Param::optional("EXPORTPORTSPECIFICINTERCONNECTION", "0 or 1", "1").one_of(&["0", "1"]),
        Param::optional("EXPORTACCESSORIES", "0 or 1", "1").one_of(&["0", "1"]),
        Param::optional("EXPORTDRIVES", "0 or 1", "0").one_of(&["0", "1"]),
        Param::optional("EXPORTDEVICESPECIFICCONFIGURATIONVALUES", "0 or 1", "0")
            .one_of(&["0", "1"]),
        Param::optional(
            "LANGUAGE",
            "The main language; the project's first when empty",
            "",
        ),
        Param::optional("SOURCEFILE", "BUSDATAIMPORT: the file", ""),
        Param::optional(
            "IMPORTMATCH",
            "0 by ids (default), 1 by device tags, 2 none (all new)",
            "0",
        )
        .one_of(&["0", "1", "2"]),
        Param::optional("ASSIGNMENTLISTFILE", "The assignment list's file", ""),
    ];
    r.register(
        ActionDef::new(
            "plcservice",
            "PLC service",
            "Exchange PLC data, generate the PLC schematic or export an assignment list",
        )
        .params(PLC_SERVICE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.plc_service_action(c),
    );
    const DEVICE_SELECTION: &[Param] = &[
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional(
            "MODE",
            "selectDevice: part data cleared and reassigned; updateDevice: device data refreshed, parts kept",
            "selectDevice",
        )
        .one_of(&["selectDevice", "updateDevice"]),
        Param::optional(
            "KeepSwappedConnPointInformation",
            "selectDevice: 1 leaves connection point designations that are the part's in another order",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "DeviceSelection",
            "Device selection",
            "Assign parts to the project's devices anew, or update their device data",
        )
        .params(DEVICE_SELECTION)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.device_selection_action(c),
    );
    const GENERATE_MACROS: &[Param] = &[
        Param::optional("PROJECTNAME", "The macro project, as edit finds it", ""),
        Param::optional(
            "PAGENAME1",
            "Only the macros of these pages; PAGENAME2, …",
            "",
        ),
        Param::optional("OVERWRITE", "1 overwrites existing variants", "0").one_of(&["0", "1"]),
        Param::optional(
            "WINDOWMACRODIR",
            "The folder of window and symbol macros; the macros folder without",
            "",
        ),
        Param::optional(
            "PAGEMACRODIR",
            "The folder of page macros; the macros folder without",
            "",
        ),
        Param::optional(
            "FILTERSCHEME",
            "Only the macro boxes this macro filter lets through",
            "",
        ),
    ];
    const PREPARE_MACROS: &[Param] = &[
        Param::optional("PROJECTNAME", "The macro project, as edit finds it", ""),
        Param::optional(
            "PAGENAME1",
            "Only the boxes of these pages; PAGENAME2, …",
            "",
        ),
        Param::optional("GroupMacroBoxes", "1 groups each box with its content", "1")
            .one_of(&["0", "1"]),
        Param::optional(
            "GroupPageMacros",
            "1 groups the content of each page macro's pages",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional("SetHandleActive", "1 activates the boxes' handles", "0")
            .one_of(&["0", "1"]),
    ];
    const UPDATE_MACROS: &[Param] = &[
        Param::optional(
            "ProjectName",
            "The project, as edit finds it, whose placed macros are all updated; without, those selected in the editor, or all of the open project when none is",
            "",
        ),
        Param::optional(
            "AutoAssignLastUsedRecord",
            "1 gives placeholders the value set last selected on them again, 0 does not; as the project's update settings say without",
            "",
        )
        .one_of(&["", "0", "1"]),
    ];
    for (id, label, description, params) in [
        (
            "generatemacros",
            "Generate macros",
            "Write the macro files of a macro project's prepared boxes and page macros",
            GENERATE_MACROS,
        ),
        (
            "preparemacros",
            "Prepare macros",
            "Prepare a macro project's boxes for automatic generation",
            PREPARE_MACROS,
        ),
        (
            "UpdateMacros",
            "Update macros",
            "Update placed macros from their files; result is how many",
            UPDATE_MACROS,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description)
                .params(params)
                .channels(crate::actions::NOT_ON_RIBBON),
            move |s: &mut AppState, c| s.macro_action(id, c),
        );
    }
    const TIDY: &[Param] = &[
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional("Quiet", "Accepted: no message is shown anyway", "0").one_of(&["0", "1"]),
    ];
    for (id, label, description) in [
        (
            "CorrectConnections",
            "Correct connections",
            "Replace connection definition points that give a whole net one line format by one potential definition point, and delete the empty ones; result is how many it placed",
        ),
        (
            "RemoveSuperfluousNetPoints",
            "Remove superfluous net definition points",
            "Delete the net definition points without a name or daisy chains, their data going to connection definition points; result is how many went",
        ),
        (
            "UniteNetPoints",
            "Unite net definition points",
            "Leave each net one net definition point holding all of its net-based connections; result is how many went",
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description)
                .params(TIDY)
                .channels(crate::actions::NOT_ON_RIBBON),
            move |s: &mut AppState, c| s.tidy_points_action(id, c),
        );
    }
    const REMOVE_REPRESENTATION: &[Param] = &[
        Param::required(
            "RepresentationType",
            "The type by name: Multi-line, Single-line, Overview, Panel layout, …",
        ),
        Param::required(
            "Source",
            "The macro files, * and ? allowed; without a folder those of the macros folder",
        ),
        Param::required("Destination", "The folder the copies go to"),
    ];
    r.register(
        ActionDef::new(
            "RemoveRepresentationType",
            "Remove representation type",
            "Copy macro files without their variants of a representation type; result is how many were written",
        )
        .params(REMOVE_REPRESENTATION)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.remove_representation_action(c),
    );
    const WORKSPACE: &[Param] = &[
        Param::optional(
            "Workspacename",
            "The workspace; CleanWorkspace: the last used without",
            "",
        ),
        Param::optional("Silent", "Accepted: no dialog is shown anyway", "0"),
    ];
    for (id, label, description) in [
        ("OpenWorkspace", "Open workspace", "Apply a saved workspace"),
        (
            "SaveWorkspace",
            "Save workspace",
            "Save the window layout as a workspace",
        ),
        (
            "CleanWorkspace",
            "Delete workspace",
            "Delete a saved workspace",
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description)
                .params(WORKSPACE)
                .channels(crate::actions::NOT_ON_RIBBON),
            move |s: &mut AppState, c| s.workspace_action(id, c),
        );
    }
    const RIBBON: &[Param] = &[Param::optional(
        "FileName",
        "The ribbon file; export: ribbon.toml in the projects folder without",
        "",
    )];
    for (id, label, description) in [
        (
            "ExportRibbon",
            "Export ribbon",
            "Write the ribbon customization to a file",
        ),
        (
            "ImportRibbon",
            "Import ribbon",
            "Read a ribbon customization from a file and apply it",
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description)
                .params(RIBBON)
                .channels(crate::actions::NOT_ON_RIBBON),
            move |s: &mut AppState, c| s.ribbon_action(id, c),
        );
    }
    r.register(
        ActionDef::new(
            "ClosePages",
            "Close pages",
            "Close the selected pages in the editor",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            let selected = s.selection();
            crate::dock::prune_pages(&mut s.dock, |id| !selected.contains(&id));
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "RedrawEditor",
            "Redraw editor",
            "Rebuild the graphical editor's image from the project data",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.reset_page_index();
            Ok(())
        },
    );
    const RENUMBER: &[Param] = &[
        Param::required("TYPE", "DEVICES, PAGES, TERMINALS, CABLES or CONNECTIONS"),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional("USESELECTION", "1 numbers the selection only", "0").one_of(&["0", "1"]),
        Param::optional(
            "CONFIGSCHEME",
            "DEVICES, TERMINALS, CABLES, CONNECTIONS: the numbering scheme",
            "",
        ),
        Param::optional(
            "STARTVALUE",
            "DEVICES, PAGES, TERMINALS, CABLES: the first number",
            "1",
        ),
        Param::optional("STEPVALUE", "DEVICES, PAGES, TERMINALS, CABLES: the step", "1"),
        Param::optional("PAGENAME", "PAGES: a page; PAGENAME1, … for several", ""),
        Param::optional(
            "KEEPINTERVAL",
            "PAGES: 1 keeps the spacing between the pages",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional("KEEPTEXT", "PAGES: 1 keeps the letters of page names", "0")
            .one_of(&["0", "1"]),
        Param::optional(
            "STRUCTUREORIENTED",
            "PAGES: 1 counts per structure identifier",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "SUBPAGES",
            "PAGES: 0 keeps subpages, 1 names them anew under each main page, 2 makes them main pages",
            "0",
        )
        .one_of(&["0", "1", "2"]),
        Param::optional(
            "IDENTIFIER",
            "DEVICES: every device of this identifier (X*)",
            "",
        ),
        Param::optional(
            "POSTNUMERATE",
            "1 numbers only what is flagged ?: DEVICES (default 0), TERMINALS (default 1)",
            "",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "ALSONUMERATEDBYPLC",
            "DEVICES, TERMINALS: 1 also those numbered by PLC",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional("KEEPEXISTING", "CABLES: 1 numbers only new cables (?)", "0")
            .one_of(&["0", "1"]),
        Param::optional("KEEPIDENTIFIER", "CABLES: 1 keeps the identifiers", "0")
            .one_of(&["0", "1"]),
        Param::optional("FILTERSCHEME", "DEVICES: the function filter; the one in use when left out", ""),
        Param::optional("NUMERATECABLES", "DEVICES: 1 also renames the cables named after their source and target", "0").one_of(&["0", "1"]),
        Param::optional("PERMITSORTCHANGE", "TERMINALS: 1 lets the sorting change", "0").one_of(&["0", "1"]),
        Param::optional("FILLGAPS", "TERMINALS: 1 uses the free numbers first", "0").one_of(&["0", "1"]),
        Param::optional("PREFIX", "TERMINALS: a text before the number; 0 for none", "0"),
        Param::optional("SUFFIX", "TERMINALS: a text after the number; 0 for none", "0"),
        Param::optional("SEQUENCE", "TERMINALS: 0 like the sorting, 1 page-based, 2 cable-based, 3 level-based", "0").one_of(&["0", "1", "2", "3"]),
        Param::optional("EXTENT", "TERMINALS with USESELECTION: 0 the selected ones, 1 all of their strips", "1").one_of(&["0", "1"]),
        Param::optional("POTENTIAL_N", "TERMINALS: N terminals 0 stay, 1 stay but count, 2 are numbered", "2").one_of(&["0", "1", "2"]),
        Param::optional("POTENTIAL_PE", "TERMINALS: PE terminals 0 stay, 1 stay but count, 2 are numbered", "0").one_of(&["0", "1", "2"]),
        Param::optional("POTENTIAL_SH", "TERMINALS: SH terminals 0 stay, 1 stay but count, 2 are numbered", "2").one_of(&["0", "1", "2"]),
        Param::optional("MULTIPLETERMINALS", "TERMINALS: equal designations 0 stay, 1 get one number, 2 are numbered singly", "2").one_of(&["0", "1", "2"]),
        Param::optional("KEEPALPHA", "TERMINALS: designations with letters 0 stay, 1 keep the letters, 2 are overwritten", "2").one_of(&["0", "1", "2"]),
        Param::optional("GROUP_1", "CONNECTIONS: the format group, from 1, STARTVALUE_1 and STEPVALUE_1 are for; GROUP_2, …", "1"),
        Param::optional("STARTVALUE_1", "CONNECTIONS: the group's first number; STARTVALUE_2, …", "1"),
        Param::optional("STEPVALUE_1", "CONNECTIONS: the group's step; STEPVALUE_2, …", "1"),
        Param::optional("OVERWRITE", "CONNECTIONS: 0 overwrites all designations, 1 all but manual ones, 2 none", "0").one_of(&["0", "1", "2"]),
        Param::optional("AVOIDIDENTICALDESIGNATIONS", "CONNECTIONS: no designation twice in 0 the project, 1 the selection, 2 anywhere allowed, 3 a counter's reset range", "0").one_of(&["0", "1", "2", "3"]),
        Param::optional("VISIBILITY", "CONNECTIONS: 0 all visible, 1 unchanged, 2 once per page and range", "1").one_of(&["0", "1", "2"]),
        Param::optional("MARKASMANUAL", "CONNECTIONS: 1 marks the designations as set by hand", "0").one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "Renumber",
            "Renumber",
            "Number devices, pages, terminals, cables or connections",
        )
        .params(RENUMBER)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.renumber_action(c),
    );
    const SEARCH: &[Param] = &[
        Param::required(
            "TYPE",
            "DEVICETAG, ALLPROPERTIES, TEXTS, PAGEDATA or PROJECTDATA",
        ),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::required("SEARCHITEM", "What to find"),
        Param::optional("CASESENSITIVE", "1 matches the case", "0").one_of(&["0", "1"]),
        Param::optional("WHOLETEXT", "1 matches whole texts only", "0").one_of(&["0", "1"]),
        Param::optional("LOGICPAGES", "1 searches logic pages", "1").one_of(&["0", "1"]),
        Param::optional("GRAPHICPAGES", "1 searches graphic pages", "1").one_of(&["0", "1"]),
        Param::optional("EVALUATIONPAGES", "1 searches report pages", "1").one_of(&["0", "1"]),
        Param::optional("NOTPLACEDFUNCTIONS", "1 searches unplaced functions", "1")
            .one_of(&["0", "1"]),
        Param::optional(
            "FILTERSCHEME",
            "Only functions this function filter lets through",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "search",
            "Search",
            "Search the project; the hits go into the search results, their number into result",
        )
        .params(SEARCH),
        |s: &mut AppState, c| s.search_action(c),
    );
    const CHECK: &[Param] = &[
        Param::required(
            "TYPE",
            "PROJECT, PAGES, INSTALLATIONSPACE, ONLYCOMPLETED or PARTS",
        ),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional(
            "VERIFICATIONSCHEME",
            "The check scheme; the one in use without",
            "",
        ),
        Param::optional("PAGENAME", "PAGES: a page; PAGENAME1, … for several", ""),
        Param::optional(
            "USEPAGEFILTER",
            "PAGES: the pages the page filter lets through",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "INSTALLATIONSPACENAME",
            "INSTALLATIONSPACE: a layout space; INSTALLATIONSPACENAME1, … for several; every one without",
            "",
        ),
        Param::optional(
            "STRUCTURE",
            "INSTALLATIONSPACE: a structure identifier of the layout space of the same number",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "check",
            "Check",
            "Check the project, pages, layout spaces or parts through a check scheme",
        )
        .params(CHECK)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.check_action(c),
    );
    const TRANSLATE: &[Param] = &[
        Param::required(
            "TYPE",
            "TRANSLATEPROJECT, TRANSLATEPAGES, REMOVELANGUAGE, EXPORTMISSINGTRANSLATIONS, IMPORTTOTRANSDB or EXPORTFROMTRANSDB",
        ),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional(
            "LANGUAGE",
            "The languages, comma-separated; the source language is never removed",
            "",
        ),
        Param::optional("IMPORTFILE", "IMPORTTOTRANSDB: the dictionary file", ""),
        Param::optional(
            "EXPORTFILE",
            "EXPORTMISSINGTRANSLATIONS, EXPORTFROMTRANSDB: the file",
            "",
        ),
        Param::optional(
            "PAGENAME",
            "TRANSLATEPAGES: a page; PAGENAME1, … for several",
            "",
        ),
        Param::optional(
            "USEPAGEFILTER",
            "TRANSLATEPAGES: the pages the page filter lets through",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "translate",
            "Translate",
            "Translate the project or pages, remove languages, exchange the dictionary",
        )
        .params(TRANSLATE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.translate_action(c),
    );
    const LANGUAGE: &[Param] = &[
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional("DISPLAY", "The display languages, separated by ;", ""),
        Param::optional(
            "VARIABLE",
            "The language of monolingual texts: a code, or nn_nn for display language nn",
            "",
        ),
        Param::optional("SOURCE", "The source language", ""),
    ];
    r.register(
        ActionDef::new(
            "SetProjectLanguage",
            "Set project language",
            "Set the project's display, monolingual and source languages",
        )
        .params(LANGUAGE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.set_project_language(c),
    );
    const GENERATE: &[Param] = &[
        Param::required("TYPE", "CONNECTIONS or CABLES").one_of(&["CONNECTIONS", "CABLES"]),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional(
            "REBUILDALLCONNECTIONS",
            "CONNECTIONS: 1 regenerates every connection, else they are updated",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "CREATIONSCHEME",
            "CABLES: the generation scheme; the last used without",
            "",
        ),
        Param::optional(
            "NUMBERINGSCHEME",
            "CABLES: the numbering scheme; the last used without",
            "",
        ),
        Param::optional(
            "AUTOSELECTSCHEME",
            "CABLES: select cable parts through this scheme",
            "",
        ),
        Param::optional(
            "REGENERATECONNS",
            "CABLES: 1 regenerates the connections first",
            "1",
        )
        .one_of(&["0", "1"]),
        Param::optional("KEEPOLDNAMES", "CABLES: 1 keeps the cables' names", "1")
            .one_of(&["0", "1"]),
        Param::optional("STARTVALUE", "CABLES: the first counter", "1"),
        Param::optional("STEPVALUE", "CABLES: the counter's step", "1"),
        Param::optional(
            "ONLYAUTOCABLES",
            "CABLES: part selection only for generated cables",
            "1",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new("generate", "Generate", "Generate connections or cables")
            .params(GENERATE)
            .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.generate_action(c),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;
    use seized_core::translation as tr;
    use seized_core::value::Lang;

    #[test]
    fn a_layout_space_check_reports_only_that_space() {
        // AUTO-021, API-037: INSTALLATIONSPACE checks the layout spaces named and leaves the
        // others' messages; ONLYCOMPLETED clears the completed messages that are fixed.
        use seized_core::check;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.settings
            .set(
                seized_core::collision3d::CHECK_SETTING,
                seized_core::value::Value::Bool(false),
            )
            .unwrap();
        let mut spaces = Vec::new();
        for _ in 0..2 {
            let space = s.new_layout_space().unwrap();
            let panels = [(); 2].map(|()| s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap());
            spaces.push((space, panels));
        }
        let name = |s: &AppState, k: usize| {
            s.session()
                .unwrap()
                .doc
                .get(spaces[k].0)
                .unwrap()
                .text(seized_core::layout_space::NAME_KEY)
                .to_string()
        };
        let collisions = |s: &AppState| -> Vec<seized_core::object::ObjectId> {
            check::messages(&s.session().unwrap().doc)
                .into_iter()
                .filter(|m| m.number == check::numbers::PLACEMENT_COLLISION)
                .filter_map(|m| m.object)
                .collect()
        };
        for k in 0..2 {
            let mut c = ActionContext::from([
                ("TYPE", "INSTALLATIONSPACE"),
                ("INSTALLATIONSPACENAME", name(&s, k).as_str()),
            ]);
            s.run_action(Some(Channel::CommandLine), "check", &mut c)
                .unwrap();
            let found = collisions(&s);
            for (j, (_, panels)) in spaces.iter().enumerate() {
                assert_eq!(
                    found.iter().any(|id| panels.contains(id)),
                    j <= k,
                    "space {j} after checking space {k}"
                );
            }
        }
        let mut c = ActionContext::from([
            ("TYPE", "INSTALLATIONSPACE"),
            ("INSTALLATIONSPACENAME", "none"),
        ]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "check", &mut c)
                .is_err()
        );
        // Both spaces' messages completed, one collision fixed: only its message goes.
        let ids: Vec<_> = check::messages(&s.session().unwrap().doc)
            .iter()
            .map(|m| m.id)
            .collect();
        s.set_messages_completed(&ids, true).unwrap();
        s.delete_items_3d(&[spaces[0].1[1]]).unwrap();
        let mut c = ActionContext::from([("TYPE", "ONLYCOMPLETED")]);
        s.run_action(Some(Channel::CommandLine), "check", &mut c)
            .unwrap();
        let left = collisions(&s);
        assert!(!left.is_empty());
        assert!(left.iter().all(|id| spaces[1].1.contains(id)), "{left:?}");
    }

    #[test]
    fn a_case_sensitive_text_search_leaves_other_cases_out() {
        // AUTO-041 acceptance: a TEXTS search with CASESENSITIVE:1 does not match text in
        // another case.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page(
            "1",
            seized_core::PageType::SchematicMultiLine,
            "Motor control",
            "",
            "",
        )
        .unwrap();
        let mut count = |item: &str, case: &str| -> usize {
            s.results.hits.clear();
            let mut c = ActionContext::from([
                ("TYPE", "PAGEDATA"),
                ("SEARCHITEM", item),
                ("CASESENSITIVE", case),
            ]);
            s.run_action(Some(Channel::CommandLine), "search", &mut c)
                .unwrap();
            c.get(seized_core::action::RESULT).unwrap().parse().unwrap()
        };
        assert_eq!(count("motor", "0"), 1);
        assert_eq!(count("motor", "1"), 0);
        assert_eq!(count("Motor", "1"), 1);
    }

    #[test]
    fn renumbering_pages_keeps_their_spacing_from_the_start_value() {
        // AUTO-039 acceptance: start 3, step 10 and keep-interval shift the pages, keeping
        // their spacing; without keep-interval they are 3, 13, 23.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        for n in ["1", "2", "5"] {
            s.create_page(n, seized_core::PageType::SchematicMultiLine, "", "", "")
                .unwrap();
        }
        let names = |s: &AppState| -> Vec<String> {
            let doc = &s.session().unwrap().doc;
            seized_core::page::pages(doc, &s.page_structure)
                .iter()
                .map(|p| p.name().to_string())
                .collect()
        };
        let mut c = ActionContext::from([
            ("TYPE", "PAGES"),
            ("STARTVALUE", "3"),
            ("STEPVALUE", "10"),
            ("KEEPINTERVAL", "1"),
        ]);
        s.run_action(Some(Channel::CommandLine), "Renumber", &mut c)
            .unwrap();
        assert_eq!(names(&s), ["3", "4", "7"]);
        c.set("KEEPINTERVAL", "0");
        s.run_action(Some(Channel::CommandLine), "Renumber", &mut c)
            .unwrap();
        assert_eq!(names(&s), ["3", "13", "23"]);
        let mut c = ActionContext::from([("TYPE", "PAGES"), ("SUBPAGES", "3")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "Renumber", &mut c)
                .is_err()
        );
    }

    #[test]
    fn terminals_take_the_options_of_the_call() {
        // AUTO-039: prefix, start and step; POSTNUMERATE is 1 for terminals, so named ones
        // stay unless it is 0.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let ids: Vec<_> = (0..3)
            .map(|k| {
                s.place_symbol(
                    page,
                    seized_geom::Point::new(40.0 + 20.0 * f64::from(k), 200.0),
                    seized_core::symbol_starter::NAME,
                    23,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap()
            })
            .collect();
        let run = |s: &mut AppState, pairs: &[(&str, &str)]| -> Result<Vec<String>, ActionError> {
            let mut c: ActionContext = [("TYPE", "TERMINALS")]
                .iter()
                .chain(pairs)
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            s.run_action(Some(Channel::CommandLine), "Renumber", &mut c)?;
            let doc = &s.session().unwrap().doc;
            Ok(ids
                .iter()
                .map(|x| seized_core::terminal::designation(doc.get(*x).unwrap()).to_string())
                .collect())
        };
        let all = [
            ("POSTNUMERATE", "0"),
            ("STARTVALUE", "10"),
            ("STEPVALUE", "5"),
            ("PREFIX", "X"),
            ("SUFFIX", "0"),
        ];
        assert_eq!(run(&mut s, &all).unwrap(), ["X10", "X15", "X20"]);
        assert_eq!(
            run(&mut s, &[("STARTVALUE", "1")]).unwrap(),
            ["X10", "X15", "X20"],
            "only those flagged ?"
        );
        // Designations with letters stay with KEEPALPHA 0.
        assert_eq!(
            run(&mut s, &[("POSTNUMERATE", "0"), ("KEEPALPHA", "0")]).unwrap(),
            ["X10", "X15", "X20"]
        );
        assert!(run(&mut s, &[("SEQUENCE", "7")]).is_err());
    }

    #[test]
    fn connections_take_a_start_and_step_per_format_group() {
        // AUTO-039: STARTVALUE_n and STEPVALUE_n; without USESELECTION the whole project is
        // numbered whatever page is selected; a group the scheme lacks is refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut pages = Vec::new();
        for n in ["1", "2"] {
            let page = s
                .create_page(n, seized_core::PageType::SchematicMultiLine, "", "", "")
                .unwrap();
            for y in [200.0, 160.0] {
                s.place_symbol(
                    page,
                    seized_geom::Point::new(40.0, y),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            }
            pages.push(page);
        }
        crate::navigator::select_pages(&mut s, &pages[..1]);
        let mut c = ActionContext::from([
            ("TYPE", "CONNECTIONS"),
            ("STARTVALUE_1", "100"),
            ("STEPVALUE_1", "10"),
        ]);
        s.run_action(Some(Channel::CommandLine), "Renumber", &mut c)
            .unwrap();
        let mut names: Vec<String> =
            seized_core::connection::connections(&s.session().unwrap().doc)
                .map(|c| {
                    c.0.text(seized_core::connection_data::DESIGNATION_KEY)
                        .to_string()
                })
                .collect();
        names.sort();
        assert_eq!(names, ["100", "110"]);
        c.set("GROUP_1", "9");
        assert!(
            s.run_action(Some(Channel::CommandLine), "Renumber", &mut c)
                .is_err()
        );
    }

    #[test]
    fn a_function_filter_limits_renumbering_and_search_for_the_call_only() {
        // AUTO-039, AUTO-041: FILTERSCHEME.
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        for (x, symbol) in [(40.0, 1), (80.0, 23)] {
            s.place_symbol(
                page,
                seized_geom::Point::new(x, 200.0),
                "IEC_Symbol",
                symbol,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        }
        let none = Filter {
            rows: vec![Row::Criterion(Criterion::new(
                "function_text",
                Operator::Equal,
                "nobody",
            ))],
        };
        s.function_filter
            .schemes
            .create(
                "Nobody",
                "",
                seized_core::scheme::SchemeOrigin::User,
                none.to_values(),
            )
            .unwrap();
        let find = |s: &mut AppState, filter: &str| {
            let mut c = ActionContext::from([
                ("TYPE", "DEVICETAG"),
                ("SEARCHITEM", "1"),
                ("FILTERSCHEME", filter),
            ]);
            s.results.hits.clear();
            s.run_action(Some(Channel::CommandLine), "search", &mut c)
                .map(|()| c.get(seized_core::action::RESULT).unwrap().to_string())
        };
        assert_ne!(find(&mut s, "").unwrap(), "0");
        assert_eq!(find(&mut s, "Nobody").unwrap(), "0");
        assert!(find(&mut s, "Unknown").is_err());
        assert!(
            s.function_filter.active.is_none(),
            "the user's filter stays"
        );
        let tags = |s: &AppState| -> Vec<String> {
            let doc = &s.session().unwrap().doc;
            doc.of_class(seized_core::function::CLASS)
                .map(|f| seized_core::function::Function(f).device_tag(&s.completion().syntax))
                .collect()
        };
        let before = tags(&s);
        let mut c = ActionContext::from([
            ("TYPE", "DEVICES"),
            ("STARTVALUE", "70"),
            ("FILTERSCHEME", "Nobody"),
        ]);
        s.run_action(Some(Channel::CommandLine), "Renumber", &mut c)
            .unwrap();
        assert_eq!(tags(&s), before);
        c.set("FILTERSCHEME", "");
        s.run_action(Some(Channel::CommandLine), "Renumber", &mut c)
            .unwrap();
        assert_ne!(tags(&s), before);
    }

    #[test]
    fn macros_lose_a_representation_type_in_their_copies() {
        // AUTO-044 acceptance: Source *.sschwm writes the changed copies to Destination; a
        // macro with only that type is left out; the sources stay.
        use seized_core::function::Representation;
        use seized_core::macros::{Kind, Variant};
        use seized_store::macro_file as mf;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let source = tmp.path().join("macros");
        let dts = seized_core::adoption::Snapshot::default();
        for (name, types) in [
            (
                "Both",
                vec![Representation::MultiLine, Representation::SingleLine],
            ),
            ("Single", vec![Representation::SingleLine]),
        ] {
            let path = mf::path_of(&source, name, Kind::Window);
            for (letter, r) in ['A', 'B'].into_iter().zip(types) {
                let mut v = Variant::new(letter);
                v.representation = Some(r.code());
                mf::save(
                    &path,
                    mf::NewVariant {
                        name,
                        kind: Kind::Window,
                        variant: &v,
                        elements: Vec::new(),
                        dts: &dts,
                        page: None,
                        preview: None,
                    },
                    false,
                )
                .unwrap();
            }
        }
        let out = tmp.path().join("out");
        let mut c = ActionContext::from([
            ("RepresentationType", "Single-line"),
            ("Source", source.join("*.sschwm").to_str().unwrap()),
            ("Destination", out.to_str().unwrap()),
        ]);
        s.run_action(
            Some(Channel::CommandLine),
            "RemoveRepresentationType",
            &mut c,
        )
        .unwrap();
        assert_eq!(c.get(seized_core::action::RESULT), Some("1"));
        let both = mf::path_of(&out, "Both", Kind::Window);
        let left: Vec<char> = mf::variants(&both)
            .unwrap()
            .iter()
            .map(|v| v.letter)
            .collect();
        assert_eq!(left, ['A']);
        assert!(!mf::path_of(&out, "Single", Kind::Window).exists());
        assert_eq!(
            mf::variants(&mf::path_of(&source, "Both", Kind::Window))
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn every_renumber_type_runs_through_its_command() {
        // AUTO-039: devices (an identifier's from a start), terminals, cables and
        // connections run as their numbering commands do.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                page,
                seized_geom::Point::new(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let dt = |s: &AppState| {
            seized_core::function::Function(s.session().unwrap().doc.get(k).unwrap())
                .device_tag(&s.completion().syntax)
        };
        let before = dt(&s);
        let mut c = ActionContext::from([("TYPE", "DEVICES"), ("STARTVALUE", "7")]);
        s.run_action(Some(Channel::CommandLine), "Renumber", &mut c)
            .unwrap();
        assert!(dt(&s).ends_with('7'), "{before} became {}", dt(&s));
        for ty in ["TERMINALS", "CABLES", "CONNECTIONS"] {
            let mut c = ActionContext::from([("TYPE", ty)]);
            s.run_action(Some(Channel::CommandLine), "Renumber", &mut c)
                .unwrap_or_else(|e| panic!("{ty}: {e}"));
        }
    }

    #[test]
    fn workspaces_ribbons_and_pages_by_action() {
        // AUTO-050 acceptance: SaveWorkspace then CleanWorkspace removes the workspace;
        // the ribbon customization goes out and comes back; ClosePages closes the selected
        // pages. AUTO-044: macros are generated only in macro projects.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let run = |s: &mut AppState, id: &str, pairs: &[(&str, &str)]| {
            let mut c: ActionContext = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            s.run_action(Some(Channel::CommandLine), id, &mut c)
        };
        run(&mut s, "SaveWorkspace", &[("Workspacename", "Night")]).unwrap();
        assert!(s.workspaces.get("Night").is_some());
        run(&mut s, "OpenWorkspace", &[("Workspacename", "Night")]).unwrap();
        let mut list = ActionContext::from([("Workspacename", "?")]);
        s.run_action(Some(Channel::CommandLine), "OpenWorkspace", &mut list)
            .unwrap();
        assert!(
            list.get(seized_core::action::RESULT)
                .unwrap()
                .contains("Night")
        );
        run(&mut s, "CleanWorkspace", &[("Workspacename", "Night")]).unwrap();
        assert!(s.workspaces.get("Night").is_none());
        let file = tmp.path().join("ribbon.toml");
        run(
            &mut s,
            "ExportRibbon",
            &[("FileName", file.to_str().unwrap())],
        )
        .unwrap();
        run(
            &mut s,
            "ImportRibbon",
            &[("FileName", file.to_str().unwrap())],
        )
        .unwrap();
        assert_eq!(
            s.settings.text("user.ribbon.customization"),
            std::fs::read_to_string(&file).unwrap()
        );
        s.open_page(page);
        assert!(s.open_pages().contains(&page));
        crate::navigator::select_pages(&mut s, &[page]);
        run(&mut s, "ClosePages", &[]).unwrap();
        assert!(!s.open_pages().contains(&page));
        run(&mut s, "RedrawEditor", &[]).unwrap();
        assert!(
            run(&mut s, "generatemacros", &[]).is_err(),
            "not a macro project"
        );
        run(&mut s, "UpdateMacros", &[]).unwrap();
    }

    #[test]
    fn an_unknown_symbol_opens_the_symbol_selection() {
        // AUTO-052 acceptance: InsertSymbol with an unknown symbol opens the symbol
        // selection; a known one starts placing it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let mut c = ActionContext::from([("SymbolLibName", "IEC_Symbol"), ("SymbolId", "999999")]);
        s.run_action(Some(Channel::Ribbon), "InsertSymbol", &mut c)
            .unwrap();
        assert!(matches!(
            s.dialog,
            Some(crate::state::Dialog::SymbolSelect(_))
        ));
        s.dialog = None;
        let mut c = ActionContext::from([("SymbolLibName", "IEC_Symbol"), ("SymbolId", "1")]);
        s.run_action(Some(Channel::Ribbon), "InsertSymbol", &mut c)
            .unwrap();
        assert!(matches!(
            s.tools.active,
            crate::tools::Tool::PlaceSymbol { .. }
        ));
        // Not offered to the command line.
        assert!(
            s.run_action(Some(Channel::CommandLine), "InsertSymbol", &mut c)
                .is_err()
        );
    }

    #[test]
    fn user_defined_properties_travel_between_projects() {
        // AUTO-054: exported from one project, imported into another.
        use seized_core::user_properties as up;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.save_user_property(
            crate::property_panel::GridDoc::Project,
            &up::UserProperty::new("Acme.Torque"),
            true,
        )
        .unwrap();
        let file = tmp.path().join("props.xml");
        let mut c = ActionContext::from([("XMLFile", file.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "ExportUserProperties", &mut c)
            .unwrap();
        let other = tmp.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        s.create_project(&other, "Q").unwrap();
        s.run_action(Some(Channel::CommandLine), "ImportUserProperties", &mut c)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(up::all(doc).iter().any(|p| p.name == "Acme.Torque"));
        // API-031 acceptance: with Overwrite, B takes A's changed definition; without, it
        // keeps its own.
        let description = |s: &AppState| {
            up::find(&s.session().unwrap().doc, "Acme.Torque")
                .unwrap()
                .description
                .get_exact(&Lang::new("en"))
                .unwrap_or("")
                .to_string()
        };
        let mut changed = up::UserProperty::new("Acme.Torque");
        changed.description = seized_core::value::MlText::single(Lang::new("en"), "Nm at 20 °C");
        std::fs::write(&file, seized_store::user_property_xml::to_xml(&[changed])).unwrap();
        s.run_action(Some(Channel::CommandLine), "ImportUserProperties", &mut c)
            .unwrap();
        assert_eq!(description(&s), "", "kept without Overwrite");
        let mut c = ActionContext::from([("XMLFile", file.to_str().unwrap()), ("Overwrite", "1")]);
        s.run_action(Some(Channel::CommandLine), "ImportUserProperties", &mut c)
            .unwrap();
        assert_eq!(description(&s), "Nm at 20 °C");
    }

    #[test]
    fn plcservice_generates_or_says_why_not() {
        // AUTO-034 (generation by action): a project without PLC devices, a bus exchange of
        // Phase 9 and an unknown type are refused, each with a message.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let run = |s: &mut AppState, ty: &str| {
            let mut c = ActionContext::from([("TYPE", ty), ("MULTILINEPAGES", "1")]);
            s.run_action(Some(Channel::CommandLine), "plcservice", &mut c)
        };
        let e = run(&mut s, "GENERATEPLCSCHEMATIC").unwrap_err();
        assert!(format!("{e:?}").contains("no PLC device"), "{e:?}");
        let e = run(&mut s, "BUSDATAEXPORT").unwrap_err();
        assert!(format!("{e:?}").contains("CONFIGURATIONPROJECT"), "{e:?}");
        assert!(run(&mut s, "NONSENSE").is_err());
        let mut c = ActionContext::from([("TYPE", "EXPORTASSIGNMENTLIST")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "plcservice", &mut c)
                .is_err(),
            "the file is needed"
        );
    }

    #[test]
    fn bus_data_export_and_reimport_by_ids_make_no_duplicates() {
        // AUTO-034 AC, API-055 AC: export with the generic converter, re-import with
        // IMPORTMATCH:0; functions update rather than duplicate.
        use seized_core::command::Change;
        use seized_core::object::Object;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let root = s.project.as_ref().unwrap().root;
        let mut o = Object::new(seized_core::function::CLASS);
        o.parent = Some(root);
        for (k, v) in [
            (
                seized_core::function::DEFINITION_KEY,
                seized_core::plc::BOX_DEFINITION,
            ),
            (seized_core::identifier::Block::Device.key(), "K1"),
            (seized_core::plc::CONFIGURATION_PROJECT_KEY, "CP"),
            (seized_core::plc::RACK_KEY, "R1"),
            (seized_core::plc_exchange::TYPE_DESIGNATION_KEY, "6ES7"),
        ] {
            o.props.insert_raw(k, 0, Value::Text(v.into()));
        }
        o.props
            .insert_raw(seized_core::function::MAIN_KEY, 0, Value::Bool(true));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("plc", vec![Change::Insert(o)])
            .unwrap();
        let file = tmp.path().join("bus.aml");
        let f = file.to_str().unwrap();
        let mut c = ActionContext::from([
            ("TYPE", "BUSDATAEXPORT"),
            ("CONVERTERID", "aml"),
            ("CONFIGURATIONPROJECT", "CP"),
            ("DESTINATIONFILE", f),
        ]);
        s.run_action(Some(Channel::CommandLine), "plcservice", &mut c)
            .unwrap();
        assert!(file.is_file());
        // Writing again needs OVERWRITE.
        let mut c2 = c.clone();
        assert!(
            s.run_action(Some(Channel::CommandLine), "plcservice", &mut c2)
                .is_err()
        );
        let count = |s: &crate::actions::tests::Checked| {
            s.session()
                .unwrap()
                .doc
                .of_class(seized_core::function::CLASS)
                .count()
        };
        let before = count(&s);
        let mut c = ActionContext::from([
            ("TYPE", "BUSDATAIMPORT"),
            ("SOURCEFILE", f),
            ("IMPORTMATCH", "0"),
        ]);
        s.run_action(Some(Channel::CommandLine), "plcservice", &mut c)
            .unwrap();
        assert_eq!(count(&s), before, "no duplicates");
        // IMPORTMATCH:2 creates everything anew.
        let mut c = ActionContext::from([
            ("TYPE", "BUSDATAIMPORT"),
            ("SOURCEFILE", f),
            ("IMPORTMATCH", "2"),
        ]);
        s.run_action(Some(Channel::CommandLine), "plcservice", &mut c)
            .unwrap();
        assert_eq!(count(&s), before * 2);
        let mut c = ActionContext::from([("TYPE", "BUSDATAEXPORT"), ("CONVERTERID", "unity")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "plcservice", &mut c)
                .is_err()
        );
    }

    #[test]
    fn the_address_overview_names_the_cpu_by_station_or_by_full_name() {
        // API-055, PLC-033 acceptance: a card of two input bytes from address 4 gives lines
        // for bytes 4 and 5 naming it; its CPU is named by station and name, or in full.
        use seized_core::command::Change;
        use seized_core::object::Object;
        use seized_core::plc;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let root = s.project.as_ref().unwrap().root;
        let changes = ["S1", "S2"]
            .into_iter()
            .map(|station| {
                let mut o = Object::new(seized_core::function::CLASS);
                o.parent = Some(root);
                for (k, v) in [
                    (seized_core::function::DEFINITION_KEY, plc::BOX_DEFINITION),
                    (seized_core::identifier::Block::Device.key(), station),
                    (plc::CONFIGURATION_PROJECT_KEY, "CP"),
                    (plc::STATION_KEY, station),
                    (plc::START_ADDRESS_KEY, "4"),
                    (plc::LENGTH_INPUTS_KEY, "16"),
                    (plc::CPU_NAME_KEY, "C1"),
                ] {
                    let slot = u16::from(k == plc::CPU_NAME_KEY);
                    o.props.insert_raw(k, slot, Value::Text(v.into()));
                }
                for k in [plc::CPU_KEY, seized_core::function::MAIN_KEY] {
                    o.props.insert_raw(k, 0, Value::Bool(true));
                }
                Change::Insert(o)
            })
            .collect();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("plc", changes)
            .unwrap();
        let file = tmp.path().join("space.csv");
        let mut run = |more: &[(&str, &str)]| {
            let mut c = ActionContext::from([
                ("TYPE", "EXPORTADDRESSOVERVIEW"),
                ("DESTINATIONFILE", file.to_str().unwrap()),
                ("OVERWRITE", "1"),
            ]);
            for (k, v) in more {
                c.set(k, *v);
            }
            s.run_action(Some(Channel::CommandLine), "plcservice", &mut c)
                .map(|()| std::fs::read_to_string(&file).unwrap())
        };
        let by_station = run(&[("PLCSTATION", "S2"), ("PLCCPU", "C1")]).unwrap();
        assert_eq!(by_station.lines().count(), 2, "{by_station}");
        assert!(by_station.starts_with("4;") && by_station.contains("S2"));
        assert!(!by_station.contains("S1"));
        assert_eq!(run(&[("PLCCPU", "CP.S2.C1")]).unwrap(), by_station);
        let several = format!("{:?}", run(&[("PLCCPU", "C1")]).unwrap_err());
        assert!(several.contains("CP.S1.C1, CP.S2.C1"), "{several}");
        assert!(run(&[("PLCCPU", "C9")]).is_err());
        assert!(run(&[("OVERWRITE", "0")]).is_err(), "the file exists");
    }

    #[test]
    fn device_selection_by_action_updates_or_reassigns() {
        // AUTO-053 acceptance: updateDevice keeps part numbers; selectDevice discards them
        // (no single part of the database is chosen for the coil afterwards).
        use seized_core::part_reference as pr;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        for number in ["0815", "0915"] {
            let (_, c) =
                seized_core::parts::new_part(&db.session.doc, db.root, number, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
        }
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                page,
                seized_geom::Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let k = s.device_main(k);
        s.bom_add_part(&[k], "0815", "").unwrap();
        let numbers = |s: &AppState| -> Vec<String> {
            pr::rows(&s.session().unwrap().doc, k)
                .into_iter()
                .map(|r| r.number)
                .collect()
        };
        assert_eq!(numbers(&s), ["0815"]);
        let mut c = ActionContext::from([("MODE", "updateDevice")]);
        s.run_action(Some(Channel::CommandLine), "DeviceSelection", &mut c)
            .unwrap();
        assert_eq!(numbers(&s), ["0815"], "updateDevice keeps the part");
        let mut c = ActionContext::from([("MODE", "selectDevice")]);
        s.run_action(Some(Channel::CommandLine), "DeviceSelection", &mut c)
            .unwrap();
        assert!(
            numbers(&s).is_empty(),
            "selectDevice discards it: {:?}",
            numbers(&s)
        );
        let mut c = ActionContext::from([("MODE", "other")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "DeviceSelection", &mut c)
                .is_err()
        );
    }

    #[test]
    fn the_source_language_is_never_removed() {
        // AUTO-040 acceptance: REMOVELANGUAGE on the source language is refused; another
        // translation language goes.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let source = s.settings.text(tr::SOURCE_SETTING);
        s.set_setting(
            tr::LANGUAGES_SETTING,
            seized_core::value::Value::Text("de,fr".into()),
        )
        .unwrap();
        let mut c =
            ActionContext::from([("TYPE", "REMOVELANGUAGE"), ("LANGUAGE", source.as_str())]);
        let e = s
            .run_action(Some(Channel::CommandLine), "translate", &mut c)
            .unwrap_err();
        assert!(e.to_string().contains("source language"), "{e}");
        let mut c = ActionContext::from([("TYPE", "REMOVELANGUAGE"), ("LANGUAGE", "fr")]);
        s.run_action(Some(Channel::CommandLine), "translate", &mut c)
            .unwrap();
        assert_eq!(s.translation_languages(), ["de"]);
    }

    #[test]
    fn set_project_language_picks_a_display_language_by_number() {
        // AUTO-026 acceptance: VARIABLE:04_04 selects the fourth display language.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut c = ActionContext::from([
            ("DISPLAY", "en;de;fr;nl"),
            ("VARIABLE", "04_04"),
            ("SOURCE", "en"),
        ]);
        s.run_action(Some(Channel::CommandLine), "SetProjectLanguage", &mut c)
            .unwrap();
        let d = s.display_languages();
        assert_eq!(d.languages.len(), 4);
        assert_eq!(d.variable, Lang::new("nl"));
        let mut c = ActionContext::from([("VARIABLE", "09_09")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "SetProjectLanguage", &mut c)
                .is_err()
        );
    }

    #[test]
    fn insert_device_takes_a_part_number_or_a_project_part() {
        // AUTO-052: PropertyIndex counts the project parts of ProjectId's project.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _) = crate::device_insert_ui::tests::contactor(tmp.path());
        let run = |s: &mut AppState, args: &[(&str, &str)]| {
            let mut c: ActionContext = args
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            s.run_action(Some(Channel::CommandLine), "InsertDevice", &mut c)
        };
        assert!(run(&mut s, &[]).is_err(), "neither part nor index");
        assert!(run(&mut s, &[("PropertyIndex", "51")]).is_err());
        assert!(
            run(&mut s, &[("PropertyIndex", "1")]).is_err(),
            "no project part"
        );
        assert!(s.inserting_device.is_none());
        s.bom_add_project_part("K", "", 1).unwrap();
        let name = s.project.as_ref().unwrap().name().to_string();
        run(&mut s, &[("ProjectId", &name), ("PropertyIndex", "1")]).unwrap();
        assert_eq!(s.inserting_device, Some(("K".into(), String::new())));
    }
}
