//! External editing in the app (ADR-0097; PRJ-058…065, AUTO-046, API-033): project data
//! written to a spreadsheet, text or XML file by an external editing scheme and read back,
//! and the export and import actions.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionContext, ActionDef, ActionError, Param};
use seized_core::external_edit::{self as xe, FileType, ObjectType, Scheme};
use seized_core::format::Choice;
use seized_core::object::{Object, ObjectId};
use seized_core::value::Lang;
use seized_store::project_file::OpenMode;

use crate::state::AppState;

/// The first cell of the row naming the columns' property keys: what an import reads the
/// columns by, so a file needs no scheme to come back.
pub const KEYS_MARKER: &str = "#keys";

/// What an import did (PRJ-062).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportReport {
    pub changed: usize,
    pub created: usize,
    /// Parts already in the database that adding only left alone.
    pub present: usize,
    pub refused: Vec<String>,
}

/// How a parts import treats new and existing records (PRJ-065, AUTO-046 `IMPORTMODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    AddOnly,
    UpdateOnly,
    Both,
}

impl ImportMode {
    pub fn from_code(code: &str) -> Option<ImportMode> {
        match code.trim() {
            "0" => Some(ImportMode::AddOnly),
            "1" => Some(ImportMode::UpdateOnly),
            "2" => Some(ImportMode::Both),
            _ => None,
        }
    }
}

