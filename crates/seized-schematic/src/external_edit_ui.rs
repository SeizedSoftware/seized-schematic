//! External editing in the app (ADR-0097; PRJ-058…065, AUTO-046, API-033): project data
//! written to a spreadsheet, text or XML file by an external editing scheme and read back,
//! and the export and import actions.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionContext, ActionDef, ActionError, Param};
use seized_core::command::Change;
use seized_core::external_edit::{
    self as xe, FileType, ImportMode, KEYS_MARKER, NewRecord, ObjectType, Scheme, SubType,
};
use seized_core::format::Choice;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::props::PropertyRegistry;
use seized_core::value::Lang;
use seized_store::project_file::OpenMode;

use crate::state::AppState;

/// The language choice standing for every language of the project (PRJ-065).
pub const ALL_LANGUAGES: &str = "*";

/// What an import did (PRJ-062).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportReport {
    pub changed: usize,
    pub created: usize,
    /// Parts already in the database that adding only left alone.
    pub present: usize,
    pub refused: Vec<String>,
}

impl ImportReport {
    /// The changes of `import`, and what it did.
    fn of(import: xe::Import) -> (Vec<Change>, ImportReport) {
        let report = ImportReport {
            changed: import.changed,
            created: import.created,
            present: import.present,
            refused: import.refused,
        };
        (import.changes, report)
    }
}

/// Reads `file`: its rows and the scheme it reads by, of the object type its rows have.
fn read_file(file: &Path, scheme: Option<&Scheme>) -> Result<(Scheme, Decoded), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let read = decode_file(file, &bytes)?;
    let ty = read
        .rows
        .iter()
        .find_map(|r| r.first().and_then(|c| xe::parse_key(c)))
        .map(|(t, _)| t);
    let scheme = match (scheme, ty) {
        (Some(s), Some(t)) => Scheme {
            object_type: t.code(),
            ..s.clone()
        },
        (Some(s), None) => s.clone(),
        (None, Some(t)) => Scheme::new(t, &[]),
        (None, None) => return Err(format!("{} holds no rows to import", file.display())),
    };
    Ok((scheme, read))
}

/// The record a new row of parts data makes (PRJ-063).
fn new_parts_record(
    doc: &Document,
    root: ObjectId,
    ty: ObjectType,
    record: &NewRecord,
) -> Result<(Object, Vec<Change>), String> {
    use seized_core::parts as pt;
    let name = |n: usize| record.text(ty.name_keys().get(n).copied().unwrap_or_default());
    let (_, insert) = match ty {
        ObjectType::Parts => pt::new_part(doc, root, name(0), name(1))?,
        ObjectType::Addresses => {
            let kind = record
                .values
                .iter()
                .find(|(k, _)| k == pt::ADDRESS_KIND_KEY)
                .and_then(|(_, v)| v.as_int())
                .unwrap_or_default();
            let long = record.text(pt::LONG_NAME_KEY);
            pt::new_address(doc, root, pt::AddressKind::from_code(kind), name(0), long)?
        }
        _ => {
            let key = ty.name_keys().first().copied().unwrap_or_default();
            if name(0).is_empty() {
                return Err("a new record needs a name".into());
            }
            if doc
                .of_class(ty.class())
                .any(|o| o.text(key).trim().eq_ignore_ascii_case(name(0)))
            {
                return Err(format!("{} exists already", name(0)));
            }
            match ty {
                ObjectType::DrillingPatterns => seized_core::drilling::new_pattern(doc, root),
                ObjectType::AccessoryLists => seized_core::part_structure::new_list(doc, root),
                _ => seized_core::part_structure::new_placement(doc, root),
            }
        }
    };
    let Change::Insert(mut o) = insert else {
        return Err("no record was made".into());
    };
    for (k, v) in &record.values {
        // A part's number and variant stand as they were checked.
        if ty != ObjectType::Parts || !ty.name_keys().contains(&k.as_str()) {
            o.props.insert_raw(k, 0, v.clone());
        }
    }
    Ok((o, Vec::new()))
}

/// The extension of the files `scheme` writes: a spreadsheet is what its template is.
fn extension(scheme: &Scheme) -> &'static str {
    let macros = scheme.file_type() == FileType::Xlsx
        && scheme
            .template
            .trim()
            .to_ascii_lowercase()
            .ends_with(".xlsm");
    if macros {
        "xlsm"
    } else {
        scheme.file_type().extension()
    }
}

