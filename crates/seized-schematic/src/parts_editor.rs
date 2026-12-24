//! The parts editor (T5.2; spec PART-004…010, PART-018): the central parts database's records
//! in a tree, a list or both, filtered and searched, created, copied and deleted, and edited on
//! a Properties tab with the property grid of the project's objects.
//!
//! Every change is a commit to the database's own [`Session`](seized_core::command::Session),
//! which writes through to the file and keeps the part rules (ADR-0064); Apply therefore has
//! nothing left to save.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::format::Choice;
use seized_core::function_template;
use seized_core::object::{Object, ObjectId};
use seized_core::part_data;
use seized_core::part_structure;
use seized_core::part_translation;
use seized_core::parts::{self, AddressKind, Part, Portion};
use seized_core::parts_tree::{self, Built, MainNode, Node, Records, TreeConfig};
use seized_core::props::PropertyDef;
use seized_core::scheme::SchemeSet;
use seized_core::value::{Lang, MlText, Value, ValueType};

use seized_store::parts_store::Format;

use crate::filter_ui::FilterTarget;
use crate::i18n::I18n;
use crate::property_panel::{GridDoc, Mode};
use crate::state::AppState;

/// The scheme group of the parts editor's filters (PART-007).
pub const FILTER_GROUP: &str = "filter.parts";
/// The scheme group of tree configurations (PART-006) and the value holding one.
pub const TREE_GROUP: &str = "parts.tree";
const TREE_KEY: &str = "config";
pub const TREE_SETTING: &str = "user.parts.tree_configuration";
/// "Expand tree with linked objects" (PART-004).
pub const LINKED_SETTING: &str = "user.parts.tree_linked_objects";
pub const FIND_SETTING: &str = "user.parts.find_properties";
/// UI-036: the search property schemes, user schemes of the properties Find looks in.
pub const FIND_SCHEMES: &str = "user.parts.find_schemes";
const FIND_SCHEME_KEY: &str = "properties";

/// The search property schemes with Default: the installation's properties (UI-036).
pub fn default_find_schemes() -> SchemeSet {
    SchemeSet::new(
        FIND_SCHEMES,
        BTreeMap::from([(
            FIND_SCHEME_KEY.to_string(),
            Value::Text(seized_core::parts_tree::FIND_KEYS.join(",")),
        )]),
    )
}
pub const OVERVIEW_SETTING: &str = "user.parts.overview_properties";
const TOGETHER_SETTING: &str = "user.parts.edit_variants_together";
/// The scheme group of preselection lists (FUN-042), project schemes, and the value
/// holding a list's parts as `number<TAB>variant` lines.
pub const PRESELECTION_GROUP: &str = "parts.preselection";
const PRESELECTION_KEY: &str = "parts";
/// The project's active preselection list (FUN-042).
pub const PRESELECTION_SETTING: &str = "project.parts.preselection";
/// The user's pre-filter (PART-034): a parts filter every chooser applies.
pub const PREFILTER_SETTING: &str = "user.parts.prefilter";
pub const PREFILTER_IN_EDITOR_SETTING: &str = "user.parts.prefilter_in_editor";
/// At most this many parts are compared (FUN-049).
pub const COMPARE_LIMIT: usize = 10;

/// The preselection lists with an empty Default.
pub fn default_preselections() -> SchemeSet {
    SchemeSet::new(
        PRESELECTION_GROUP,
        BTreeMap::from([(PRESELECTION_KEY.to_string(), Value::Text(String::new()))]),
    )
}

/// What a view of the parts passes (PART-007, PART-034, FUN-042), worked out once per
/// frame.
struct Pass {
    fmt: seized_core::value::DisplayFormat,
    keys: Vec<String>,
    /// NEWS-006: Find looks in every language.
    all_languages: bool,
    pattern: Option<seized_core::find::Pattern>,
    prefilter: Option<seized_core::filter::Filter>,
    preselection: Option<Vec<(String, String)>>,
    /// PART-007: only parts with check-run messages.
    faulty: Option<std::collections::BTreeSet<ObjectId>>,
    /// PART-026: a part chooser never offers supplemental parts.
    choosing: bool,
}

impl Pass {
    fn passes(&self, filter: &crate::filter_ui::FilterChoice, o: &Object) -> bool {
        let part = o.class == parts::CLASS;
        (!part || filter.passes(o, &self.fmt))
            && (!part
                || self
                    .prefilter
                    .as_ref()
                    .is_none_or(|f| f.matches(o, &self.fmt)))
            && (!part
                || self.preselection.as_ref().is_none_or(|l| {
                    l.iter()
                        .any(|(n, v)| n == Part(o).number() && v == Part(o).variant())
                }))
            && (!part || self.faulty.as_ref().is_none_or(|f| f.contains(&o.id)))
            && !(part && self.choosing && parts::is_supplemental(o))
            && self
                .pattern
                .as_ref()
                .is_none_or(|p| parts_tree::found(o, &self.keys, p, &self.fmt, self.all_languages))
    }
}

/// The tree configurations with the built-in one as Default.
pub fn default_tree_schemes() -> SchemeSet {
    SchemeSet::new(TREE_GROUP, tree_values(&TreeConfig::default()))
}

fn tree_values(cfg: &TreeConfig) -> BTreeMap<String, Value> {
    BTreeMap::from([(
        TREE_KEY.to_string(),
        Value::Text(serde_json::to_string(cfg).expect("a tree configuration serializes")),
    )])
}

/// How the navigation pane shows the records (PART-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Tree,
    /// Every part, never an address.
    List,
    /// The tree, with the parts of the selected node listed below it.
    Combination,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Properties,
    /// Key properties read-only, with the image and macro tiles (PART-017).
    Overview,
    /// The variant's device definition (PART-021, FUN-020).
    Templates,
    /// A connection point pattern's points (PART-028).
    Points,
    /// The variant's user-defined properties (PART-020).
    UserProperties,
    /// A part's accessories (PART-022).
    Accessories,
    /// An assembly's or module's positions (PART-023, PART-024).
    Positions,
    /// An accessory list's parts (PART-022).
    Entries,
    /// An accessory placement's rows (PART-022).
    Placement,
    /// A part's safety-related values per use case (PART-030).
    SafetyValues,
    /// A variant's drilling patterns (PART-027).
    Manufacturing,
    /// A drilling pattern's cut-outs (PART-027).
    Cutouts,
    /// The mechanics tables of enclosures, housings and busbar adapters (PART-031).
    Doors,
    MountingPanels,
    MountingRails,
    KeepOutAreas,
    /// The check-run messages of the selected parts, of all on a main node (PART-018).
    Messages,
    Info,
}

/// What is selected in the navigation pane.
#[derive(Debug, Clone, PartialEq)]
pub enum Sel {
    /// A main node, by its index in the configuration.
    Main(usize),
    /// A grouping node: its main node and the (property, value) of each level down to it.
    Group {
        main: usize,
        path: Vec<(String, Option<Value>)>,
    },
    /// A part number node.
    Part(String),
    /// A variant or an address.
    Record(ObjectId),
}

/// The Paste data dialog (PART-009).
#[derive(Debug, Clone, PartialEq)]
pub struct PasteData {
    pub chosen: Vec<bool>,
    /// Function templates go below the target's own instead of replacing them.
    pub keep_templates: bool,
    /// The product groups differ: asked before pasting.
    pub confirm: bool,
}

/// The preselection lists dialog (FUN-042).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PreselectionDialog {
    pub scheme: String,
    pub name: String,
    pub entries: Vec<(String, String)>,
    pub error: Option<String>,
}

fn preselection_entries(values: &BTreeMap<String, Value>) -> Vec<(String, String)> {
    values
        .get(PRESELECTION_KEY)
        .and_then(Value::as_text)
        .unwrap_or("")
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (n, v) = l.split_once('\t').unwrap_or((l, ""));
            (n.to_string(), v.to_string())
        })
        .collect()
}

fn preselection_values(entries: &[(String, String)]) -> BTreeMap<String, Value> {
    let text = entries
        .iter()
        .map(|(n, v)| format!("{n}\t{v}"))
        .collect::<Vec<_>>()
        .join("\n");
    BTreeMap::from([(PRESELECTION_KEY.to_string(), Value::Text(text))])
}

/// The tree configuration dialog (PART-006).
#[derive(Debug, Clone, PartialEq)]
pub struct TreeDialog {
    pub scheme: String,
    pub config: TreeConfig,
    /// The name typed for New and Copy.
    pub name: String,
    /// The main node being edited.
    pub editing: Option<usize>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartsEditor {
    pub view: View,
    pub sel: Option<Sel>,
    /// Further records chosen with Ctrl (several targets of Paste data, Copy, Delete).
    pub marked: Vec<ObjectId>,
    pub tab: Tab,
    pub mode: Mode,
    pub prop_find: String,
    /// The Properties tab groups its rows by category (tree) or lists them.
    pub prop_tree: bool,
    /// The Find field, and the term confirmed with Enter (PART-007).
    pub find: String,
    pub found: Option<String>,
    /// The parts "List with preselection" shows (PART-005).
    pub list_only: Option<Vec<ObjectId>>,
    /// The variants copied.
    pub clipboard: Vec<ObjectId>,
    pub paste_data: Option<PasteData>,
    /// The designation typed for New variant.
    pub new_variant: Option<String>,
    pub tree_dialog: Option<TreeDialog>,
    /// Configuring the properties Find searches.
    pub find_config: Option<Vec<String>>,
    /// Configuring the Overview tab's properties.
    pub overview_config: Option<Vec<String>>,
    /// The function template selected on its tab.
    pub template: Option<ObjectId>,
    /// The row index selected while several records are edited as a block (EDT-044).
    pub block_row: Option<usize>,
    /// Choosing the definition of a new template for this part variant.
    pub defining: Option<(ObjectId, crate::function_definitions_ui::DefinitionsDialog)>,
    /// Optimize database asks first, naming these properties (PART-005).
    pub optimize: Option<Vec<String>>,
    pub message: Option<String>,
    /// Choosing parts without the right to change them (FUN-049): the commands that create,
    /// paste or delete are off.
    pub read_only: bool,
    /// A part chooser (FUN-049): pre-filtering and the preselection list apply.
    pub choosing: bool,
    /// The variants marked for comparison, at most ten (FUN-049).
    pub compare: Vec<ObjectId>,
    /// The preselection lists dialog, open.
    pub preselections: Option<PreselectionDialog>,
    /// The connection categories dialog, open (PART-029).
    pub categories: Option<CategoriesDialog>,
    pub processing: Option<crate::part_lists_ui::ProcessingDialog>,
    /// The editor fills the window (NEWS-006).
    pub maximized: bool,
    /// How high the editor's window lets the tree, the list and the properties be; none in
    /// a chooser.
    pub window_height: Option<f32>,
    /// Multilingual input of a part text, open (PART-035).
    pub multilingual: Option<MultilingualInput>,
    /// The parts translation settings dialog, open (PART-035).
    pub translation: Option<TranslationDialog>,
    /// The scheme the User-defined properties tab assigns (PART-020).
    pub property_scheme: String,
    /// The property the tab's New adds.
    pub add_property: String,
    /// The property schemes dialog, open (PART-020).
    pub property_schemes: Option<crate::part_properties_ui::SchemesDialog>,
    /// Migrate free properties, open (PART-020).
    pub migrate: Option<crate::part_properties_ui::MigrateDialog>,
    /// The export and import dialogs, open (PART-036).
    pub export: Option<crate::parts_exchange_ui::ExportDialog>,
    pub import: Option<crate::parts_exchange_ui::ImportDialog>,
    /// The part comparison, open (PART-032).
    pub comparison: Option<crate::part_compare_ui::CompareDialog>,
    /// The comparison's Select part confirmed the chooser with the selected part.
    pub confirmed: bool,
    /// The property write protection dialog, open (PART-033).
    pub protection: Option<crate::part_protection_ui::ProtectionDialog>,
    /// The Run check dialog on part master data (PART-019).
    pub check: Option<crate::check_ui::RunDialog>,
    /// PART-007: the views show only parts with check-run messages.
    pub only_faulty: bool,
    /// The parts with check-run messages, marked in the tree (PART-019), as of this frame.
    pub faulty: std::collections::BTreeSet<ObjectId>,
    /// Assign function templates asking for confirmation (PART-021): the part variants.
    pub assign_templates: Option<Vec<ObjectId>>,
}

impl PartsEditor {
    /// A part chooser, without the right to change parts (FUN-049).
    pub fn chooser() -> PartsEditor {
        PartsEditor {
            read_only: true,
            choosing: true,
            prop_tree: true,
            ..PartsEditor::default()
        }
    }
}

/// Multilingual input (PART-035): a part's translatable text, per slot one row per language.
#[derive(Debug, Clone, PartialEq)]
pub struct MultilingualInput {
    pub part: ObjectId,
    pub key: String,
    pub name: String,
    pub slots: Vec<(u16, Vec<(Lang, String)>)>,
}

/// The parts translation settings dialog (PART-035).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TranslationDialog {
    /// The language typed for Add.
    pub language: String,
    pub error: Option<String>,
}

/// The connection categories dialog (PART-029): the built-in list, then the user's own
/// entries, which it adds and deletes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CategoriesDialog {
    /// The name typed for New.
    pub name: String,
    pub selected: Option<String>,
    pub error: Option<String>,
}

impl AppState {
    /// The user's parts translation settings (PART-035).
    pub fn part_translation(&self) -> part_translation::Settings {
        part_translation::Settings::of(
            &self.settings.text(part_translation::LANGUAGES_SETTING),
            &self.settings.text(part_translation::SOURCE_SETTING),
            &self.settings.text(part_translation::PROPERTIES_SETTING),
            &self.lang,
        )
    }

    /// Multilingual input of `key` on `part` (PART-035), one block per slot the Properties
    /// tab lists; none when the property is not translated.
    pub fn multilingual_input(
        &self,
        part: ObjectId,
        def: &PropertyDef,
        slots: &[u16],
    ) -> Option<MultilingualInput> {
        let t = self.part_translation();
        if !t.translatable(&def.key) || def.value_type != ValueType::MlText {
            return None;
        }
        let o = self.parts.as_ref()?.session.doc.get(part)?;
        let slots = slots
            .iter()
            .map(|slot| {
                let v = match o.props.get(&def.key, *slot) {
                    Some(Value::MlText(m)) => m.clone(),
                    _ => MlText::default(),
                };
                (*slot, part_translation::input_rows(&v, &t))
            })
            .collect();
        Some(MultilingualInput {
            part,
            key: def.key.clone(),
            name: def.name.clone(),
            slots,
        })
    }