/// The rows as `file_type` writes them.
pub fn encode(file_type: FileType, rows: &[Vec<String>]) -> Vec<u8> {
    let tsv = || {
        rows.iter()
            .map(|r| {
                r.iter()
                    .map(|c| c.replace(['\t', '\n', '\r'], " "))
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\r\n")
    };
    match file_type {
        FileType::Xlsx => seized_io::list_file::write_xlsx(&[("Data", rows.to_vec())]),
        FileType::Text => tsv().into_bytes(),
        FileType::UnicodeText => {
            // UTF-16 little endian with its byte order mark.
            let mut out = vec![0xff, 0xfe];
            for u in tsv().encode_utf16() {
                out.extend_from_slice(&u.to_le_bytes());
            }
            out
        }
        FileType::Xml => {
            use seized_io::list_file::xml_escape;
            let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rows>\n");
            let keys = rows
                .iter()
                .find(|r| r.first().is_some_and(|c| c == KEYS_MARKER))
                .cloned()
                .unwrap_or_default();
            for r in rows {
                let Some(first) = r.first() else { continue };
                if xe::parse_key(first).is_none() {
                    continue;
                }
                out.push_str(&format!("  <row key=\"{}\">\n", xml_escape(first)));
                for (k, v) in keys.iter().skip(1).zip(r.iter().skip(1)) {
                    out.push_str(&format!(
                        "    <value property=\"{}\">{}</value>\n",
                        xml_escape(k),
                        xml_escape(v)
                    ));
                }
                out.push_str("  </row>\n");
            }
            out.push_str("</rows>\n");
            // The keys go in as a processing instruction so the file reads back alone.
            out.replacen(
                "<rows>",
                &format!(
                    "<?seized-keys {}?>\n<rows>",
                    xml_escape(&keys[1.min(keys.len())..].join("\t"))
                ),
                1,
            )
            .into_bytes()
        }
    }
}

/// The rows of a file written by `encode`, by its extension and contents.
pub fn decode(path: &Path, bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "xlsx" | "xlsm" => seized_io::list_file::read_xlsx(bytes),
        "xml" => decode_xml(&String::from_utf8_lossy(bytes)),
        _ => {
            let text = if bytes.starts_with(&[0xff, 0xfe]) {
                let units: Vec<u16> = bytes[2..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                String::from_utf16_lossy(&units)
            } else {
                String::from_utf8_lossy(bytes)
                    .trim_start_matches('\u{feff}')
                    .to_string()
            };
            Ok(text
                .lines()
                .map(|l| l.split('\t').map(str::to_string).collect())
                .collect())
        }
    }
}

fn decode_xml(text: &str) -> Result<Vec<Vec<String>>, String> {
    use seized_io::list_file::xml_unescape;
    let doc = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let keys: Vec<String> = doc
        .root()
        .children()
        .find(|n| n.is_pi() && n.pi().is_some_and(|p| p.target == "seized-keys"))
        .and_then(|n| n.pi()?.value)
        .map(|v| xml_unescape(v).split('\t').map(str::to_string).collect())
        .unwrap_or_default();
    let mut rows = vec![
        std::iter::once(KEYS_MARKER.to_string())
            .chain(keys.iter().cloned())
            .collect(),
    ];
    for row in doc.descendants().filter(|n| n.has_tag_name("row")) {
        let mut r = vec![row.attribute("key").unwrap_or_default().to_string()];
        for k in &keys {
            let v = row
                .children()
                .find(|c| c.has_tag_name("value") && c.attribute("property") == Some(k.as_str()))
                .and_then(|c| c.text())
                .unwrap_or_default();
            r.push(v.to_string());
        }
        rows.push(r);
    }
    Ok(rows)
}

impl AppState {
    /// The objects of `ty` an export covers: the whole project's with `complete`, else the
    /// selected ones (selected pages for pages); in page order, cross-referenced functions
    /// together by device tag.
    pub fn external_edit_objects(
        &self,
        ty: ObjectType,
        complete: bool,
    ) -> Result<Vec<ObjectId>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let pages: Vec<ObjectId> = seized_core::page::pages(doc, &self.page_structure)
            .into_iter()
            .map(|p| p.id())
            .collect();
        let selection = self.selection_set();
        Ok(match ty {
            ObjectType::Pages if complete => pages,
            ObjectType::Pages => selection.pages,
            ObjectType::Parts => return Err("parts are exported from parts management".into()),
            ObjectType::Functions | ObjectType::Connections => {
                let mut all: Vec<&Object> = doc.of_class(ty.class()).collect();
                if !complete {
                    all.retain(|o| selection.objects.contains(&o.id));
                }
                if ty == ObjectType::Functions {
                    let completion = self.completion();
                    let order = |o: &Object| {
                        let page = seized_core::compare::page_of(doc, o)
                            .and_then(|p| pages.iter().position(|q| *q == p))
                            .unwrap_or(usize::MAX);
                        (seized_core::device_tag::shown(doc, o, &completion), page)
                    };
                    all.sort_by_cached_key(|o| order(o));
                }
                all.into_iter().map(|o| o.id).collect()
            }
        })
    }

    /// An informational column's text for `o` (PRJ-058).
    fn external_edit_info(&self, o: &Object, key: &str) -> String {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return String::new();
        };
        match key {
            xe::INFO_DT_FULL => seized_core::device_tag::shown(doc, o, &self.completion()),
            xe::INFO_DEFINITION => o.text(seized_core::function::DEFINITION_KEY).to_string(),
            xe::INFO_POSITION => seized_core::compare::page_of(doc, o)
                .and_then(|p| doc.get(p))
                .map(|p| seized_core::page::PageRef(p).full_name(&self.page_structure))
                .unwrap_or_default(),
            xe::INFO_PAGE_FULL => seized_core::page::PageRef(o).full_name(&self.page_structure),
            xe::INFO_PAGE_TYPE => seized_core::page::PageRef(o)
                .page_type()
                .label()
                .to_string(),
            _ => String::new(),
        }
    }

    /// The column label of `key` for object type `ty`.
    fn external_edit_label(&self, ty: ObjectType, key: &str) -> String {
        if let Some((_, l)) = xe::info_columns(ty).iter().find(|(k, _)| *k == key) {
            return self.i18n.tr(l).to_string();
        }
        self.session()
            .and_then(|s| s.registry.get(ty.class(), key))
            .map_or_else(|| key.to_string(), |d| d.name.clone())
    }

    /// The external editing scheme `name`.
    pub fn external_edit_scheme(&self, name: &str) -> Result<Scheme, String> {
        self.external_edit_schemes
            .get(name)
            .and_then(|s| Scheme::from_values(&s.values))
            .ok_or_else(|| format!("there is no external editing scheme {name}"))
    }

    /// The table of `objects` by `scheme` in `lang`, the keys row first (PRJ-060).
    pub fn external_edit_table(
        &self,
        scheme: &Scheme,
        objects: &[ObjectId],
        lang: &Lang,
    ) -> Result<Vec<Vec<String>>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let ty = scheme.object_type();
        let mut rows = vec![
            std::iter::once(KEYS_MARKER.to_string())
                .chain(scheme.columns.iter().cloned())
                .collect::<Vec<_>>(),
        ];
        rows.extend(xe::export(
            doc,
            scheme,
            objects,
            lang,
            &|k| self.external_edit_label(ty, k),
            &|o, k| self.external_edit_info(o, k),
        ));
        Ok(rows)
    }

    /// Exports `objects` by `scheme` in `lang` to `file` (PRJ-060).
    pub fn external_export(
        &self,
        scheme: &Scheme,
        objects: &[ObjectId],
        lang: &Lang,
        file: &Path,
    ) -> Result<(), String> {
        let rows = self.external_edit_table(scheme, objects, lang)?;
        self.write_external_file(scheme, &rows, file)
    }

    /// Writes `rows` (the keys row first, then the header unless the scheme has none) as
    /// `scheme` says: a spreadsheet with a template is filled at `#H#` and `###` (PRJ-059).
    fn write_external_file(
        &self,
        scheme: &Scheme,
        rows: &[Vec<String>],
        file: &Path,
    ) -> Result<(), String> {
        let bytes = if scheme.file_type() == FileType::Xlsx && !scheme.template.trim().is_empty() {
            let template = self
                .project_path_vars()
                .expand(scheme.template.trim())
                .map_err(|e| e.to_string())?;
            let template = std::fs::read(&template).map_err(|e| format!("{template}: {e}"))?;
            let has_header = scheme.header_mode() != xe::HeaderMode::None;
            let (keys, rest) = rows.split_first().ok_or("nothing to export")?;
            let (header, data) = match rest.split_first() {
                Some((h, d)) if has_header => (h.clone(), d),
                _ => (Vec::new(), rest),
            };
            // The keys row leads the data, so the file reads back alone.
            let labels: Vec<Vec<String>> = std::iter::once(keys.clone())
                .chain(data.iter().cloned())
                .collect();
            seized_io::workbook_template::fill_with(
                &template,
                &[seized_io::workbook_template::PageValues {
                    name: String::new(),
                    header,
                    labels,
                    footer: Vec::new(),
                }],
                &[],
                &seized_io::workbook_template::EXTERNAL_EDITING,
            )?
        } else {
            encode(scheme.file_type(), rows)
        };
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Imports `file` into the current project (PRJ-062, PRJ-063): the columns from the
    /// file's keys row (else `scheme`'s), changes as one step, new functions unplaced.
    pub fn external_import(
        &mut self,
        file: &Path,
        scheme: Option<&Scheme>,
        lang: &Lang,
    ) -> Result<ImportReport, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let rows = decode(file, &bytes)?;
        let first_type = rows
            .iter()
            .filter_map(|r| r.first().and_then(|c| xe::parse_key(c)))
            .map(|(t, _)| t)
            .next();
        let mut scheme = match (scheme, first_type) {
            (Some(s), _) => s.clone(),
            (None, Some(t)) => Scheme::new(t, &[]),
            (None, None) => return Err(format!("{} holds no rows to import", file.display())),
        };
        if let Some(keys) = rows
            .iter()
            .find(|r| r.first().is_some_and(|c| c == KEYS_MARKER))
        {
            scheme.columns = keys[1..].to_vec();
        }
        if let Some(t) = first_type {
            scheme.object_type = t.code();
        }
        if scheme.object_type() == ObjectType::Parts {
            return Err("parts are imported in parts management".into());
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let root = p.root;
        let ty = scheme.object_type();
        let create = |values: &[(String, seized_core::value::Value)]| -> Result<Object, String> {
            match ty {
                // PRJ-063: a new function is unplaced.
                ObjectType::Functions => {
                    let mut o = Object::new(seized_core::function::CLASS);
                    o.parent = Some(root);
                    for (k, v) in values {
                        o.props.insert_raw(k, 0, v.clone());
                    }
                    Ok(o)
                }
                _ => Err(format!(
                    "new {} are not created by an import",
                    ty.name().to_lowercase()
                )),
            }
        };
        let import = xe::import(
            &p.session.doc,
            &p.session.registry,
            &scheme,
            &rows,
            lang,
            &create,
        );
        let report = ImportReport {
            changed: import.changed,
            created: import.created.len(),
            present: 0,
            refused: import.refused,
        };
        if !import.changes.is_empty() {
            let label = self.i18n.tr("Import externally edited data").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit(&label, import.changes)
                .map_err(|e| e.to_string())?;
        }
        for r in &report.refused {
            self.log_message(
                seized_store::system_log::modules::IMPORT,
                30,
                seized_store::system_log::Severity::Warning,
                r,
                None,
            );
        }
        Ok(report)
    }

    /// Exports the parts database's parts by `scheme` (PRJ-060): `selected` ones, else all,
    /// by part number and variant. Returns how many.
    pub fn parts_external_export(
        &mut self,
        scheme: &Scheme,
        selected: Option<&[ObjectId]>,
        lang: &Lang,
        file: &Path,
    ) -> Result<usize, String> {
        if scheme.object_type() != ObjectType::Parts {
            return Err("the scheme does not export parts".into());
        }
        let db = self.parts_database()?;
        let doc = &db.session.doc;
        let mut parts: Vec<&Object> = seized_core::parts::parts(doc)
            .filter(|o| selected.is_none_or(|s| s.contains(&o.id)))
            .collect();
        parts.sort_by(|a, b| {
            (
                a.text(seized_core::parts::NUMBER_KEY),
                a.text(seized_core::parts::VARIANT_KEY),
            )
                .cmp(&(
                    b.text(seized_core::parts::NUMBER_KEY),
                    b.text(seized_core::parts::VARIANT_KEY),
                ))
        });
        let ids: Vec<ObjectId> = parts.iter().map(|o| o.id).collect();
        let reg = &db.session.registry;
        let label = |k: &str| {
            reg.get(seized_core::parts::CLASS, k)
                .map_or_else(|| k.to_string(), |d| d.name.clone())
        };
        let mut rows = vec![
            std::iter::once(KEYS_MARKER.to_string())
                .chain(scheme.columns.iter().cloned())
                .collect::<Vec<_>>(),
        ];
        rows.extend(xe::export(doc, scheme, &ids, lang, &label, &|_, _| {
            String::new()
        }));
        self.write_external_file(scheme, &rows, file)?;
        Ok(ids.len())
    }

    /// Imports parts `file` into the parts database (PRJ-062, PRJ-065): rows identified by
    /// object id or, `by_name`, by part number and variant; `mode` decides about new and
    /// existing records; replacing is complete (an empty cell clears). One step.
    pub fn parts_external_import(
        &mut self,
        file: &Path,
        by_name: bool,
        mode: ImportMode,
        lang: &Lang,
    ) -> Result<ImportReport, String> {
        use seized_core::command::Change;
        use seized_core::parts as pt;
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let rows = decode(file, &bytes)?;
        let columns: Vec<String> = rows
            .iter()
            .find(|r| r.first().is_some_and(|c| c == KEYS_MARKER))
            .map(|r| r[1..].to_vec())
            .ok_or_else(|| format!("{} names no columns (#keys)", file.display()))?;
        let col = |key: &str| columns.iter().position(|c| c == key);
        let (number_col, variant_col) = (col(pt::NUMBER_KEY), col(pt::VARIANT_KEY));
        let db = self.parts_database()?;
        let (root, doc, reg) = (db.root, &db.session.doc, &db.session.registry);
        let mut report = ImportReport::default();
        let mut changes: Vec<Change> = Vec::new();
        for (n, row) in rows.iter().enumerate() {
            let Some((ty, id)) = row.first().and_then(|c| xe::parse_key(c)) else {
                continue;
            };
            let line = n + 1;
            if ty != ObjectType::Parts {
                report.refused.push(format!("row {line}: not a part"));
                continue;
            }
            let cells = &row[1..];
            let cell = |c: Option<usize>| {
                c.and_then(|c| cells.get(c))
                    .map(String::as_str)
                    .unwrap_or_default()
            };
            let (number, variant) = (cell(number_col), cell(variant_col));
            let existing = if by_name {
                pt::find(doc, number, variant)
            } else {
                id.and_then(|id| doc.get(id))
                    .filter(|o| o.class == pt::CLASS)
            };
            let values = match xe::row_values(reg, pt::CLASS, &columns, cells, lang, existing) {
                Ok(v) => v,
                Err(e) => {
                    report.refused.push(format!("row {line}: {e}"));
                    continue;
                }
            };
            match (existing, mode) {
                (Some(_), ImportMode::AddOnly) => report.present += 1,
                (Some(o), _) => {
                    let row_changes: Vec<Change> = values
                        .into_iter()
                        .filter(|(k, v)| o.get(k) != v.as_ref())
                        .map(|(key, value)| Change::SetProp {
                            id: o.id,
                            key,
                            slot: 0,
                            value,
                        })
                        .collect();
                    if !row_changes.is_empty() {
                        report.changed += 1;
                        changes.extend(row_changes);
                    }
                }
                (None, ImportMode::UpdateOnly) => {}
                (None, _) => match pt::new_part(doc, root, number, variant) {
                    Ok((new_id, insert)) => {
                        changes.push(insert);
                        changes.extend(
                            values
                                .into_iter()
                                .filter(|(k, _)| k != pt::NUMBER_KEY && k != pt::VARIANT_KEY)
                                .map(|(key, value)| Change::SetProp {
                                    id: new_id,
                                    key,
                                    slot: 0,
                                    value,
                                }),
                        );
                        report.created += 1;
                    }
                    Err(e) => report.refused.push(format!("row {line}: {e}")),
                },
            }
        }
        if !changes.is_empty() {
            db.session
                .commit("Import parts data", changes)
                .map_err(|e| e.to_string())?;
        }
        // PRJ-062: messages report new records, records present and refused rows.
        let summary = format!(
            "{}: {} part(s) created, {} changed, {} already present, {} refused",
            file.display(),
            report.created,
            report.changed,
            report.present,
            report.refused.len()
        );
        self.log_message(
            seized_store::system_log::modules::PARTS,
            30,
            seized_store::system_log::Severity::Note,
            &summary,
            None,
        );
        for r in &report.refused {
            self.log_message(
                seized_store::system_log::modules::PARTS,
                31,
                seized_store::system_log::Severity::Warning,
                r,
                None,
            );
        }
        Ok(report)
    }

    /// The export actions (AUTO-046, API-033): scheme `ConfigScheme` (the last used, else
    /// the type's shipped one), whole project or selection, the file `Destination` (the
    /// scheme's target without), `ExecutionMode` 1 opens it afterwards.
    fn external_export_action(
        &mut self,
        c: &mut ActionContext,
        ty: Option<ObjectType>,
    ) -> Result<(), ActionError> {
        let params = c.clone();
        let given = |k: &str| {
            params
                .get(k)
                .or_else(|| params.get(&k.to_ascii_uppercase()))
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        };
        let opened = self
            .resolve_project(given("ProjectName").as_deref(), OpenMode::Default)
            .map_err(ActionError::Failed)?;
        let result = (|| {
            let name = given("ConfigScheme")
                .or_else(|| {
                    ty.map(|t| match t {
                        ObjectType::Functions => seized_core::scheme::DEFAULT_SCHEME.to_string(),
                        other => other.name().to_string(),
                    })
                })
                .ok_or_else(|| ActionError::InvalidArgument("ConfigScheme is needed".into()))?;
            let scheme = self
                .external_edit_scheme(&name)
                .map_err(ActionError::InvalidArgument)?;
            if let Some(t) = ty
                && scheme.object_type() != t
            {
                return Err(ActionError::InvalidArgument(format!(
                    "scheme {name} exports {}, not {}",
                    scheme.object_type().name(),
                    t.name()
                )));
            }
            let complete = given("CompleteProject").as_deref() == Some("1");
            let objects = self
                .external_edit_objects(scheme.object_type(), complete)
                .map_err(ActionError::Failed)?;
            let lang = given("Language")
                .map(|l| Lang::new(&l))
                .unwrap_or_else(|| self.source_lang());
            let file = given("Destination")
                .or_else(|| (!scheme.target.is_empty()).then(|| scheme.target.clone()))
                .ok_or_else(|| ActionError::InvalidArgument("Destination is needed".into()))?;
            let file = PathBuf::from(
                self.project_path_vars()
                    .expand(&file)
                    .map_err(|e| ActionError::InvalidArgument(e.to_string()))?,
            );
            // AUTO-046: the destination's format is the scheme's.
            let ext = file
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if ext != scheme.file_type().extension() {
                return Err(ActionError::InvalidArgument(format!(
                    "scheme {name} writes .{} files, not .{ext}",
                    scheme.file_type().extension()
                )));
            }
            self.external_export(&scheme, &objects, &lang, &file)
                .map_err(ActionError::Failed)?;
            if given("ExecutionMode").as_deref() == Some("1") {
                crate::session::open_with_system(&file).map_err(ActionError::Failed)?;
            }
            c.set("Destination", file.display().to_string());
            Ok(())
        })();
        if opened && let Some(path) = self.project.as_ref().map(|p| p.path.clone()) {
            self.close_path(&path);
        }
        result
    }
}