/// Import mode `code` of the action (AUTO-046).
fn import_mode(code: &str) -> Option<ImportMode> {
    let code: i64 = code.trim().parse().ok()?;
    ImportMode::ALL.iter().copied().find(|m| m.code() == code)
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
            // The second column holds sub-objects' keys where the file has any.
            let lead = 1 + usize::from(keys.get(1).is_some_and(|k| k == xe::SUB_KEYS_MARKER));
            for r in rows {
                let Some(first) = r.first() else { continue };
                let sub = r
                    .get(1)
                    .filter(|_| lead == 2)
                    .filter(|c| xe::parse_sub_key(c).is_some());
                if xe::parse_key(first).is_none() && sub.is_none() {
                    continue;
                }
                out.push_str(&format!("  <row key=\"{}\"", xml_escape(first)));
                if let Some(sub) = sub {
                    out.push_str(&format!(" sub=\"{}\"", xml_escape(sub)));
                }
                out.push_str(">\n");
                for (k, v) in keys.iter().skip(lead).zip(r.iter().skip(lead)) {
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

/// A file read back: its rows, and those the workbook's named import range covers.
#[derive(Debug, Default)]
pub struct Decoded {
    pub rows: Vec<Vec<String>>,
    /// The worksheet they stand on; empty for other files.
    pub sheet: String,
    pub range: Option<(usize, usize)>,
}

/// The rows of a file written by `encode`, by its extension and contents, with a workbook's
/// named import range (PRJ-062).
pub fn decode_file(path: &Path, bytes: &[u8]) -> Result<Decoded, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "xlsx" | "xlsm") {
        return Ok(Decoded {
            rows: decode(path, bytes)?,
            ..Decoded::default()
        });
    }
    // The data stands on the first sheet unless a template's author moved it.
    let mut sheets = seized_io::list_file::read_xlsx_sheets(bytes)?;
    let keyed = |rows: &[Vec<String>]| {
        rows.iter()
            .any(|r| r.first().is_some_and(|c| c == KEYS_MARKER))
    };
    let at = sheets.iter().position(|(_, r)| keyed(r)).unwrap_or(0);
    let (sheet, rows) = sheets.swap_remove(at);
    Ok(Decoded {
        rows,
        sheet,
        range: seized_io::workbook_names::named_rows(bytes, xe::IMPORT_RANGE)?,
    })
}

/// The rows of a file written by `encode`, by its extension and contents.
pub fn decode(path: &Path, bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "xlsx" | "xlsm" => Ok(decode_file(path, bytes)?.rows),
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
        let subs = keys.first().is_some_and(|k| k == xe::SUB_KEYS_MARKER);
        if subs {
            r.push(row.attribute("sub").unwrap_or_default().to_string());
        }
        for k in keys.iter().skip(usize::from(subs)) {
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
        if ty.in_parts() {
            return Err("parts data is exported from parts management".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let pages: Vec<ObjectId> = seized_core::page::pages(doc, &self.page_structure)
            .into_iter()
            .map(|p| p.id())
            .collect();
        let selection = self.selection_set();
        if ty == ObjectType::Pages {
            return Ok(if complete { pages } else { selection.pages });
        }
        let mut all: Vec<&Object> = doc.of_class(ty.class()).filter(|o| ty.covers(o)).collect();
        if !complete {
            all.retain(|o| selection.objects.contains(&o.id));
        }
        let completion = self.completion();
        let tagged = matches!(ty, ObjectType::Functions | ObjectType::Cables);
        all.sort_by_cached_key(|o| {
            let page = seized_core::compare::page_of(doc, o)
                .and_then(|p| pages.iter().position(|q| *q == p))
                .unwrap_or(usize::MAX);
            let tag = if tagged {
                seized_core::device_tag::shown(doc, o, &completion)
            } else {
                String::new()
            };
            (tag, page)
        });
        Ok(all.into_iter().map(|o| o.id).collect())
    }

    /// An informational column's text for `o` (PRJ-058).
    fn external_edit_info(&self, o: &Object, key: &str) -> String {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return String::new();
        };
        let page = || seized_core::page::PageRef(o);
        match key {
            xe::INFO_DT_FULL => seized_core::device_tag::shown(doc, o, &self.completion()),
            xe::INFO_DEFINITION => o.text(seized_core::function::DEFINITION_KEY).to_string(),
            xe::INFO_POSITION => {
                let mut format = seized_core::xref::Settings::from_settings(&self.settings).format;
                format.full_structure = true;
                seized_core::xref::location(doc, o, None, &self.page_structure, &format)
            }
            xe::INFO_SYMBOL => seized_core::component::SymbolRef::of(o)
                .map(|r| format!("{} / {}", r.library, r.number))
                .unwrap_or_default(),
            xe::INFO_FUNCTION_TEXT => {
                let s = seized_core::path_text::Settings::from_settings(&self.settings);
                let text = seized_core::path_text::automatic(doc, o, &s);
                xe::cell(text.as_ref(), &self.source_lang())
            }
            xe::INFO_PAGE_FULL => page().full_name(&self.page_structure),
            xe::INFO_PAGE_TYPE => page().page_type().label().to_string(),
            _ => String::new(),
        }
    }

    /// The languages an export or import takes for `choice` (PRJ-065): the one it names,
    /// the source language for an empty one, every project language for [`ALL_LANGUAGES`].
    fn edit_languages(&self, choice: &str) -> Vec<Lang> {
        let source = self.source_lang();
        match choice.trim() {
            "" => vec![source],
            ALL_LANGUAGES => {
                let mut all = vec![source];
                for l in self.translation_languages() {
                    let l = Lang::new(&l);
                    if !all.contains(&l) {
                        all.push(l);
                    }
                }
                all
            }
            l => vec![Lang::new(l)],
        }
    }

    /// The external editing scheme `name`.
    pub fn external_edit_scheme(&self, name: &str) -> Result<Scheme, String> {
        self.external_edit_schemes
            .get(name)
            .and_then(|s| Scheme::from_values(&s.values))
            .ok_or_else(|| format!("there is no external editing scheme {name}"))
    }

    /// The table of `objects` of `doc` by `scheme` in `langs` (PRJ-060), and its columns.
    fn external_edit_table(
        &self,
        doc: &Document,
        reg: &PropertyRegistry,
        scheme: &Scheme,
        objects: &[ObjectId],
        langs: &[Lang],
    ) -> (Vec<xe::Column>, Vec<Vec<String>>) {
        let ty = scheme.object_type();
        let columns = xe::columns(scheme, reg, langs);
        let source = self.source_lang();
        let label = |c: &xe::Column| property_label(&self.i18n, reg, ty, c);
        let words = xe::Words {
            lang: langs.first().unwrap_or(&source),
            label: &label,
            info: &|o, k| self.external_edit_info(o, k),
            tr: &|t| self.i18n.tr(t).to_string(),
        };
        let rows = xe::export(doc, scheme, &columns, objects, &words);
        (columns, rows)
    }

    /// Exports `objects` of the project by `scheme` in `langs` to `file` (PRJ-060).
    pub fn external_export(
        &self,
        scheme: &Scheme,
        objects: &[ObjectId],
        langs: &[Lang],
        file: &Path,
    ) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let (columns, rows) = self.external_edit_table(&s.doc, &s.registry, scheme, objects, langs);
        self.write_external_file(scheme, &s.registry, &columns, &rows, file)
    }

    /// Writes `rows` (the row naming the columns first, then the header unless the scheme
    /// has none) as `scheme` says: a spreadsheet with a template is filled at `#H#` and
    /// `###`, its columns formatted by the template's format sheet (PRJ-059); every
    /// spreadsheet names the rows an import reads (PRJ-062).
    fn write_external_file(
        &self,
        scheme: &Scheme,
        reg: &PropertyRegistry,
        columns: &[xe::Column],
        rows: &[Vec<String>],
        file: &Path,
    ) -> Result<(), String> {
        use seized_io::workbook_template as wt;
        let spreadsheet = scheme.file_type() == FileType::Xlsx;
        let mut bytes = if spreadsheet && !scheme.template.trim().is_empty() {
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
            // The names of the columns lead the data, so the file reads back alone.
            let labels: Vec<Vec<String>> = std::iter::once(keys.clone())
                .chain(data.iter().cloned())
                .collect();
            let lead = keys.len() - columns.len();
            let formats = std::iter::repeat_n(wt::KEY_FORMAT, lead)
                .chain(columns.iter().map(|c| {
                    if c.changeable(reg, scheme.object_type()) {
                        wt::CHANGEABLE_FORMAT
                    } else {
                        wt::READ_ONLY_FORMAT
                    }
                }))
                .collect();
            wt::fill_with(
                &template,
                &[wt::PageValues {
                    header,
                    labels,
                    formats,
                    header_rows: 1,
                    ..wt::PageValues::default()
                }],
                &[],
                &wt::EXTERNAL_EDITING,
            )?
        } else {
            encode(scheme.file_type(), rows)
        };
        if spreadsheet {
            use seized_io::workbook_names as names;
            let Decoded {
                rows: written,
                sheet,
                ..
            } = decode_file(file, &bytes)?;
            let keyed = |r: &Vec<String>| {
                r.first()
                    .is_some_and(|c| c == KEYS_MARKER || xe::parse_key(c).is_some())
                    || r.get(1).is_some_and(|c| xe::parse_sub_key(c).is_some())
            };
            let first = written.iter().position(keyed);
            let last = written.iter().rposition(keyed);
            if let Some(range) = first.zip(last) {
                bytes = names::name_rows(&bytes, xe::IMPORT_RANGE, &sheet, range)?;
            }
            if scheme.calculate {
                bytes = names::calculate_on_load(&bytes)?;
            }
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Imports `file` into the current project (PRJ-062, PRJ-063): the columns from the
    /// file (else `scheme`'s), changes as one step, new functions unplaced.
    pub fn external_import(
        &mut self,
        file: &Path,
        scheme: Option<&Scheme>,
        lang: &Lang,
    ) -> Result<ImportReport, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let (scheme, read) = read_file(file, scheme)?;
        let ty = scheme.object_type();
        if ty.in_parts() {
            return Err("parts data is imported in parts management".into());
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let create = |doc: &Document, r: &NewRecord| self.new_project_record(doc, p.root, ty, r);
        let import = xe::import(
            &p.session.doc,
            &p.session.registry,
            &scheme,
            &read.rows,
            &xe::Options {
                mode: ImportMode::Both,
                by_name: false,
                range: read.range,
                lang,
                create: &create,
            },
        );
        let (changes, report) = ImportReport::of(import);
        if !changes.is_empty() {
            let label = self.i18n.tr("Import externally edited data").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit(&label, changes)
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

    /// The object a new row of the project's data makes (PRJ-063): a page, or an unplaced
    /// function; what is drawn on a page is not made by a file. The full name and the full
    /// device tag, which are information in every other row, identify a new one where no
    /// column of its own does.
    fn new_project_record(
        &self,
        doc: &Document,
        root: ObjectId,
        ty: ObjectType,
        record: &NewRecord,
    ) -> Result<(Object, Vec<Change>), String> {
        use seized_core::identifier::{Block, PAGE_BLOCKS};
        let syntax = &self.page_structure.syntax;
        match ty {
            ObjectType::Functions | ObjectType::Cables => {
                let mut o = Object::new(seized_core::function::CLASS);
                o.parent = Some(root);
                let tag = record.text(xe::INFO_DT_FULL);
                if !tag.is_empty() {
                    let full = syntax
                        .parse_tag(tag, &Block::ALL)
                        .map_err(|e| format!("{tag}: {e}"))?;
                    for (b, v) in full.blocks {
                        o.props
                            .insert_raw(b.key(), 0, seized_core::value::Value::Text(v));
                    }
                }
                let definition = record.text(xe::INFO_DEFINITION);
                if seized_core::function_definitions::library()
                    .get(definition)
                    .is_some()
                {
                    o.props.insert_raw(
                        seized_core::function::DEFINITION_KEY,
                        0,
                        seized_core::value::Value::Text(definition.to_string()),
                    );
                }
                for (k, v) in &record.values {
                    o.props.insert_raw(k, 0, v.clone());
                }
                Ok((o, Vec::new()))
            }
            ObjectType::Pages => {
                let full = syntax
                    .parse_page(record.text(xe::INFO_PAGE_FULL), &PAGE_BLOCKS)
                    .map_err(|e| e.to_string())?;
                let text = |k: &str| {
                    record
                        .values
                        .iter()
                        .find(|(key, _)| key == k)
                        .and_then(|(_, v)| v.as_text())
                        .map(str::to_string)
                };
                let structure = PAGE_BLOCKS
                    .iter()
                    .map(|b| {
                        let own = full.blocks.iter().find(|(f, _)| f == b);
                        let v = text(b.key()).or_else(|| own.map(|(_, v)| v.clone()));
                        (*b, v.unwrap_or_default())
                    })
                    .collect();
                let shown = record.text(xe::INFO_PAGE_TYPE);
                let page_type = seized_core::PageType::ALL
                    .into_iter()
                    .find(|t| t.label().eq_ignore_ascii_case(shown))
                    .unwrap_or(seized_core::PageType::SchematicMultiLine);
                let spec = seized_core::page::NewPage {
                    name: text("page_name").or(full.page).unwrap_or_default(),
                    page_type,
                    description: None,
                    structure,
                    grid_mm: Some(self.new_page_grid(page_type)),
                    plot_frame: Some(self.settings.text("project.page.plot_frame")),
                    document: None,
                    creator: self.editor(),
                    now: self.env.now(),
                };
                let (id, changes) =
                    seized_core::page::create_page(doc, root, &spec, &self.page_structure)
                        .map_err(|e| e.to_string())?;
                let (mut page, mut rest) = (None, Vec::new());
                for c in changes {
                    match c {
                        Change::Insert(o) if o.id == id => page = Some(o),
                        c => rest.push(c),
                    }
                }
                let mut page = page.ok_or("no page was made")?;
                for (k, v) in &record.values {
                    // Its name and structure were checked above.
                    if k != "page_name" && !PAGE_BLOCKS.iter().any(|b| b.key() == k) {
                        page.props.insert_raw(k, 0, v.clone());
                    }
                }
                Ok((page, rest))
            }
            _ => Err(format!(
                "new {} are drawn on a page, not made by an import",
                ty.name().to_lowercase()
            )),
        }
    }

    /// Exports records of the parts database by `scheme` (PRJ-060): the `selected` ones of
    /// its object type, else all, by name. Returns how many.
    pub fn parts_external_export(
        &mut self,
        scheme: &Scheme,
        selected: Option<&[ObjectId]>,
        langs: &[Lang],
        file: &Path,
    ) -> Result<usize, String> {
        let ty = scheme.object_type();
        if !ty.in_parts() {
            return Err("the scheme does not export parts data".into());
        }
        self.parts_database()?;
        let db = self.parts.as_ref().ok_or("no parts database is open")?;
        let (doc, reg) = (&db.session.doc, &db.session.registry);
        let mut records: Vec<&Object> = doc
            .of_class(ty.class())
            .filter(|o| selected.is_none_or(|s| s.contains(&o.id)))
            .collect();
        records.sort_by_key(|o| ty.name_keys().iter().map(|k| o.text(k)).collect::<Vec<_>>());
        let ids: Vec<ObjectId> = records.iter().map(|o| o.id).collect();
        let (columns, rows) = self.external_edit_table(doc, reg, scheme, &ids, langs);
        self.write_external_file(scheme, reg, &columns, &rows, file)?;
        Ok(ids.len())
    }

    /// Imports `file` into the parts database (PRJ-062, PRJ-065): records identified by
    /// object id or, `by_name`, by name; `mode` decides about new and existing ones;
    /// replacing is complete (an empty cell clears). One step.
    pub fn parts_external_import(
        &mut self,
        file: &Path,
        by_name: bool,
        mode: ImportMode,
        lang: &Lang,
    ) -> Result<ImportReport, String> {
        let (scheme, read) = read_file(file, None)?;
        let ty = scheme.object_type();
        if !ty.in_parts() {
            return Err("project data is imported into the project".into());
        }
        let db = self.parts_database()?;
        let root = db.root;
        let create = |doc: &Document, r: &NewRecord| new_parts_record(doc, root, ty, r);
        let import = xe::import(
            &db.session.doc,
            &db.session.registry,
            &scheme,
            &read.rows,
            &xe::Options {
                mode,
                by_name,
                range: read.range,
                lang,
                create: &create,
            },
        );
        let (changes, report) = ImportReport::of(import);
        if !changes.is_empty() {
            db.session
                .commit("Import parts data", changes)
                .map_err(|e| e.to_string())?;
        }
        // PRJ-062: messages report new records, records present and refused rows.
        let summary = format!(
            "{}: {} record(s) created, {} changed, {} already present, {} refused",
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
            let langs = self.edit_languages(&given("Language").unwrap_or_default());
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
            if ext != extension(&scheme) {
                return Err(ActionError::InvalidArgument(format!(
                    "scheme {name} writes .{} files, not .{ext}",
                    extension(&scheme)
                )));
            }
            self.external_export(&scheme, &objects, &langs, &file)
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

const LANGUAGE_HELP: &str = "The language of multilingual texts; the project's source language without, every project \
                             language with *";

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
        Param::optional("Language", LANGUAGE_HELP, ""),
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
        Param::optional("LANGUAGE", LANGUAGE_HELP, ""),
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
            let langs = s.edit_languages(c.get("LANGUAGE").unwrap_or_default());
            let file = PathBuf::from(c.get("DESTINATION").unwrap_or_default());
            let marked = (c.get("COMPLETEPROJECT") == Some("0")).then(|| {
                s.parts_editor
                    .as_ref()
                    .map(|e| e.marked.clone())
                    .unwrap_or_default()
            });
            let n = s
                .parts_external_export(&scheme, marked.as_deref(), &langs, &file)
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
        Param::optional("LANGUAGE", LANGUAGE_HELP, ""),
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
            let mode = import_mode(c.get("IMPORTMODE").unwrap_or("1"))
                .ok_or_else(|| ActionError::InvalidArgument("IMPORTMODE is 0, 1 or 2".into()))?;
            let by_name = c.get("IDENTIFYBYNAMEINSTEADOFID") == Some("1");
            let lang = s
                .edit_languages(c.get("LANGUAGE").unwrap_or_default())
                .remove(0);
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
        Param::optional("Language", LANGUAGE_HELP, ""),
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
            let lang = s
                .edit_languages(c.get("Language").unwrap_or_default())
                .remove(0);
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
    pub columns: ColumnChooser,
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
            columns: ColumnChooser::default(),
            error: None,
        }
    }

    /// Exports what dialog `d` says and returns the file written.
    fn run_external_edit(&mut self, d: &EditDialog) -> Result<PathBuf, String> {
        let scheme = d.edited.clone().ok_or("Choose a scheme")?;
        let langs = self.edit_languages(&d.language);
        if d.output == OutputType::Reload && !can_reload(&scheme) {
            return Err("Give the scheme the application its files are edited with".into());
        }
        let file = if d.output == OutputType::Reload {
            // The round trip edits a file of its own (the target is not used).
            self.config.root.join("external_edit").join(format!(
                "{}.{}",
                d.scheme.replace(['/', '\\', ':'], "_"),
                extension(&scheme)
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
            self.parts_external_export(&scheme, selected, &langs, &file)?;
        } else {
            let objects = self.external_edit_objects(scheme.object_type(), d.complete)?;
            self.external_export(&scheme, &objects, &langs, &file)?;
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

/// Whether the files of `scheme` can be edited and read back in one step (PRJ-058): a
/// spreadsheet has an application, a text file needs the scheme's.
fn can_reload(scheme: &Scheme) -> bool {
    scheme.file_type() == FileType::Xlsx || !scheme.application.trim().is_empty()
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
                    if t.in_parts() == d.parts {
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
            if sc.file_type() == FileType::Xlsx {
                ui.label("");
                ui.add_enabled(
                    !sc.template.trim().is_empty(),
                    egui::Checkbox::new(
                        &mut sc.calculate,
                        i.tr("Calculate formulas after the export"),
                    ),
                );
                ui.end_row();
            }
        });
    ui.separator();
    ui.strong(i.tr("Data"));
    let reg = if ty.in_parts() {
        state.parts.as_ref().map(|p| p.session.registry.clone())
    } else {
        state.session().map(|s| s.registry.clone())
    }
    .unwrap_or_else(PropertyRegistry::standard);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| available_ui(ui, i, ty, &reg, &mut d.columns, &mut sc.columns));
        ui.vertical(|ui| selected_ui(ui, i, ty, &reg, &mut d.columns.selected, &mut sc.columns));
    });
}

/// The language an export or import takes (PRJ-065): one of the project's, or all of them.
fn language_choice(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    languages: &[Lang],
    chosen: &mut String,
    label: egui::Id,
) {
    let all = i.tr("All project languages").to_string();
    let shown = if chosen == ALL_LANGUAGES {
        all.clone()
    } else {
        chosen.clone()
    };
    egui::ComboBox::from_id_salt("external_edit_language")
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for l in languages {
                ui.selectable_value(chosen, l.0.clone(), &l.0);
            }
            ui.selectable_value(chosen, ALL_LANGUAGES.to_string(), all);
        })
        .response
        .labelled_by(label);
}

/// What the scheme's Data tab chooses columns with (PRJ-064).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ColumnChooser {
    /// The kind of sub-object whose properties are listed; none: the object's own.
    pub source: Option<SubType>,
    /// The sub-object addressed beside its object's properties; 0: each in its own row.
    pub index: usize,
    /// The category listed; empty: every one.
    pub category: String,
    pub find: String,
    /// The available properties marked.
    pub marked: BTreeSet<String>,
    /// The selected columns marked, by place.
    pub selected: BTreeSet<usize>,
}

/// The name of the property or information column `c` shows.
fn property_label(
    i: &crate::i18n::I18n,
    reg: &PropertyRegistry,
    ty: ObjectType,
    c: &xe::Column,
) -> String {
    match xe::info_columns(ty).iter().find(|(k, _)| *k == c.key) {
        Some((_, l)) => i.tr(l).to_string(),
        None => reg
            .get(c.class(ty), &c.key)
            .map_or_else(|| c.key.clone(), |d| d.name.clone()),
    }
}

/// A column's label: its sub-object, then its property.
fn column_label(
    i: &crate::i18n::I18n,
    reg: &PropertyRegistry,
    ty: ObjectType,
    c: &xe::Column,
) -> String {
    let label = property_label(i, reg, ty, c);
    match c.sub {
        Some((t, Some(n))) => format!("{} [{n}] / {label}", i.tr(t.name())),
        Some((t, None)) => format!("{} / {label}", i.tr(t.name())),
        None => label,
    }
}

/// The properties a scheme can take as columns.
fn available_ui(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    ty: ObjectType,
    reg: &PropertyRegistry,
    c: &mut ColumnChooser,
    columns: &mut Vec<String>,
) {
    ui.label(i.tr("Available format elements"));
    c.source = c.source.filter(|t| ty.subs().contains(t));
    if !ty.subs().is_empty() {
        let before = c.source;
        let name = |t: Option<SubType>| i.tr(t.map_or(ty.name(), SubType::name)).to_string();
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Source object"));
            egui::ComboBox::from_id_salt("external_edit_source")
                .selected_text(name(c.source))
                .show_ui(ui, |ui| {
                    for t in std::iter::once(None).chain(ty.subs().iter().copied().map(Some)) {
                        ui.selectable_value(&mut c.source, t, name(t));
                    }
                })
                .response
                .labelled_by(l.id);
        });
        if c.source != before {
            c.marked.clear();
            c.category.clear();
        }
        if c.source.is_some() {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Number"));
                ui.add(egui::DragValue::new(&mut c.index).range(0..=999))
                    .labelled_by(l.id)
                    .on_hover_text(i.tr(
                        "0 gives each its own row below its object, another number puts that one beside the object's own properties",
                    ));
            });
        }
    }
    let class = c.source.map_or(ty.class(), |t| t.rows().class);
    let categories: BTreeSet<&str> = reg.listed(class).map(|d| d.category.as_str()).collect();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Category"));
        let shown = if c.category.is_empty() {
            i.tr("(All)").to_string()
        } else {
            i.tr(&c.category).to_string()
        };
        egui::ComboBox::from_id_salt("external_edit_category")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut c.category, String::new(), i.tr("(All)"));
                for k in categories {
                    ui.selectable_value(&mut c.category, k.to_string(), i.tr(k));
                }
            })
            .response
            .labelled_by(l.id);
    });
    let l = ui.label(i.tr("Find"));
    ui.text_edit_singleline(&mut c.find).labelled_by(l.id);
    let find = c.find.to_lowercase();
    let column = |key: &str| {
        xe::Column {
            sub: c.source.map(|t| (t, (c.index > 0).then_some(c.index))),
            key: key.to_string(),
            lang: None,
        }
        .to_string()
    };
    let info = xe::info_columns(ty)
        .iter()
        .filter(|_| c.source.is_none() && c.category.is_empty())
        .map(|(k, l)| (k.to_string(), i.tr(l).to_string()));
    let available: Vec<(String, String)> = info
        .chain(
            reg.listed(class)
                .filter(|d| c.category.is_empty() || d.category == c.category)
                .map(|d| (d.key.clone(), d.name.clone())),
        )
        .filter(|(k, l)| {
            !columns.contains(&column(k)) && (find.is_empty() || l.to_lowercase().contains(&find))
        })
        .collect();
    let mut add = Vec::new();
    egui::ScrollArea::vertical()
        .id_salt("external_edit_available")
        .max_height(220.0)
        .show(ui, |ui| {
            for (k, l) in &available {
                let r = ui
                    .selectable_label(c.marked.contains(k), l)
                    .on_hover_text(k);
                if r.double_clicked() {
                    add.push(k.clone());
                } else if r.clicked() && !c.marked.remove(k) {
                    c.marked.insert(k.clone());
                }
            }
        });
    if ui
        .add_enabled(!c.marked.is_empty(), egui::Button::new(i.tr("Add")))
        .clicked()
    {
        // In the list's order, whatever order they were marked in.
        add.extend(
            available
                .iter()
                .filter(|(k, _)| c.marked.contains(k))
                .map(|(k, _)| k.clone()),
        );
    }
    if !add.is_empty() {
        columns.extend(add.iter().map(|k| column(k)));
        c.marked.clear();
    }
}