    /// Stores what Multilingual input holds, one step.
    pub fn store_multilingual(&mut self, m: &MultilingualInput) -> Result<(), String> {
        let changes = m
            .slots
            .iter()
            .map(|(slot, rows)| {
                let v = part_translation::from_rows(rows);
                seized_core::command::Change::SetProp {
                    id: m.part,
                    key: m.key.clone(),
                    slot: *slot,
                    value: (!v.is_empty()).then_some(Value::MlText(v)),
                }
            })
            .collect();
        let db = self.parts_database()?;
        db.session
            .commit("Multilingual input", changes)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Translates the texts of `parts` from the dictionary (TRN-022, TRN-025): the parts'
    /// translatable properties, by the project-independent settings. Returns how many texts
    /// changed.
    pub fn translate_parts(&mut self, parts: &[ObjectId]) -> Result<usize, String> {
        let config = seized_core::translation::Config::of_parts(&self.settings, &self.lang);
        if config.targets.is_empty() {
            return Err("Add translation languages in the parts translation settings".into());
        }
        let mut langs = config.targets.clone();
        langs.push(config.source.clone());
        self.check_languages(&langs)?;
        let mut t = seized_core::translation::Translator::new(&self.dictionary()?.dict, config);
        let db = self.parts_database()?;
        let changes = t.run(&db.session.doc, &db.session.registry, parts.iter().copied());
        let n = changes.len();
        if n > 0 {
            db.session
                .commit("Translate", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    /// The keywords found for the source text of Multilingual input's first slot (TRN-027,
    /// PART-035): those beginning with it, with their comments.
    pub fn part_found_words(
        &mut self,
        m: &MultilingualInput,
    ) -> Vec<seized_core::dictionary::Keyword> {
        let source = self.part_translation().source;
        let text = m
            .slots
            .first()
            .and_then(|(_, rows)| rows.iter().find(|(l, _)| *l == source))
            .map(|(_, t)| t.clone())
            .unwrap_or_default();
        match self.dictionary() {
            Ok(d) => seized_core::dictionary::found_words(&d.dict, &source.0, &text)
                .into_iter()
                .take(20)
                .cloned()
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Remove translations (PART-035): `key` of `parts` keeps its source text alone.
    pub fn remove_part_translations(
        &mut self,
        parts: &[ObjectId],
        key: &str,
        slots: &[u16],
    ) -> Result<(), String> {
        let source = self.part_translation().source;
        let db = self.parts_database()?;
        let doc = &db.session.doc;
        let changes: Vec<_> = parts
            .iter()
            .filter_map(|id| doc.get(*id))
            .flat_map(|o| {
                slots
                    .iter()
                    .filter_map(|slot| match o.props.get(key, *slot) {
                        Some(Value::MlText(m)) if part_translation::dependent(m) => {
                            Some(seized_core::command::Change::SetProp {
                                id: o.id,
                                key: key.into(),
                                slot: *slot,
                                value: Some(Value::MlText(seized_core::translation::neutral(
                                    m, &source.0,
                                ))),
                            })
                        }
                        _ => None,
                    })
            })
            .collect();
        if changes.is_empty() {
            return Ok(());
        }
        db.session
            .commit("Remove translations", changes)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Opens the parts editor on the central parts database (PART-004).
    pub fn open_parts_editor(&mut self) -> Result<(), String> {
        self.in_parts_management(Self::open_managed_parts)
    }

    fn open_managed_parts(&mut self) -> Result<(), String> {
        if self.parts.is_none() && self.parts_server_incomplete() {
            // PART-003: a server login's password is asked for again after a restart.
            self.dialog = Some(crate::state::Dialog::SqlServer(self.sql_server_dialog()));
            return Ok(());
        }
        self.parts_database()?;
        if self.parts_editor.is_none() {
            // NEWS-001: an older database asks to be upgraded first.
            if self.parts_format == Format::Older {
                self.parts_upgrade_prompt = true;
            } else {
                self.show_parts_editor();
            }
        }
        Ok(())
    }

    fn show_parts_editor(&mut self) {
        self.mark_parts_editing();
        self.parts_editor = Some(PartsEditor {
            prop_tree: true,
            // ADR-0117: parts are master data; without the right they are only looked at.
            // NEWS-001: so is a database of another format.
            // CLD-065: and so is a library collection.
            read_only: !self.may(seized_core::rights::EDIT_MASTER_DATA)
                || !self.may(&seized_core::rights::window(crate::rights_ui::PARTS_WINDOW))
                || self.parts_format != Format::Current
                || self.parts_from_library(),
            ..Default::default()
        });
    }

    /// The answer to the upgrade question (NEWS-001): Yes upgrades the database, keeping a
    /// back-up of the old file, and opens it for editing; No opens it for viewing only.
    pub fn answer_parts_upgrade(&mut self, upgrade: bool) -> Result<(), String> {
        self.in_parts_management(|s| s.upgrade_managed_parts(upgrade))
    }

    fn upgrade_managed_parts(&mut self, upgrade: bool) -> Result<(), String> {
        self.parts_upgrade_prompt = false;
        if upgrade {
            let backup = self.upgrade_parts_database()?;
            self.status = format!(
                "{} {}",
                self.i18n
                    .tr("Parts database upgraded; the old file is kept as"),
                backup.display()
            );
            self.parts_database()?;
        }
        self.show_parts_editor();
        Ok(())
    }

    /// The tree configuration in use (PART-006); the built-in one when the scheme is gone or
    /// unreadable.
    pub fn parts_tree_config(&self) -> TreeConfig {
        let mut cfg: TreeConfig = self
            .parts_trees
            .get(&self.settings.text(TREE_SETTING))
            .and_then(|s| s.values.get(TREE_KEY))
            .and_then(Value::as_text)
            .and_then(|t| serde_json::from_str(t).ok())
            .unwrap_or_default();
        // PART-004: "expand tree with linked objects" is the user's option.
        cfg.linked = self.settings.bool(LINKED_SETTING);
        cfg
    }

    /// The properties Find searches (PART-007).
    pub fn parts_find_keys(&self) -> Vec<String> {
        self.key_list_setting(FIND_SETTING)
    }

    /// The keys a comma-separated list setting holds.
    fn key_list_setting(&self, setting: &str) -> Vec<String> {
        self.settings
            .text(setting)
            .split(',')
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(String::from)
            .collect()
    }

    /// The pre-filter in force for `ed` (PART-034): in every chooser, in the editor too when
    /// the user says so.
    pub fn parts_prefilter(&self, ed: &PartsEditor) -> Option<seized_core::filter::Filter> {
        if !ed.choosing && !self.settings.bool(PREFILTER_IN_EDITOR_SETTING) {
            return None;
        }
        let name = self.settings.text(PREFILTER_SETTING);
        let s = self.parts_filter.schemes.get(&name)?;
        seized_core::filter::Filter::from_values(&s.values).ok()
    }

    /// Find in the parts editor (PART-007): the text narrows tree and list; when nothing is
    /// found here and the portal is offered, the search continues there with the text as
    /// typed. Returns the portal's hits when it was asked.
    pub fn parts_find(
        &mut self,
        ed: &mut PartsEditor,
        text: &str,
    ) -> Result<Option<usize>, String> {
        let t = text.trim();
        ed.found = (!t.is_empty()).then(|| t.to_string());
        if t.is_empty() || !self.parts_list(ed).is_empty() {
            return Ok(None);
        }
        if !self.portal_offered(ed) {
            return Ok(None);
        }
        self.open_portal_search(t).map(Some)
    }

    /// Whether the editor or chooser `ed` offers the catalog portal (PART-034, NEWS-006).
    fn portal_offered(&self, ed: &PartsEditor) -> bool {
        if ed.choosing {
            self.part_selection_portal_icon()
        } else {
            self.portal_allowed == Some(true)
                && crate::cloud_ui::load_connection(&self.config.root).is_some()
        }
    }

    /// The parts of the project's active preselection list (FUN-042); none when no list is
    /// active.
    pub fn parts_preselection(&self) -> Option<Vec<(String, String)>> {
        let name = self.settings.text(PRESELECTION_SETTING);
        if name.is_empty() {
            return None;
        }
        let s = self.preselections.get(&name)?;
        Some(preselection_entries(&s.values))
    }

    fn parts_pass(&self, ed: &PartsEditor) -> Pass {
        Pass {
            fmt: self.display_format(),
            keys: self.parts_find_keys(),
            all_languages: self.settings.bool(parts_tree::ALL_LANGUAGES_SETTING),
            pattern: ed
                .found
                .as_deref()
                .map(|t| seized_core::find::Pattern::new(t, false, false)),
            prefilter: self.parts_prefilter(ed),
            preselection: if ed.choosing {
                self.parts_preselection()
            } else {
                None
            },
            faulty: ed.only_faulty.then(|| self.faulty_parts()),
            choosing: ed.choosing,
        }
    }

    /// "(Pre-filtering)" before the database's name while a pre-filter applies (PART-034).
    pub fn parts_title(&self, ed: &PartsEditor) -> String {
        let name = self.parts.as_ref().map(|p| p.name()).unwrap_or_default();
        if self.parts_prefilter(ed).is_some() {
            format!("({}) {name}", self.i18n.tr("Pre-filtering"))
        } else {
            name
        }
    }

    /// The tree as the editor shows it: the active filter, the pre-filter and the
    /// preselection list applied to parts, Find to every record (PART-007).
    pub fn parts_tree(&self, ed: &PartsEditor) -> Vec<Built> {
        let Some(db) = &self.parts else {
            return Vec::new();
        };
        let pass = self.parts_pass(ed);
        parts_tree::build(
            &db.session.doc,
            &self.parts_tree_config(),
            |o| pass.passes(&self.parts_filter, o),
            &pass.fmt,
        )
    }

    /// The parts the list view shows (PART-004: every part, never an address), or the
    /// preselection; sorted by part number and variant.
    pub fn parts_list(&self, ed: &PartsEditor) -> Vec<ObjectId> {
        let Some(db) = &self.parts else {
            return Vec::new();
        };
        let pass = self.parts_pass(ed);
        let doc = &db.session.doc;
        let mut out: Vec<&Object> = parts::parts(doc)
            .filter(|o| ed.list_only.as_ref().is_none_or(|p| p.contains(&o.id)))
            .filter(|o| pass.passes(&self.parts_filter, o))
            .collect();
        out.sort_by(|a, b| {
            (Part(a).number(), Part(a).variant()).cmp(&(Part(b).number(), Part(b).variant()))
        });
        out.into_iter().map(|o| o.id).collect()
    }

    /// The records the Properties tab edits (PART-004): a part node its first variant, or
    /// all of them with "edit the variants of a node together"; the marked records too.
    pub fn parts_edited(&self, ed: &PartsEditor) -> Vec<ObjectId> {
        let Some(db) = &self.parts else {
            return Vec::new();
        };
        let mut out: Vec<ObjectId> = match &ed.sel {
            Some(Sel::Part(n)) => {
                let mut v = parts::variants(&db.session.doc, n);
                v.sort_by_key(|o| Part(o).variant());
                let all = self.settings.bool(TOGETHER_SETTING);
                v.iter()
                    .take(if all { usize::MAX } else { 1 })
                    .map(|o| o.id)
                    .collect()
            }
            Some(Sel::Record(id)) => vec![*id],
            _ => Vec::new(),
        };
        for m in &ed.marked {
            if !out.contains(m) {
                out.push(*m);
            }
        }
        out.retain(|id| db.session.doc.get(*id).is_some());
        out
    }

    /// The records a command works on (PART-005, PART-009): a part node with all its
    /// variants, a grouping node with every part beneath it, and the marked records.
    pub fn parts_chosen(&self, ed: &PartsEditor) -> Vec<ObjectId> {
        let Some(db) = &self.parts else {
            return Vec::new();
        };
        let doc = &db.session.doc;
        let mut out: Vec<ObjectId> = match &ed.sel {
            Some(Sel::Part(n)) => parts::variants(doc, n).iter().map(|o| o.id).collect(),
            Some(Sel::Record(id)) => vec![*id],
            Some(Sel::Group { .. }) => self
                .parts_node(ed)
                .map(|n| parts_tree::parts_under(&n))
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        for m in &ed.marked {
            if !out.contains(m) {
                out.push(*m);
            }
        }
        out
    }

    /// The tree node of a grouping selection.
    fn parts_node(&self, ed: &PartsEditor) -> Option<Node> {
        let Some(Sel::Group { main, path }) = &ed.sel else {
            return None;
        };
        let tree = self.parts_tree(ed);
        let mut nodes = &tree.get(*main)?.nodes;
        let mut found = None;
        for (key, value) in path {
            let n = nodes.iter().find(
                |n| matches!(n, Node::Group { key: k, value: v, .. } if k == key && v == value),
            )?;
            if let Node::Group { children, .. } = n {
                nodes = children;
            }
            found = Some(n.clone());
        }
        found
    }

    /// The main node a selection lies in, by what it shows.
    fn parts_records(&self, ed: &PartsEditor) -> Option<Records> {
        let cfg = self.parts_tree_config();
        let doc = &self.parts.as_ref()?.session.doc;
        match &ed.sel {
            Some(Sel::Main(m) | Sel::Group { main: m, .. }) => {
                cfg.main_nodes.get(*m).map(|n| n.records)
            }
            Some(Sel::Part(_)) => Some(Records::Parts),
            Some(Sel::Record(id)) => match doc.get(*id) {
                Some(o) if o.class == parts::CLASS => Some(Records::Parts),
                Some(o) if o.class == part_data::PATTERN_CLASS => {
                    Some(Records::ConnectionPointPatterns)
                }
                Some(o) if o.class == seized_core::drilling::PATTERN_CLASS => {
                    Some(Records::DrillingPatterns)
                }
                Some(o) if o.class == part_structure::LIST_CLASS => Some(Records::AccessoryLists),
                Some(o) if o.class == part_structure::PLACEMENT_CLASS => {
                    Some(Records::AccessoryPlacements)
                }
                Some(o) => Some(
                    match AddressKind::from_code(
                        o.get(parts::ADDRESS_KIND_KEY)
                            .and_then(Value::as_int)
                            .unwrap_or(0),
                    ) {
                        AddressKind::Customer => Records::Customers,
                        AddressKind::ManufacturerSupplier => Records::ManufacturersSuppliers,
                    },
                ),
                None => None,
            },
            None => None,
        }
    }

    /// The (property, value) pairs of the grouping node selected: what a part created or
    /// pasted there gets (PART-008, PART-009).
    fn parts_level(ed: &PartsEditor) -> Vec<(String, Option<Value>)> {
        match &ed.sel {
            Some(Sel::Group { path, .. }) => path.clone(),
            _ => Vec::new(),
        }
    }

    /// New (PART-008): under a main or grouping node of parts a part `New(n)` with the
    /// node's grouping values; at a part `<number>(n)`; under an address node an address
    /// `New_n`. The new record is selected.
    pub fn parts_new(&mut self, ed: &mut PartsEditor) -> Result<(), String> {
        self.parts_new_as(ed, false)
    }

    /// New > Supplemental part (PART-026): a part of record type supplemental part, named
    /// like a new part.
    pub fn parts_new_supplemental(&mut self, ed: &mut PartsEditor) -> Result<(), String> {
        self.parts_new_as(ed, true)
    }

    fn parts_new_as(&mut self, ed: &mut PartsEditor, supplemental: bool) -> Result<(), String> {
        let records = self
            .parts_records(ed)
            .ok_or("Select where the new record goes")?;
        let level = Self::parts_level(ed);
        let stem = match &ed.sel {
            Some(Sel::Part(n)) => n.clone(),
            Some(Sel::Record(id)) if records == Records::Parts => self
                .parts
                .as_ref()
                .and_then(|db| db.session.doc.get(*id))
                .map(|o| Part(o).number().to_string())
                .unwrap_or_else(|| "New".into()),
            _ => "New".into(),
        };
        // PART-020: the schemes assigned automatically to new parts.
        let automatic = seized_core::part_properties::automatic(&self.part_property_schemes);
        // NEWS-005: new parts note their origin database.
        let origin = self
            .settings
            .bool(parts::SET_ORIGIN_SETTING)
            .then(|| self.settings.text(crate::parts_ui::DATABASE_SETTING))
            .filter(|p| !p.trim().is_empty());
        let db = self.parts_database()?;
        let doc = &db.session.doc;
        let (id, changes, label) =
            match records {
                Records::Parts => {
                    let number = parts::next_number(doc, &stem, &[]);
                    let (id, mut c) = parts::new_part(doc, db.root, &number, "")?;
                    if let seized_core::command::Change::Insert(o) = &mut c {
                        if supplemental {
                            o.props.insert_raw(
                                parts::RECORD_TYPE_KEY,
                                0,
                                Value::Int(parts::RecordType::Supplemental.code()),
                            );
                        }
                        if let Some(origin) = &origin {
                            o.props
                                .insert_raw(parts::ORIGIN_KEY, 0, Value::Text(origin.clone()));
                        }
                    }
                    let mut changes = vec![c];
                    changes.extend(seized_core::part_properties::for_new(doc, id, &automatic));
                    changes.extend(level.iter().map(|(k, v)| {
                        seized_core::command::Change::SetProp {
                            id,
                            key: k.clone(),
                            slot: 0,
                            value: v.clone(),
                        }
                    }));
                    (id, changes, "New part")
                }
                _ if supplemental => return Err("Supplemental parts are parts".into()),
                Records::ManufacturersSuppliers | Records::Customers => {
                    let kind = if records == Records::Customers {
                        AddressKind::Customer
                    } else {
                        AddressKind::ManufacturerSupplier
                    };
                    let short = parts::next_short_name(doc);
                    let (id, c) = parts::new_address(doc, db.root, kind, &short, "")?;
                    (id, vec![c], "New address")
                }
                // PART-028: a pattern named New(n).
                Records::ConnectionPointPatterns => {
                    let (id, c) = part_data::new_pattern(doc, db.root);
                    (id, vec![c], "New connection point pattern")
                }
                // PART-027: a drilling pattern named New(n).
                Records::DrillingPatterns => {
                    let (id, c) = seized_core::drilling::new_pattern(doc, db.root);
                    (id, vec![c], "New drilling pattern")
                }
                // PART-022: lists and placements named New(n).
                Records::AccessoryLists => {
                    let (id, c) = part_structure::new_list(doc, db.root);
                    (id, vec![c], "New accessory list")
                }
                Records::AccessoryPlacements => {
                    let (id, c) = part_structure::new_placement(doc, db.root);
                    (id, vec![c], "New accessory placement")
                }
            };
        db.session
            .commit(label, changes)
            .map_err(|e| e.to_string())?;
        ed.sel = Some(Sel::Record(id));
        ed.marked.clear();
        ed.tab = Tab::Properties;
        Ok(())
    }

    /// New variant (PART-008) of the part selected, designated `variant`.
    pub fn parts_new_variant(&mut self, ed: &mut PartsEditor, variant: &str) -> Result<(), String> {
        let number = match &ed.sel {
            Some(Sel::Part(n)) => n.clone(),
            Some(Sel::Record(id)) => self
                .parts
                .as_ref()
                .and_then(|db| db.session.doc.get(*id))
                .filter(|o| o.class == parts::CLASS)
                .map(|o| Part(o).number().to_string())
                .ok_or("Select a part")?,
            _ => return Err("Select a part".into()),
        };
        let db = self.parts_database()?;
        let (id, c) = parts::new_part(&db.session.doc, db.root, &number, variant)?;
        db.session
            .commit("New variant", vec![c])
            .map_err(|e| e.to_string())?;
        ed.sel = Some(Sel::Record(id));
        ed.marked.clear();
        Ok(())
    }

    /// Deletes the chosen records (PART-005); an address a part names stays.
    pub fn parts_delete(&mut self, ed: &mut PartsEditor) -> Result<(), String> {
        let chosen = self.parts_chosen(ed);
        if chosen.is_empty() {
            return Err("Select the records to delete".into());
        }
        let db = self.parts_database()?;
        let changes = parts::delete(&db.session.doc, &chosen)?;
        db.session
            .commit("Delete", changes)
            .map_err(|e| e.to_string())?;
        ed.sel = None;
        ed.marked.clear();
        ed.clipboard.retain(|id| !chosen.contains(id));
        Ok(())
    }

    /// Copy (PART-009): the chosen variants.
    pub fn parts_copy(&mut self, ed: &mut PartsEditor) -> Result<(), String> {
        let doc = &self
            .parts
            .as_ref()
            .ok_or("No parts database open")?
            .session
            .doc;
        let chosen: Vec<ObjectId> = self
            .parts_chosen(ed)
            .into_iter()
            .filter(|id| doc.get(*id).is_some_and(|o| o.class == parts::CLASS))
            .collect();
        if chosen.is_empty() {
            return Err("Select the parts to copy".into());
        }
        ed.clipboard = chosen;
        Ok(())
    }

    /// Paste (PART-009): the copied variants as new parts at the selected level.
    pub fn parts_paste(&mut self, ed: &mut PartsEditor) -> Result<(), String> {
        if ed.clipboard.is_empty() {
            return Err("Copy parts first".into());
        }
        let level = Self::parts_level(ed);
        let db = self.parts_database()?;
        let (numbers, changes) =
            parts::copy_parts(&db.session.doc, db.root, &ed.clipboard, &level)?;
        db.session
            .commit("Paste parts", changes)
            .map_err(|e| e.to_string())?;
        if let [n] = &numbers[..] {
            ed.sel = Some(Sel::Part(n.clone()));
        }
        ed.marked.clear();
        Ok(())
    }

    /// The data portions the copied part has (PART-009: the others are greyed).
    pub fn parts_portions(&self, ed: &PartsEditor) -> Vec<bool> {
        let source = self
            .parts
            .as_ref()
            .zip(ed.clipboard.first())
            .and_then(|(db, id)| db.session.doc.get(*id).map(|o| (db, o)));
        Portion::ALL
            .iter()
            .map(|p| {
                source.is_some_and(|(db, o)| p.present(&db.session.doc, &db.session.registry, o))
            })
            .collect()
    }

    /// Whether a target of Paste data has other product groups than the copied part
    /// (PART-009: asked first).
    pub fn parts_groups_differ(&self, ed: &PartsEditor) -> bool {
        let Some(db) = &self.parts else {
            return false;
        };
        let doc = &db.session.doc;
        let Some(src) = ed.clipboard.first().and_then(|id| doc.get(*id)) else {
            return false;
        };
        self.parts_chosen(ed)
            .iter()
            .filter_map(|id| doc.get(*id))
            .any(|t| t.class == parts::CLASS && !parts::same_product_group(src, t))
    }

    /// Paste data (PART-009): the portions chosen, from the first copied variant onto the
    /// chosen records.
    pub fn parts_paste_data(
        &mut self,
        ed: &PartsEditor,
        portions: &[Portion],
        keep_templates: bool,
    ) -> Result<(), String> {
        let source = *ed.clipboard.first().ok_or("Copy a part first")?;
        let targets: Vec<ObjectId> = self.parts_chosen(ed);
        if targets.is_empty() {
            return Err("Select the parts to paste the data onto".into());
        }
        let db = self.parts_database()?;
        let changes = parts::paste_data(
            &db.session.doc,
            &db.session.registry,
            source,
            &targets,
            portions,
            keep_templates,
        );
        db.session
            .commit("Paste data", changes)
            .map_err(|e| e.to_string())
    }

    /// "List with preselection" (PART-005): the list of the parts of the selected node.
    pub fn parts_list_preselected(&self, ed: &mut PartsEditor) {
        ed.list_only = Some(self.parts_chosen(ed));
        ed.view = View::List;
    }

    /// The filter toggle (PART-004): the last filter, or none.
    pub fn toggle_parts_filter(&mut self) -> Result<(), String> {
        let next = match &self.parts_filter.active {
            Some(_) => None,
            None => Some(
                self.parts_filter
                    .last
                    .clone()
                    .ok_or("No filter was used yet")?,
            ),
        };
        self.activate_filter(FilterTarget::Parts, next.as_deref())
    }

    /// The properties the Overview tab shows (PART-017).
    pub fn parts_overview_keys(&self) -> Vec<String> {
        self.key_list_setting(OVERVIEW_SETTING)
    }

    /// The file a part's image reference names (PART-017): absolute as it is, relative to the
    /// parts database's folder.
    pub fn part_image_path(&self, reference: &str) -> Option<std::path::PathBuf> {
        let reference = reference.trim();
        if reference.is_empty() {
            return None;
        }
        let p = std::path::Path::new(reference);
        if p.is_absolute() {
            return Some(p.to_path_buf());
        }
        let db = self.settings.text(crate::parts_ui::DATABASE_SETTING);
        Some(std::path::Path::new(&db).parent()?.join(p))
    }

    /// The properties the parts filters and tree configurations test (PART-005: what
    /// Optimize database names before it runs).
    pub fn parts_optimized_keys(&self) -> Vec<String> {
        let filters: Vec<seized_core::filter::Filter> = self
            .parts_filter
            .schemes
            .iter()
            .filter_map(|s| seized_core::filter::Filter::from_values(&s.values).ok())
            .collect();
        let trees: Vec<TreeConfig> = self
            .parts_trees
            .iter()
            .filter_map(|s| s.values.get(TREE_KEY))
            .filter_map(Value::as_text)
            .filter_map(|t| serde_json::from_str(t).ok())
            .collect();
        parts_tree::used_keys(&filters, &trees)
    }

    /// Optimize database (PART-005): fresh query statistics and a compacted file.
    pub fn optimize_parts_database(&mut self) -> Result<(), String> {
        self.parts_database()?;
        let path = self.settings.text(crate::parts_ui::DATABASE_SETTING);
        seized_store::parts_store::PartsDb::optimize(std::path::Path::new(&path))
            .map_err(|e| e.to_string())?;
        self.status = self.i18n.tr("The parts database is optimized.").to_string();
        Ok(())
    }

    /// A new function template of exact definition `definition` at the end of part variant
    /// `part`'s list (PART-021, FUN-020).
    pub fn parts_add_template(
        &mut self,
        part: ObjectId,
        definition: &str,
    ) -> Result<ObjectId, String> {
        let db = self.parts_database()?;
        let (id, c) = function_template::add(&db.session.doc, part, definition)?;
        db.session
            .commit("New function template", vec![c])
            .map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// Deletes function template `id` (PART-021).
    pub fn parts_remove_template(&mut self, id: ObjectId) -> Result<(), String> {
        let db = self.parts_database()?;
        let c = function_template::remove(&db.session.doc, id)?;
        db.session
            .commit("Delete function template", c)
            .map_err(|e| e.to_string())
    }

    /// Moves function template `id` a row up or down.
    pub fn parts_shift_template(&mut self, id: ObjectId, up: bool) -> Result<(), String> {
        let db = self.parts_database()?;
        let c = function_template::shift(&db.session.doc, id, up);
        db.session
            .commit("Move function template", c)
            .map_err(|e| e.to_string())
    }

    /// The contact or coil index of function template `id` of a harness library's relay goes
    /// to its pins (HPRT-013).
    fn parts_share_index(&mut self, id: ObjectId) {
        use seized_core::value::Value;
        let Ok(db) = self.parts_database() else {
            return;
        };
        let doc = &db.session.doc;
        let value = doc
            .get(id)
            .and_then(|t| t.props.get(function_template::INDEX_KEY, 1))
            .and_then(Value::as_text)
            .unwrap_or("")
            .to_string();
        let cs = seized_core::harness_functions::set_index(doc, id, &value);
        if !cs.is_empty()
            && let Err(e) = db.session.commit("Contact or coil index", cs)
        {
            self.status = e.to_string();
        }
    }

    /// Marks variant `id` for comparison, or unmarks it (FUN-049: at most ten).
    pub fn parts_toggle_compare(&self, ed: &mut PartsEditor, id: ObjectId) -> Result<(), String> {
        if let Some(k) = ed.compare.iter().position(|c| *c == id) {
            ed.compare.remove(k);
            return Ok(());
        }
        if ed.compare.len() >= COMPARE_LIMIT {
            return Err(format!("At most {COMPARE_LIMIT} parts are compared"));
        }
        ed.compare.push(id);
        Ok(())
    }

    /// Activates preselection list `name` for the project (`None`: no list; FUN-042).
    pub fn activate_preselection(&mut self, name: Option<&str>) -> Result<(), String> {
        if let Some(n) = name
            && self.preselections.get(n).is_none()
        {
            return Err(format!("no preselection list named {n}"));
        }
        self.set_setting(PRESELECTION_SETTING, Value::Text(name.unwrap_or("").into()))
    }

    /// Adds the variants `ids` of the parts database to the preselection list being edited
    /// (FUN-042: added through the part chooser).
    pub fn add_to_preselection(&self, d: &mut PreselectionDialog, ids: &[ObjectId]) {
        let Some(db) = &self.parts else { return };
        for o in ids.iter().filter_map(|id| db.session.doc.get(*id)) {
            if o.class != parts::CLASS {
                continue;
            }
            let e = (Part(o).number().to_string(), Part(o).variant().to_string());
            if !d.entries.contains(&e) {
                d.entries.push(e);
            }
        }
    }

    /// A scheme toolbar command on the preselection lists (FUN-042, UI-041): New and Save
    /// store the entries shown; they are the project's schemes.
    pub fn run_preselection_scheme(
        &mut self,
        cmd: crate::widgets::SchemeCmd,
        d: &mut PreselectionDialog,
        i: &I18n,
    ) -> Result<(), String> {
        let config_root = self.config.root.clone();
        let values = preselection_values(&d.entries);
        let origin = if self.can_edit() {
            seized_core::scheme::SchemeOrigin::Project
        } else {
            seized_core::scheme::SchemeOrigin::User
        };
        let out = crate::widgets::run_scheme_cmd(
            cmd,
            crate::widgets::SchemeTarget {
                set: &mut self.preselections,
                selected: &d.scheme,
                origin,
                config_root: &config_root,
            },
            &mut d.name,
            || values,
            i,
        )?;
        if out.changed {
            let set = self.preselections.clone();
            self.save_scheme_set(&set)?;
        }
        if let Some(n) = out.selected {
            d.entries = self
                .preselections
                .get(&n)
                .map(|s| preselection_entries(&s.values))
                .unwrap_or_default();
            d.scheme = n;
        }
        if let Some(m) = out.status {
            self.status = m;
        }
        Ok(())
    }

    /// Stores a property edited on the Properties tab in the parts database (PART-010).
    pub fn set_part_property(
        &mut self,
        ids: &[ObjectId],
        key: &str,
        slot: u16,
        value: Option<Value>,
    ) -> Result<(), String> {
        // PART-033: protected properties of parts are refused here, the user interface's
        // path; import commits past it.
        if self.part_property_protected(key)
            && self.parts.as_ref().is_some_and(|db| {
                ids.iter()
                    .filter_map(|id| db.session.doc.get(*id))
                    .any(|o| o.class == parts::CLASS)
            })
        {
            return Err(format!("{key} is configured read-only"));
        }
        let db = self.parts_database()?;
        let changes = ids
            .iter()
            .map(|id| seized_core::command::Change::SetProp {
                id: *id,
                key: key.into(),
                slot,
                value: value.clone(),
            })
            .collect();
        db.session
            .commit("Edit part", changes)
            .map_err(|e| e.to_string())
    }

    /// Uses tree configuration scheme `name` (PART-006).
    pub fn use_parts_tree(&mut self, name: &str) -> Result<(), String> {
        if self.parts_trees.get(name).is_none() {
            return Err(format!("no tree configuration named {name}"));
        }
        self.set_setting(TREE_SETTING, Value::Text(name.into()))
    }

    /// A scheme toolbar command on the tree configurations (PART-006, UI-041).
    pub fn run_parts_tree_scheme(
        &mut self,
        cmd: crate::widgets::SchemeCmd,
        d: &mut TreeDialog,
        i: &I18n,
    ) -> Result<(), String> {
        let config_root = self.config.root.clone();
        let values = tree_values(&d.config);
        let out = crate::widgets::run_scheme_cmd(
            cmd,
            crate::widgets::SchemeTarget {
                set: &mut self.parts_trees,
                selected: &d.scheme,
                origin: seized_core::scheme::SchemeOrigin::User,
                config_root: &config_root,
            },
            &mut d.name,
            || values,
            i,
        )?;
        if out.changed {
            self.save_user_schemes(&self.parts_trees)?;
        }
        if let Some(n) = out.selected {
            self.use_parts_tree(&n)?;
            d.scheme = n;
            d.config = self.parts_tree_config();
            d.editing = None;
        }
        if let Some(m) = out.status {
            self.status = m;
        }
        Ok(())
    }

    /// Database statistics for the Info tab (PART-018): (label, count).
    pub fn parts_info(&self, ed: &PartsEditor) -> Vec<(String, usize)> {
        let Some(db) = &self.parts else {
            return Vec::new();
        };
        let doc = &db.session.doc;
        let mut numbers: Vec<&str> = parts::parts(doc).map(|o| Part(o).number()).collect();
        let variants = numbers.len();
        numbers.sort_unstable();
        numbers.dedup();
        let kind = |k: AddressKind| {
            doc.of_class(parts::ADDRESS_CLASS)
                .filter(|o| {
                    o.get(parts::ADDRESS_KIND_KEY).and_then(Value::as_int) == Some(k.code())
                })
                .count()
        };
        let mut out = vec![
            ("Parts".to_string(), numbers.len()),
            ("Part variants".to_string(), variants),
            (
                "Manufacturers / suppliers".to_string(),
                kind(AddressKind::ManufacturerSupplier),
            ),
            ("Customers".to_string(), kind(AddressKind::Customer)),
        ];
        // Per configured main node: its records as the tree shows them.
        for b in self.parts_tree(ed) {
            let count = b.nodes.iter().map(count_records).sum();
            out.push((format!("{} ({})", b.name, b.records.label()), count));
        }
        out
    }
}

fn count_records(n: &Node) -> usize {
    match n {
        Node::Group { children, .. } => children.iter().map(count_records).sum(),
        Node::Part { variants, .. } => variants.len(),
        Node::Record { .. } => 1,
    }
}

/// The least height of the tree, the list and the properties, and theirs in a chooser.
const PANE_HEIGHT: f32 = 440.0;
/// What the editor keeps free below them for its buttons and a message.
const FOOTER_HEIGHT: f32 = 60.0;
/// The room the maximized editor's frame takes at each side.
const MAXIMIZED_MARGIN: f32 = 16.0;

impl PartsEditor {
    /// How high the tree, the list and the properties may be.
    fn pane_height(&self) -> f32 {
        self.window_height.unwrap_or(PANE_HEIGHT)
    }
}

/// The parts editor window (PART-004). Returns whether it closed.
pub fn show(state: &mut AppState, ctx: &egui::Context) -> bool {
    let Some(mut ed) = state.parts_editor.take() else {
        return false;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut close = false;
    ed.faulty = state.faulty_parts();
    let mut title = format!("{} - {}", i.tr("Parts management"), state.parts_title(&ed));
    // NEWS-001: the read-only indication in the title.
    match state.parts_format {
        Format::Older => title = format!("{title} ({})", i.tr("older format, read-only")),
        Format::Newer => title = format!("{title} ({})", i.tr("newer format, read-only")),
        Format::Current => {}
    }
    // Maximized it is a window of its own, so that Restore finds the size and place it had.
    let window = if ed.maximized {
        egui::Window::new(title)
            .id(egui::Id::unique("parts_editor_maximized"))
            .fixed_rect(ctx.content_rect().shrink(MAXIMIZED_MARGIN))
            .collapsible(false)
    } else {
        egui::Window::new(title)
            .id(egui::Id::unique("parts_editor"))
            .default_size([960.0, 600.0])
    };
    window.open(&mut open).show(ctx, |ui| {
        if state.parts.is_none() {
            ui.label(i.tr("Choose a parts database first (Parts database…)"));
            return;
        }
        toolbar(state, ui, &i, &mut ed);
        ui.separator();
        let height = (ui.available_height() - FOOTER_HEIGHT).max(PANE_HEIGHT);
        ed.window_height = Some(height);
        // The line between the panes takes all the height there is: not the buttons' too.
        let panes = egui::vec2(ui.available_width(), height);
        ui.allocate_ui_with_layout(panes, egui::Layout::left_to_right(egui::Align::TOP), |ui| {
            ui.vertical(|ui| {
                ui.set_width(340.0);
                navigation(state, ui, &i, &mut ed);
            });
            ui.separator();
            ui.vertical(|ui| detail(state, ui, &i, &mut ed));
        });
        ui.separator();
        if let Some(m) = &ed.message {
            ui.colored_label(ui.visuals().warn_fg_color, m);
        }
        ui.horizontal(|ui| {
            // Every edit is already stored: Apply confirms, Close closes (PART-004).
            if ui
                .button(i.tr("Apply"))
                .on_hover_text(i.tr("The changes are saved as they are made"))
                .clicked()
            {
                ed.message = None;
            }
            if ui.button(i.tr("Close")).clicked() {
                close = true;
            }
        });
    });
    dialogs(state, ctx, &i, &mut ed);
    // UI-040: the graphical preview shows the parts selected here.
    state.part_preview = if open && !close {
        state.parts_edited(&ed)
    } else {
        Vec::new()
    };
    if open && !close {
        state.parts_editor = Some(ed);
        return false;
    }
    state.unmark_parts_editing();
    state.close_selection_parts();
    !ed.choosing
}

/// After the parts editor closed: what its changes mean for the open project.
pub fn offer_sync(state: &mut AppState) {
    if state.dialog.is_none() && state.session().is_some() {
        // FUN-034, FUN-045: after editing parts, synchronizing is offered when the database
        // now holds newer parts than the project.
        let newer = state.parts_sync_rows().is_ok_and(|rows| {
            rows.iter()
                .any(|r| r.status == seized_core::parts_sync::Status::SystemNewer)
        });
        if newer {
            state.dialog = Some(crate::state::Dialog::PartsSync(
                crate::parts_sync_ui::SyncDialog {
                    differences: true,
                    ..Default::default()
                },
            ));
        }
    }
}

impl crate::state::AppState {
    /// A chooser of one part of the parts database, for [`choose_part`].
    pub fn part_chooser(&mut self) -> Result<Box<PartsEditor>, String> {
        self.parts_database()?;
        Ok(Box::new(PartsEditor::chooser()))
    }
}

/// A chooser's OK and Cancel (FUN-049): OK also when the comparison's Select part
/// confirmed it (PART-032).
pub(crate) fn chooser_ok_cancel(ui: &mut egui::Ui, i: &I18n, ed: &mut PartsEditor) -> Option<bool> {
    let answer = crate::app::ok_cancel(ui, i, "OK");
    if std::mem::take(&mut ed.confirmed) {
        Some(true)
    } else {
        answer
    }
}

/// The window of the part chooser open in `slot` (FUN-049): the parts editor's views. OK
/// returns the chosen parts; OK and Cancel close it.
pub(crate) fn chooser_window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    title: &str,
    id: &str,
    slot: &mut Option<Box<PartsEditor>>,
) -> Option<Vec<ObjectId>> {
    let ed = slot.as_deref_mut()?;
    let mut answer = None;
    egui::Window::new(title)
        .id(egui::Id::unique(id))
        .default_size([520.0, 520.0])
        .show(ctx, |ui| {
            toolbar(state, ui, i, ed);
            ui.separator();
            navigation(state, ui, i, ed);
            ui.separator();
            answer = chooser_ok_cancel(ui, i, ed);
        });
    let ok = answer?;
    let chosen = ok.then(|| state.parts_chosen(ed));
    *slot = None;
    chosen
}

/// [`chooser_window`] for one part: the number and variant of the first chosen.
pub(crate) fn choose_part(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    id: &str,
    slot: &mut Option<Box<PartsEditor>>,
) -> Option<(String, String)> {
    let chosen = chooser_window(state, ctx, i, i.tr("Part selection"), id, slot)?;
    state.part_names(&chosen).into_iter().next()
}

impl AppState {
    /// The numbers and variants of parts `ids` of the open parts database.
    pub(crate) fn part_names(&self, ids: &[ObjectId]) -> Vec<(String, String)> {
        let Some(db) = &self.parts else {
            return Vec::new();
        };
        ids.iter()
            .filter_map(|id| db.session.doc.get(*id))
            .map(|o| {
                let p = seized_core::parts::Part(o);
                (p.number().to_string(), p.variant().to_string())
            })
            .collect()
    }
}

/// Views, filter, Find and Extras (PART-004, PART-005, PART-007).
pub(crate) fn toolbar(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, ed: &mut PartsEditor) {
    // PART-032: the comparison, opened from here in the editor and every chooser.
    crate::part_compare_ui::window(state, ui.ctx(), i, ed);
    ui.horizontal(|ui| {
        ui.selectable_value(&mut ed.view, View::Tree, i.tr("Tree"));
        ui.selectable_value(&mut ed.view, View::List, i.tr("List"));
        ui.selectable_value(&mut ed.view, View::Combination, i.tr("Combination"));
        let filtered = state.parts_filter.active.is_some();
        if ui
            .selectable_label(filtered, i.tr("Filtered"))
            .on_hover_text(i.tr("Switch between the last filter and the unfiltered view"))
            .clicked()
        {
            ed.message = state.toggle_parts_filter().err();
        }
        // NEWS-006: maximize and restore; a chooser is a dialog of its own size.
        if !ed.choosing {
            let (label, hint) = if ed.maximized {
                ("Restore", "Back to the size before")
            } else {
                ("Maximize", "Fill the program window")
            };
            if ui.button(i.tr(label)).on_hover_text(i.tr(hint)).clicked() {
                ed.maximized = !ed.maximized;
            }
        }
        // NEWS-006: the catalog portal, pre-filtering or not.
        if state.portal_offered(ed)
            && ui
                .button(i.tr("Parts catalog portal"))
                .on_hover_text(i.tr("Search the portal for the text in Find"))
                .clicked()
        {
            let text = ed.find.trim().to_string();
            ed.message = state.open_portal_search(&text).err();
        }
        // PART-007: the criterion "check run messages available".
        ui.checkbox(&mut ed.only_faulty, i.tr("Check run messages available"));
        // FUN-049: the parts marked for comparison.
        if !ed.compare.is_empty() {
            ui.label(format!(
                "{} ({}/{COMPARE_LIMIT})",
                i.tr("Compare"),
                ed.compare.len()
            ));
            if ui.small_button(i.tr("Compare parts")).clicked() {
                crate::part_compare_ui::open(ed);
            }
            if ui.small_button(i.tr("Reset")).clicked() {
                ed.compare.clear();
            }
        }
        // FUN-042: a chooser shows the project's preselection list in force.
        if ed.choosing && state.project.is_some() {
            let active = state.settings.text(PRESELECTION_SETTING).to_string();
            let none = i.tr("- None -").to_string();
            let mut pick: Option<Option<String>> = None;
            let l = ui.label(i.tr("Preselection"));
            egui::ComboBox::from_id_salt("parts_preselection")
                .selected_text(if active.is_empty() {
                    none.clone()
                } else {
                    active.clone()
                })
                .show_ui(ui, |ui| {
                    if ui.selectable_label(active.is_empty(), &none).clicked() {
                        pick = Some(None);
                    }
                    for n in state.preselections.names() {
                        if ui.selectable_label(n == active, n).clicked() {
                            pick = Some(Some(n.to_string()));
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            if let Some(p) = pick {
                ed.message = state.activate_preselection(p.as_deref()).err();
            }
        }
        ui.menu_button(i.tr("Extras"), |ui| {
            let mut linked = state.settings.bool(LINKED_SETTING);
            if ui
                .checkbox(&mut linked, i.tr("Expand tree with linked objects"))
                .changed()
            {
                ed.message = state.set_setting(LINKED_SETTING, Value::Bool(linked)).err();
            }
            if ui
                .add_enabled(
                    !ed.compare.is_empty(),
                    egui::Button::new(i.tr("Compare parts")),
                )
                .clicked()
            {
                crate::part_compare_ui::open(ed);
                ui.close();
            }
            // NEWS-021: the write-protection dialog has its own right.
            if ui
                .add_enabled(
                    state.may(seized_core::rights::CONFIGURE_PROPERTY_WRITE_PROTECTION),
                    egui::Button::new(i.tr("Write protection…")),
                )
                .clicked()
            {
                ed.protection = Some(crate::part_protection_ui::ProtectionDialog::of(state));
                ui.close();
            }
            if ui.button(i.tr("Export…")).clicked() {
                ed.export = Some(crate::parts_exchange_ui::ExportDialog {
                    selected_only: !state.parts_edited(ed).is_empty(),
                    ..Default::default()
                });
                ui.close();
            }
            if ui.button(i.tr("Import…")).clicked() {
                ed.import = Some(Default::default());
                ui.close();
            }
            if ui.button(i.tr("Upload parts data…")).clicked() {
                ed.message = state.open_parts_upload(Vec::new()).err();
                ui.close();
            }
            // PART-038: each change is stored as it is made; what is left is the cloud.
            if ui
                .add_enabled(
                    state.cloud_parts_id().is_some(),
                    egui::Button::new(i.tr("Save and synchronize")),
                )
                .clicked()
            {
                ed.message = match state.synchronize_cloud_parts() {
                    Ok(()) => state
                        .cloud_parts_prompt
                        .is_none()
                        .then(|| state.status.clone()),
                    Err(e) => Some(e),
                };
                ui.close();
            }
            // PRJ-060, PRJ-062: Edit properties externally.
            ui.separator();
            if ui
                .button(i.tr("Edit properties externally: Export data…"))
                .clicked()
            {
                let marked = state.parts_edited(ed);
                state.dialog = Some(crate::state::Dialog::ExternalEdit(Box::new(
                    state.external_edit_dialog(true, marked),
                )));
                ui.close();
            }
            if ui
                .button(i.tr("Edit properties externally: Import data…"))
                .clicked()
            {
                state.dialog = Some(crate::state::Dialog::PartsEditImport(
                    crate::external_edit_ui::PartsImportDialog {
                        files: Vec::new(),
                        by_name: false,
                        mode: seized_core::external_edit::ImportMode::UpdateOnly,
                        error: None,
                    },
                ));
                ui.close();
            }
            ui.separator();
            if ui.button(i.tr("Configure properties…")).clicked() {
                ed.message = state.open_user_properties(GridDoc::Parts).err();
                ui.close();
            }
            if ui.button(i.tr("Property schemes…")).clicked() {
                ed.property_schemes = Some(crate::part_properties_ui::SchemesDialog {
                    scheme: ed.property_scheme.clone(),
                    ..Default::default()
                });
                ui.close();
            }
            if ui.button(i.tr("Migrate free properties…")).clicked() {
                ed.migrate = Some(Default::default());
                ui.close();
            }
            ui.menu_button(i.tr("Translation"), |ui| {
                if ui.button(i.tr("Translation settings…")).clicked() {
                    ed.translation = Some(TranslationDialog::default());
                    ui.close();
                }
                // TRN-013: the parts' texts become keywords of the dictionary.
                if ui
                    .button(i.tr("Import texts into the dictionary…"))
                    .clicked()
                {
                    ed.message = state.ask_import_parts_texts().err();
                    ui.close();
                }
            });
            if ui.button(i.tr("Connection categories…")).clicked() {
                ed.categories = Some(CategoriesDialog::default());
                ui.close();
            }
            if ui.button(i.tr("Termination processing types…")).clicked() {
                ed.processing = Some(state.processing_dialog());
                ui.close();
            }
            if state.project.is_some() && ui.button(i.tr("Preselection lists…")).clicked() {
                let scheme = match state.settings.text(PRESELECTION_SETTING) {
                    n if n.is_empty() => seized_core::scheme::DEFAULT_SCHEME.to_string(),
                    n => n.to_string(),
                };
                let entries = state
                    .preselections
                    .get(&scheme)
                    .map(|s| preselection_entries(&s.values))
                    .unwrap_or_default();
                ed.preselections = Some(PreselectionDialog {
                    scheme,
                    entries,
                    ..Default::default()
                });
                ui.close();
            }
            if ui.button(i.tr("Tree configuration…")).clicked() {
                let scheme = state.settings.text(TREE_SETTING).to_string();
                ed.tree_dialog = Some(TreeDialog {
                    scheme,
                    config: state.parts_tree_config(),
                    name: String::new(),
                    editing: None,
                    error: None,
                });
                ui.close();
            }
            if ui.button(i.tr("Configure search…")).clicked() {
                ed.find_config = Some(state.parts_find_keys());
                ui.close();
            }
            if ui.button(i.tr("Optimize database…")).clicked() {
                ed.optimize = Some(state.parts_optimized_keys());
                ui.close();
            }
            // PART-019: checks on the selected parts, their messages deleted.
            if ui.button(i.tr("Check parts…")).clicked() {
                let selected = state
                    .parts_chosen(ed)
                    .into_iter()
                    .filter(|id| ed_is_part(state, *id))
                    .collect();
                ed.check = Some(state.part_check_dialog(selected));
                ui.close();
            }
            if ui.button(i.tr("Delete check-run messages")).clicked() {
                ed.message = state.delete_part_messages().err();
                ui.close();
            }
            // RPT-014: the system messages are reachable from the parts management too.
            if ui.button(i.tr("Display system messages")).clicked() {
                state.show_messages = true;
                ui.close();
            }
            if ui.button(i.tr("Settings…")).clicked() {
                let d = state.parts_source_dialog();
                state.dialog = Some(crate::state::Dialog::PartsSource(Box::new(d)));
                ui.close();
            }
        });
    });
    let out = crate::filter_ui::selector(ui, i, FILTER_GROUP, &mut state.parts_filter);
    crate::filter_ui::apply_selector(state, FilterTarget::Parts, out);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        let r = ui
            .add(egui::TextEdit::singleline(&mut ed.find).desired_width(220.0))
            .labelled_by(l.id);
        // PART-007: confirmed with Enter; empty shows everything again.
        if r.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter)) {
            let t = ed.find.trim().to_string();
            if let Err(e) = state.parts_find(ed, &t) {
                state.report_error(e);
            }
        }
        // UI-036: the properties Find looks in.
        if ui
            .small_button("…")
            .on_hover_text(i.tr("Configure search"))
            .clicked()
        {
            ed.find_config = Some(state.parts_find_keys());
        }
        if ed.found.is_some() && ui.small_button(i.tr("Clear")).clicked() {
            ed.find.clear();
            ed.found = None;
        }
    });
}

/// The navigation pane: tree, list or both (PART-004).
pub(crate) fn navigation(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, ed: &mut PartsEditor) {
    match ed.view {
        View::Tree => {
            egui::ScrollArea::vertical()
                .id_salt("parts_tree")
                .max_height(ed.pane_height())
                .show(ui, |ui| tree(state, ui, i, ed));
        }
        View::List => {
            if ed.list_only.is_some() {
                ui.horizontal(|ui| {
                    ui.weak(i.tr("Preselection"));
                    if ui.small_button(i.tr("Show all")).clicked() {
                        ed.list_only = None;
                    }
                });
            }
            let ids = state.parts_list(ed);
            let height = ed.pane_height();
            list(state, ui, i, ed, &ids, height);
        }
        View::Combination => {
            egui::ScrollArea::vertical()
                .id_salt("parts_tree")
                .max_height(240.0)
                .show(ui, |ui| tree(state, ui, i, ed));
            ui.separator();
            let ids = state.parts_chosen(&PartsEditor {
                marked: Vec::new(),
                ..ed.clone()
            });
            let ids: Vec<ObjectId> = ids
                .into_iter()
                .filter(|id| {
                    state
                        .parts
                        .as_ref()
                        .and_then(|p| p.session.doc.get(*id))
                        .is_some_and(|o| o.class == parts::CLASS)
                })
                .collect();
            let height = ed.pane_height() - 260.0;
            list(state, ui, i, ed, &ids, height);
        }
    }
}

fn tree(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, ed: &mut PartsEditor) {
    let built = state.parts_tree(ed);
    let Some(db) = &state.parts else { return };
    let doc = &db.session.doc;
    let mut ask = None;
    for (m, b) in built.iter().enumerate() {
        let id = ui.make_persistent_id(("parts_main", m));
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, m == 0)
            .show_header(ui, |ui| {
                let r = ui.selectable_label(ed.sel == Some(Sel::Main(m)), i.tr(&b.name));
                if r.clicked() {
                    ed.sel = Some(Sel::Main(m));
                    ed.marked.clear();
                    ed.tab = Tab::Info;
                }
                r.context_menu(|ui| {
                    ed.sel = Some(Sel::Main(m));
                    ask = context_menu(ui, i, ed, true, b.records == Records::Parts);
                });
            })
            .body(|ui| {
                for n in &b.nodes {
                    node(ui, i, ed, doc, m, &[], n, &mut ask);
                }
            });
    }
    if let Some(a) = ask {
        run(state, ed, a);
    }
}

fn ed_is_part(state: &AppState, id: ObjectId) -> bool {
    state
        .parts
        .as_ref()
        .and_then(|p| p.session.doc.get(id))
        .is_some_and(|o| o.class == parts::CLASS)
}

/// What a context menu asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    New,
    NewSupplemental,
    NewVariant,
    Copy,
    Paste,
    PasteData,
    Delete,
    ListPreselected,
    SelectInTree,
    AssignTemplates,
    Upload,
}

#[allow(clippy::too_many_arguments)]
fn node(
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &mut PartsEditor,
    doc: &seized_core::object::Document,
    main: usize,
    path: &[(String, Option<Value>)],
    n: &Node,
    ask: &mut Option<Ask>,
) {
    let ctrl = ui.input(|inp| inp.modifiers.command);
    match n {
        Node::Group {
            label,
            key,
            value,
            children,
        } => {
            let mut here = path.to_vec();
            here.push((key.clone(), value.clone()));
            let sel = Sel::Group {
                main,
                path: here.clone(),
            };
            let id = ui.make_persistent_id(("parts_group", main, format!("{here:?}")));
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
                .show_header(ui, |ui| {
                    let r = ui.selectable_label(ed.sel.as_ref() == Some(&sel), label);
                    if r.clicked() {
                        ed.sel = Some(sel.clone());
                        ed.marked.clear();
                    }
                    r.context_menu(|ui| {
                        ed.sel = Some(sel.clone());
                        *ask = context_menu(ui, i, ed, true, true);
                    });
                })
                .body(|ui| {
                    for c in children {
                        node(ui, i, ed, doc, main, &here, c, ask);
                    }
                });
        }
        Node::Part {
            number,
            variants,
            links,
        } => {
            let sel = Sel::Part(number.clone());
            let single = (variants.len() == 1)
                .then(|| doc.get(variants[0]).map(|o| Part(o).variant().to_string()))
                .flatten();
            let faulty = variants.iter().any(|v| ed.faulty.contains(v));
            let mut leaf = |ui: &mut egui::Ui| {
                if faulty {
                    crate::part_check_ui::marker(ui, i);
                }
                let r = ui
                    .selectable_label(ed.sel.as_ref() == Some(&sel), number)
                    .interact(egui::Sense::drag());
                // UI-022: a part dragged onto a page inserts its device.
                if let Some(v) = &single
                    && !ed.choosing
                {
                    crate::device_insert_ui::drag_part(ui, &r, number, v);
                }
                if r.clicked() {
                    ed.sel = Some(sel.clone());
                    ed.marked.clear();
                    ed.tab = Tab::Properties;
                }
                r.context_menu(|ui| {
                    ed.sel = Some(sel.clone());
                    *ask = context_menu(ui, i, ed, true, true);
                });
            };
            if variants.len() < 2 && links.is_empty() {
                leaf(ui);
                return;
            }
            let id = ui.make_persistent_id(("parts_part", number));
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
                .show_header(ui, leaf)
                .body(|ui| {
                    // PART-004: linked records, marked; Go to selects the record's own node.
                    for l in links {
                        let name = doc
                            .get(*l)
                            .map(seized_core::parts_tree::record_name)
                            .unwrap_or_default();
                        let r = ui
                            .selectable_label(false, format!("› {name}"))
                            .on_hover_text(i.tr("Linked object"));
                        let mut go = r.double_clicked();
                        r.context_menu(|ui| {
                            if ui.button(i.tr("Go to")).clicked() {
                                go = true;
                                ui.close();
                            }
                        });
                        if go {
                            ed.sel = Some(Sel::Record(*l));
                            ed.marked.clear();
                            ed.tab = Tab::Properties;
                        }
                    }
                    if variants.len() < 2 {
                        return;
                    }
                    for v in variants {
                        let label = doc
                            .get(*v)
                            .map(|o| match Part(o).variant() {
                                "" => i.tr("(no variant)").to_string(),
                                x => x.to_string(),
                            })
                            .unwrap_or_default();
                        let p = doc.get(*v).map(|o| {
                            let p = Part(o);
                            (p.number().to_string(), p.variant().to_string())
                        });
                        let p = p.as_ref().map(|(n, v)| (n.as_str(), v.as_str()));
                        record(ui, i, ed, *v, &label, ctrl, p, ask);
                    }
                });
        }
        Node::Record { id, label } => record(ui, i, ed, *id, label, ctrl, None, ask),
    }
}

/// A variant or address row: click selects it, Ctrl+click marks it as well.
#[allow(clippy::too_many_arguments)]
fn record(
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &mut PartsEditor,
    id: ObjectId,
    label: &str,
    ctrl: bool,
    part: Option<(&str, &str)>,
    ask: &mut Option<Ask>,
) {
    let selected = ed.sel == Some(Sel::Record(id)) || ed.marked.contains(&id);
    let r = ui
        .horizontal(|ui| {
            if ed.faulty.contains(&id) {
                crate::part_check_ui::marker(ui, i);
            }
            ui.selectable_label(selected, label)
                .interact(egui::Sense::drag())
        })
        .inner;
    // UI-022: a part variant dragged onto a page inserts its device.
    if let Some((number, variant)) = part
        && !ed.choosing
    {
        crate::device_insert_ui::drag_part(ui, &r, number, variant);
    }
    let part = part.is_some();
    if r.clicked() {
        if ctrl && ed.sel.is_some() {
            if let Some(k) = ed.marked.iter().position(|m| *m == id) {
                ed.marked.remove(k);
            } else {
                ed.marked.push(id);
            }
        } else {
            ed.sel = Some(Sel::Record(id));
            ed.marked.clear();
            ed.tab = Tab::Properties;
        }
    }
    r.context_menu(|ui| {
        if !selected {
            ed.sel = Some(Sel::Record(id));
            ed.marked.clear();
        }
        *ask = context_menu(ui, i, ed, true, part);
    });
}

/// The context menu (PART-005); `in_tree`: the tree's, `parts`: on parts.
fn context_menu(
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &PartsEditor,
    in_tree: bool,
    parts: bool,
) -> Option<Ask> {
    let mut ask = None;
    let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, a: Ask| {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(label)))
            .clicked()
        {
            ask = Some(a);
            ui.close();
        }
    };
    let on_part = matches!(ed.sel, Some(Sel::Part(_) | Sel::Record(_))) && parts;
    // FUN-049: choosing without the right to modify offers no changing command.
    let modify = !ed.read_only;
    if in_tree {
        item(ui, modify, "New", Ask::New);
        item(
            ui,
            modify && parts,
            "New supplemental part",
            Ask::NewSupplemental,
        );
    }
    item(ui, modify && on_part, "New variant", Ask::NewVariant);
    ui.separator();
    item(ui, parts, "Copy", Ask::Copy);
    item(
        ui,
        modify && parts && in_tree && !ed.clipboard.is_empty(),
        "Paste",
        Ask::Paste,
    );
    item(
        ui,
        modify && on_part && !ed.clipboard.is_empty(),
        "Paste data…",
        Ask::PasteData,
    );
    ui.separator();
    if in_tree {
        item(ui, parts, "List with preselection", Ask::ListPreselected);
    } else {
        item(ui, true, "Select in tree", Ask::SelectInTree);
    }
    item(
        ui,
        modify && ed.sel.is_some() && !matches!(ed.sel, Some(Sel::Main(_))),
        "Delete",
        Ask::Delete,
    );
    ui.separator();
    // PART-021: single, selected or all records (a grouping node).
    item(
        ui,
        modify && parts && ed.sel.is_some(),
        "Assign function templates",
        Ask::AssignTemplates,
    );
    // PART-038, CLD-065: into a cloud parts database or the library.
    item(ui, parts && ed.sel.is_some(), "Upload…", Ask::Upload);
    ask
}

fn run(state: &mut AppState, ed: &mut PartsEditor, a: Ask) {
    let result = match a {
        Ask::New => state.parts_new(ed),
        Ask::NewSupplemental => state.parts_new_supplemental(ed),
        Ask::NewVariant => {
            ed.new_variant = Some(String::new());
            Ok(())
        }
        Ask::Copy => state.parts_copy(ed),
        Ask::Paste => state.parts_paste(ed),
        Ask::PasteData => {
            ed.paste_data = Some(PasteData {
                chosen: vec![false; Portion::ALL.len()],
                keep_templates: false,
                confirm: false,
            });
            Ok(())
        }
        Ask::Delete => state.parts_delete(ed),
        Ask::AssignTemplates => {
            ed.assign_templates = Some(state.parts_chosen(ed));
            Ok(())
        }
        Ask::Upload => state.open_parts_upload(state.parts_chosen(ed)),
        Ask::ListPreselected => {
            state.parts_list_preselected(ed);
            Ok(())
        }
        Ask::SelectInTree => {
            if let Some(Sel::Record(id)) = &ed.sel
                && let Some(n) = state
                    .parts
                    .as_ref()
                    .and_then(|p| p.session.doc.get(*id))
                    .map(|o| Part(o).number().to_string())
            {
                // The part node; its variants are beneath it.
                let single = state
                    .parts
                    .as_ref()
                    .is_some_and(|p| parts::variants(&p.session.doc, &n).len() < 2);
                if single {
                    ed.sel = Some(Sel::Part(n));
                }
            }
            ed.view = View::Tree;
            Ok(())
        }
    };
    ed.message = result.err();
}

/// The parts list (PART-004): one row per variant.
fn list(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &mut PartsEditor,
    ids: &[ObjectId],
    height: f32,
) {
    let fmt = state.display_format();
    let Some(db) = &state.parts else { return };
    let doc = &db.session.doc;
    let columns = [
        (parts::NUMBER_KEY, "Part number"),
        (parts::VARIANT_KEY, "Variant"),
        ("part.type_number", "Type number"),
        (parts::MANUFACTURER_KEY, "Manufacturer"),
        ("part.description", "Description"),
    ];
    let ctrl = ui.input(|inp| inp.modifiers.command);
    let mut ask = None;
    egui::ScrollArea::both()
        .id_salt(("parts_list", height as i32))
        .max_height(height)
        .show(ui, |ui| {
            egui::Grid::new(("parts_list_grid", height as i32))
                .striped(true)
                .show(ui, |ui| {
                    ui.strong(i.tr("Compare"));
                    for (_, h) in columns {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for id in ids {
                        let Some(o) = doc.get(*id) else { continue };
                        let selected = ed.sel == Some(Sel::Record(*id)) || ed.marked.contains(id);
                        let mut compared = ed.compare.contains(id);
                        if ui.checkbox(&mut compared, "").changed() {
                            ed.message = state.parts_toggle_compare(ed, *id).err();
                        }
                        for (n, (k, _)) in columns.iter().enumerate() {
                            let text = o.get(k).map(|v| v.display(&fmt)).unwrap_or_default();
                            if n == 0 {
                                let r = ui
                                    .selectable_label(selected, text)
                                    .interact(egui::Sense::drag());
                                // UI-022: a part dragged onto a page inserts its device.
                                if !ed.choosing {
                                    let p = Part(o);
                                    crate::device_insert_ui::drag_part(
                                        ui,
                                        &r,
                                        p.number(),
                                        p.variant(),
                                    );
                                }
                                if r.clicked() {
                                    if ctrl && ed.sel.is_some() {
                                        if let Some(p) = ed.marked.iter().position(|m| m == id) {
                                            ed.marked.remove(p);
                                        } else {
                                            ed.marked.push(*id);
                                        }
                                    } else {
                                        ed.sel = Some(Sel::Record(*id));
                                        ed.marked.clear();
                                        ed.tab = Tab::Properties;
                                    }
                                }
                                r.context_menu(|ui| {
                                    if !selected {
                                        ed.sel = Some(Sel::Record(*id));
                                        ed.marked.clear();
                                    }
                                    ask = context_menu(ui, i, ed, false, true);
                                });
                            } else {
                                ui.label(text);
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    if let Some(a) = ask {
        run(state, ed, a);
    }
}

/// The detail pane: Properties or Info (PART-004, PART-010, PART-018).
fn detail(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, ed: &mut PartsEditor) {
    let records = state.parts_edited(ed);
    if records.is_empty() && ed.tab != Tab::Messages {
        ed.tab = Tab::Info;
    }
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!records.is_empty(), |ui| {
            ui.selectable_value(&mut ed.tab, Tab::Properties, i.tr("Properties"));
            ui.selectable_value(&mut ed.tab, Tab::Overview, i.tr("Overview"));
            // A device definition belongs to one part variant.
            let one_part = matches!(&records[..], [id] if state
                .parts
                .as_ref()
                .and_then(|p| p.session.doc.get(*id))
                .is_some_and(|o| o.class == parts::CLASS));
            ui.add_enabled_ui(one_part, |ui| {
                ui.selectable_value(&mut ed.tab, Tab::Templates, i.tr("Function templates"));
            });
            ui.add_enabled_ui(one_part, |ui| {
                ui.selectable_value(
                    &mut ed.tab,
                    Tab::UserProperties,
                    i.tr("User-defined properties"),
                );
            });
            if !one_part && matches!(ed.tab, Tab::Templates | Tab::UserProperties) {
                ed.tab = Tab::Properties;
            }
            // ADR-0071: the record-specific tables.
            // EDT-044: several records share their tabs, edited as a block.
            let specific = match state.parts.as_ref() {
                Some(db) => crate::part_structure_ui::common_tabs(&db.session.doc, &records),
                None => Vec::new(),
            };
            for (t, label) in &specific {
                ui.selectable_value(&mut ed.tab, *t, i.tr(label));
            }
            if matches!(
                ed.tab,
                Tab::Accessories
                    | Tab::Positions
                    | Tab::Entries
                    | Tab::Placement
                    | Tab::SafetyValues
                    | Tab::Doors
                    | Tab::MountingPanels
                    | Tab::MountingRails
                    | Tab::KeepOutAreas
            ) && !specific.iter().any(|(t, _)| *t == ed.tab)
            {
                ed.tab = Tab::Properties;
            }
            let pattern = matches!(&records[..], [id] if state
                .parts
                .as_ref()
                .and_then(|p| p.session.doc.get(*id))
                .is_some_and(|o| o.class == part_data::PATTERN_CLASS));
            if pattern {
                ui.selectable_value(&mut ed.tab, Tab::Points, i.tr("Connection points"));
            } else if ed.tab == Tab::Points {
                ed.tab = Tab::Properties;
            }
        });
        ui.selectable_value(&mut ed.tab, Tab::Messages, i.tr("Messages"));
        ui.selectable_value(&mut ed.tab, Tab::Info, i.tr("Info"));
    });
    ui.separator();
    match ed.tab {
        Tab::Info => info(state, ui, i, ed),
        Tab::Messages => crate::part_check_ui::messages_tab(state, ui, i, ed),
        Tab::Overview => overview(state, ui, i, ed, &records),
        Tab::Templates => templates_tab(state, ui, i, ed, records[0]),
        Tab::UserProperties => crate::part_properties_ui::tab(state, ui, i, ed, records[0]),
        Tab::Accessories
        | Tab::Positions
        | Tab::Entries
        | Tab::Placement
        | Tab::SafetyValues
        | Tab::Doors
        | Tab::MountingPanels
        | Tab::MountingRails
        | Tab::KeepOutAreas
        | Tab::Manufacturing
        | Tab::Cutouts => {
            if records.len() > 1 {
                crate::part_structure_ui::block_tab(state, ui, i, ed, &records)
            } else {
                crate::part_structure_ui::tab(state, ui, i, ed, records[0])
            }
        }
        Tab::Points => points_tab(state, ui, i, ed, records[0]),
        Tab::Properties => properties(state, ui, i, ed, &records),
    }
}

/// A pattern's Connection points tab (PART-028): its points in order with their data; new
/// points designated by the next free number.
fn points_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &mut PartsEditor,
    pattern: ObjectId,
) {
    let Some(db) = &state.parts else { return };
    let doc = &db.session.doc;
    let rows: Vec<(ObjectId, String)> = part_data::points(doc, pattern)
        .iter()
        .map(|o| (o.id, o.text(part_data::POINT_DESIGNATION_KEY).to_string()))
        .collect();
    // The point New would add: the lowest free number as its designation.
    let next = (1..)
        .map(|n: usize| n.to_string())
        .find(|d| !rows.iter().any(|(_, x)| x == d))
        .expect("a free designation");
    let (new_id, new_point) = part_data::add_point(doc, pattern, &next);
    if ed
        .template
        .is_some_and(|t| !rows.iter().any(|(id, _)| *id == t))
    {
        ed.template = None;
    }
    let mut result: Result<(), String> = Ok(());
    ui.horizontal(|ui| {
        if ui.button(i.tr("New")).clicked() {
            result = state.parts_database().and_then(|db| {
                db.session
                    .commit("New connection point", vec![new_point.clone()])
                    .map_err(|e| e.to_string())
            });
            ed.template = Some(new_id);
        }
        let selected = ed.template;
        if ui
            .add_enabled(selected.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(t) = selected
        {
            result = state.parts_database().and_then(|db| {
                db.session
                    .commit(
                        "Delete connection point",
                        vec![seized_core::command::Change::Remove(t)],
                    )
                    .map_err(|e| e.to_string())
            });
        }
    });
    if let Err(e) = result {
        ed.message = Some(e);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(160.0);
            for (id, d) in &rows {
                if ui.selectable_label(ed.template == Some(*id), d).clicked() {
                    ed.template = Some(*id);
                }
            }
        });
        ui.separator();
        ui.vertical(|ui| {
            let Some(t) = ed.template else {
                ui.weak(i.tr("Select a connection point."));
                return;
            };
            let objs = [t];
            let rows = crate::property_panel::rows_for(
                state,
                GridDoc::Parts,
                part_data::POINT_CLASS,
                &objs,
                Mode::All,
            );
            let fmt = state.display_format();
            let mut edit = None;
            egui::ScrollArea::vertical()
                .id_salt("parts_point_props")
                .max_height(ed.pane_height() - 60.0)
                .show(ui, |ui| {
                    edit = crate::property_panel::property_grid(
                        state,
                        GridDoc::Parts,
                        ui,
                        "parts_point_grid",
                        part_data::POINT_CLASS,
                        &objs,
                        &rows,
                        "",
                    );
                });
            if let Some(e) = edit {
                crate::property_panel::apply_edit(state, GridDoc::Parts, e, &fmt);
            }
        });
    });
    if let Some(m) = state.prop_ui.message.take() {
        ed.message = Some(m);
    }
}

/// The Function templates tab (PART-021, FUN-020): the variant's templates in order, each
/// labelled by its definition and description; the selected one's properties beside them.
fn templates_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &mut PartsEditor,
    part: ObjectId,
) {
    let Some(db) = &state.parts else { return };
    let doc = &db.session.doc;
    let mechanics = doc.get(part).is_some_and(function_template::is_mechanics);
    let rows: Vec<(ObjectId, String)> = function_template::templates(doc, part)
        .iter()
        .map(|t| (t.id, function_template::label(t, &state.lang)))
        .collect();
    if ed
        .template
        .is_some_and(|t| !rows.iter().any(|(id, _)| *id == t))
    {
        ed.template = None;
    }
    let mut result = Ok(());
    ui.horizontal(|ui| {
        let can_add = !(mechanics && !rows.is_empty());
        if ui
            .add_enabled(can_add, egui::Button::new(i.tr("New…")))
            .on_hover_text(i.tr("Add a function template"))
            .clicked()
        {
            ed.defining = Some((
                part,
                crate::function_definitions_ui::DefinitionsDialog {
                    choosing: true,
                    offer: crate::function_definitions_ui::Offer {
                        exact_only: true,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            ));
        }
        let selected = ed.template;
        if ui
            .add_enabled(
                selected.is_some() && !mechanics,
                egui::Button::new(i.tr("Delete")),
            )
            .clicked()
            && let Some(t) = selected
        {
            result = state.parts_remove_template(t);
        }
        for (up, label) in [(true, "Up"), (false, "Down")] {
            if ui
                .add_enabled(selected.is_some(), egui::Button::new(i.tr(label)))
                .clicked()
                && let Some(t) = selected
            {
                result = state.parts_shift_template(t, up);
            }
        }
    });
    if mechanics {
        ui.weak(i.tr("A mechanics part has exactly one function template."));
    }
    if let Err(e) = result {
        ed.message = Some(e);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(240.0);
            egui::ScrollArea::vertical()
                .id_salt("parts_templates")
                .max_height(ed.pane_height() - 60.0)
                .show(ui, |ui| {
                    if rows.is_empty() {
                        ui.weak(i.tr("No function templates"));
                    }
                    for (n, (id, label)) in rows.iter().enumerate() {
                        if ui
                            .selectable_label(
                                ed.template == Some(*id),
                                format!("{}. {label}", n + 1),
                            )
                            .clicked()
                        {
                            ed.template = Some(*id);
                        }
                    }
                });
        });
        ui.separator();
        ui.vertical(|ui| {
            let Some(t) = ed.template else {
                ui.weak(i.tr("Select a function template."));
                return;
            };
            let objs = [t];
            let rows = crate::property_panel::rows_for(
                state,
                GridDoc::Parts,
                function_template::CLASS,
                &objs,
                Mode::All,
            );
            let fmt = state.display_format();
            let mut edit = None;
            egui::ScrollArea::vertical()
                .id_salt("parts_template_props")
                .max_height(ed.pane_height() - 60.0)
                .show(ui, |ui| {
                    edit = crate::property_panel::property_grid(
                        state,
                        GridDoc::Parts,
                        ui,
                        "parts_template_grid",
                        function_template::CLASS,
                        &objs,
                        &rows,
                        "",
                    );
                });
            if let Some(e) = edit {
                let index = e.1.key == function_template::INDEX_KEY;
                crate::property_panel::apply_edit(state, GridDoc::Parts, e, &fmt);
                if index {
                    state.parts_share_index(t);
                }
            }
        });
    });
    if let Some(m) = state.prop_ui.message.take() {
        ed.message = Some(m);
    }
}

/// The Overview tab (PART-017): the overview properties read-only, then the tiles of each
/// part in turn: its image, then its schematic macro.
fn overview(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &mut PartsEditor,
    records: &[ObjectId],
) {
    let fmt = state.display_format();
    let keys = state.parts_overview_keys();
    let Some(db) = &state.parts else { return };
    let doc = &db.session.doc;
    let reg = &db.session.registry;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Configure…")).clicked() {
            ed.overview_config = Some(keys.clone());
        }
    });
    egui::Grid::new("parts_overview")
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Property"));
            for id in records {
                ui.strong(doc.get(*id).map(|o| Part(o).label()).unwrap_or_default());
            }
            ui.end_row();
            for k in &keys {
                let name = reg
                    .get(parts::CLASS, k)
                    .map_or_else(|| k.clone(), |d| d.name.clone());
                ui.label(i.tr(&name));
                for id in records {
                    ui.label(
                        doc.get(*id)
                            .and_then(|o| o.get(k))
                            .map(|v| v.display(&fmt))
                            .unwrap_or_default(),
                    );
                }
                ui.end_row();
            }
        });
    ui.separator();
    part_tiles(state, ui, i, records);
}