/// The external editing actions (AUTO-046, API-033).
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    const EXPORT: &[Param] = &[
        Param::optional(
            "ProjectName",
            "The project, as edit finds it; the current one without",
            "",
        ),
        Param::optional(
            "CompleteProject",
            "1 exports every object of the type, 0 the selected ones",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "ConfigScheme",
            "The external editing scheme; the type's shipped one without",
            "",
        ),
        Param::optional(
            "Language",
            "The language of multilingual texts; the project's source language without",
            "",
        ),
        Param::optional("Destination", "The file; the scheme's target without", ""),
        Param::optional("ExecutionMode", "0 exports, 1 also opens the file", "0")
            .one_of(&["0", "1"]),
    ];
    for (id, label, ty) in [
        ("ExternalEditExport", "Export for external editing", None),
        (
            "ExportPagesForEdit",
            "Export pages for external editing",
            Some(ObjectType::Pages),
        ),
        (
            "ExportFunctionsForEdit",
            "Export functions for external editing",
            Some(ObjectType::Functions),
        ),
        (
            "ExportConnectionsForEdit",
            "Export connections for external editing",
            Some(ObjectType::Connections),
        ),
    ] {
        r.register(
            ActionDef::new(
                id,
                label,
                "Write project data to a file by an external editing scheme",
            )
            .params(EXPORT)
            .channels(crate::actions::NOT_ON_RIBBON),
            move |s: &mut AppState, c| s.external_export_action(c, ty),
        );
    }
    const PARTS_EXPORT: &[Param] = &[
        Param::optional(
            "COMPLETEPROJECT",
            "1 exports the whole parts database, 0 the parts marked in parts management",
            "1",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "CONFIGSCHEME",
            "The external editing scheme of parts; Parts without",
            "Parts",
        ),
        Param::optional(
            "LANGUAGE",
            "The language of multilingual texts; the project's source language without",
            "",
        ),
        Param::required("DESTINATION", "The file"),
    ];
    r.register(
        ActionDef::new(
            "ExportPartsForEdit",
            "Export parts for external editing",
            "Write parts of the parts database to a file by an external editing scheme",
        )
        .params(PARTS_EXPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let name = c
                .get("CONFIGSCHEME")
                .filter(|v| !v.is_empty())
                .unwrap_or("Parts")
                .to_string();
            let scheme = s
                .external_edit_scheme(&name)
                .map_err(ActionError::InvalidArgument)?;
            let lang = c
                .get("LANGUAGE")
                .filter(|l| !l.is_empty())
                .map(Lang::new)
                .unwrap_or_else(|| s.source_lang());
            let file = PathBuf::from(c.get("DESTINATION").unwrap_or_default());
            let marked = (c.get("COMPLETEPROJECT") == Some("0")).then(|| {
                s.parts_editor
                    .as_ref()
                    .map(|e| e.marked.clone())
                    .unwrap_or_default()
            });
            let n = s
                .parts_external_export(&scheme, marked.as_deref(), &lang, &file)
                .map_err(ActionError::Failed)?;
            c.set("Exported", n.to_string());
            Ok(())
        },
    );
    const PARTS_IMPORT: &[Param] = &[
        Param::required("DATACONFIGURATIONFILE", "The externally edited parts file"),
        Param::optional(
            "IMPORTMODE",
            "0 adds new parts only, 1 updates existing ones only, 2 both",
            "1",
        )
        .one_of(&["0", "1", "2"]),
        Param::optional(
            "IDENTIFYBYNAMEINSTEADOFID",
            "1 identifies parts by part number and variant",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional(
            "LANGUAGE",
            "The language of multilingual texts; the project's source language without",
            "",
        ),
        Param::optional(
            "SHOWIMPORTMESSAGES",
            "Accepted: the summary goes to the system messages",
            "",
        ),
        Param::optional("PROGRESSTITLE", "Accepted: no progress window is shown", ""),
    ];
    r.register(
        ActionDef::new(
            "ImportPartsFromEdit",
            "Import externally edited parts",
            "Read an externally edited parts file into the parts database",
        )
        .params(PARTS_IMPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let file = PathBuf::from(c.get("DATACONFIGURATIONFILE").unwrap_or_default());
            let mode = ImportMode::from_code(c.get("IMPORTMODE").unwrap_or("1"))
                .ok_or_else(|| ActionError::InvalidArgument("IMPORTMODE is 0, 1 or 2".into()))?;
            let by_name = c.get("IDENTIFYBYNAMEINSTEADOFID") == Some("1");
            let lang = c
                .get("LANGUAGE")
                .filter(|l| !l.is_empty())
                .map(Lang::new)
                .unwrap_or_else(|| s.source_lang());
            let report = s
                .parts_external_import(&file, by_name, mode, &lang)
                .map_err(ActionError::Failed)?;
            c.set("Created", report.created.to_string());
            c.set("Changed", report.changed.to_string());
            c.set("Present", report.present.to_string());
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "data.external_edit",
            "Edit externally…",
            "Export the selected project data for editing in another program, and read it back",
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(crate::state::Dialog::ExternalEdit(Box::new(
                s.external_edit_dialog(false, Vec::new()),
            )));
            Ok(())
        },
    );
    r.enabled_when("data.external_edit", AppState::has_project);
    r.register(
        ActionDef::new(
            "data.external_import",
            "Import externally edited data…",
            "Read a file exported for external editing back into the project",
        ),
        |s: &mut AppState, _| {
            let Some(file) = s
                .picker
                .open_file(&s.projects_dir, crate::picker::FileKind::ExternalEdit)
            else {
                return Ok(());
            };
            let lang = s.source_lang();
            let r = s
                .external_import(&file, None, &lang)
                .map_err(ActionError::Failed)?;
            s.status = report_text(&s.i18n.clone(), &r);
            Ok(())
        },
    );
    r.enabled_when("data.external_import", AppState::can_edit);
    const IMPORT: &[Param] = &[
        Param::optional("ProjectLink", "The project; the current one without", ""),
        Param::required("DataConfigurationFile", "The externally edited file"),
        Param::optional(
            "Language",
            "The language of multilingual texts; the project's source language without",
            "",
        ),
        Param::optional("ProgressTitle", "Accepted: no progress window is shown", ""),
    ];
    r.register(
        ActionDef::new(
            "ExternalEditImport",
            "Import externally edited data",
            "Read an externally edited file back into the project",
        )
        .params(IMPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let file = PathBuf::from(c.get("DataConfigurationFile").unwrap_or_default());
            let lang = c
                .get("Language")
                .filter(|l| !l.is_empty())
                .map(Lang::new)
                .unwrap_or_else(|| s.source_lang());
            let opened = s
                .resolve_project(c.get("ProjectLink"), OpenMode::Default)
                .map_err(ActionError::Failed)?;
            let result = s.external_import(&file, None, &lang);
            if opened && let Some(path) = s.project.as_ref().map(|p| p.path.clone()) {
                s.close_path(&path);
            }
            let report = result.map_err(ActionError::Failed)?;
            c.set("Changed", report.changed.to_string());
            c.set("Created", report.created.to_string());
            Ok(())
        },
    );
}