/// Where a scheme's marked columns go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Move {
    First,
    Up,
    Down,
    Last,
    Exchange,
    Remove,
}

/// Moves the `marked` places of `columns`, which stay marked.
fn move_columns(columns: &mut Vec<String>, marked: &mut BTreeSet<usize>, to: Move) {
    marked.retain(|n| *n < columns.len());
    let is_marked = |n: usize| marked.contains(&n);
    let mut order: Vec<usize> = (0..columns.len()).collect();
    match to {
        Move::First => order.sort_by_key(|n| !is_marked(*n)),
        Move::Last => order.sort_by_key(|n| is_marked(*n)),
        Move::Up => {
            for k in 1..order.len() {
                if is_marked(order[k]) && !is_marked(order[k - 1]) {
                    order.swap(k, k - 1);
                }
            }
        }
        Move::Down => {
            for k in (1..order.len()).rev() {
                if is_marked(order[k - 1]) && !is_marked(order[k]) {
                    order.swap(k, k - 1);
                }
            }
        }
        Move::Exchange => {
            if let (2, Some(a), Some(b)) = (marked.len(), marked.first(), marked.last()) {
                order.swap(*a, *b);
            }
        }
        Move::Remove => order.retain(|n| !is_marked(*n)),
    }
    let places = (0..order.len()).filter(|k| is_marked(order[*k])).collect();
    *columns = order.iter().map(|n| columns[*n].clone()).collect();
    *marked = places;
}