/// A tile of a part's preview (PART-017, UI-040).
#[derive(Debug, Clone, PartialEq)]
pub enum Tile {
    /// The part's image file, as named and as resolved.
    Image {
        part: String,
        reference: String,
        path: std::path::PathBuf,
    },
    /// A variant of its schematic macro.
    Macro {
        part: String,
        name: String,
        /// Its letter and representation type; none when the file cannot be read.
        variant: Option<(char, Option<i64>)>,
    },
    /// A variant of its graphical (3D) macro (P3D-044).
    Macro3d {
        part: String,
        name: String,
        variant: Option<(char, Option<i64>)>,
    },
}

impl AppState {
    /// The variants of macro file `name` of a part, read once; one entry without a variant
    /// when it cannot be read.
    fn tile_variants(&mut self, name: &str) -> Vec<Option<(char, Option<i64>)>> {
        // A path in full stays one when joined.
        let file = self.macros_dir.join(name);
        let read = |file: &std::path::PathBuf| {
            let v = seized_store::macro_file::variants(file).unwrap_or_default();
            v.iter().map(|v| (v.letter, v.representation)).collect()
        };
        let known = self
            .macro_variants
            .entry(file.clone())
            .or_insert_with(|| read(&file));
        match known.is_empty() {
            true => vec![None],
            false => known.iter().copied().map(Some).collect(),
        }
    }