/// What the Edit externally dialog does with the file (PRJ-065).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputType {
    Export,
    ExportAndOpen,
    /// Edit in the external application and reload.
    Reload,
}

/// The Edit externally dialog (PRJ-060, PRJ-065), for project data or, from parts
/// management, parts.
#[derive(Debug, Clone, PartialEq)]
pub struct EditDialog {
    pub parts: bool,
    /// Parts management's marked parts.
    pub selected: Vec<ObjectId>,
    pub scheme: String,
    /// The scheme as edited in the scheme settings (PRJ-064).
    pub edited: Option<Scheme>,
    pub language: String,
    pub target: String,
    /// The whole project, or the whole parts database.
    pub complete: bool,
    pub output: OutputType,
    /// The file being edited externally (the round trip).
    pub editing: Option<PathBuf>,
    /// The object type a new scheme exports.
    pub new_type: ObjectType,
    /// The name typed for New, Copy and Import.
    pub name: String,
    /// The find text of the scheme's Data tab.
    pub find: String,
    pub error: Option<String>,
}

/// The parts import dialog (PRJ-062, PRJ-065).
#[derive(Debug, Clone, PartialEq)]
pub struct PartsImportDialog {
    pub files: Vec<PathBuf>,
    pub by_name: bool,
    pub mode: ImportMode,
    pub error: Option<String>,
}