/// The columns a scheme has, in output order.
fn selected_ui(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    ty: ObjectType,
    reg: &PropertyRegistry,
    marked: &mut BTreeSet<usize>,
    columns: &mut Vec<String>,
) {
    ui.label(i.tr("Selected format elements"));
    ui.horizontal_wrapped(|ui| {
        for (label, to) in [
            ("To beginning", Move::First),
            ("Up", Move::Up),
            ("Down", Move::Down),
            ("To end", Move::Last),
            ("Exchange", Move::Exchange),
            ("Remove", Move::Remove),
        ] {
            let on = match to {
                Move::Exchange => marked.len() == 2,
                _ => !marked.is_empty(),
            };
            if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
                move_columns(columns, marked, to);
            }
        }
    });
    egui::Grid::new("external_edit_selected")
        .striped(true)
        .num_columns(2)
        .show(ui, |ui| {
            ui.strong(i.tr("Name"));
            ui.strong(i.tr("Changeable"));
            ui.end_row();
            for (n, text) in columns.iter().enumerate() {
                let c = xe::Column::parse(text);
                let label = column_label(i, reg, ty, &c);
                let r = ui
                    .selectable_label(marked.contains(&n), label)
                    .on_hover_text(text);
                if r.clicked() && !marked.remove(&n) {
                    marked.insert(n);
                }
                ui.label(i.tr(if c.changeable(reg, ty) { "Yes" } else { "No" }));
                ui.end_row();
            }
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
                let lang = state.edit_languages(&d.language).remove(0);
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
                .filter(|(_, t)| t.in_parts() == d.parts)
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
            language_choice(
                ui,
                i,
                &state.edit_languages(ALL_LANGUAGES),
                &mut d.language,
                l.id,
            );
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
                let reload = d.edited.as_ref().is_some_and(can_reload);
                if !reload && d.output == OutputType::Reload {
                    d.output = OutputType::Export;
                }
                let r = ui.add_enabled(
                    reload,
                    egui::RadioButton::new(
                        d.output == OutputType::Reload,
                        i.tr("Edit in external application and reload"),
                    ),
                );
                if r.clicked() {
                    // The round trip has a file of its own.
                    d.output = OutputType::Reload;
                    d.target.clear();
                }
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
    for m in ImportMode::ALL {
        ui.radio_value(&mut d.mode, *m, i.tr(m.name()));
    }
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
        s.external_export(&scheme, &objects, &[s.source_lang()], &file)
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
        s.external_export(&scheme, &objects, &[s.source_lang()], &file)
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

    #[test]
    fn a_new_page_row_makes_the_page_its_full_name_says() {
        // PRJ-063: a copied row keyed 13/0; the name it has already is refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::Overview, "First", "", "")
            .unwrap();
        let scheme = s.external_edit_scheme("Pages").unwrap();
        let objects = s.external_edit_objects(ObjectType::Pages, true).unwrap();
        let file = tmp.path().join("pages.txt");
        let lang = s.source_lang();
        let text = Scheme {
            file_type: FileType::Text.code(),
            ..scheme
        };
        s.external_export(&text, &objects, std::slice::from_ref(&lang), &file)
            .unwrap();
        let mut rows = decode(&file, &std::fs::read(&file).unwrap()).unwrap();
        let mut copy = rows.last().unwrap().clone();
        copy[0] = "13/0".into();
        rows.push(copy.clone());
        copy[1] = "/2".into();
        copy[3] = "Second".into();
        rows.push(copy);
        std::fs::write(&file, encode(FileType::Text, &rows)).unwrap();
        let r = s.external_import(&file, None, &lang).unwrap();
        assert_eq!((r.created, r.refused.len()), (1, 1), "{:?}", r.refused);
        let doc = &s.session().unwrap().doc;
        let pages = seized_core::page::pages(doc, &s.page_structure);
        let second = pages.last().unwrap();
        assert_eq!(second.full_name(&s.page_structure), "/2");
        assert_eq!(second.page_type(), seized_core::PageType::Overview);
        let text = second.0.get("page_description");
        assert_eq!(xe::cell(text, &lang), "Second");
    }

    #[test]
    fn all_languages_go_out_in_columns_of_their_own() {
        // PRJ-065: only the languages imported are replaced.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(
            seized_core::translation::LANGUAGES_SETTING,
            seized_core::value::Value::Text("en_US,de_DE".into()),
        )
        .unwrap();
        let page = s
            .create_page("1", seized_core::PageType::Overview, "First", "", "")
            .unwrap();
        let scheme = s.external_edit_scheme("Pages").unwrap();
        let langs = s.edit_languages(ALL_LANGUAGES);
        assert!(langs.len() > 1, "{langs:?}");
        let file = tmp.path().join("pages.xlsx");
        s.external_export(&scheme, &[page], &langs, &file).unwrap();
        let mut rows = decode(&file, &std::fs::read(&file).unwrap()).unwrap();
        let key = xe::key(ObjectType::Pages, Some(page));
        edit_cell(&mut rows, "page_description@de_DE", &key, "Erste");
        std::fs::write(&file, encode(FileType::Xlsx, &rows)).unwrap();
        s.external_import(&file, None, &langs[0]).unwrap();
        let o = s.session().unwrap().doc.get(page).unwrap();
        let text = o.get("page_description").and_then(|v| v.as_ml()).unwrap();
        assert_eq!(text.get_exact(&Lang::new("de_DE")), Some("Erste"));
        assert_eq!(text.get_exact(&langs[0]), Some("First"));
    }

    #[test]
    fn a_workbook_names_the_rows_an_import_reads() {
        // PRJ-062: a row put below the named range is refused, saying so.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::Overview, "", "", "")
            .unwrap();
        let mut scheme = s.external_edit_scheme("Pages").unwrap();
        scheme.calculate = true;
        let file = tmp.path().join("pages.xlsx");
        let lang = s.source_lang();
        s.external_export(&scheme, &[page], std::slice::from_ref(&lang), &file)
            .unwrap();
        let bytes = std::fs::read(&file).unwrap();
        assert_eq!(decode_file(&file, &bytes).unwrap().range, Some((0, 2)));
        let mut rows = decode(&file, &bytes).unwrap();
        rows.push(vec!["13/0".into(), "/2".into()]);
        let book = seized_io::workbook_names::name_rows(
            &encode(FileType::Xlsx, &rows),
            xe::IMPORT_RANGE,
            "Data",
            (0, 2),
        )
        .unwrap();
        std::fs::write(&file, book).unwrap();
        let r = s.external_import(&file, None, &lang).unwrap();
        assert_eq!((r.created, r.refused.len()), (0, 1), "{:?}", r.refused);
    }

    #[test]
    fn marked_columns_move_together() {
        let start: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        for (to, columns, places) in [
            (Move::First, "bdac", vec![0, 1]),
            (Move::Last, "acbd", vec![2, 3]),
            (Move::Up, "badc", vec![0, 2]),
            (Move::Down, "acbd", vec![2, 3]),
            (Move::Exchange, "adcb", vec![1, 3]),
            (Move::Remove, "ac", vec![]),
        ] {
            let mut c = start.clone();
            let mut marked = BTreeSet::from([1, 3]);
            move_columns(&mut c, &mut marked, to);
            assert_eq!(c.concat(), columns, "{to:?}");
            assert_eq!(marked.into_iter().collect::<Vec<_>>(), places, "{to:?}");
        }
    }
}