    /// The tiles of parts `ids` (PART-017): for each part its image, the variants of its
    /// schematic macro while a project is open, then those of its graphical (3D) macro;
    /// parts without any have none.
    pub fn part_tiles(&mut self, ids: &[ObjectId]) -> Vec<Tile> {
        let Some(db) = &self.parts else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let shown: Vec<Object> = ids
            .iter()
            .filter_map(|id| db.session.doc.get(*id))
            .filter(|o| o.class == parts::CLASS)
            .cloned()
            .collect();
        for o in &shown {
            let part = Part(o).label();
            let reference = o.text(parts_tree::IMAGE_KEY);
            if let Some(path) = self.part_image_path(reference) {
                out.push(Tile::Image {
                    part: part.clone(),
                    reference: reference.to_string(),
                    path,
                });
            }
            let name = o.text(parts_tree::MACRO_KEY);
            if !name.is_empty() && self.has_project() {
                let variants = self.tile_variants(name).into_iter();
                out.extend(variants.map(|variant| Tile::Macro {
                    part: part.clone(),
                    name: name.to_string(),
                    variant,
                }));
            }
            let name = o.text(parts_tree::GRAPHIC_MACRO_KEY);
            if !name.is_empty() {
                let variants = self.tile_variants(name).into_iter();
                out.extend(variants.map(|variant| Tile::Macro3d {
                    part: part.clone(),
                    name: name.to_string(),
                    variant,
                }));
            }
        }
        out
    }
}