impl AppState {
    /// The Edit externally dialog for project data or, `parts`, parts management's
    /// `selected` parts.
    pub fn external_edit_dialog(&self, parts: bool, selected: Vec<ObjectId>) -> EditDialog {
        let scheme = if parts {
            "Parts"
        } else {
            seized_core::scheme::DEFAULT_SCHEME
        };
        EditDialog {
            parts,
            complete: parts && selected.is_empty(),
            selected,
            scheme: scheme.into(),
            edited: self.external_edit_scheme(scheme).ok(),
            language: self.source_lang().0.clone(),
            target: String::new(),
            output: OutputType::Export,
            editing: None,
            new_type: if parts {
                ObjectType::Parts
            } else {
                ObjectType::Functions
            },
            name: String::new(),
            find: String::new(),
            error: None,
        }
    }

    /// Exports what dialog `d` says and returns the file written.
    fn run_external_edit(&mut self, d: &EditDialog) -> Result<PathBuf, String> {
        let scheme = d.edited.clone().ok_or("Choose a scheme")?;
        let lang = Lang::new(d.language.trim());
        let file = if d.output == OutputType::Reload {
            // The round trip edits a file of its own (the target is not used).
            self.config.root.join("external_edit").join(format!(
                "{}.{}",
                d.scheme.replace(['/', '\\', ':'], "_"),
                scheme.file_type().extension()
            ))
        } else {
            let target = if d.target.trim().is_empty() {
                scheme.target.clone()
            } else {
                d.target.clone()
            };
            if target.trim().is_empty() {
                return Err("Choose the target file".into());
            }
            PathBuf::from(
                self.project_path_vars()
                    .expand(target.trim())
                    .map_err(|e| e.to_string())?,
            )
        };
        if d.parts {
            let selected = (!d.complete).then_some(d.selected.as_slice());
            self.parts_external_export(&scheme, selected, &lang, &file)?;
        } else {
            let objects = self.external_edit_objects(scheme.object_type(), d.complete)?;
            self.external_export(&scheme, &objects, &lang, &file)?;
        }
        match d.output {
            OutputType::Export => {}
            OutputType::ExportAndOpen => crate::session::open_with_system(&file)?,
            OutputType::Reload => {
                // An application of the scheme's own is watched; the system's handler is not.
                self.external_editor = if scheme.application.trim().is_empty() {
                    crate::session::open_with_system(&file)?;
                    None
                } else {
                    let app = self
                        .project_path_vars()
                        .expand(scheme.application.trim())
                        .map_err(|e| e.to_string())?;
                    Some(
                        std::process::Command::new(&app)
                            .arg(&file)
                            .spawn()
                            .map_err(|e| format!("{app}: {e}"))?,
                    )
                };
            }
        }
        Ok(file)
    }

    /// Imports the round trip's `file` (project data, or `parts`).
    fn reload_external_edit(
        &mut self,
        parts: bool,
        file: &Path,
        lang: &Lang,
    ) -> Result<ImportReport, String> {
        if parts {
            self.parts_external_import(file, false, ImportMode::Both, lang)
        } else {
            self.external_import(file, None, lang)
        }
    }
}

fn report_text(i: &crate::i18n::I18n, r: &ImportReport) -> String {
    format!(
        "{} {}, {} {}, {} {}",
        r.changed,
        i.tr("changed"),
        r.created,
        i.tr("created"),
        r.refused.len(),
        i.tr("refused (see the system messages)")
    )
}