/// Shows the tiles of parts `ids` side by side (PART-017, UI-040).
pub fn part_tiles(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, ids: &[ObjectId]) {
    let tile = state.settings.int("user.gui.preview_tile_width").max(80) as f32;
    let tiles = state.part_tiles(ids);
    if tiles.is_empty() {
        ui.weak(i.tr("No image or macro"));
        return;
    }
    egui::ScrollArea::horizontal()
        .id_salt("part_tiles")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for t in tiles {
                    ui.vertical(|ui| {
                        ui.set_width(tile);
                        let size = egui::vec2(tile, tile);
                        match &t {
                            Tile::Image {
                                part,
                                reference,
                                path,
                            } => {
                                match state.images.texture(ui.ctx(), path) {
                                    Some(tex) => {
                                        ui.add(
                                            egui::Image::new((tex, size))
                                                .maintain_aspect_ratio(true)
                                                .fit_to_exact_size(size),
                                        );
                                    }
                                    None => {
                                        ui.weak(format!(
                                            "{}: {reference}",
                                            i.tr("Image not found")
                                        ));
                                    }
                                }
                                ui.small(format!("{part} - {}", i.tr("Image")));
                            }
                            Tile::Macro {
                                part,
                                name,
                                variant,
                            }
                            | Tile::Macro3d {
                                part,
                                name,
                                variant,
                            } => {
                                let file = state.macros_dir.join(name);
                                let picture = variant
                                    .and_then(|(c, _)| state.macro_preview(ui.ctx(), &file, c));
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_min_size(size - egui::vec2(12.0, 12.0));
                                    ui.label(name);
                                    if let Some((letter, r)) = variant {
                                        let r = r
                                            .and_then(
                                                seized_core::function::Representation::from_code,
                                            )
                                            .map_or("", |r| r.label());
                                        let v = i.tr("Variant");
                                        ui.weak(format!("{v} {letter} {}", i.tr(r)));
                                    }
                                    if let Some(t) = picture {
                                        let w = tile - 12.0;
                                        let size = egui::vec2(w, w * 297.0 / 420.0);
                                        ui.add(egui::Image::from_texture((t, size)));
                                    }
                                });
                                let kind = match &t {
                                    Tile::Macro3d { .. } => "Graphical macro",
                                    _ => "Schematic macro",
                                };
                                ui.small(format!("{part} - {}", i.tr(kind)));
                            }
                        }
                    });
                }
            });
        });
}

fn info(state: &AppState, ui: &mut egui::Ui, i: &I18n, ed: &PartsEditor) {
    let Some(db) = &state.parts else { return };
    egui::Grid::new("parts_info").num_columns(2).show(ui, |ui| {
        ui.label(i.tr("Database"));
        ui.label(db.name());
        ui.end_row();
        ui.label(i.tr("File"));
        ui.label(state.settings.text(crate::parts_ui::DATABASE_SETTING));
        ui.end_row();
        for (label, n) in state.parts_info(ed) {
            ui.label(i.tr(&label));
            ui.label(n.to_string());
            ui.end_row();
        }
    });
}

/// The Properties tab (PART-010): all, filled or scheme rows, as a tree of categories or a
/// list, with Find over names and values.
fn properties(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &mut PartsEditor,
    records: &[ObjectId],
) {
    let Some(class) = state
        .parts
        .as_ref()
        .and_then(|p| p.session.doc.get(records[0]))
        .map(|o| o.class.clone())
    else {
        return;
    };
    if let Some(db) = &state.parts {
        let doc = &db.session.doc;
        let label = |id: &ObjectId| {
            doc.get(*id).map_or_else(String::new, |o| {
                if o.class == parts::CLASS {
                    Part(o).label()
                } else {
                    o.text(parts::SHORT_NAME_KEY).to_string()
                }
            })
        };
        let names: Vec<String> = records.iter().map(label).collect();
        ui.strong(names.join(", "));
        // PART-011: why the record cannot stay as it is.
        for id in records {
            if let Some(o) = doc.get(*id).filter(|o| o.class == parts::CLASS) {
                for e in parts::check(doc, o) {
                    ui.colored_label(ui.visuals().warn_fg_color, e);
                }
                for n in seized_core::part_macro::notices(o) {
                    ui.weak(n);
                }
            }
        }
    }
    ui.horizontal(|ui| {
        ui.selectable_value(&mut ed.mode, Mode::All, i.tr("All"));
        ui.selectable_value(&mut ed.mode, Mode::Filled, i.tr("Filled"));
        ui.selectable_value(&mut ed.mode, Mode::Scheme, i.tr("Scheme"));
        ui.separator();
        ui.selectable_value(&mut ed.prop_tree, true, i.tr("Tree"));
        ui.selectable_value(&mut ed.prop_tree, false, i.tr("List"));
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut ed.prop_find).labelled_by(l.id);
    });
    let rows = crate::property_panel::rows_for(state, GridDoc::Parts, &class, records, ed.mode);
    let find = ed.prop_find.to_lowercase();
    let fmt = state.display_format();
    let mut edit = None;
    egui::ScrollArea::vertical()
        .id_salt("parts_props")
        .max_height(ed.pane_height() - 20.0)
        .show(ui, |ui| {
            if ed.prop_tree {
                let mut categories: Vec<&str> =
                    rows.iter().map(|(d, _)| d.category.as_str()).collect();
                categories.dedup();
                for c in categories {
                    let sub: Vec<_> = rows
                        .iter()
                        .filter(|(d, _)| d.category == c)
                        .cloned()
                        .collect();
                    egui::CollapsingHeader::new(i.tr(c))
                        .id_salt(("parts_cat", c))
                        .default_open(!find.is_empty() || ed.mode != Mode::All)
                        .show(ui, |ui| {
                            let out = crate::property_panel::property_grid(
                                state,
                                GridDoc::Parts,
                                ui,
                                ("parts_grid", c),
                                &class,
                                records,
                                &sub,
                                &find,
                            );
                            edit = edit.take().or(out);
                        });
                }
            } else {
                edit = crate::property_panel::property_grid(
                    state,
                    GridDoc::Parts,
                    ui,
                    "parts_grid",
                    &class,
                    records,
                    &rows,
                    &find,
                );
            }
        });
    if let Some(e) = edit {
        crate::property_panel::apply_edit(state, GridDoc::Parts, e, &fmt);
    }
    translation_buttons(state, ui, i, ed, &class, records, &rows);
    if let Some(m) = state.prop_ui.message.take() {
        ed.message = Some(m);
    }
}

/// PART-035: with a translated text selected in the grid, Multilingual input (one part) and
/// Remove translations (every part edited).
fn translation_buttons(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &mut PartsEditor,
    class: &str,
    records: &[ObjectId],
    rows: &[(PropertyDef, u16)],
) {
    let Some((c, key)) = state.prop_ui.info.clone() else {
        return;
    };
    if c != class || class != parts::CLASS {
        return;
    }
    let Some(def) = rows.iter().map(|(d, _)| d).find(|d| d.key == key) else {
        return;
    };
    if def.value_type != ValueType::MlText || !state.part_translation().translatable(&key) {
        return;
    }
    let slots: Vec<u16> = rows
        .iter()
        .filter(|(d, _)| d.key == key)
        .map(|(_, s)| *s)
        .collect();
    let def = def.clone();
    let read_only = ed.read_only || state.parts.as_ref().is_none_or(|p| p.session.read_only);
    ui.horizontal(|ui| {
        ui.label(i.tr(&def.name));
        if ui
            .add_enabled(
                !read_only && records.len() == 1,
                egui::Button::new(i.tr("Multilingual input…")),
            )
            .clicked()
        {
            ed.multilingual = state.multilingual_input(records[0], &def, &slots);
        }
        if ui
            .add_enabled(!read_only, egui::Button::new(i.tr("Remove translations")))
            .clicked()
        {
            ed.message = state.remove_part_translations(records, &key, &slots).err();
        }
        if ui
            .add_enabled(!read_only, egui::Button::new(i.tr("Translate")))
            .on_hover_text(i.tr("Translate the parts' texts from the dictionary"))
            .clicked()
        {
            ed.message = state.translate_parts(records).err();
        }
    });
}

/// Multilingual input filled from keyword `k` (TRN-027): every row of a language `k` has.
fn fill_rows(m: &mut MultilingualInput, k: &seized_core::dictionary::Keyword) {
    if let Some((_, rows)) = m.slots.first_mut() {
        for (l, t) in rows.iter_mut() {
            if !k.text(&l.0).is_empty() {
                *t = k.text(&l.0).to_string();
            }
        }
    }
}

/// The editor's own dialogs: New variant, Paste data, tree configuration, Find properties.
fn dialogs(state: &mut AppState, ctx: &egui::Context, i: &I18n, ed: &mut PartsEditor) {
    crate::part_check_ui::run_window(state, ctx, i, ed);
    if let Some(ids) = ed.assign_templates.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Assign function templates"))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(format!(
                    "{} {}",
                    i.tr("The function templates of these parts are replaced by those of their schematic macros:"),
                    ids.len()
                ));
                match crate::app::ok_cancel(ui, i, "OK") {
                    Some(true) => {
                        keep = false;
                        match state.assign_function_templates(&ids) {
                            Ok(n) => {
                                state.status = format!(
                                    "{} {n}/{}",
                                    i.tr("Function templates assigned:"),
                                    ids.len()
                                );
                            }
                            Err(e) => ed.message = Some(e),
                        }
                    }
                    Some(false) => keep = false,
                    None => {}
                }
            });
        if keep {
            ed.assign_templates = Some(ids);
        }
    }
    if let Some(mut v) = ed.new_variant.take() {
        let mut keep = true;
        egui::Window::new(i.tr("New variant"))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Variant"));
                    ui.add(egui::TextEdit::singleline(&mut v).char_limit(parts::VARIANT_LENGTH))
                        .labelled_by(l.id);
                });
                match crate::app::ok_cancel(ui, i, "OK") {
                    Some(true) => match state.parts_new_variant(ed, &v) {
                        Ok(()) => keep = false,
                        Err(e) => ed.message = Some(e),
                    },
                    Some(false) => keep = false,
                    None => {}
                }
            });
        if keep {
            ed.new_variant = Some(v);
        }
    }
    if let Some(mut d) = ed.paste_data.take() {
        let mut keep = true;
        let present = state.parts_portions(ed);
        egui::Window::new(i.tr("Paste data"))
            .collapsible(false)
            .show(ctx, |ui| {
                if d.confirm {
                    ui.label(
                        i.tr("The product groups of the parts differ. Paste the data anyway?"),
                    );
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Yes")).clicked() {
                            let portions = chosen_portions(&d);
                            ed.message = state
                                .parts_paste_data(ed, &portions, d.keep_templates)
                                .err();
                            keep = false;
                        }
                        if ui.button(i.tr("No")).clicked() {
                            keep = false;
                        }
                    });
                    return;
                }
                for (k, p) in Portion::ALL.iter().enumerate() {
                    ui.add_enabled(
                        present[k],
                        egui::Checkbox::new(&mut d.chosen[k], i.tr(p.name())),
                    );
                    if *p == Portion::Templates {
                        ui.indent("keep_templates", |ui| {
                            ui.add_enabled(
                                present[k] && d.chosen[k],
                                egui::Checkbox::new(
                                    &mut d.keep_templates,
                                    i.tr("Keep existing function templates"),
                                ),
                            );
                        });
                    }
                }
                ui.weak(i.tr("The chosen data is deleted at the targets, then replaced."));
                match crate::app::ok_cancel(ui, i, "OK") {
                    Some(true) => {
                        if state.parts_groups_differ(ed) {
                            d.confirm = true;
                        } else {
                            let portions = chosen_portions(&d);
                            ed.message = state
                                .parts_paste_data(ed, &portions, d.keep_templates)
                                .err();
                            keep = false;
                        }
                    }
                    Some(false) => keep = false,
                    None => {}
                }
            });
        if keep {
            ed.paste_data = Some(d);
        }
    }
    if let Some(mut d) = ed.tree_dialog.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Tree configuration"))
            .default_width(560.0)
            .show(ctx, |ui| keep = tree_dialog(state, ui, i, &mut d));
        if keep {
            ed.tree_dialog = Some(d);
        }
    }
    if let Some(mut d) = ed.preselections.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Preselection lists"))
            .default_width(480.0)
            .show(ctx, |ui| {
                keep = preselection_dialog(state, ui, i, ed, &mut d)
            });
        if keep {
            ed.preselections = Some(d);
        }
    }
    if let Some(mut m) = ed.multilingual.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Multilingual input"))
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.strong(i.tr(&m.name));
                for (slot, rows) in &mut m.slots {
                    if *slot > 0 {
                        ui.label(format!("[{slot}]"));
                    }
                    egui::Grid::new(("multilingual", *slot)).show(ui, |ui| {
                        for (lang, text) in rows.iter_mut() {
                            let l = ui.label(&lang.0);
                            ui.text_edit_singleline(text).labelled_by(l.id);
                            ui.end_row();
                        }
                    });
                }
                // TRN-027: the keywords found for the source text; choosing one fills
                // every language it has.
                let found = state.part_found_words(&m);
                if !found.is_empty() {
                    ui.label(i.tr("Found words"));
                    for k in &found {
                        let mut row = k
                            .texts
                            .iter()
                            .map(|(l, t)| format!("{l}: {t}"))
                            .collect::<Vec<_>>()
                            .join("  |  ");
                        if !k.comment.is_empty() {
                            row.push_str(&format!("  ({})", k.comment));
                        }
                        if ui.selectable_label(false, row).clicked() {
                            fill_rows(&mut m, k);
                        }
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button(i.tr("OK")).clicked() {
                        ed.message = state.store_multilingual(&m).err();
                        keep = false;
                    }
                    if ui.button(i.tr("Cancel")).clicked() {
                        keep = false;
                    }
                });
            });
        if keep {
            ed.multilingual = Some(m);
        }
    }
    if let Some(mut d) = ed.protection.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Write protection"))
            .default_width(420.0)
            .show(ctx, |ui| {
                keep = crate::part_protection_ui::dialog_ui(state, ui, i, &mut d)
            });
        if keep {
            ed.protection = Some(d);
        }
    }
    if let Some(mut d) = ed.export.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Export parts"))
            .default_width(520.0)
            .show(ctx, |ui| {
                keep = crate::parts_exchange_ui::export_dialog(state, ui, i, ed, &mut d)
            });
        if keep {
            ed.export = Some(d);
        }
    }
    if let Some(mut d) = ed.import.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Import parts"))
            .default_width(560.0)
            .show(ctx, |ui| {
                keep = crate::parts_exchange_ui::import_dialog(state, ui, i, &mut d)
            });
        if keep {
            ed.import = Some(d);
        }
    }
    if let Some(mut d) = ed.property_schemes.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Property schemes"))
            .default_width(560.0)
            .show(ctx, |ui| {
                keep = crate::part_properties_ui::schemes_dialog(state, ui, i, &mut d)
            });
        if keep {
            ed.property_schemes = Some(d);
        }
    }
    if let Some(mut d) = ed.migrate.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Migrate free properties"))
            .default_width(720.0)
            .show(ctx, |ui| {
                keep = crate::part_properties_ui::migrate_dialog(state, ui, i, &mut d)
            });
        if keep {
            ed.migrate = Some(d);
        }
    }
    if let Some(mut d) = ed.translation.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Translation settings"))
            .default_width(420.0)
            .show(ctx, |ui| keep = translation_dialog(state, ui, i, &mut d));
        if keep {
            ed.translation = Some(d);
        }
    }
    if let Some(mut d) = ed.categories.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Connection categories"))
            .default_width(360.0)
            .show(ctx, |ui| keep = categories_dialog(state, ui, i, &mut d));
        if keep {
            ed.categories = Some(d);
        }
    }
    if let Some(mut d) = ed.processing.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Termination processing types"))
            .default_width(420.0)
            .show(ctx, |ui| {
                keep = crate::part_lists_ui::dialog_ui(state, ui, i, &mut d);
            });
        if keep {
            ed.processing = Some(d);
        }
    }
    if let Some((part, mut d)) = ed.defining.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Function definition"))
            .default_width(880.0)
            .show(ctx, |ui| {
                match crate::function_definitions_ui::dialog_ui(state, ui, i, &mut d) {
                    crate::function_definitions_ui::Answer::Open => {}
                    crate::function_definitions_ui::Answer::Closed => keep = false,
                    crate::function_definitions_ui::Answer::Chosen(key) => {
                        match state.parts_add_template(part, &key) {
                            Ok(id) => ed.template = Some(id),
                            Err(e) => ed.message = Some(e),
                        }
                        keep = false;
                    }
                }
            });
        if keep {
            ed.defining = Some((part, d));
        }
    }
    if let Some(keys) = ed.optimize.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Optimize database"))
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(i.tr("The filters and tree configurations use these properties:"));
                if keys.is_empty() {
                    ui.weak(i.tr("None"));
                }
                for k in &keys {
                    ui.label(k);
                }
                ui.weak(i.tr("The database's statistics are refreshed and the file is compacted."));
                match crate::app::ok_cancel(ui, i, "Optimize") {
                    Some(true) => {
                        ed.message = state.optimize_parts_database().err();
                        keep = false;
                    }
                    Some(false) => keep = false,
                    None => {}
                }
            });
        if keep {
            ed.optimize = Some(keys);
        }
    }
    let fields = [
        (
            &mut ed.overview_config,
            "Configure overview",
            OVERVIEW_SETTING,
        ),
        (&mut ed.find_config, "Configure search", FIND_SETTING),
    ];
    let mut error = None;
    for (keys, title, setting) in fields {
        if let Some(e) = key_list_dialog(state, ctx, i, keys, title, setting) {
            error = Some(e);
        }
    }
    if error.is_some() {
        ed.message = error;
    }
}

/// The search property scheme toolbar (UI-036): choosing a scheme takes its properties,
/// Save and New store the ones listed.
fn find_scheme_bar(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, keys: &mut Vec<String>) {
    let shown = keys.join(",");
    let selected = state
        .find_schemes
        .iter()
        .find(|s| s.values.get(FIND_SCHEME_KEY).and_then(Value::as_text) == Some(shown.as_str()))
        .map_or_else(
            || seized_core::scheme::DEFAULT_SCHEME.to_string(),
            |s| s.name.clone(),
        );
    let Some(cmd) =
        crate::widgets::scheme_bar(ui, i, "parts_find_schemes", &state.find_schemes, &selected)
    else {
        return;
    };
    let config_root = state.config.root.clone();
    let mut name = std::mem::take(&mut state.find_scheme_name);
    let r = crate::widgets::run_scheme_cmd(
        cmd,
        crate::widgets::SchemeTarget {
            set: &mut state.find_schemes,
            selected: &selected,
            origin: seized_core::scheme::SchemeOrigin::User,
            config_root: &config_root,
        },
        &mut name,
        || BTreeMap::from([(FIND_SCHEME_KEY.to_string(), Value::Text(shown.clone()))]),
        i,
    );
    state.find_scheme_name = name;
    match r {
        Ok(out) => {
            if out.changed {
                let set = state.find_schemes.clone();
                if let Err(e) = state.save_scheme_set(&set) {
                    state.report_error(e);
                }
            }
            if let Some(n) = out.selected
                && let Some(s) = state.find_schemes.get(&n)
            {
                *keys = s
                    .values
                    .get(FIND_SCHEME_KEY)
                    .and_then(Value::as_text)
                    .unwrap_or("")
                    .split(',')
                    .map(str::trim)
                    .filter(|k| !k.is_empty())
                    .map(String::from)
                    .collect();
            }
        }
        Err(e) => state.report_error(e),
    }
}

/// A dialog choosing the ordered properties a setting lists (the Overview tab's, Find's);
/// returns an error storing them.
fn key_list_dialog(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    open: &mut Option<Vec<String>>,
    title: &str,
    setting: &str,
) -> Option<String> {
    let mut keys = open.take()?;
    let mut keep = true;
    let mut error = None;
    egui::Window::new(i.tr(title))
        .id(egui::Id::unique("parts_key_list"))
        .default_width(420.0)
        .show(ctx, |ui| {
            // UI-036: the search properties are kept as schemes too.
            if setting == FIND_SETTING {
                find_scheme_bar(state, ui, i, &mut keys);
            }
            let candidates = part_properties(state);
            crate::widgets::KeyList {
                id_salt: setting,
                candidates: &candidates,
                fixed: &[],
                editable: true,
            }
            .show(ui, i, &mut keys);
            match crate::app::ok_cancel(ui, i, "OK") {
                Some(true) => {
                    error = state
                        .set_setting(setting, Value::Text(keys.join(",")))
                        .err();
                    keep = false;
                }
                Some(false) => keep = false,
                None => {}
            }
        });
    if keep {
        *open = Some(keys);
    }
    error
}

fn chosen_portions(d: &PasteData) -> Vec<Portion> {
    Portion::ALL
        .iter()
        .zip(&d.chosen)
        .filter(|(_, on)| **on)
        .map(|(p, _)| *p)
        .collect()
}

/// `(key, name)` of every part property, by name.
fn part_properties(state: &AppState) -> Vec<(String, String)> {
    let reg = match &state.parts {
        Some(p) => &p.session.registry,
        None => seized_core::props::PropertyRegistry::shared(),
    };
    let mut v: Vec<(String, String)> = reg
        .listed(parts::CLASS)
        .map(|d| (d.key.clone(), d.name.clone()))
        .collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v
}

/// The preselection lists (FUN-042): the project's lists as schemes, their parts added from
/// the editor's selection; one of them restricts part selection. True while it stays open.
/// Shows the parts translation settings (PART-035): the target languages with Add and
/// Delete, the source language and the translated properties; false once closed.
fn translation_dialog(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut TranslationDialog,
) -> bool {
    let languages = state
        .settings
        .text(part_translation::LANGUAGES_SETTING)
        .to_string();
    let mut store: Option<(&str, String)> = None;
    ui.strong(i.tr("Translation languages"));
    for l in languages
        .split(',')
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        ui.horizontal(|ui| {
            ui.label(l);
            if ui.small_button(i.tr("Delete")).clicked() {
                store = Some((
                    part_translation::LANGUAGES_SETTING,
                    part_translation::Settings::with_target(&languages, l, false),
                ));
            }
        });
    }
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut d.language);
        if ui.button(i.tr("Add")).clicked() {
            store = Some((
                part_translation::LANGUAGES_SETTING,
                part_translation::Settings::with_target(&languages, &d.language, true),
            ));
            d.language.clear();
        }
    });
    let mut source = state
        .settings
        .text(part_translation::SOURCE_SETTING)
        .to_string();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Source language"));
        if crate::widgets::kept_line(ui, part_translation::SOURCE_SETTING, &l, &mut source) {
            store = Some((part_translation::SOURCE_SETTING, source.trim().to_string()));
        }
        ui.weak(i.tr("empty: the dialog language"));
    });
    let mut props = state
        .settings
        .text(part_translation::PROPERTIES_SETTING)
        .to_string();
    let l = ui.label(i.tr("Translated part properties"));
    let key = part_translation::PROPERTIES_SETTING;
    if crate::widgets::kept(ui, key, &mut props, |ui, t| {
        ui.add(crate::widgets::multiline(t)).labelled_by(l.id)
    }) {
        store = Some((part_translation::PROPERTIES_SETTING, props));
    }
    if let Some((key, v)) = store {
        d.error = state.set_setting(key, Value::Text(v)).err();
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    !ui.button(i.tr("Close")).clicked()
}