/// The scheme settings (PRJ-064): the scheme toolbar, the General and the Data tab.
fn scheme_ui(state: &mut AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, d: &mut EditDialog) {
    let set = state.external_edit_schemes.clone();
    let cmd = crate::widgets::scheme_bar(ui, i, "external_edit_schemes", &set, &d.scheme);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
        let l = ui.label(i.tr("Object type of a new scheme"));
        egui::ComboBox::from_id_salt("external_edit_new_type")
            .selected_text(i.tr(d.new_type.name()))
            .show_ui(ui, |ui| {
                for t in ObjectType::ALL {
                    if (*t == ObjectType::Parts) == d.parts {
                        ui.selectable_value(&mut d.new_type, *t, i.tr(t.name()));
                    }
                }
            })
            .response
            .labelled_by(l.id);
    });
    if let Some(cmd) = cmd {
        let config_root = state.config.root.clone();
        let fresh = Scheme::new(d.new_type, &[]);
        let edited = d.edited.clone();
        let new = cmd == crate::widgets::SchemeCmd::New;
        match crate::widgets::run_scheme_cmd(
            cmd,
            crate::widgets::SchemeTarget {
                set: &mut state.external_edit_schemes,
                selected: &d.scheme,
                origin: seized_core::scheme::SchemeOrigin::User,
                config_root: &config_root,
            },
            &mut d.name,
            || {
                if new {
                    fresh.to_values()
                } else {
                    edited.map(|e| e.to_values()).unwrap_or_default()
                }
            },
            i,
        ) {
            Ok(out) => {
                if out.changed {
                    let set = state.external_edit_schemes.clone();
                    if let Err(e) = state.save_scheme_set(&set) {
                        d.error = Some(e);
                    }
                }
                if let Some(n) = out.selected {
                    d.edited = state.external_edit_scheme(&n).ok();
                    d.scheme = n;
                }
            }
            Err(e) => d.error = Some(e),
        }
    }
    let Some(sc) = d.edited.as_mut() else {
        return;
    };
    let ty = sc.object_type();
    ui.label(format!("{}: {}", i.tr("Object type"), i.tr(ty.name())));
    ui.separator();
    ui.strong(i.tr("General"));
    egui::Grid::new("external_edit_general")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("File type"));
            let mut ft = sc.file_type();
            egui::ComboBox::from_id_salt("external_edit_file_type")
                .selected_text(i.tr(ft.name()))
                .show_ui(ui, |ui| {
                    for f in FileType::ALL {
                        ui.selectable_value(&mut ft, *f, i.tr(f.name()));
                    }
                })
                .response
                .labelled_by(l.id);
            sc.file_type = ft.code();
            ui.end_row();
            let vars = state.project_path_vars();
            for (label, text) in [
                ("Target file", &mut sc.target),
                ("Template", &mut sc.template),
                ("Application", &mut sc.application),
            ] {
                let l = ui.label(i.tr(label));
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(text).labelled_by(l.id);
                    crate::widgets::path_variable_menu(ui, i, &vars, text);
                });
                ui.end_row();
            }
            let l = ui.label(i.tr("Include column header"));
            let mut h = sc.header_mode();
            egui::ComboBox::from_id_salt("external_edit_header")
                .selected_text(i.tr(h.name()))
                .show_ui(ui, |ui| {
                    for m in xe::HeaderMode::ALL {
                        ui.selectable_value(&mut h, *m, i.tr(m.name()));
                    }
                })
                .response
                .labelled_by(l.id);
            sc.header = h.code();
            ui.end_row();
        });
    ui.separator();
    ui.strong(i.tr("Data"));
    let reg = if ty == ObjectType::Parts {
        state.parts.as_ref().map(|p| p.session.registry.clone())
    } else {
        state.session().map(|s| s.registry.clone())
    }
    .unwrap_or_else(seized_core::props::PropertyRegistry::standard);
    let label_of = |k: &str| -> (String, bool) {
        match xe::info_columns(ty).iter().find(|(c, _)| *c == k) {
            Some((_, l)) => (i.tr(l).to_string(), false),
            None => reg
                .get(ty.class(), k)
                .map_or((k.to_string(), false), |def| {
                    (def.name.clone(), xe::changeable(def))
                }),
        }
    };
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.label(i.tr("Available format elements"));
            let l = ui.label(i.tr("Find"));
            ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
            let find = d.find.to_lowercase();
            let available: Vec<(String, String)> = xe::info_columns(ty)
                .iter()
                .map(|(k, l)| (k.to_string(), i.tr(l).to_string()))
                .chain(
                    reg.listed(ty.class())
                        .map(|def| (def.key.clone(), def.name.clone())),
                )
                .filter(|(k, l)| {
                    !sc.columns.contains(k) && (find.is_empty() || l.to_lowercase().contains(&find))
                })
                .collect();
            egui::ScrollArea::vertical()
                .id_salt("external_edit_available")
                .max_height(220.0)
                .show(ui, |ui| {
                    for (k, l) in available {
                        if ui.selectable_label(false, l).on_hover_text(&k).clicked() {
                            sc.columns.push(k);
                        }
                    }
                });
        });
        ui.vertical(|ui| {
            ui.label(i.tr("Selected format elements"));
            let mut action = None;
            egui::Grid::new("external_edit_selected")
                .striped(true)
                .show(ui, |ui| {
                    for (n, k) in sc.columns.iter().enumerate() {
                        let (l, changeable) = label_of(k);
                        ui.label(l).on_hover_text(k);
                        ui.label(i.tr(if changeable {
                            "Changeable"
                        } else {
                            "Read-only"
                        }));
                        if ui.small_button(i.tr("Up")).clicked() {
                            action = Some((n, -1));
                        }
                        if ui.small_button(i.tr("Down")).clicked() {
                            action = Some((n, 1));
                        }
                        if ui.small_button(i.tr("Remove")).clicked() {
                            action = Some((n, 0));
                        }
                        ui.end_row();
                    }
                });
            match action {
                Some((n, 0)) => {
                    sc.columns.remove(n);
                }
                Some((n, -1)) if n > 0 => sc.columns.swap(n, n - 1),
                Some((n, 1)) if n + 1 < sc.columns.len() => sc.columns.swap(n, n + 1),
                _ => {}
            }
        });
    });
}