/// Shows the connection categories (PART-029); returns false once closed.
fn categories_dialog(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut CategoriesDialog,
) -> bool {
    let own = state
        .settings
        .text(part_data::CATEGORIES_SETTING)
        .to_string();
    let entries = part_data::categories(&own);
    egui::ScrollArea::vertical()
        .id_salt("connection_categories")
        .max_height(320.0)
        .show(ui, |ui| {
            egui::Grid::new("connection_categories_grid")
                .striped(true)
                .show(ui, |ui| {
                    for e in &entries {
                        ui.label(e.number.to_string());
                        let name = if e.legacy {
                            format!("{} ({})", e.name, i.tr("legacy"))
                        } else {
                            e.name.clone()
                        };
                        let picked = d.selected.as_deref() == Some(e.name.as_str());
                        if ui.selectable_label(picked, name).clicked() {
                            d.selected = Some(e.name.clone());
                        }
                        ui.end_row();
                    }
                });
        });
    let mut stored = None;
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut d.name);
        if ui.button(i.tr("New")).clicked() {
            stored = Some(part_data::add_category(&own, &d.name));
        }
        let custom = d
            .selected
            .as_ref()
            .is_some_and(|n| entries.iter().any(|e| &e.name == n && !e.builtin));
        if ui
            .add_enabled(custom, egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(n) = &d.selected
        {
            stored = Some(part_data::remove_category(&own, n));
        }
    });
    if let Some(r) = stored {
        d.error = r
            .and_then(|v| state.set_setting(part_data::CATEGORIES_SETTING, Value::Text(v)))
            .err();
        state.apply_part_lists();
        if d.error.is_none() {
            d.name.clear();
        }
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    !ui.button(i.tr("Close")).clicked()
}

fn preselection_dialog(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &PartsEditor,
    d: &mut PreselectionDialog,
) -> bool {
    let cmd = crate::widgets::scheme_bar(
        ui,
        i,
        "parts_preselections",
        &state.preselections,
        &d.scheme,
    );
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
    });
    if let Some(cmd) = cmd {
        d.error = state.run_preselection_scheme(cmd, d, i).err();
    }
    ui.separator();
    let mut remove = None;
    egui::ScrollArea::vertical()
        .id_salt("parts_preselection_entries")
        .max_height(260.0)
        .show(ui, |ui| {
            if d.entries.is_empty() {
                ui.weak(i.tr("No parts"));
            }
            for (k, (n, v)) in d.entries.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(if v.is_empty() {
                        n.clone()
                    } else {
                        format!("{n} ({v})")
                    });
                    if ui.small_button(i.tr("Remove")).clicked() {
                        remove = Some(k);
                    }
                });
            }
        });
    if let Some(k) = remove {
        d.entries.remove(k);
    }
    ui.horizontal(|ui| {
        if ui
            .button(i.tr("Add the selected parts"))
            .on_hover_text(i.tr("Add the parts selected in the tree or list"))
            .clicked()
        {
            let chosen = state.parts_chosen(ed);
            state.add_to_preselection(d, &chosen);
        }
        if ui.button(i.tr("Save")).clicked() {
            d.error = state
                .run_preselection_scheme(crate::widgets::SchemeCmd::Save, d, i)
                .err();
        }
        if ui
            .button(i.tr("Use for the project"))
            .on_hover_text(i.tr("Part selection offers only these parts"))
            .clicked()
        {
            d.error = state.activate_preselection(Some(&d.scheme.clone())).err();
        }
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    !ui.button(i.tr("Close")).clicked()
}

/// The tree configuration dialog (PART-006); true while it stays open.
fn tree_dialog(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut TreeDialog) -> bool {
    let cmd =
        crate::widgets::scheme_bar(ui, i, "parts_tree_schemes", &state.parts_trees, &d.scheme);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
    });
    if let Some(cmd) = cmd {
        d.error = state.run_parts_tree_scheme(cmd, d, i).err();
    }
    ui.separator();
    let mut remove = None;
    let mut swap = None;
    egui::Grid::new("parts_main_nodes")
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Main node"));
            ui.strong(i.tr("Record type"));
            ui.end_row();
            let count = d.config.main_nodes.len();
            for (k, m) in d.config.main_nodes.iter().enumerate() {
                if ui.selectable_label(d.editing == Some(k), &m.name).clicked() {
                    d.editing = Some(k);
                }
                ui.label(i.tr(m.records.label()));
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(k > 0, egui::Button::new(i.tr("Up")).small())
                        .clicked()
                    {
                        swap = Some((k, k - 1));
                    }
                    if ui
                        .add_enabled(k + 1 < count, egui::Button::new(i.tr("Down")).small())
                        .clicked()
                    {
                        swap = Some((k, k + 1));
                    }
                    if ui.small_button(i.tr("Remove")).clicked() {
                        remove = Some(k);
                    }
                });
                ui.end_row();
            }
        });
    if let Some((a, b)) = swap {
        d.config.main_nodes.swap(a, b);
        d.editing = Some(b);
    }
    if let Some(k) = remove {
        d.config.main_nodes.remove(k);
        d.editing = None;
    }
    if ui.button(i.tr("New main node")).clicked() {
        d.config.main_nodes.push(MainNode {
            records: Records::Parts,
            name: i.tr("New").to_string(),
            filter: None,
            properties: Vec::new(),
        });
        d.editing = Some(d.config.main_nodes.len() - 1);
    }
    if let Some(k) = d.editing
        && k < d.config.main_nodes.len()
    {
        ui.separator();
        main_node_editor(state, ui, i, &mut d.config.main_nodes[k]);
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        // OK stores the configuration in its scheme (shipped ones as a copy is asked for).
        Some(true) => match state.run_parts_tree_scheme(crate::widgets::SchemeCmd::Save, d, i) {
            Ok(()) => false,
            Err(e) => {
                d.error = Some(e);
                true
            }
        },
        Some(false) => false,
        None => true,
    }
}

/// One main node (PART-006): record type, name, filter and grouping properties.
fn main_node_editor(state: &AppState, ui: &mut egui::Ui, i: &I18n, m: &mut MainNode) {
    egui::Grid::new("parts_main_node")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Record type"));
            egui::ComboBox::from_id_salt("parts_main_records")
                .selected_text(i.tr(m.records.label()))
                .show_ui(ui, |ui| {
                    for r in Records::ALL {
                        ui.selectable_value(&mut m.records, r, i.tr(r.label()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut m.name).labelled_by(l.id);
            ui.end_row();
            // The filter: one of the parts filters, copied into the node.
            let l = ui.label(i.tr("Filter"));
            let shown = match &m.filter {
                None => i.tr("- Not activated -").to_string(),
                Some(f) => state
                    .parts_filter
                    .schemes
                    .iter()
                    .find(|s| {
                        seized_core::filter::Filter::from_values(&s.values)
                            .ok()
                            .as_ref()
                            == Some(f)
                    })
                    .map_or_else(|| i.tr("(own)").to_string(), |s| s.name.clone()),
            };
            egui::ComboBox::from_id_salt("parts_main_filter")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(m.filter.is_none(), i.tr("- Not activated -"))
                        .clicked()
                    {
                        m.filter = None;
                    }
                    for s in state.parts_filter.schemes.iter() {
                        if ui.selectable_label(false, &s.name).clicked() {
                            m.filter = seized_core::filter::Filter::from_values(&s.values).ok();
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
        });
    if m.records == Records::Parts {
        ui.label(i.tr("Grouping properties, outermost first"));
        let candidates = part_properties(state);
        crate::widgets::KeyList {
            id_salt: "parts_main_properties",
            candidates: &candidates,
            fixed: &[],
            editable: true,
        }
        .show(ui, i, &mut m.properties);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use seized_core::scheme::DEFAULT_SCHEME;

    fn with_db(tmp: &std::path::Path) -> Checked {
        let mut s = test_state(tmp);
        s.create_parts_database(&tmp.join("Parts")).unwrap();
        s.open_parts_editor().unwrap();
        s
    }

    fn editor(s: &mut AppState) -> PartsEditor {
        s.parts_editor.take().unwrap()
    }

    /// The index of the main node showing `r`.
    fn main_of(s: &AppState, r: Records) -> usize {
        s.parts_tree_config()
            .main_nodes
            .iter()
            .position(|m| m.records == r)
            .unwrap()
    }

    #[test]
    fn a_selection_list_on_its_default_is_not_filled() {
        // NEWS-006: the filled view hides a selection list left on (or set to) its default.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let db = s.parts.as_mut().unwrap();
        let (id, c) = parts::new_part(&db.session.doc, db.root, "A", "").unwrap();
        db.session.commit("a", vec![c]).unwrap();
        let (key, first, second) = db
            .session
            .registry
            .listed(parts::CLASS)
            .filter(|d| !d.read_only && d.slots == seized_core::props::Slots::Single)
            .find_map(|d| match &d.editor {
                seized_core::props::Editor::Choice(l) if l.len() > 1 => {
                    Some((d.key.clone(), l[0].0.clone(), l[1].0.clone()))
                }
                _ => None,
            })
            .expect("parts have a selection list");
        let rows = |s: &AppState| -> Vec<String> {
            crate::property_panel::rows_for(
                s,
                GridDoc::Parts,
                parts::CLASS,
                &[id],
                crate::property_panel::Mode::Filled,
            )
            .into_iter()
            .map(|(d, _)| d.key)
            .collect()
        };
        for (value, shown) in [(first, false), (second, true)] {
            let db = s.parts.as_mut().unwrap();
            db.session
                .commit(
                    "set",
                    vec![seized_core::command::Change::set(id, &key, value)],
                )
                .unwrap();
            assert_eq!(rows(&s).contains(&key), shown, "{key}");
        }
    }

    #[test]
    fn a_new_part_notes_its_origin_database() {
        // NEWS-005: with "set origin database" on, a new part names the database.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let mut ed = editor(&mut s);
        ed.sel = Some(Sel::Main(main_of(&s, Records::Parts)));
        s.parts_new(&mut ed).unwrap();
        let Some(Sel::Record(id)) = ed.sel.clone() else {
            panic!("the new part is selected")
        };
        let db = s.settings.text(crate::parts_ui::DATABASE_SETTING);
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert_eq!(doc.get(id).unwrap().text(parts::ORIGIN_KEY), db);
    }

    #[test]
    fn new_under_the_pattern_node_creates_a_named_pattern() {
        // PART-028: New on Connection point patterns creates New(1), which the tree lists
        // under that node; a second one is New(2).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let mut ed = editor(&mut s);
        ed.sel = Some(Sel::Main(main_of(&s, Records::ConnectionPointPatterns)));
        s.parts_new(&mut ed).unwrap();
        let Some(Sel::Record(id)) = ed.sel.clone() else {
            panic!("the new pattern is selected")
        };
        let doc = &s.parts.as_ref().unwrap().session.doc;
        let o = doc.get(id).unwrap();
        assert_eq!(o.class, part_data::PATTERN_CLASS);
        assert_eq!(o.text(part_data::PATTERN_NAME_KEY), "New(1)");
        ed.sel = Some(Sel::Main(main_of(&s, Records::ConnectionPointPatterns)));
        s.parts_new(&mut ed).unwrap();
        let Some(Sel::Record(id2)) = ed.sel.clone() else {
            panic!()
        };
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert_eq!(
            doc.get(id2).unwrap().text(part_data::PATTERN_NAME_KEY),
            "New(2)"
        );
    }

    #[test]
    fn multilingual_input_and_remove_translations_on_a_part() {
        // PART-035: with German as a target, the description is typed in both languages;
        // Remove translations leaves the source text alone. Untranslated properties offer
        // no input.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let mut ed = editor(&mut s);
        ed.sel = Some(Sel::Main(0));
        s.parts_new(&mut ed).unwrap();
        let Some(Sel::Record(id)) = ed.sel.clone() else {
            panic!()
        };
        s.set_setting(
            part_translation::LANGUAGES_SETTING,
            Value::Text("de".into()),
        )
        .unwrap();
        let reg = s.parts.as_ref().unwrap().session.registry.clone();
        let def = reg.get(parts::CLASS, "part.description").unwrap().clone();
        let mut m = s.multilingual_input(id, &def, &[0]).unwrap();
        let rows = &mut m.slots[0].1;
        assert_eq!(rows.len(), 2);
        rows[0].1 = "Tacho".into();
        rows[1].1 = "Tachometer".into();
        s.store_multilingual(&m).unwrap();
        let value = |s: &AppState| match s
            .parts
            .as_ref()
            .unwrap()
            .session
            .doc
            .get(id)
            .unwrap()
            .get("part.description")
        {
            Some(Value::MlText(m)) => m.clone(),
            v => panic!("{v:?}"),
        };
        assert!(part_translation::dependent(&value(&s)));
        s.remove_part_translations(&[id], "part.description", &[0])
            .unwrap();
        let v = value(&s);
        assert!(!part_translation::dependent(&v));
        assert_eq!(v.get_exact(&s.lang), Some("Tacho"));
        let number = reg.get(parts::CLASS, parts::NUMBER_KEY).unwrap().clone();
        assert!(s.multilingual_input(id, &number, &[0]).is_none());
    }

    #[test]
    fn part_texts_are_translated_from_the_dictionary() {
        // T6.19 AC: translating "Tacho" in a part lists the candidates and fills every target
        // language. TRN-025 AC: a property taken off the translated list is skipped.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let mut ed = editor(&mut s);
        ed.sel = Some(Sel::Main(0));
        s.parts_new(&mut ed).unwrap();
        let Some(Sel::Record(id)) = ed.sel.clone() else {
            panic!()
        };
        let source = s.lang.0.clone();
        s.set_setting(
            part_translation::LANGUAGES_SETTING,
            Value::Text("de,fr".into()),
        )
        .unwrap();
        s.create_dictionary(&tmp.path().join("d.sdict")).unwrap();
        for l in ["de", "fr"] {
            s.edit_dictionary(|f| f.add_language(l)).unwrap();
        }
        let mut k = seized_core::dictionary::Keyword::default();
        k.texts.insert(source.clone(), "Tacho".into());
        k.texts.insert("de".into(), "Tachometer".into());
        k.texts.insert("fr".into(), "Tachymètre".into());
        k.comment = "Instrument".into();
        s.save_keyword(&k, &source).unwrap();
        let reg = s.parts.as_ref().unwrap().session.registry.clone();
        let def = reg.get(parts::CLASS, "part.description").unwrap().clone();
        let mut m = s.multilingual_input(id, &def, &[0]).unwrap();
        m.slots[0].1[0].1 = "Tach".into();
        let found = s.part_found_words(&m);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].comment, "Instrument");
        fill_rows(&mut m, &found[0]);
        assert!(m.slots[0].1.iter().all(|(_, t)| !t.is_empty()));
        // The translation run over the part.
        let typed = MlText::single(s.lang.clone(), "Tacho");
        let db = s.parts_database().unwrap();
        db.session
            .commit(
                "typed",
                vec![seized_core::command::Change::set(
                    id,
                    "part.description",
                    Value::MlText(typed),
                )],
            )
            .unwrap();
        s.set_setting(
            part_translation::PROPERTIES_SETTING,
            Value::Text("part.part_variant_description".into()),
        )
        .unwrap();
        assert_eq!(s.translate_parts(&[id]).unwrap(), 0, "not translated");
        s.set_setting(
            part_translation::PROPERTIES_SETTING,
            Value::Text("part.description".into()),
        )
        .unwrap();
        assert_eq!(s.translate_parts(&[id]).unwrap(), 1);
        let v = s
            .parts
            .as_ref()
            .unwrap()
            .session
            .doc
            .get(id)
            .unwrap()
            .get("part.description")
            .and_then(Value::as_ml)
            .cloned()
            .unwrap();
        assert_eq!(
            v.get_exact(&seized_core::value::Lang::new("fr")),
            Some("Tachymètre")
        );
    }

    #[test]
    fn own_connection_categories_are_a_user_setting() {
        // PART-029: an added category follows the built-in ones and survives as a setting.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let v = part_data::add_category("", "Fibre").unwrap();
        s.set_setting(part_data::CATEGORIES_SETTING, Value::Text(v))
            .unwrap();
        let own = s.settings.text(part_data::CATEGORIES_SETTING).to_string();
        let all = part_data::categories(&own);
        let last = all.last().unwrap();
        assert_eq!((last.name.as_str(), last.builtin), ("Fibre", false));
        assert!(part_data::remove_category(&own, &all[0].name).is_err());
    }

    #[test]
    fn a_new_part_under_a_component_node_moves_to_its_subgroup() {
        // PART-008 acceptance: create a part under the parts node, set a subgroup: it shows
        // under that subgroup.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let mut ed = editor(&mut s);
        ed.sel = Some(Sel::Main(0));
        s.parts_new(&mut ed).unwrap();
        let Some(Sel::Record(id)) = ed.sel.clone() else {
            panic!("the new part is selected")
        };
        assert_eq!(s.parts_edited(&ed), vec![id]);
        let o = s.parts.as_ref().unwrap().session.doc.get(id).unwrap();
        assert_eq!(Part(o).number(), "New(1)");
        let tree = s.parts_tree(&ed);
        assert!(matches!(&tree[0].nodes[0], Node::Group { label, .. } if label == "Undefined"));
        for (k, v) in [
            (parts::GENERIC_GROUP_KEY, "electrical_engineering"),
            (parts::GROUP_KEY, "relays_contactors"),
            (parts::SUBGROUP_KEY, "contactors"),
        ] {
            s.set_part_property(&[id], k, 0, Some(Value::Text(v.into())))
                .unwrap();
        }
        let tree = s.parts_tree(&ed);
        let Node::Group { label, .. } = &tree[0].nodes[0] else {
            panic!()
        };
        assert_eq!(label, "Electrical engineering");
        // New under the subgroup node gives the new part its classification.
        ed.sel = Some(Sel::Group {
            main: 0,
            path: vec![
                (
                    parts::GENERIC_GROUP_KEY.into(),
                    Some(Value::Text("electrical_engineering".into())),
                ),
                (
                    parts::GROUP_KEY.into(),
                    Some(Value::Text("relays_contactors".into())),
                ),
                (
                    parts::SUBGROUP_KEY.into(),
                    Some(Value::Text("contactors".into())),
                ),
            ],
        });
        assert_eq!(s.parts_chosen(&ed), vec![id], "the part beneath the node");
        s.parts_new(&mut ed).unwrap();
        let Some(Sel::Record(id2)) = ed.sel.clone() else {
            panic!()
        };
        let o = s.parts.as_ref().unwrap().session.doc.get(id2).unwrap();
        assert_eq!(Part(o).number(), "New(2)");
        assert_eq!(o.text(parts::SUBGROUP_KEY), "contactors");
    }

    #[test]
    fn variants_addresses_and_their_rules() {
        // PART-008: New variant of a part; a duplicate is refused; New under the
        // manufacturers node gives New_1; an address a part names cannot be deleted.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let mut ed = editor(&mut s);
        ed.sel = Some(Sel::Main(0));
        s.parts_new(&mut ed).unwrap();
        s.parts_new_variant(&mut ed, "1").unwrap();
        ed.sel = Some(Sel::Part("New(1)".into()));
        assert!(s.parts_new_variant(&mut ed, "1").is_err(), "exists already");
        assert!(
            s.parts_new_variant(&mut ed, "1234").is_err(),
            "over 3 characters"
        );
        // A part node edits its first variant, or all of them when asked.
        ed.sel = Some(Sel::Part("New(1)".into()));
        assert_eq!(s.parts_edited(&ed).len(), 1);
        s.set_setting(TOGETHER_SETTING, Value::Bool(true)).unwrap();
        assert_eq!(s.parts_edited(&ed).len(), 2);
        ed.sel = Some(Sel::Main(main_of(&s, Records::ManufacturersSuppliers)));
        s.parts_new(&mut ed).unwrap();
        let Some(Sel::Record(m)) = ed.sel.clone() else {
            panic!()
        };
        let short = s
            .parts
            .as_ref()
            .unwrap()
            .session
            .doc
            .get(m)
            .unwrap()
            .text(parts::SHORT_NAME_KEY)
            .to_string();
        assert_eq!(short, "New_1");
        let first = s.parts_list(&ed)[0];
        s.set_part_property(
            &[first],
            parts::MANUFACTURER_KEY,
            0,
            Some(Value::Text(short)),
        )
        .unwrap();
        ed.sel = Some(Sel::Record(m));
        assert!(s.parts_delete(&mut ed).is_err(), "in use");
        // A manufacturer that does not exist is refused, and undone.
        assert!(
            s.set_part_property(
                &[first],
                parts::SUPPLIER_KEY,
                0,
                Some(Value::Text("XYZ".into()))
            )
            .is_err()
        );
    }

    #[test]
    fn the_list_never_shows_addresses_and_follows_filter_and_find() {
        // PART-004 acceptance: the list hides customers; the combination view lists the parts
        // of the selected node. PART-007 acceptance: a filter by manufacturer with a quick
        // input value narrows the tree; Find narrows it too.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let mut ed = editor(&mut s);
        let db = s.parts.as_mut().unwrap();
        let root = db.root;
        let mut changes = Vec::new();
        for (short, kind) in [
            ("LAPP", AddressKind::ManufacturerSupplier),
            ("SIE", AddressKind::ManufacturerSupplier),
            ("ACME", AddressKind::Customer),
        ] {
            let (_, c) = parts::new_address(&db.session.doc, root, kind, short, "").unwrap();
            db.session.commit("a", vec![c]).unwrap();
        }
        for (n, m) in [("LAPP.1", "LAPP"), ("LAPP.2", "LAPP"), ("SIE.1", "SIE")] {
            let (id, c) = parts::new_part(&db.session.doc, root, n, "").unwrap();
            changes.push(c);
            changes.push(seized_core::command::Change::set(
                id,
                parts::MANUFACTURER_KEY,
                Value::Text(m.into()),
            ));
        }
        db.session.commit("parts", changes).unwrap();
        assert_eq!(s.parts_list(&ed).len(), 3, "no addresses");
        let tree = s.parts_tree(&ed);
        assert_eq!(
            tree[main_of(&s, Records::Customers)].nodes.len(),
            1,
            "the customer is in the tree"
        );
        // Combination: the parts node lists every part beneath it.
        ed.sel = Some(Sel::Group {
            main: 0,
            path: vec![(parts::GENERIC_GROUP_KEY.into(), None)],
        });
        assert_eq!(s.parts_chosen(&ed).len(), 3);
        // A filter by manufacturer; quick input sets its value.
        let mut by_maker = seized_core::filter::Criterion::new(
            parts::MANUFACTURER_KEY,
            seized_core::filter::Operator::Equal,
            "",
        );
        by_maker.quick_input = true;
        let mut f = seized_core::filter::Filter::default();
        f.rows.push(seized_core::filter::Row::Criterion(by_maker));
        s.parts_filter
            .schemes
            .create(
                "By manufacturer",
                "",
                seized_core::scheme::SchemeOrigin::User,
                f.to_values(),
            )
            .unwrap();
        s.activate_filter(FilterTarget::Parts, Some("By manufacturer"))
            .unwrap();
        let (_, active) = s.parts_filter.active.as_mut().unwrap();
        let rows = active.quick_inputs()[0].clone();
        active.set_values(&rows, "LAPP");
        assert_eq!(s.parts_list(&ed).len(), 2);
        assert_eq!(
            s.parts_tree(&ed)[main_of(&s, Records::Customers)]
                .nodes
                .len(),
            1,
            "addresses are not filtered"
        );
        // The toggle switches to the unfiltered view and back.
        s.toggle_parts_filter().unwrap();
        assert_eq!(s.parts_list(&ed).len(), 3);
        s.toggle_parts_filter().unwrap();
        assert!(s.parts_filter.active.is_some());
        s.activate_filter(FilterTarget::Parts, None).unwrap();
        ed.found = Some("sie*".into());
        assert_eq!(s.parts_list(&ed).len(), 1);
        // List with preselection: the parts of the selected node only.
        ed.found = None;
        ed.sel = Some(Sel::Part("LAPP.1".into()));
        s.parts_list_preselected(&mut ed);
        assert_eq!(ed.view, View::List);
        assert_eq!(s.parts_list(&ed).len(), 1);
    }

    #[test]
    fn copy_paste_and_paste_data() {
        // PART-009: pasting a copied part node gives <original>(1) with all variants; Paste
        // data replaces only the portion chosen, at every marked target.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let mut ed = editor(&mut s);
        ed.sel = Some(Sel::Main(0));
        s.parts_new(&mut ed).unwrap();
        s.parts_new_variant(&mut ed, "1").unwrap();
        ed.sel = Some(Sel::Part("New(1)".into()));
        s.parts_copy(&mut ed).unwrap();
        assert_eq!(ed.clipboard.len(), 2);
        ed.sel = Some(Sel::Main(0));
        s.parts_paste(&mut ed).unwrap();
        assert_eq!(ed.sel, Some(Sel::Part("New(1)(1)".into())));
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert_eq!(parts::variants(doc, "New(1)(1)").len(), 2);
        // Paste data: the technical data of the first copied variant onto two targets.
        let reg = &s.parts.as_ref().unwrap().session.registry;
        let tech = reg
            .class(parts::CLASS)
            .find(|d| {
                d.category == "Electrical ratings and supply"
                    && d.value_type == seized_core::value::ValueType::Text
            })
            .unwrap()
            .key
            .clone();
        let source = ed.clipboard[0];
        s.set_part_property(&[source], &tech, 0, Some(Value::Text("230 V".into())))
            .unwrap();
        assert_eq!(
            s.parts_portions(&ed),
            vec![true, false, false, false, false, false]
        );
        ed.sel = Some(Sel::Part("New(1)(1)".into()));
        assert!(!s.parts_groups_differ(&ed));
        s.parts_paste_data(&ed, &[Portion::Technical], false)
            .unwrap();
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert!(
            parts::variants(doc, "New(1)(1)")
                .iter()
                .all(|o| o.text(&tech) == "230 V")
        );
        // Delete removes the node's variants.
        s.parts_delete(&mut ed).unwrap();
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert!(parts::variants(doc, "New(1)(1)").is_empty());
    }

    #[test]
    fn tree_configurations_are_schemes() {
        // PART-006 acceptance: a main node with two grouping properties gives two nested
        // levels above the part numbers; the configuration is chosen through the settings.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let ed = editor(&mut s);
        let i = s.i18n.clone();
        let mut d = TreeDialog {
            scheme: DEFAULT_SCHEME.into(),
            config: TreeConfig {
                main_nodes: vec![MainNode {
                    records: Records::Parts,
                    name: "By maker".into(),
                    filter: None,
                    properties: vec![parts::MANUFACTURER_KEY.into(), "part.type_number".into()],
                }],
                linked: false,
            },
            name: "Makers".into(),
            editing: None,
            error: None,
        };
        s.run_parts_tree_scheme(crate::widgets::SchemeCmd::New, &mut d, &i)
            .unwrap();
        assert_eq!(s.settings.text(TREE_SETTING), "Makers");
        assert_eq!(s.parts_tree_config().main_nodes[0].name, "By maker");
        let db = s.parts.as_mut().unwrap();
        let (_, c) = parts::new_part(&db.session.doc, db.root, "P", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let tree = s.parts_tree(&ed);
        let Node::Group { children, .. } = &tree[0].nodes[0] else {
            panic!()
        };
        let Node::Group { children, .. } = &children[0] else {
            panic!()
        };
        assert!(matches!(&children[0], Node::Part { number, .. } if number == "P"));
        // Back to Default: the built-in tree.
        s.use_parts_tree(DEFAULT_SCHEME).unwrap();
        assert_eq!(s.parts_tree_config(), TreeConfig::default());
    }

    #[test]
    fn overview_tiles_follow_each_part_in_order() {
        // PART-017 acceptance: a part with an image and a schematic macro gives its tiles in
        // the stated order; several parts follow one another. UI-040: the preview shows the
        // parts selected in the editor. Relative images lie beside the database.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut ed = editor(&mut s);
        ed.sel = Some(Sel::Main(0));
        s.parts_new(&mut ed).unwrap();
        let Some(Sel::Record(a)) = ed.sel.clone() else {
            panic!()
        };
        ed.sel = Some(Sel::Main(0));
        s.parts_new(&mut ed).unwrap();
        let Some(Sel::Record(b)) = ed.sel.clone() else {
            panic!()
        };
        let text = |v: &str| Some(Value::Text(v.into()));
        s.set_part_property(&[a], parts_tree::IMAGE_KEY, 0, text("img/a.png"))
            .unwrap();
        s.set_part_property(&[a], parts_tree::MACRO_KEY, 0, text("SIE/3RT.ema"))
            .unwrap();
        s.set_part_property(&[b], parts_tree::MACRO_KEY, 0, text("B.ema"))
            .unwrap();
        // P3D-044: the graphical macro after the schematic one.
        s.set_part_property(
            &[a],
            parts_tree::GRAPHIC_MACRO_KEY,
            0,
            text("SIE/3RT.sschlm"),
        )
        .unwrap();
        let tiles = s.part_tiles(&[a, b]);
        assert_eq!(
            tiles,
            vec![
                Tile::Image {
                    part: "New(1)".into(),
                    reference: "img/a.png".into(),
                    path: tmp.path().join("img/a.png"),
                },
                Tile::Macro {
                    part: "New(1)".into(),
                    name: "SIE/3RT.ema".into(),
                    variant: None,
                },
                Tile::Macro3d {
                    part: "New(1)".into(),
                    name: "SIE/3RT.sschlm".into(),
                    variant: None,
                },
                Tile::Macro {
                    part: "New(2)".into(),
                    name: "B.ema".into(),
                    variant: None,
                },
            ]
        );
        // Without a project the schematic macros are left out.
        let project = s.project.take();
        let tiles = s.part_tiles(&[a, b]);
        assert_eq!(tiles.len(), 2);
        assert!(matches!(tiles[1], Tile::Macro3d { .. }));
        s.project = project;
        let absolute = tmp.path().join("abs/x.png");
        assert_eq!(
            s.part_image_path(&absolute.display().to_string()),
            Some(absolute)
        );
        assert_eq!(s.parts_overview_keys()[0], parts::NUMBER_KEY);
    }

    #[test]
    fn optimize_names_the_properties_in_use_and_keeps_the_data() {
        // PART-005: Optimize database shows the properties of the filters and tree
        // configurations, then runs; the parts survive it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let mut ed = editor(&mut s);
        let mut f = seized_core::filter::Filter::default();
        f.rows.push(seized_core::filter::Row::Criterion(
            seized_core::filter::Criterion::new(
                parts::MANUFACTURER_KEY,
                seized_core::filter::Operator::Equal,
                "LAPP",
            ),
        ));
        s.parts_filter
            .schemes
            .create(
                "Lapp",
                "",
                seized_core::scheme::SchemeOrigin::User,
                f.to_values(),
            )
            .unwrap();
        let keys = s.parts_optimized_keys();
        assert!(keys.contains(&parts::MANUFACTURER_KEY.to_string()));
        assert!(
            keys.contains(&parts::SUBGROUP_KEY.to_string()),
            "the default tree's"
        );
        ed.sel = Some(Sel::Main(0));
        s.parts_new(&mut ed).unwrap();
        s.optimize_parts_database().unwrap();
        // Reopened from the file, the part is there.
        s.parts = None;
        assert_eq!(s.parts_list(&ed).len(), 0, "closed");
        s.parts_database().unwrap();
        assert_eq!(s.parts_list(&ed).len(), 1);
    }

    #[test]
    fn function_templates_travel_with_their_part() {
        // FUN-020 acceptance: three template rows store the definition. PART-009: copying
        // a part copies its templates; Paste data appends them with "keep existing"; deleting
        // a part removes them.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        let mut ed = editor(&mut s);
        ed.sel = Some(Sel::Main(0));
        s.parts_new(&mut ed).unwrap();
        let Some(Sel::Record(p)) = ed.sel.clone() else {
            panic!()
        };
        let lib = seized_core::function_definitions::library();
        let exact = |frag: &str| {
            lib.definitions
                .iter()
                .find(|d| !d.general && !d.deprecated && d.key.contains(frag))
                .unwrap()
                .key
                .clone()
        };
        let coil = exact("/coil/coil_2");
        let no = exact("/no_contact/no_contact_2");
        for k in [&coil, &no, &no] {
            s.parts_add_template(p, k).unwrap();
        }
        let count =
            |doc: &seized_core::object::Document, id| function_template::templates(doc, id).len();
        assert_eq!(count(&s.parts.as_ref().unwrap().session.doc, p), 3);
        // Copy and paste: New(1)(1) with the three templates.
        ed.sel = Some(Sel::Record(p));
        s.parts_copy(&mut ed).unwrap();
        ed.sel = Some(Sel::Main(0));
        s.parts_paste(&mut ed).unwrap();
        let copy = parts::find(&s.parts.as_ref().unwrap().session.doc, "New(1)(1)", "")
            .unwrap()
            .id;
        assert_eq!(count(&s.parts.as_ref().unwrap().session.doc, copy), 3);
        // Paste data, templates kept: six at the copy.
        assert!(s.parts_portions(&ed)[2], "the copied part has templates");
        ed.sel = Some(Sel::Record(copy));
        s.parts_paste_data(&ed, &[Portion::Templates], true)
            .unwrap();
        assert_eq!(count(&s.parts.as_ref().unwrap().session.doc, copy), 6);
        s.parts_paste_data(&ed, &[Portion::Templates], false)
            .unwrap();
        assert_eq!(count(&s.parts.as_ref().unwrap().session.doc, copy), 3);
        // Delete: no template is left behind.
        s.parts_delete(&mut ed).unwrap();
        let left = s
            .parts
            .as_ref()
            .unwrap()
            .session
            .doc
            .of_class(function_template::CLASS)
            .filter(|t| t.parent == Some(copy))
            .count();
        assert_eq!(left, 0);
        assert_eq!(count(&s.parts.as_ref().unwrap().session.doc, p), 3);
    }

    #[test]
    fn pre_filtering_preselection_and_compare_shape_the_chooser() {
        // PART-034 acceptance: pre-filtered discontinued parts are absent in part selection
        // but present in the parts editor while the option is off. FUN-042 acceptance: an
        // active preselection list hides every other part in selection. FUN-049 acceptance:
        // an eleventh compare mark is refused. PART-012: a part found by its ERP number.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = with_db(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let editor_view = editor(&mut s);
        let chooser = PartsEditor {
            choosing: true,
            ..Default::default()
        };
        let db = s.parts.as_mut().unwrap();
        let root = db.root;
        let mut ids = Vec::new();
        for n in 0..12 {
            let (id, c) = parts::new_part(&db.session.doc, root, &format!("P{n:02}"), "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
            ids.push(id);
        }
        db.session
            .commit(
                "old",
                vec![seized_core::command::Change::set(
                    ids[0],
                    parts::DISCONTINUED_KEY,
                    Value::Bool(true),
                )],
            )
            .unwrap();
        db.session
            .commit(
                "erp",
                vec![seized_core::command::Change::SetProp {
                    id: ids[3],
                    key: parts::ERP_KEY.into(),
                    slot: 2,
                    value: Some(Value::Text("4711".into())),
                }],
            )
            .unwrap();
        assert_eq!(
            parts::by_erp(&db.session.doc, 2, "4711").map(|o| o.id),
            Some(ids[3])
        );
        assert!(parts::by_erp(&db.session.doc, 1, "4711").is_none());
        // The pre-filter: current parts only.
        let mut f = seized_core::filter::Filter::default();
        f.rows.push(seized_core::filter::Row::Criterion(
            seized_core::filter::Criterion::new(
                parts::DISCONTINUED_KEY,
                seized_core::filter::Operator::NotEqual,
                "Yes",
            ),
        ));
        s.parts_filter
            .schemes
            .create(
                "Current",
                "",
                seized_core::scheme::SchemeOrigin::User,
                f.to_values(),
            )
            .unwrap();
        s.set_setting(PREFILTER_SETTING, Value::Text("Current".into()))
            .unwrap();
        assert_eq!(
            s.parts_list(&chooser).len(),
            11,
            "the discontinued part is hidden"
        );
        assert_eq!(s.parts_list(&editor_view).len(), 12, "the editor shows it");
        assert!(s.parts_title(&chooser).contains("Pre-filtering"));
        s.set_setting(PREFILTER_IN_EDITOR_SETTING, Value::Bool(true))
            .unwrap();
        assert_eq!(s.parts_list(&editor_view).len(), 11);
        s.set_setting(PREFILTER_SETTING, Value::Text(String::new()))
            .unwrap();
        // A preselection list of two parts restricts the chooser only.
        let i = s.i18n.clone();
        let mut d = PreselectionDialog {
            scheme: seized_core::scheme::DEFAULT_SCHEME.into(),
            name: "Panel A".into(),
            ..Default::default()
        };
        s.add_to_preselection(&mut d, &ids[1..3]);
        s.run_preselection_scheme(crate::widgets::SchemeCmd::New, &mut d, &i)
            .unwrap();
        s.activate_preselection(Some("Panel A")).unwrap();
        assert_eq!(s.parts_list(&chooser), ids[1..3].to_vec());
        assert_eq!(s.parts_list(&editor_view).len(), 12);
        assert_eq!(
            s.preselections.get("Panel A").map(|x| x.origin),
            Some(seized_core::scheme::SchemeOrigin::Project)
        );
        // Compare: ten at most.
        let mut ed = PartsEditor::default();
        for id in &ids[..COMPARE_LIMIT] {
            s.parts_toggle_compare(&mut ed, *id).unwrap();
        }
        assert!(s.parts_toggle_compare(&mut ed, ids[10]).is_err());
        s.parts_toggle_compare(&mut ed, ids[0]).unwrap();
        assert_eq!(ed.compare.len(), COMPARE_LIMIT - 1, "unmarked");
    }
}