/// The Edit externally dialog; true when it closes.
pub fn edit_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    d: &mut EditDialog,
) -> bool {
    // The round trip: waiting for the external application (PRJ-058).
    if let Some(file) = d.editing.clone() {
        let ended = match state.external_editor.as_mut() {
            Some(child) => child.try_wait().ok().flatten().is_some(),
            None => true,
        };
        ui.label(format!(
            "{} {}",
            i.tr("Editing externally:"),
            file.display()
        ));
        if !ended {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
            ui.weak(i.tr("Waiting for the external application to close…"));
            return false;
        }
        ui.label(i.tr("Import the changes now?"));
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(i.tr("Import")).clicked() {
                let lang = Lang::new(d.language.trim());
                match state.reload_external_edit(d.parts, &file, &lang) {
                    Ok(r) => {
                        state.status = report_text(i, &r);
                        close = true;
                    }
                    Err(e) => d.error = Some(e),
                }
            }
            if ui.button(i.tr("Discard")).clicked() {
                close = true;
            }
        });
        crate::backstage::show_error(ui, &d.error);
        if close {
            state.external_editor = None;
        }
        return close;
    }
    egui::Grid::new("external_edit")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Settings"));
            let before = d.scheme.clone();
            let names: Vec<(String, ObjectType)> = state
                .external_edit_schemes
                .iter()
                .filter_map(|s| {
                    Some((
                        s.name.clone(),
                        Scheme::from_values(&s.values)?.object_type(),
                    ))
                })
                .filter(|(_, t)| (*t == ObjectType::Parts) == d.parts)
                .collect();
            egui::ComboBox::from_id_salt("external_edit_scheme")
                .selected_text(d.scheme.as_str())
                .show_ui(ui, |ui| {
                    for (n, t) in names {
                        ui.selectable_value(
                            &mut d.scheme,
                            n.clone(),
                            format!("{n} ({})", i.tr(t.name())),
                        );
                    }
                })
                .response
                .labelled_by(l.id);
            if d.scheme != before {
                d.edited = state.external_edit_scheme(&d.scheme).ok();
            }
            ui.end_row();
            let l = ui.label(i.tr("Language"));
            ui.text_edit_singleline(&mut d.language).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Target file"));
            ui.add_enabled(
                d.output != OutputType::Reload,
                egui::TextEdit::singleline(&mut d.target),
            )
            .labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Output type"));
            ui.vertical(|ui| {
                ui.radio_value(&mut d.output, OutputType::Export, i.tr("Export"));
                ui.radio_value(
                    &mut d.output,
                    OutputType::ExportAndOpen,
                    i.tr("Export and start application"),
                );
                ui.radio_value(
                    &mut d.output,
                    OutputType::Reload,
                    i.tr("Edit in external application and reload"),
                );
            });
            ui.end_row();
        });
    ui.checkbox(
        &mut d.complete,
        i.tr(if d.parts {
            "Apply to entire parts management"
        } else {
            "Apply to entire project"
        }),
    );
    egui::CollapsingHeader::new(i.tr("Scheme settings"))
        .id_salt("external_edit_scheme_settings")
        .show(ui, |ui| scheme_ui(state, ui, i, d));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.run_external_edit(d) {
            Ok(file) if d.output == OutputType::Reload => {
                d.editing = Some(file);
                d.error = None;
                false
            }
            Ok(file) => {
                state.status = format!("{} {}", i.tr("Exported to"), file.display());
                true
            }
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The parts import dialog; true when it closes.
pub fn parts_import_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    d: &mut PartsImportDialog,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(i.tr("File name"));
        ui.label(
            d.files
                .iter()
                .map(|f| f.display().to_string())
                .collect::<Vec<_>>()
                .join("; "),
        );
        if ui.button(i.tr("Browse…")).clicked() {
            let files = state
                .picker
                .open_files(&state.projects_dir, crate::picker::FileKind::ExternalEdit);
            if !files.is_empty() {
                d.files = files;
            }
        }
    });
    ui.label(i.tr("Record identification"));
    ui.radio_value(&mut d.by_name, false, i.tr("Via object ID"));
    ui.radio_value(&mut d.by_name, true, i.tr("Via name"));
    ui.label(i.tr("Import"));
    ui.radio_value(
        &mut d.mode,
        ImportMode::AddOnly,
        i.tr("Add new records only"),
    );
    ui.radio_value(
        &mut d.mode,
        ImportMode::UpdateOnly,
        i.tr("Replace existing records only"),
    );
    ui.radio_value(
        &mut d.mode,
        ImportMode::Both,
        i.tr("Replace existing records and add new ones"),
    );
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Import") {
        Some(true) => {
            let lang = state.source_lang();
            let mut total = ImportReport::default();
            for f in d.files.clone() {
                match state.parts_external_import(&f, d.by_name, d.mode, &lang) {
                    Ok(r) => {
                        total.changed += r.changed;
                        total.created += r.created;
                        total.present += r.present;
                        total.refused.extend(r.refused);
                    }
                    Err(e) => {
                        d.error = Some(e);
                        return false;
                    }
                }
            }
            state.status = report_text(i, &total);
            true
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;

    fn edit_cell(rows: &mut [Vec<String>], column: &str, row_key: &str, text: &str) {
        let keys = rows.iter().find(|r| r[0] == KEYS_MARKER).unwrap().clone();
        let col = keys.iter().position(|k| k == column).unwrap();
        let row = rows.iter_mut().find(|r| r[0] == row_key).unwrap();
        row[col] = text.into();
    }

    #[test]
    fn pages_go_out_and_their_description_comes_back_but_not_the_full_name() {
        // PRJ-058 acceptance, in each file type.
        for ft in FileType::ALL {
            let tmp = tempfile::tempdir().unwrap();
            let mut s = test_state(tmp.path());
            s.create_project(tmp.path(), "P").unwrap();
            let page = s
                .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
                .unwrap();
            let file = tmp.path().join(format!("pages.{}", ft.extension()));
            let mut scheme = s.external_edit_scheme("Pages").unwrap();
            scheme.file_type = ft.code();
            s.external_edit_schemes
                .create(
                    "Mine",
                    "",
                    seized_core::scheme::SchemeOrigin::User,
                    scheme.to_values(),
                )
                .unwrap();
            let mut c = ActionContext::from([
                ("ConfigScheme", "Mine"),
                ("CompleteProject", "1"),
                ("Destination", file.to_str().unwrap()),
            ]);
            s.run_action(Some(Channel::CommandLine), "ExportPagesForEdit", &mut c)
                .unwrap_or_else(|e| panic!("{ft:?}: {e}"));
            let mut rows = decode(&file, &std::fs::read(&file).unwrap()).unwrap();
            let key = xe::key(ObjectType::Pages, Some(page));
            edit_cell(&mut rows, "page_description", &key, "Motor control");
            edit_cell(&mut rows, xe::INFO_PAGE_FULL, &key, "/99");
            std::fs::write(&file, encode(*ft, &rows)).unwrap();
            let mut c = ActionContext::from([("DataConfigurationFile", file.to_str().unwrap())]);
            s.run_action(Some(Channel::CommandLine), "ExternalEditImport", &mut c)
                .unwrap_or_else(|e| panic!("{ft:?}: {e}"));
            assert_eq!(c.get("Changed"), Some("1"), "{ft:?}");
            let doc = &s.session().unwrap().doc;
            let p = seized_core::page::PageRef(doc.get(page).unwrap());
            assert_eq!(
                p.full_name(&s.page_structure),
                "/1",
                "{ft:?}: the full name is informational"
            );
            let lang = s.source_lang();
            assert_eq!(
                doc.get(page)
                    .unwrap()
                    .get("page_description")
                    .and_then(|v| v.as_ml())
                    .and_then(|m| m.get_exact(&lang)),
                Some("Motor control"),
                "{ft:?}"
            );
        }
    }

    #[test]
    fn a_function_row_keyed_17_0_creates_an_unplaced_function() {
        // PRJ-063 acceptance: a duplicated row with key 17/0 and another DT.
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
        let file = tmp.path().join("functions.txt");
        let mut scheme = s.external_edit_scheme("Default").unwrap();
        scheme.file_type = FileType::Text.code();
        let objects = s
            .external_edit_objects(ObjectType::Functions, true)
            .unwrap();
        assert_eq!(objects.len(), 1);
        s.external_export(&scheme, &objects, &s.source_lang(), &file)
            .unwrap();
        let mut rows = decode(&file, &std::fs::read(&file).unwrap()).unwrap();
        let mut copy = rows.last().unwrap().clone();
        copy[0] = "17/0".into();
        let keys = rows[0].clone();
        let dt = keys
            .iter()
            .position(|k| k == seized_core::identifier::Block::Device.key())
            .unwrap();
        copy[dt] = "K99".into();
        rows.push(copy);
        rows.push(vec!["13/0".into()]);
        std::fs::write(&file, encode(FileType::Text, &rows)).unwrap();
        let lang = s.source_lang();
        let report = s.external_import(&file, None, &lang).unwrap();
        assert_eq!(report.created, 1);
        assert_eq!(
            report.refused.len(),
            1,
            "a row of another type: {:?}",
            report.refused
        );
        let doc = &s.session().unwrap().doc;
        let new = doc
            .of_class(seized_core::function::CLASS)
            .find(|o| o.text(seized_core::identifier::Block::Device.key()) == "K99")
            .expect("the new function");
        assert!(
            !seized_core::function::Function(new).is_placed(doc),
            "unplaced"
        );
    }

    #[test]
    fn parts_go_out_and_come_back_by_mode_and_identification() {
        // PRJ-062 acceptance: a new part row creates a part; PRJ-065 acceptance: replacing
        // existing records only adds nothing.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (_, c) = seized_core::parts::new_part(&db.session.doc, db.root, "A", "1").unwrap();
        db.session.commit("a", vec![c]).unwrap();
        let file = tmp.path().join("parts.xlsx");
        let mut c = ActionContext::from([("DESTINATION", file.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "ExportPartsForEdit", &mut c)
            .unwrap();
        assert_eq!(c.get("Exported"), Some("1"));
        let mut rows = decode(&file, &std::fs::read(&file).unwrap()).unwrap();
        let keys = rows[0].clone();
        let at = |k: &str| keys.iter().position(|x| x == k).unwrap();
        let mut new = rows.last().unwrap().clone();
        new[0] = "117/0".into();
        new[at(seized_core::parts::NUMBER_KEY)] = "B".into();
        rows.last_mut().unwrap()[at("part.type_number")] = "T-1".into();
        rows.push(new);
        std::fs::write(&file, encode(FileType::Xlsx, &rows)).unwrap();
        let path = file.to_str().unwrap();
        // Replace existing only: B is not added, A changes.
        let mut c = ActionContext::from([("DATACONFIGURATIONFILE", path), ("IMPORTMODE", "1")]);
        s.run_action(Some(Channel::CommandLine), "ImportPartsFromEdit", &mut c)
            .unwrap();
        assert_eq!((c.get("Created"), c.get("Changed")), (Some("0"), Some("1")));
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert!(seized_core::parts::find(doc, "B", "1").is_none());
        assert_eq!(
            seized_core::parts::find(doc, "A", "1")
                .unwrap()
                .text("part.type_number"),
            "T-1"
        );
        // Add new only, by name: B is created, A is present.
        let mut c = ActionContext::from([
            ("DATACONFIGURATIONFILE", path),
            ("IMPORTMODE", "0"),
            ("IDENTIFYBYNAMEINSTEADOFID", "1"),
        ]);
        s.run_action(Some(Channel::CommandLine), "ImportPartsFromEdit", &mut c)
            .unwrap();
        assert_eq!((c.get("Created"), c.get("Present")), (Some("1"), Some("1")));
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert!(seized_core::parts::find(doc, "B", "1").is_some());
    }

    #[test]
    fn the_round_trip_waits_for_the_application_and_reloads() {
        // PRJ-058: the scheme's application is watched; once it closes the file is read back.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut d = s.external_edit_dialog(false, Vec::new());
        d.scheme = "Pages".into();
        let mut scheme = s.external_edit_scheme("Pages").unwrap();
        // An "application" that edits nothing and closes at once.
        scheme.application = "true".into();
        d.edited = Some(scheme);
        d.complete = true;
        d.output = OutputType::Reload;
        let file = s.run_external_edit(&d).unwrap();
        assert!(file.starts_with(s.config.root.join("external_edit")));
        let mut child = s
            .external_editor
            .take()
            .expect("the application is watched");
        child.wait().unwrap();
        let lang = s.source_lang();
        let r = s.reload_external_edit(false, &file, &lang).unwrap();
        assert_eq!((r.changed, r.created, r.refused.len()), (0, 0, 0));
    }

    #[test]
    fn a_template_fills_at_its_markers_and_reads_back() {
        // PRJ-059: the headers at #H#, the rows at ###; the file still imports.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let template = tmp.path().join("template.xlsx");
        std::fs::write(
            &template,
            seized_io::list_file::write_xlsx(&[(
                "Data",
                vec![
                    vec!["Pages".to_string()],
                    vec!["#H#".to_string()],
                    vec!["###".to_string()],
                ],
            )]),
        )
        .unwrap();
        let mut scheme = s.external_edit_scheme("Pages").unwrap();
        scheme.template = template.display().to_string();
        let file = tmp.path().join("out.xlsx");
        let objects = s.external_edit_objects(ObjectType::Pages, true).unwrap();
        s.external_export(&scheme, &objects, &s.source_lang(), &file)
            .unwrap();
        let mut rows = decode(&file, &std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(rows[0][0], "Pages", "the template's own cells stay");
        assert_eq!(rows[1][0], "Key", "the header at #H#");
        let key = xe::key(ObjectType::Pages, Some(page));
        edit_cell(&mut rows, "page_description", &key, "From the template");
        std::fs::write(&file, encode(FileType::Xlsx, &rows)).unwrap();
        let lang = s.source_lang();
        let r = s.external_import(&file, None, &lang).unwrap();
        assert_eq!(r.changed, 1);
    }
}
