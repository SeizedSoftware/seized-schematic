//! Settings: layers, definitions, resolution and path variables (T0.5, ADR-0005;
//! spec UI-055, UI-043, UI-038).

use std::collections::BTreeMap;
use std::fmt;

use crate::value::{Lang, MlText, Value};

/// The columns of the connection point pattern tab as shipped: all of them (CAB-060).
pub const PATTERN_COLUMNS: &str = "designation,plug,bus,level,index,x,y,z,direction,\
    vector_x,vector_y,vector_z,extra,category,dimension,min_cross_section,max_cross_section,\
    max_connections,dual_sleeve,min_awg,max_awg,termination";

/// The columns the connection point table of 3D placements shows as delivered (P3D-035).
pub const CONNECTION_POINT_COLUMNS: &str = "cpp_point.connection_point_designation,\
    cpp_point.plug_designation,cpp_point.level,cpp_point.internal_external_index,\
    cpp_point.x_position,cpp_point.y_position,cpp_point.z_position,\
    cpp_point.routing_direction,\
    cpp_point.x_vector,cpp_point.y_vector,cpp_point.z_vector,cpp_point.additional_length";

/// Wheel zoom the other way round (HLIB-066).
pub const INVERT_ZOOM_SETTING: &str = "user.graphics.invert_zoom";
/// How the page editor marks what is selected or under the mouse (HDOC-066); empty: the
/// program's theme.
pub const SELECTED_COLOR_SETTING: &str = "user.graphics.selected_color";
pub const HIGHLIGHT_COLOR_SETTING: &str = "user.graphics.highlight_color";
/// The squares at a selected object's points (screen points).
pub const GRIP_SIZE_SETTING: &str = "user.graphics.grip_size";
/// HDOC-066: texts drawn smaller than this many screen points are blocks; 0 draws all.
pub const GREEKING_SETTING: &str = "user.display.greeking_limit";

/// The store a setting lives in. A setting belongs to exactly one layer; there is no cascade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Layer {
    Company,
    Station,
    User,
    Project,
}

impl Layer {
    pub const ALL: [Layer; 4] = [Layer::Company, Layer::Station, Layer::User, Layer::Project];

    pub fn key(self) -> &'static str {
        match self {
            Layer::Company => "company",
            Layer::Station => "station",
            Layer::User => "user",
            Layer::Project => "project",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Layer::Company => "Company",
            Layer::Station => "Workstation",
            Layer::User => "User",
            Layer::Project => "Project",
        }
    }
}

/// What the rows of a [`SettingType::Table`] are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableOf {
    /// Identifiers with descriptions ([`crate::pct::Identifier`], PRE-039).
    Identifiers,
    /// Pre-planning depth rules ([`crate::planning_depth::Rule`], PRE-041).
    DepthRules,
    /// References across additional representation types
    /// ([`crate::xref::AdditionalReference`], EDT-006).
    AdditionalReferences,
}

/// The kind of value a setting holds.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingType {
    Bool,
    Int {
        min: i64,
        max: i64,
    },
    Dec,
    /// A length kept in mm, shown and typed in the user's length unit.
    Length,
    Text,
    /// A text of several lines in several languages, stored as [`translations_text`] writes
    /// it (RPT-021).
    Translated,
    /// One of a fixed set of keys.
    Choice(&'static [&'static str]),
    /// A file or directory path; may contain path variables.
    Path,
    /// A password, stored encrypted with the installation's key (ADR-0183) and never shown.
    Secret,
    /// A font family installed on the computer; empty for the built-in font (GED-053).
    Font,
    /// A colour as `#rrggbb`.
    Color,
    /// A colour as `#rrggbb`, or empty for none.
    OptionalColor,
    /// The name of a plot frame (PRJ-007, ADR-0014).
    PlotFrame,
    /// Rows edited in a table on a page of their own, stored as text.
    Table(TableOf),
    /// The project group definitions, as text (UI-046).
    ProjectGroups,
    /// The number of a project group, 0 for none (UI-046).
    ProjectGroup,
    /// A connection symbol of this kind in the project, as `library:number` (CAB-019,
    /// PRE-042).
    ConnectionSymbol(crate::connection_symbol::Kind),
    /// The name of one of the project's interruption point symbol schemes (CON-038).
    InterruptionScheme,
    /// The name of a form of this form type; empty for none (EDT-012).
    Form(&'static str),
    /// A [`crate::harness_tags::Template`] over the properties of placed objects or, where
    /// true, of paths.
    Template {
        paths: bool,
    },
}

/// The texts of a [`SettingType::Translated`] setting. A plain text stands for `source`, the
/// language it was typed in, and so for every language without its own.
pub fn translations(stored: &str, source: &Lang) -> MlText {
    serde_json::from_str(stored).unwrap_or_else(|_| MlText::single(source.clone(), stored))
}

/// What a [`SettingType::Translated`] setting stores for `texts`; empty without any.
pub fn translations_text(texts: &MlText) -> String {
    if texts.is_empty() {
        String::new()
    } else {
        serde_json::to_string(texts).expect("texts serialize")
    }
}

/// Declaration of one setting.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingDef {
    /// Dotted path starting with the layer key, e.g. `user.gui.language`.
    pub path: &'static str,
    pub layer: Layer,
    pub kind: SettingType,
    pub default: Value,
    pub label: &'static str,
    pub description: &'static str,
    /// Settings-dialog page, `/`-separated below the layer, e.g. `Display/Units`.
    pub page: &'static str,
    /// Holds several values, indexed 0 to count − 1 (API-025, ADR-0100).
    pub indexed: bool,
}

impl SettingDef {
    /// The setting with several values (API-025).
    pub const fn indexed(mut self) -> Self {
        self.indexed = true;
        self
    }

    /// Full tree path of the page: `<Layer label>/<page>`.
    pub fn page_path(&self) -> String {
        format!("{}/{}", self.layer.label(), self.page)
    }

    /// Whether the value is a folder, an address or access to something (HLIB-065): wrong on
    /// another computer, or not meant for others.
    pub fn is_sensitive(&self) -> bool {
        const PARTS: [&str; 6] = [
            "token", "password", "address", "database", "server", "program",
        ];
        self.kind == SettingType::Path
            || self.layer != Layer::Project && PARTS.iter().any(|p| self.path.contains(p))
    }

    /// Hidden settings (empty page) are edited by their own dialogs, not the settings tree.
    pub fn is_hidden(&self) -> bool {
        self.page.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SettingError {
    Unknown(String),
    WrongType {
        path: String,
        expected: String,
    },
    OutOfRange {
        path: String,
        value: i64,
        min: i64,
        max: i64,
    },
    NotAChoice {
        path: String,
        value: String,
        choices: Vec<String>,
    },
    /// No value at this index (API-025): the setting has `count` values.
    Index {
        path: String,
        index: usize,
        count: usize,
    },
    /// A setting declared by code needs a path `<layer>.<module>…<name>` outside the
    /// reserved `<layer>.declared` node (ADR-0100).
    InvalidPath(String),
    /// Code cannot redeclare a built-in setting.
    BuiltIn(String),
    /// A path variable in the value is not defined.
    Variable {
        path: String,
        name: String,
    },
    /// The startup file sets it (ADR-0182): it cannot change while the program runs.
    Overridden(String),
}

impl fmt::Display for SettingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingError::Unknown(p) => write!(f, "unknown setting '{p}'"),
            SettingError::Overridden(p) => write!(
                f,
                "setting '{p}' is set by the startup file and cannot change here"
            ),
            SettingError::WrongType { path, expected } => {
                write!(f, "setting '{path}' expects {expected}")
            }
            SettingError::OutOfRange {
                path,
                value,
                min,
                max,
            } => write!(f, "setting '{path}': {value} is outside {min}..={max}"),
            SettingError::NotAChoice {
                path,
                value,
                choices,
            } => write!(
                f,
                "setting '{path}': '{value}' is not one of {}",
                choices.join(", ")
            ),
            SettingError::Index { path, index, count } => {
                write!(
                    f,
                    "setting '{path}' has {count} value(s), none at index {index}"
                )
            }
            SettingError::InvalidPath(p) => write!(f, "'{p}' is not a path for a new setting"),
            SettingError::BuiltIn(p) => write!(f, "setting '{p}' is built in"),
            SettingError::Variable { path, name } => {
                write!(f, "setting '{path}' names the unknown variable '{name}'")
            }
        }
    }
}

impl std::error::Error for SettingError {}

impl SettingDef {
    /// Parses a textual value (command line, scripts) according to the setting's type.
    pub fn parse_text(&self, text: &str) -> Result<Value, SettingError> {
        let wrong = |expected: &str| SettingError::WrongType {
            path: self.path.into(),
            expected: expected.into(),
        };
        let v = match self.kind {
            SettingType::Bool => match text.trim().to_ascii_lowercase().as_str() {
                "true" | "yes" | "1" | "on" => Value::Bool(true),
                "false" | "no" | "0" | "off" => Value::Bool(false),
                _ => return Err(wrong("yes/no")),
            },
            SettingType::Int { .. } => {
                Value::Int(text.trim().parse().map_err(|_| wrong("a whole number"))?)
            }
            SettingType::Dec | SettingType::Length => Value::Dec(
                text.trim()
                    .replace(',', ".")
                    .parse()
                    .map_err(|_| wrong("a number"))?,
            ),
            _ => Value::Text(text.to_string()),
        };
        self.validate(&v)?;
        Ok(v)
    }

    /// Checks that `v` is acceptable for this setting.
    pub fn validate(&self, v: &Value) -> Result<(), SettingError> {
        let wrong = |expected: &str| SettingError::WrongType {
            path: self.path.into(),
            expected: expected.into(),
        };
        match (&self.kind, v) {
            (SettingType::Bool, Value::Bool(_)) => Ok(()),
            (SettingType::Int { min, max }, Value::Int(i)) => {
                if (min..=max).contains(&i) {
                    Ok(())
                } else {
                    Err(SettingError::OutOfRange {
                        path: self.path.into(),
                        value: *i,
                        min: *min,
                        max: *max,
                    })
                }
            }
            (SettingType::Dec | SettingType::Length, Value::Dec(_)) => Ok(()),
            (
                SettingType::Text
                | SettingType::Translated
                | SettingType::Path
                | SettingType::Secret
                | SettingType::Font
                | SettingType::ConnectionSymbol(_)
                | SettingType::InterruptionScheme
                | SettingType::Form(_)
                | SettingType::Template { .. }
                | SettingType::PlotFrame
                | SettingType::Table(_)
                | SettingType::ProjectGroups,
                Value::Text(_),
            ) => Ok(()),
            (SettingType::OptionalColor, Value::Text(t)) if t.is_empty() => Ok(()),
            (SettingType::Color | SettingType::OptionalColor, Value::Text(t)) => {
                crate::config_prefs::parse_colour(t)
                    .map(|_| ())
                    .ok_or_else(|| wrong("a colour as #rrggbb"))
            }
            (SettingType::ProjectGroup, Value::Int(i)) => {
                if (0..=crate::project_groups::GROUPS as i64).contains(i) {
                    Ok(())
                } else {
                    Err(SettingError::OutOfRange {
                        path: self.path.into(),
                        value: *i,
                        min: 0,
                        max: crate::project_groups::GROUPS as i64,
                    })
                }
            }
            (SettingType::Choice(choices), Value::Text(s)) => {
                if choices.contains(&s.as_str()) {
                    Ok(())
                } else {
                    Err(SettingError::NotAChoice {
                        path: self.path.into(),
                        value: s.clone(),
                        choices: choices.iter().map(|c| c.to_string()).collect(),
                    })
                }
            }
            (SettingType::Bool, _) => Err(wrong("yes/no")),
            (SettingType::Int { .. }, _) => Err(wrong("a whole number")),
            (SettingType::Dec | SettingType::Length, _) => Err(wrong("a number")),
            _ => Err(wrong("text")),
        }
    }
}

/// Offers the deprecated "superior" option of device structures (PRJ-026).
pub const NON_STANDARD_STRUCTURE: &str = "project.compatibility.non_standard_structure";

const fn def(
    path: &'static str,
    layer: Layer,
    page: &'static str,
    kind: SettingType,
    default: Value,
    label: &'static str,
    description: &'static str,
) -> SettingDef {
    SettingDef {
        path,
        layer,
        kind,
        default,
        label,
        description,
        page,
        indexed: false,
    }
}

/// All declared settings.
#[derive(Debug, Clone, Default)]
pub struct SettingsRegistry {
    /// In declaration order: the order a settings page lists them (font slot 10 after 9).
    defs: indexmap::IndexMap<&'static str, SettingDef>,
    /// The settings code declared at run time (ADR-0100), which it may redeclare.
    declared: std::collections::BTreeSet<&'static str>,
}

impl SettingsRegistry {
    pub fn declare(&mut self, d: SettingDef) {
        assert!(
            d.path.starts_with(d.layer.key()),
            "setting {} must start with its layer key",
            d.path
        );
        assert!(
            self.defs.insert(d.path, d.clone()).is_none(),
            "duplicate setting {}",
            d.path
        );
    }

    pub fn get(&self, path: &str) -> Option<&SettingDef> {
        self.defs.get(path)
    }

    fn get_mut(&mut self, path: &str) -> Option<&mut SettingDef> {
        self.defs.get_mut(path)
    }

    /// Whether `path` was declared by code at run time rather than built in.
    pub fn is_declared(&self, path: &str) -> bool {
        self.declared.contains(path)
    }

    /// Declares or replaces a setting created by code (ADR-0100). Its strings are leaked
    /// into the registry's `'static` ones: they live as long as the program, and code
    /// declares few. A redeclaration with the same definition leaks nothing.
    fn declare_runtime(&mut self, path: &str, d: &Declaration) -> Result<(), SettingError> {
        if self.defs.contains_key(path) && !self.declared.contains(path) {
            return Err(SettingError::BuiltIn(path.into()));
        }
        let kind = d.kind(self.defs.get(path).map(|old| &old.kind));
        let default = d.default_value(path, &kind)?;
        if let Some(old) = self.defs.get(path)
            && old.kind == kind
            && old.default == default
            && old.indexed == d.indexed
        {
            return Ok(());
        }
        let leaked: &'static str = match self.defs.get_key_value(path) {
            Some((k, _)) => k,
            None => Box::leak(path.to_string().into_boxed_str()),
        };
        let layer = Layer::ALL
            .into_iter()
            .find(|l| leaked.split('.').next() == Some(l.key()))
            .ok_or_else(|| SettingError::InvalidPath(path.into()))?;
        let label = leaked.rsplit('.').next().unwrap_or(leaked);
        self.defs.insert(
            leaked,
            SettingDef {
                path: leaked,
                layer,
                kind,
                default,
                label,
                description: "Declared by code",
                page: "",
                indexed: d.indexed,
            },
        );
        self.declared.insert(leaked);
        Ok(())
    }

    /// Forgets the run-time settings of `layer` (before its store is loaded again).
    fn forget_declared(&mut self, layer: Layer) {
        let gone: Vec<&'static str> = self
            .declared
            .iter()
            .copied()
            .filter(|p| self.defs.get(p).is_some_and(|d| d.layer == layer))
            .collect();
        for p in gone {
            self.defs.shift_remove(p);
            self.declared.remove(p);
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &SettingDef> {
        self.defs.values()
    }

    pub fn layer(&self, layer: Layer) -> impl Iterator<Item = &SettingDef> {
        self.defs.values().filter(move |d| d.layer == layer)
    }

    /// The settings Seized Schematic declares today. Grows as features are added.
    pub fn standard() -> Self {
        use SettingType::*;
        let t = |s: &str| Value::Text(s.into());
        let mut r = Self::default();
        let langs: &'static [&'static str] = &["en", "de", "fr", "es", "it", "nl", "zh", "ru"];
        // `vec!` builds the definitions on the heap: as one array on the stack they made a frame of
        // hundreds of kilobytes in debug builds, which tests running on 2 MB threads ran out of.
        for d in vec![
            def(
                "company.name",
                Layer::Company,
                "General",
                Text,
                t("Basic"),
                "Company name",
                "Name used for the company settings store",
            ),
            def(
                "company.seats.server",
                Layer::Company,
                "General",
                Text,
                t(""),
                "Seat server",
                "Where workstations get their modules (name:port); empty: every module is available to everyone (SYS-022)",
            ),
            def(
                crate::working_section::SETTING,
                Layer::Project,
                "",
                Text,
                t(""),
                "Working sections",
                "The project's defined working sections (PRJ-077, ADR-0098)",
            ),
            def(
                crate::working_section::ACTIVE_SETTING,
                Layer::Project,
                "",
                Bool,
                Value::Bool(false),
                "Working sections on",
                "Working sections limit what users see and edit (PRJ-076)",
            ),
            def(
                crate::working_section::XREF_PREFIX_SETTING,
                Layer::Project,
                "Cross-references",
                Text,
                t(""),
                "Prefix of external cross-references",
                "Written before the cross-references subprojects keep to the original (PRJ-079)",
            ),
            def(
                crate::automated::LAST_SCHEME_SETTING,
                Layer::User,
                "",
                Text,
                t(""),
                "Automated processing scheme",
                "The automated processing scheme last run (AUTO-005)",
            ),
            def(
                crate::automated::SCRIPTS_DIR_SETTING,
                Layer::Company,
                "Paths",
                Path,
                t("$(COMPANY_CONFIG)/scripts"),
                "Scripts folder",
                "Where automated processing schemes write their scripts (AUTO-001)",
            ),
            def(
                crate::tags::SETTING,
                Layer::Company,
                "",
                Text,
                t(""),
                "Tags",
                "The tags of symbols and their assignments, shared in the company (DEV-007)",
            ),
            def(
                crate::parts::PROTECTED_SETTING,
                Layer::Company,
                "Parts",
                Text,
                t(""),
                "Write-protected part properties",
                "The part properties greyed and refused in the editor; import still changes them (PART-033)",
            ),
            // PART-041: the rights database, set per workstation (ADR-0117).
            def(
                "station.rights_database",
                Layer::Station,
                "",
                Path,
                t("$(STATION_CONFIG)/rights.srdb"),
                "Rights database",
                "The rights database this workstation signs users in with; without it the program does not start",
            ),
            def(
                "station.rights_database_source",
                Layer::Station,
                "",
                Path,
                t(""),
                "Central rights database",
                "The database the rights database of this workstation is a local copy of, taken over at each start",
            ),
            def(
                "user.rights.cloud_account",
                Layer::User,
                "",
                Text,
                t(""),
                "Cloud account",
                "The account the server confirmed last (PART-040), which signs in while the server is out of reach",
            ),
            // UI-051: the workstation's graphics performance (ADR-0118).
            def(
                crate::view3d_settings::PERFORMANCE_SETTING,
                Layer::Station,
                "Graphics",
                Choice(&["low", "medium", "high", "very_high", crate::view3d_settings::CUSTOM]),
                t("high"),
                "Available graphics performance",
                "Multisampling of 3D views: Low 1, Medium 2, High 4, Very high 8 samples; with custom, the settings below decide",
            ),
            def(
                crate::view3d_settings::DETAIL_SETTING,
                Layer::Station,
                "Graphics",
                Bool,
                Value::Bool(false),
                "Increase detail of 3D models",
                "Smoother tessellation of curved surfaces, built in the background; only at Very high performance",
            ),
            def(
                crate::view3d_settings::SAMPLES_SETTING,
                Layer::Station,
                "Graphics",
                Choice(&["1", "2", "4", "8"]),
                t("4"),
                "Anti-aliasing samples",
                "How often each pixel of a 3D view is drawn to smooth its edges; 1 smooths nothing (HDOC-064)",
            ),
            def(
                crate::view3d_settings::SHADING_SETTING,
                Layer::Station,
                "Graphics",
                Choice(&crate::view3d_settings::SHADINGS),
                t("gouraud"),
                "Shading model",
                "Flat shows every triangle, Gouraud and Phong smooth curved surfaces, Phong with gloss, Gooch shades from warm to cool colours as technical drawings do (HDOC-064)",
            ),
            def(
                crate::view3d_settings::CULLING_SETTING,
                Layer::Station,
                "Graphics",
                Int { min: 0, max: 50 },
                Value::Int(0),
                "Hide objects smaller than (pixels)",
                "Smaller objects of a 3D view are not drawn; 0 draws everything (HDOC-064)",
            ),
            def(
                crate::view3d_settings::BACKFACES_SETTING,
                Layer::Station,
                "Graphics",
                Bool,
                Value::Bool(false),
                "Hide faces seen from behind",
                "Faster, but open surfaces are seen from one side only (HDOC-064)",
            ),
            def(
                crate::view3d_settings::TRANSPARENCY_SETTING,
                Layer::Station,
                "Graphics",
                Bool,
                Value::Bool(false),
                "Alternate transparency",
                "Transparent parts are drawn as a pattern of dots: always in the right order, but coarser (HDOC-064)",
            ),
            def(
                crate::view3d_settings::FRAME_RATE_SETTING,
                Layer::Station,
                "Graphics",
                Bool,
                Value::Bool(false),
                "Constant frame rate",
                "Small objects are left out while a 3D view moves too slowly (HDOC-064)",
            ),
            def(
                crate::view3d_settings::FRAME_RATE_CULLING_SETTING,
                Layer::Station,
                "Graphics",
                Int { min: 2, max: 200 },
                Value::Int(20),
                "Constant frame rate: leave out up to (pixels)",
                "The largest object left out while the view moves (HDOC-064)",
            ),
            def(
                crate::view3d_settings::DRIVER_SETTING,
                Layer::Station,
                "Graphics",
                Choice(&["automatic", "vulkan", "direct3d", "metal", "opengl", "software"]),
                t("automatic"),
                "Graphics driver",
                "What the program draws with, from the next start; OpenGL may misbehave over remote desktop. A driver this computer lacks leaves the choice automatic (HDOC-064, HDOC-066)",
            ),
            def(
                "station.messages_dir",
                Layer::Station,
                "Paths",
                Path,
                t("$(STATION_CONFIG)/messages"),
                "System message folder",
                "Where system messages and logs of this computer are written",
            ),
            // TRN-038: the change of standard's reusable assignments, JSON, listed and
            // deleted in the Stored assignments dialog rather than the settings tree.
            def(
                "user.standard_change.master_data",
                Layer::User,
                "",
                Text,
                t("[]"),
                "Stored master data assignments",
                "Plot frames and forms the change of standard replaces in every run",
            ),
            def(
                "user.standard_change.schemes",
                Layer::User,
                "",
                Text,
                t("[]"),
                "Stored symbol assignment schemes",
                "Symbol assignment schemes the change of standard offers in every run",
            ),
            // GED-050, P3D-008, P3D-009: the 3D view (ADR-0118).
            def(
                crate::collision3d::CHECK_SETTING,
                Layer::User,
                "3D",
                Bool,
                Value::Bool(true),
                "Collision check",
                "Placing and editing 3D items is refused where items would overlap (P3D-037)",
            ),
            // P3D-054: the view page templates.
            def(
                crate::view_template::SETTING,
                Layer::Project,
                "Reports/Model views",
                Text,
                t(""),
                "Model view templates",
                "Named templates generating pages with model views of filtered basic items",
            ),
            // P3D-057: the schemes of model views.
            def(
                crate::view_schemes::LABELING_SETTING,
                Layer::Project,
                "Reports/Model views",
                Text,
                t(""),
                "Item labeling schemes",
                "Which properties label the items of a model view, by function definition",
            ),
            def(
                crate::view_dimensions::SETTING,
                Layer::Project,
                "Reports/Model views",
                Text,
                t(""),
                "Automatic dimensioning schemes",
                "What a model view dimensions by itself, and where the dimensions stand",
            ),
            def(
                crate::view_schemes::SELECTION_SETTING,
                Layer::Project,
                "Reports/Model views",
                Text,
                t(""),
                "Item selection schemes",
                "Which kinds of item a model view shows",
            ),
            // GED-048: the model view colours (ADR-0124).
            def(
                crate::model_view::LINE_COLOR_SETTING,
                Layer::Project,
                "Graphical editing/Model views",
                Color,
                t("#000000"),
                "Model view lines",
                "The colour of a model view's visible edges",
            ),
            def(
                crate::model_view::HIDDEN_COLOR_SETTING,
                Layer::Project,
                "Graphical editing/Model views",
                Color,
                t("#808080"),
                "Model view hidden lines",
                "The colour of the hidden edges a wire-frame model view shows",
            ),
            def(
                crate::view3d_settings::BACKGROUND_1_SETTING,
                Layer::User,
                "3D",
                Color,
                t("#dce3ec"),
                "Shading background 1",
                "The 3D view's background at the top; a different background 2 makes a vertical gradient",
            ),
            def(
                crate::view3d_settings::BACKGROUND_2_SETTING,
                Layer::User,
                "3D",
                Color,
                t("#8b98a8"),
                "Shading background 2",
                "The 3D view's background at the bottom",
            ),
            def(
                crate::view3d_settings::MIDDLE_BUTTON_SETTING,
                Layer::User,
                "3D",
                Choice(&["pan", "rotate"]),
                t("pan"),
                "Middle mouse button",
                "pan: middle-drag pans and Shift+middle-drag rotates; rotate: the other way round",
            ),
            def(
                crate::view3d_settings::ANIMATE_SETTING,
                Layer::User,
                "3D",
                Bool,
                Value::Bool(true),
                "Rotate when changing viewpoints",
                "Changing the viewpoint turns the view to it instead of jumping",
            ),
            def(
                crate::view3d_settings::CUBE_VISIBLE_SETTING,
                Layer::User,
                "3D",
                Bool,
                Value::Bool(true),
                "Navigation cube visible",
                "The cube at the top right of 3D views",
            ),
            def(
                crate::view3d_settings::TRIAD_SETTING,
                Layer::User,
                "3D",
                Bool,
                Value::Bool(true),
                "Coordinate axes visible",
                "The X, Y and Z axes at the origin of 3D views (HDOC-064)",
            ),
            def(
                crate::view3d_settings::ROTATION_CENTRE_SETTING,
                Layer::User,
                "3D",
                Bool,
                Value::Bool(false),
                "Show the centre of rotation",
                "A mark at the point the view turns about, while the mouse turns it (HDOC-064)",
            ),
            def(
                crate::view3d_settings::TURN_CENTRE_SETTING,
                Layer::User,
                "3D",
                Bool,
                Value::Bool(true),
                "Show the centre of rotation of a 3D mouse",
                "A black dot at the point the view turns about, while a 3D mouse turns it (HLIB-047)",
            ),
            def(
                crate::view3d_settings::CUBE_SIZE_SETTING,
                Layer::User,
                "3D",
                Choice(&["very_small", "small", "medium", "large", "very_large"]),
                t("medium"),
                "Navigation cube size",
                "The cube and its buttons together",
            ),
            def(
                crate::view3d_settings::REPRESENTATION_SETTING,
                Layer::User,
                "3D",
                Text,
                t("sign"),
                "Representation of items",
                "What item names show besides the designation, comma-separated: sign, description, device_tag, part_number, item_number",
            ),
            def(
                crate::view3d_settings::COLLISION_COLOR_SETTING,
                Layer::User,
                "3D",
                Color,
                t("#e61a1a"),
                "Collision colour",
                "Items that would collide",
            ),
            def(
                crate::view3d_settings::ACTIVE_SURFACE_COLOR_SETTING,
                Layer::User,
                "3D",
                Color,
                t("#1e6edc"),
                "Active mounting surface colour",
                "The outline of the mounting surface placed on",
            ),
            def(
                crate::view3d_settings::ACTIVE_BUNDLE_COLOR_SETTING,
                Layer::User,
                "3D",
                Color,
                t("#d08a1e"),
                "Active copper bundle colour",
                "The outline of the copper bundle the busbar being placed joins",
            ),
            // P3D-011 (ADR-0139): what a simplified layout space reduces.
            def(
                crate::view3d_settings::SIMPLIFIED_STRIPS_SETTING,
                Layer::User,
                "3D",
                Bool,
                Value::Bool(true),
                "Simplify terminal strips",
                "In a simplified layout space a terminal strip is one block with its device tag",
            ),
            def(
                crate::view3d_settings::SIMPLIFIED_MACROS_SETTING,
                Layer::User,
                "3D",
                Bool,
                Value::Bool(true),
                "Simplify 3D macros, rails and wire ducts",
                "In a simplified layout space these are cuboids of their dimensions",
            ),
            def(
                crate::view3d_settings::GRID_SNAP_SETTING,
                Layer::User,
                "3D",
                Bool,
                Value::Bool(false),
                "Snap to grid",
                "Points picked in the 3D view lie on the crossings of the 3D grid of the mounting surface",
            ),
            def(
                crate::view3d_settings::GRID_SIZE_SETTING,
                Layer::User,
                "3D",
                Dec,
                Value::Dec(10.0),
                "3D grid",
                "The increment of the 3D grid in mm",
            ),
            def(
                crate::view3d_settings::GRID_SHOW_SETTING,
                Layer::User,
                "3D",
                Bool,
                Value::Bool(true),
                "Show grid",
                "The 3D grid's lines on the mounting surface placed on or activated",
            ),
            def(
                crate::view3d_settings::GRID_SIZES_SETTING,
                Layer::User,
                "3D",
                Text,
                t("1;5;10;25;50"),
                "Grid sizes",
                "Up to five grid sizes in mm, separated by semicolons, offered above the 3D view",
            ),
            def(
                crate::view3d_settings::HOME_VIEW_SETTING,
                Layer::User,
                "3D",
                Choice(&[
                    "top", "bottom", "left", "right", "front", "rear", "sw", "se", "ne", "nw",
                    crate::view3d_settings::OWN_HOME,
                ]),
                t("sw"),
                "Home view",
                "The view the cube's home button and the home view shortcut select",
            ),
            def(
                crate::view3d_settings::OWN_HOME_SETTING,
                Layer::User,
                "3D",
                Text,
                t(""),
                "Own home view",
                "Azimuth, elevation and roll in degrees, for the home view that is your own; Shift+click on the home button keeps the view as it is",
            ),
            def(
                "user.gui.language",
                Layer::User,
                "Languages",
                Choice(langs),
                t("en"),
                "Dialog language",
                "Language of menus and dialogs",
            ),
            def(
                "user.gui.alt_language",
                Layer::User,
                "Languages",
                Choice(langs),
                t("en"),
                "Alternative language",
                "Used when the project language has no dictionary language",
            ),
            def(
                "user.gui.theme",
                Layer::User,
                "User interface",
                Choice(&["system", "light", "dark"]),
                t("system"),
                "Design",
                "Light, dark or automatic (follow the operating system)",
            ),
            def(
                "user.gui.recent_count",
                Layer::User,
                "User interface",
                Int { min: 0, max: 25 },
                Value::Int(10),
                "Recently used projects",
                "Number of entries in the recent and pinned project lists",
            ),
            def(
                "user.session.restore",
                Layer::User,
                "User interface",
                Bool,
                Value::Bool(true),
                "Open most recent projects",
                "Reopen the projects that were open at exit",
            ),
            def(
                "user.session.open_last_page",
                Layer::User,
                "User interface",
                Bool,
                Value::Bool(true),
                "Open most recent page",
                "Also reopen the last page (needs the previous option)",
            ),
            def(
                "user.gui.show_ids",
                Layer::User,
                "User interface",
                Bool,
                Value::Bool(false),
                "Display identifying numbers",
                "Show property keys and command ids next to names",
            ),
            def(
                "user.display.length_unit",
                Layer::User,
                "Display/Units",
                Choice(&["mm", "cm", "m", "in", "ft"]),
                t("mm"),
                "Length",
                "Unit used to display lengths",
            ),
            def(
                "user.display.weight_unit",
                Layer::User,
                "Display/Units",
                Choice(&["kg", "lb"]),
                t("kg"),
                "Weight",
                "Unit used to display weights",
            ),
            def(
                "user.display.graphical_color",
                Layer::User,
                "Display/2D",
                Int { min: 0, max: 255 },
                Value::Int(8),
                "Colour of graphical components",
                "Palette colour graphical functions and their texts are drawn in",
            ),
            def(
                crate::compare::REPLACEMENTS_SETTING,
                Layer::Project,
                "Revisions",
                Text,
                t(""),
                "Structure identifier replacement scheme",
                "Identifiers named differently in the project than in the reference: block key, reference designation, project designation, tab-separated, one per line (PDAT-045)",
            ),
            def(
                crate::compare::MAX_SHOWN_SETTING,
                Layer::Project,
                "Revisions",
                Int {
                    min: 1,
                    max: 1_000_000,
                },
                Value::Int(1000),
                "Maximum displayed results",
                "How many property comparison results the results dialog shows; all are stored (PDAT-053)",
            ),
            def(
                crate::revision::SHOW_MARKERS_SETTING,
                Layer::User,
                "Revisions",
                Bool,
                Value::Bool(true),
                "Show revision markers",
                "Draw revision clouds around changed objects and the deletion markers (PDAT-047)",
            ),
            def(
                crate::revision::ADDED_COLOR_SETTING,
                Layer::User,
                "Revisions",
                Int { min: 0, max: 255 },
                Value::Int(9),
                "Colour of added objects' markers",
                "Palette colour of the revision cloud of an added object (PDAT-048)",
            ),
            def(
                crate::revision::CHANGED_COLOR_SETTING,
                Layer::User,
                "Revisions",
                Int { min: 0, max: 255 },
                Value::Int(1),
                "Colour of changed objects' markers",
                "Palette colour of the revision cloud of a changed object (PDAT-048)",
            ),
            def(
                crate::revision::DELETED_COLOR_SETTING,
                Layer::User,
                "Revisions",
                Int { min: 0, max: 255 },
                Value::Int(21),
                "Colour of deletion markers",
                "Palette colour of deletion markers (PDAT-048, PDAT-049)",
            ),
            def(
                crate::revision::REPORT_COLOR_SETTING,
                Layer::User,
                "Revisions",
                Int { min: 0, max: 255 },
                Value::Int(5),
                "Colour of markers new in reports",
                "Palette colour of the revision cloud of a text an updated report did not hold before (PDAT-048)",
            ),
            def(
                crate::revision::INDIVIDUAL_SETTING,
                Layer::User,
                "Revisions",
                Bool,
                Value::Bool(true),
                "Individually mark modified elements in groups",
                "Each changed element of a group or a new page has a marker of its own; off, the group or the page has one (PDAT-048)",
            ),
            def(
                crate::revision::TEXT_OUTSIDE_SETTING,
                Layer::User,
                "Revisions",
                Bool,
                Value::Bool(true),
                "Do not highlight marker text",
                "Marker texts stand outside the revision cloud, else inside it; the text of a group marked as a whole always stands inside (PDAT-048)",
            ),
            def(
                crate::revision::FIXED_SIZE_SETTING,
                Layer::User,
                "Revisions",
                Bool,
                Value::Bool(false),
                "Fixed marker size",
                "Revision clouds keep the marker size instead of adjusting to the object (PDAT-048)",
            ),
            def(
                crate::revision::SIZE_SETTING,
                Layer::User,
                "Revisions",
                Dec,
                Value::Dec(5.0),
                "Marker size (mm)",
                "The fixed size of revision clouds, or their minimum size when they adjust to the object (PDAT-048)",
            ),
            def(
                crate::revision::WATERMARK_SETTING,
                Layer::Project,
                "Revisions",
                Text,
                t("Draft"),
                "Watermark",
                "What draft pages show at their centre until they are completed (PDAT-036)",
            ),
            def(
                crate::revision::SCHEME_SETTING,
                Layer::Project,
                "Revisions",
                Text,
                t("A-Z"),
                "Revision index scheme",
                "Prefix, counter characters in brackets and suffix, e.g. Rev[0-9] or [A,K,S]; without brackets the characters alone (PDAT-054)",
            ),
            def(
                crate::revision::WIDTH_SETTING,
                Layer::Project,
                "Revisions",
                Int { min: 0, max: 9 },
                Value::Int(0),
                "Minimum counter digits",
                "The revision index counter's minimum width, padded with the filler; 0: as wide as it needs (PDAT-054)",
            ),
            def(
                crate::revision::FILLER_SETTING,
                Layer::Project,
                "Revisions",
                Text,
                t("0"),
                "Counter filler",
                "The character padding the revision index counter to its minimum width (PDAT-054)",
            ),
            def(
                crate::revision::PROMPT_DESCRIPTION_SETTING,
                Layer::Project,
                "Revisions",
                Bool,
                Value::Bool(false),
                "Always prompt for the page modification description",
                "An edit that makes a page of the revision project a draft asks for its description and reason (PDAT-052)",
            ),
            def(
                crate::revision::PROMPT_TEXT_SETTING,
                Layer::Project,
                "Revisions",
                Bool,
                Value::Bool(false),
                "Always prompt for marker text",
                "An edit that marks objects of the revision project asks for the marker text, the automatic one suggested (PDAT-052)",
            ),
            def(
                crate::revision::PDF_ON_COMPLETION_SETTING,
                Layer::Project,
                "Revisions",
                Bool,
                Value::Bool(false),
                "Output project as PDF on completion",
                "Completing the project writes a PDF of all its pages, as the PDF export's scheme says (PDAT-039, PDAT-052)",
            ),
            def(
                crate::revision::KEEP_ON_INSERT_SETTING,
                Layer::User,
                "Revisions",
                Bool,
                Value::Bool(false),
                "Keep revision data on insertion",
                "Pasted pages and inserted page macros keep their revision data and draft marks (MAC-025, PDAT-036)",
            ),
            def(
                crate::revision::ALWAYS_COMPLETE_SETTING,
                Layer::Project,
                "Revisions",
                Text,
                t(""),
                "Always complete page types",
                "Page types completed even when unchanged, comma-separated keys (PDAT-052)",
            ),
            def(
                crate::revision::NEVER_COMPLETE_SETTING,
                Layer::Project,
                "Revisions",
                Text,
                t(""),
                "Never complete page types",
                "Page types never completed, comma-separated keys (PDAT-052)",
            ),
            def(
                crate::xref::ADDITIONAL_COLOR_SETTING,
                Layer::User,
                "Display/2D",
                Int { min: -1, max: 255 },
                Value::Int(-1),
                "Colour of additional representation types",
                "Palette colour symbols of the representation types additional multi-line, fluid power and P&I are drawn in; -1: as pair cross-references, in their own (EDT-006)",
            ),
            def(
                crate::options::FADED_COLOR_SETTING,
                Layer::User,
                "Display/2D",
                Int { min: 0, max: 255 },
                Value::Int(244),
                "Colour of switched-off project options",
                "Palette colour the content of switched-off project options is drawn in when they are shown transparently (MAC-029)",
            ),
            def(
                crate::options::TRANSPARENT_SETTING,
                Layer::Project,
                "Display/2D",
                Bool,
                Value::Bool(false),
                "Show switched-off project options transparently",
                "Draw what switched-off project options hold lighter instead of hiding it; reports, connections and search treat it as hidden all the same (MAC-029)",
            ),
            def(
                "user.display.external_color",
                Layer::User,
                "Display/2D",
                Int { min: 0, max: 255 },
                Value::Int(5),
                "Colour of external components",
                "Palette colour external functions and their texts are drawn in",
            ),
            def(
                GREEKING_SETTING,
                Layer::User,
                "Display/Graphics",
                Int { min: 0, max: 100 },
                Value::Int(0),
                "Text greeking limit (screen points)",
                "Texts drawn smaller than this are shown as blocks, which draws large pages faster; 0 draws every text (HDOC-066, HLIB-068)",
            ),
            def(
                "user.display.decimals",
                Layer::User,
                "Display/Units",
                Int { min: 0, max: 8 },
                Value::Int(2),
                "Decimal places",
                "Decimal places shown for lengths and weights",
            ),
            def(
                crate::panel_layout::DIRECTION_SETTING,
                Layer::User,
                "Graphical editing/2D panel layout",
                Choice(&["horizontal", "vertical"]),
                t("horizontal"),
                "Direction of equipment",
                "Multiple placement runs left to right, or top to bottom (GED-086)",
            ),
            def(
                crate::panel_layout::ROTATION_SETTING,
                Layer::User,
                "Graphical editing/2D panel layout",
                Dec,
                Value::Dec(0.0),
                "Rotation angle",
                "Degrees counter-clockwise a part is turned when placed (GED-086)",
            ),
            def(
                crate::panel_layout::HANDLE_SETTING,
                Layer::User,
                "Graphical editing/2D panel layout",
                Choice(&crate::panel_layout::HANDLE_CODES),
                t("middle_left"),
                "Handle",
                "The point of a part that goes where you click (GED-086)",
            ),
            def(
                crate::panel_layout::APPLY_SETTING,
                Layer::User,
                "Graphical editing/2D panel layout",
                Choice(&crate::panel_layout::Apply::CODES),
                t("macro_dimensions"),
                "Apply",
                "What a placement's size and look come from: the part's dimensions, its macro scaled into them, its macro in its own size, or the Extension and distance dialog before each placement, without or with the macro (GED-086)",
            ),
            def(
                crate::panel_layout::MACRO_HANDLE_SETTING,
                Layer::User,
                "Graphical editing/2D panel layout",
                Bool,
                Value::Bool(false),
                "By preference from macro",
                "A part drawn by its macro is held at the macro's own handle (GED-086)",
            ),
            def(
                "user.graphics.grid_sizes",
                Layer::User,
                "Graphical editing",
                Text,
                t("1;2;4;8;16"),
                "Grid sizes",
                "Up to five grid sizes in mm, separated by semicolons, offered in the editor status bar",
            ),
            def(
                "user.graphics.increment_graphical",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Increment in drawing units",
                "The keyboard cursor moves by millimetres instead of grid steps",
            ),
            def(
                "user.graphics.increment_x",
                Layer::User,
                "Graphical editing",
                Dec,
                Value::Dec(1.0),
                "Increment X",
                "Horizontal step of the keyboard cursor: grid steps, or mm in drawing units",
            ),
            def(
                "user.graphics.increment_y",
                Layer::User,
                "Graphical editing",
                Dec,
                Value::Dec(1.0),
                "Increment Y",
                "Vertical step of the keyboard cursor: grid steps, or mm in drawing units",
            ),
            def(
                crate::potential::POTENTIAL_TRACKING_COLOR_SETTING,
                Layer::User,
                "Graphical editing",
                Int { min: 0, max: 255 },
                Value::Int(1),
                "Potential tracking colour",
                "Palette colour a tracked potential is highlighted in",
            ),
            def(
                crate::potential::SIGNAL_TRACKING_COLOR_SETTING,
                Layer::User,
                "Graphical editing",
                Int { min: 0, max: 255 },
                Value::Int(27),
                "Signal tracking colour",
                "Palette colour a tracked signal is highlighted in",
            ),
            def(
                crate::net::TRACKING_COLOR_SETTING,
                Layer::User,
                "Graphical editing",
                Int { min: 0, max: 255 },
                Value::Int(6),
                "Net tracking colour",
                "Palette colour a tracked net is highlighted in",
            ),
            def(
                "user.graphics.background",
                Layer::User,
                "Graphical editing",
                Choice(&["white", "black", "gray"]),
                t("white"),
                "Colour scheme",
                "Background of the graphical editor; element colours adapt to it",
            ),
            def(
                crate::symbol_page::SHOW_ROTATED_SETTING,
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Show rotated placements",
                "Symbol pages show the rotated placements of placed properties instead of the normal ones",
            ),
            def(
                crate::symbol_page::NUMBERS_SETTING,
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Properties as numbers",
                "Symbol and form pages show placed properties and placeholder texts as numbers, and print them so",
            ),
            def(
                crate::form_page::HIDE_PLACEHOLDERS_SETTING,
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Hide placeholder texts",
                "Form pages hide their placeholder texts, for editing the graphics",
            ),
            def(
                crate::form_page::PATHS_SETTING,
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Show form rows and columns",
                "Form pages draw the division into rows and columns",
            ),
            // CAB-045, CAB-049: the global extra length of routed connections.
            def(
                crate::routing::EXTRA_SETTING,
                Layer::Project,
                "Routing connections",
                Dec,
                Value::Dec(0.0),
                "Extra length (mm)",
                "Added to every routed connection: half to its track, a quarter to each end",
            ),
            // CAB-054: the connection property connection filters on paths compare.
            def(
                crate::routing::FILTER_PROPERTY_SETTING,
                Layer::Project,
                "Routing connections",
                Text,
                Value::Text(crate::connection_data::COLOR_KEY.into()),
                "Connection filter criterion",
                "The property of a connection, or of its wire's part, whose values the connection filters of routing paths, wire ducts and 3D routing aids allow",
            ),
            // CAB-054: the values offered on the routing paths.
            def(
                crate::routing::FILTER_VALUES_SETTING,
                Layer::Project,
                "Routing connections",
                Text,
                Value::Text(String::new()),
                "Connection filter values",
                "Up to 100 values the connection filters of routing paths, wire ducts and 3D routing aids choose from, separated by semicolons",
            ),
            // CON-043: what the routing track lists.
            def(
                crate::topology::SUPPRESS_UNPLACED_SETTING,
                Layer::Project,
                "Routing connections",
                Bool,
                Value::Bool(false),
                "Suppress unplaced topology routing paths in the routing track",
                "Routing paths that are not placed on a page are left out of the shown routing track",
            ),
            def(
                crate::topology::POINTS_IN_TRACK_SETTING,
                Layer::Project,
                "Routing connections",
                Bool,
                Value::Bool(false),
                "Output routing points with length in the routing track",
                "Routing points with a routing length are listed between the paths of the shown routing track",
            ),
            // CON-039, CAB-045: the routing connections on topology pages.
            def(
                crate::routing::SHOW_SETTING,
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(true),
                "Show routing connections",
                "Topology pages draw routed connections along their paths and the others as direct lines",
            ),
            // GED-051: the property dialog after inserting topology objects.
            def(
                crate::topology::DIALOG_SETTING,
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(true),
                "Properties while inserting routing points and routing paths",
                "Open the property dialog after inserting a routing point or routing path",
            ),
            def(
                "user.graphics.show_invisible",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Show invisible elements",
                "Draw invisible elements in their own colour, so they can be selected and edited",
            ),
            def(
                "user.graphics.show_insertion_points",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Show insertion points",
                "Mark the insertion points of texts (and symbols) with small filled squares",
            ),
            def(
                crate::smart_connect::SETTING,
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Smart connect",
                "Cutting and pasting schematic parts ends their cut connections in numbered interruption points (CON-037)",
            ),
            def(
                crate::smart_connect::SCHEMES_SETTING,
                Layer::Project,
                "",
                Text,
                t(""),
                "Interruption point symbol schemes",
                "The symbols, property arrangements and distances of the interruption points smart connect makes, by name (CON-038)",
            ),
            def(
                crate::groups::GROUPING_SETTING,
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(true),
                "Grouping",
                "Picking a member of a group picks the whole group; off, every element is on its own",
            ),
            def(
                "user.editing.global",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Global editing",
                "A DT changed in the properties dialog changes every function of the device",
            ),
            def(
                "user.graphics.direct_editing",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Direct editing",
                "Double-clicking a text edits it in place instead of opening its properties",
            ),
            def(
                "user.graphics.show_empty_texts",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Show empty texts",
                "Show texts without content as a placeholder, so they can be selected and deleted",
            ),
            def(
                "user.graphics.cursor",
                Layer::User,
                "Graphical editing",
                Choice(&["small", "crosshairs"]),
                t("small"),
                "Cursor",
                "A small cross, or crosshairs across the whole editor",
            ),
            def(
                "user.graphics.multiple_clipboards",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Multiple clipboards",
                "Copy and cut ask for a description and keep each clipboard; paste offers a choice",
            ),
            def(
                "user.graphics.no_clipboard_description",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Do not show description dialog",
                "With multiple clipboards, copy and cut keep each clipboard without asking for a description (MAC-025)",
            ),
            def(
                "user.graphics.scroll",
                Layer::User,
                "Graphical editing",
                Choice(&["Word processing", "CAD"]),
                t("Word processing"),
                "Scroll behaviour",
                "As in word processing (the wheel scrolls, Ctrl+wheel zooms) or as in CAD (the \
                 wheel zooms, Ctrl+wheel scrolls); Shift+wheel scrolls sideways",
            ),
            def(
                INVERT_ZOOM_SETTING,
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Invert mouse zoom",
                "Turning the wheel towards you zooms in, on pages and in 3D views (HLIB-066)",
            ),
            def(
                SELECTED_COLOR_SETTING,
                Layer::User,
                "Graphical editing",
                OptionalColor,
                t(""),
                "Color of selected objects",
                "On pages, as #rrggbb; empty: the color of the program's theme (HDOC-066)",
            ),
            def(
                HIGHLIGHT_COLOR_SETTING,
                Layer::User,
                "Graphical editing",
                OptionalColor,
                t(""),
                "Color of objects under the mouse",
                "On pages, as #rrggbb; empty: the color of the program's theme (HDOC-066)",
            ),
            def(
                GRIP_SIZE_SETTING,
                Layer::User,
                "Graphical editing",
                Int { min: 3, max: 30 },
                Value::Int(7),
                "Grip size",
                "The edge of the squares at a selected object's points, in points of the screen (HDOC-066)",
            ),
            // Output (PAGE-051, PAGE-052): print margins are shared by printing and PDF
            // export; the PDF's paper is the plot frame's or a chosen format.
            def(
                "user.print.margin_left",
                Layer::User,
                "Output",
                Dec,
                Value::Dec(10.0),
                "Left margin (mm)",
                "No-print zone at the left edge, for printing and PDF export",
            ),
            def(
                "user.print.margin_right",
                Layer::User,
                "Output",
                Dec,
                Value::Dec(10.0),
                "Right margin (mm)",
                "No-print zone at the right edge, for printing and PDF export",
            ),
            def(
                "user.print.margin_top",
                Layer::User,
                "Output",
                Dec,
                Value::Dec(10.0),
                "Top margin (mm)",
                "No-print zone at the top edge, for printing and PDF export",
            ),
            def(
                "user.print.margin_bottom",
                Layer::User,
                "Output",
                Dec,
                Value::Dec(10.0),
                "Bottom margin (mm)",
                "No-print zone at the bottom edge, for printing and PDF export",
            ),
            // Printing (PAGE-055): fitted to the paper or at exact scale, black and white.
            def(
                "user.print.paper_width",
                Layer::User,
                "Output/Printing",
                Dec,
                Value::Dec(297.0),
                "Paper width (mm)",
                "Width of the paper printed on",
            ),
            def(
                "user.print.paper_height",
                Layer::User,
                "Output/Printing",
                Dec,
                Value::Dec(210.0),
                "Paper height (mm)",
                "Height of the paper printed on",
            ),
            def(
                "user.print.size",
                Layer::User,
                "Output/Printing",
                Choice(&["fit", "exact"]),
                t("fit"),
                "Print size",
                "Scaled to the paper, or to scale 1:1 (what does not fit is cut off)",
            ),
            def(
                "user.print.keep_aspect",
                Layer::User,
                "Output/Printing",
                Bool,
                Value::Bool(true),
                "Keep aspect ratio",
                "Scaled pages keep their proportions; off: stretched to cover the paper",
            ),
            def(
                "user.print.page_scale",
                Layer::User,
                "Output/Printing",
                Bool,
                Value::Bool(false),
                "To page scale",
                "At 1:1, pages with a scale print at that scale rather than their frame's size",
            ),
            def(
                "user.print.factor_x",
                Layer::User,
                "Output/Printing",
                Dec,
                Value::Dec(1.0),
                "Horizontal factor",
                "Corrects a printer's horizontal scale at 1:1 (200 mm printing 199 mm: 200/199)",
            ),
            def(
                "user.print.factor_y",
                Layer::User,
                "Output/Printing",
                Dec,
                Value::Dec(1.0),
                "Vertical factor",
                "Corrects a printer's vertical scale at 1:1",
            ),
            def(
                "user.print.position",
                Layer::User,
                "Output/Printing",
                Choice(&[
                    "center",
                    "top_left",
                    "top_right",
                    "bottom_left",
                    "bottom_right",
                ]),
                t("center"),
                "Print position",
                "Where a page printed to scale sits on the paper",
            ),
            def(
                "user.print.black_white",
                Layer::User,
                "Output/Printing",
                Bool,
                Value::Bool(true),
                "Print in black and white",
                "All elements but images black on white",
            ),
            def(
                "user.print.invert_white",
                Layer::User,
                "Output/Printing",
                Bool,
                Value::Bool(false),
                "Invert white graphical elements",
                "In black and white, white elements print black too",
            ),
            def(
                "user.exchange.dwg_converter",
                Layer::User,
                "Interfaces",
                Path,
                t(""),
                "DWG converter",
                "The ODA File Converter program that turns DXF into DWG and back (ADR-0017)",
            ),
            def(
                "user.pdf.output_size",
                Layer::User,
                "Output",
                Choice(&["original", "fit"]),
                t("original"),
                "PDF output size",
                "Original size (the plot frame's paper) or scaled to the paper format below",
            ),
            def(
                "user.pdf.paper_width",
                Layer::User,
                "Output",
                Dec,
                Value::Dec(420.0),
                "Paper width (mm)",
                "Width of the paper pages are scaled to",
            ),
            def(
                "user.pdf.paper_height",
                Layer::User,
                "Output",
                Dec,
                Value::Dec(297.0),
                "Paper height (mm)",
                "Height of the paper pages are scaled to",
            ),
            def(
                "user.graphics.tooltip",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(true),
                "Show tooltip",
                "Show what an element is when the cursor rests on it",
            ),
            def(
                "user.graphics.antialias",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(true),
                "Smooth lines (anti-aliasing)",
                "Off draws sharper, possibly stepped circles and oblique lines",
            ),
            def(
                "user.graphics.input_box_2d",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Always show input box (2D)",
                "Show the input box while a command runs, not only once you type a number",
            ),
            def(
                "user.graphics.input_box_3d",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Always show input box (3D)",
                "Show the input box in 3D layout spaces while a command runs",
            ),
            def(
                "user.graphics.input_box_transparency",
                Layer::User,
                "Graphical editing",
                Int { min: 0, max: 85 },
                Value::Int(30),
                "Input box transparency without focus (%)",
                "How transparent the input box is while it does not have the keyboard",
            ),
            def(
                "user.graphics.input_box_transparency_focus",
                Layer::User,
                "Graphical editing",
                Int { min: 0, max: 85 },
                Value::Int(0),
                "Input box transparency with focus (%)",
                "How transparent the input box is while you type into it",
            ),
            def(
                "user.identity.code",
                Layer::User,
                "Display/User code and address",
                Text,
                t(""),
                "Code",
                "Short code written to Creator and Last editor when the sign-in name is not used",
            ),
            def(
                "user.identity.name",
                Layer::User,
                "Display/User code and address",
                Text,
                t(""),
                "Name",
                "Full name, shown to other users of a project",
            ),
            def(
                "user.identity.phone",
                Layer::User,
                "Display/User code and address",
                Text,
                t(""),
                "Phone",
                "Shown to other users of a project",
            ),
            def(
                "user.identity.email",
                Layer::User,
                "Display/User code and address",
                Text,
                t(""),
                "E-mail",
                "Shown to other users of a project",
            ),
            def(
                "user.identity.customer_number",
                Layer::User,
                "Display/User code and address",
                Text,
                t(""),
                "Customer number",
                "Customer number of the user",
            ),
            def(
                "user.identity.use_sign_in",
                Layer::User,
                "Display/User code and address",
                Bool,
                Value::Bool(true),
                "Use sign-in name for changes",
                "Write the sign-in name to Creator and Last editor; when off, the code (or the name)",
            ),
            def(
                "user.templates_dir",
                Layer::User,
                "Paths",
                Path,
                t("$(DOCUMENTS)/Seized Schematic Templates"),
                "Basic projects folder",
                "Default folder for basic projects (templates for new projects)",
            ),
            def(
                "user.forms_dir",
                Layer::User,
                "Paths",
                Path,
                t("$(DOCUMENTS)/Seized Schematic Forms"),
                "Forms folder",
                "Folder of the forms (master data, ADR-0066)",
            ),
            def(
                "user.macros_dir",
                Layer::User,
                "Paths",
                Path,
                t("$(DOCUMENTS)/Seized Schematic Macros"),
                "Macros folder",
                "Folder of the window, symbol and page macros (ADR-0086)",
            ),
            def(
                "user.macros.collection.include",
                Layer::User,
                "Management/Macro collection",
                Text,
                t(""),
                "Directories",
                "The folders below the macros folder the macro collection includes, separated by ';'; empty: all (DEV-013)",
            ),
            def(
                "user.macros.collection.exclude",
                Layer::User,
                "Management/Macro collection",
                Text,
                t(""),
                "Exceptions",
                "Folders below the macros folder whose macros the insert center leaves out, separated by ';' (DEV-013)",
            ),
            def(
                "user.macros.collection.auto_check",
                Layer::User,
                "Management/Macro collection",
                Bool,
                Value::Bool(true),
                "Automatically check macro directory for changes",
                "Opening the macros of the insert center reads the folder again; off, only macros saved here are added (DEV-013)",
            ),
            def(
                "user.plot_frames_dir",
                Layer::User,
                "Paths",
                Path,
                t("$(DOCUMENTS)/Seized Schematic Plot Frames"),
                "Plot frames folder",
                "Folder of the plot frames (master data, ADR-0076)",
            ),
            def(
                "user.symbols_dir",
                Layer::User,
                "Paths",
                Path,
                t("$(DOCUMENTS)/Seized Schematic Symbols"),
                "Symbol libraries folder",
                "Folder of the symbol libraries (master data); the delivered libraries are put there",
            ),
            def(
                crate::device_tree::FORMAT_SETTING,
                Layer::User,
                "",
                Text,
                t(""),
                "Device navigator: function format",
                "The block format the device navigator shows after each function (UI-034, ADR-0031)",
            ),
            def(
                crate::function::TABLE_SETTING,
                Layer::User,
                "",
                Text,
                t(crate::function::DEFAULT_TABLE),
                "Properties shown for functions",
                "Per kind of function, the properties the properties dialog's table shows (DEV-039)",
            ),
            def(
                "user.templates.recent",
                Layer::User,
                "",
                Text,
                t(""),
                "Recent basic projects",
                "The last basic projects used to create projects, most recent first",
            ),
            def(
                "user.generator.configuration_file",
                Layer::User,
                "",
                Text,
                t(""),
                "Last configuration file of the project generator",
                "The file answers were last exported to or imported from (BLD-026)",
            ),
            def(
                crate::master_data::DIRECTORY_SCHEME_SETTING,
                Layer::User,
                "Paths",
                Text,
                t(""),
                "Directory scheme",
                "The directory scheme whose folders are in use (MD-003); empty: the folders as set",
            ),
            def(
                crate::master_data::SHIPPED_SETTING,
                Layer::User,
                "Paths",
                Int {
                    min: 0,
                    max: i64::MAX,
                },
                Value::Int(0),
                "Shipped master data installed",
                "The date of the shipped master data the master data folders were last synchronized with (MD-007)",
            ),
            def(
                crate::master_data::CONTENT_SETTING,
                Layer::User,
                "Paths",
                Int {
                    min: 0,
                    max: i64::MAX,
                },
                Value::Int(0),
                "Delivered examples installed",
                "The date of the shipped master data whose macros, sample basic projects and sample parts were last installed (MD-007)",
            ),
            def(
                "user.projects_dir",
                Layer::User,
                "Paths",
                Path,
                t("$(DOCUMENTS)/Seized Schematic Projects"),
                "Projects folder",
                "Default folder for new projects",
            ),
            def(
                "user.undo.limit",
                Layer::User,
                "Editing",
                Int {
                    min: 1,
                    max: 100_000,
                },
                Value::Int(1000),
                "Undo steps",
                "Maximum number of undo steps per project",
            ),
            def(
                "user.gui.notify_messages",
                Layer::User,
                "User interface",
                Bool,
                Value::Bool(true),
                "Show notification for system messages",
                "A notice appears for a few seconds when a new system message arrives",
            ),
            def(
                "user.gui.extended_log",
                Layer::User,
                "User interface",
                Bool,
                Value::Bool(false),
                "Extended log",
                "Every command is written to the system message log with its parameters' names and how long it took, to find faults and slow commands; the status bar shows + while it is on (UI-012)",
            ),
            def(
                "user.gui.preview_tile_width",
                Layer::User,
                "User interface",
                Int { min: 80, max: 800 },
                Value::Int(180),
                "Preview tile minimum width",
                "Width in pixels of each tile in the graphical preview",
            ),
            def(
                "user.gui.command_bar",
                Layer::User,
                "User interface",
                Choice(&["ribbon", "menu"]),
                t("ribbon"),
                "Commands",
                "Ribbon with tabs and command groups, or a classic menu bar (same commands)",
            ),
            def(
                "user.ribbon.customization",
                Layer::User,
                "",
                Text,
                t(""),
                "Ribbon customization",
                "Quick access toolbar and ribbon changes (edited in the Customize dialog)",
            ),
            def(
                "user.ribbon.minimized",
                Layer::User,
                "",
                Bool,
                Value::Bool(false),
                "Minimize the ribbon",
                "Show only the tab headers; a tab's commands open on click",
            ),
            def(
                "user.tables",
                Layer::User,
                "",
                Text,
                t(""),
                "Table layouts",
                "Column widths, row height, font size and frozen rows of tables (dialog memory)",
            ),
            def(
                "user.keys.overrides",
                Layer::User,
                "",
                Text,
                t(""),
                "Keyboard shortcuts",
                "Changed shortcut assignments (edited in the keyboard shortcuts dialog)",
            ),
            def(
                "user.management.database",
                Layer::User,
                "Management",
                Path,
                t(""),
                "Project management database",
                "The database project management keeps its directories and projects in",
            ),
            def(
                "user.management.source",
                Layer::User,
                "Management",
                Choice(&["file", "server"]),
                t("file"),
                "Project management database lies in",
                "The project management database is a file or lies on an SQL Server (PRJ-016, ADR-0260)",
            ),
            def(
                "user.management.sql_server",
                Layer::User,
                "Management",
                Text,
                t(""),
                "SQL Server of project management",
                "The server of the project management database: host, host,port or host\\instance,port",
            ),
            def(
                "user.management.sql_catalog",
                Layer::User,
                "Management",
                Text,
                t(""),
                "SQL Server database of project management",
                "The database (catalog) holding the directories and projects",
            ),
            def(
                "user.management.sql_login",
                Layer::User,
                "Management",
                Choice(&["integrated", "server"]),
                t("integrated"),
                "SQL Server login of project management",
                "The operating system's login (Windows) or a server login with user and password; the password is never stored",
            ),
            def(
                "user.management.sql_user",
                Layer::User,
                "Management",
                Text,
                t(""),
                "SQL Server user of project management",
                "The user of a server login",
            ),
            def(
                "user.management.sql_recent",
                Layer::User,
                "",
                Text,
                t(""),
                "SQL Server databases used last",
                "The project management databases used last (dialog memory)",
            ),
            def(
                "user.backup.directory",
                Layer::User,
                "Management",
                Path,
                t(""),
                "Backup directory",
                "Where projects were last backed up; proposed for the next backup and restore",
            ),
            def(
                "user.backup.per_project",
                Layer::User,
                "",
                Text,
                t(""),
                "Backup choices per project",
                "The backup method, directory and options last used for each project (PRJ-049)",
            ),
            def(
                "user.sync.source",
                Layer::User,
                "Management",
                Path,
                t(""),
                "Project data source",
                "The project whose data was last taken over into another; proposed next time",
            ),
            def(
                "user.insert_center.recent",
                Layer::User,
                "",
                Text,
                t(""),
                "Recently inserted",
                "The insert center's Recent folder, newest first (DEV-005)",
            ),
            def(
                "user.insert_center.scheme",
                Layer::User,
                "",
                Text,
                t(""),
                "Insert center scheme",
                "The insert center scheme in use (DEV-016)",
            ),
            def(
                "user.properties.function_table_scheme",
                Layer::User,
                "",
                Text,
                t(""),
                "Properties table configuration",
                "The configuration of the properties dialog's table in use (DEV-039)",
            ),
            def(
                "user.table_edit.scheme",
                Layer::User,
                "",
                Text,
                t(""),
                "Table editing scheme",
                "The scheme of table editing in use (EDT-047)",
            ),
            def(
                "user.plug_editor.columns",
                Layer::User,
                "",
                Text,
                t(""),
                "Edit plug columns",
                "The optional columns the Edit plug dialog shows (TRM-044)",
            ),
            def(
                "user.graphics.show_cable_connection_points",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Show cable connection points",
                "Mark the cable connection points with an arrow (GED-022)",
            ),
            def(
                "user.graphics.show_external_targets",
                Layer::User,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Show external targets",
                "Mark the external connection points with an arrow (GED-022)",
            ),
            def(
                "user.topology.pattern_columns",
                Layer::User,
                "",
                Text,
                t(PATTERN_COLUMNS),
                "Connection point pattern columns",
                "The columns of the connection point pattern tab, separated by commas (CAB-060)",
            ),
            def(
                "user.topology.pattern_column_scheme",
                Layer::User,
                "",
                Text,
                t("Default"),
                "Connection point pattern column scheme",
                "The column scheme the connection point pattern tab shows (CAB-060)",
            ),
            def(
                "user.plug_editor.column_scheme",
                Layer::User,
                "",
                Text,
                t("Default"),
                "Edit plug column scheme",
                "The column scheme the Edit plug dialog's columns were last taken from (TRM-044)",
            ),
            def(
                "user.connection_points.columns",
                Layer::User,
                "",
                Text,
                t(CONNECTION_POINT_COLUMNS),
                "Connection point columns",
                "The columns of the connection point table of 3D placements (P3D-035)",
            ),
            def(
                "user.connection_points.column_scheme",
                Layer::User,
                "",
                Text,
                t("Default"),
                "Connection point column scheme",
                "The column scheme the connection point table's columns were last taken from (P3D-035)",
            ),
            def(
                "user.insert_center.favorites",
                Layer::User,
                "",
                Text,
                t(""),
                "Favorites",
                "The insert center's favorites, carried by user settings export (DEV-006)",
            ),
            def(
                "user.insert_center.favorite_parts",
                Layer::User,
                "",
                Text,
                t(""),
                "Favorite parts",
                "The parts among the insert center's favorites, one a line (DEV-006, NEWS-005)",
            ),
            def(
                "user.messages.filter",
                Layer::User,
                "",
                Text,
                t(""),
                "Message filter",
                "The message management filter, as last set (RPT-010)",
            ),
            def(
                "user.labeling.scheme",
                Layer::User,
                "",
                Text,
                t(""),
                "Labeling scheme",
                "The manufacturing data export scheme used last (RPT-044)",
            ),
            def(
                "user.filter.pages",
                Layer::User,
                "",
                Text,
                t(""),
                "Page filter",
                "The page filter in use (PAGE-010)",
            ),
            def(
                "user.navigator.columns",
                Layer::User,
                "",
                Text,
                t("Default"),
                "Page list columns",
                "Column scheme of the page navigator's list view",
            ),
            def(
                "user.workspace.last",
                Layer::User,
                "",
                Text,
                t(""),
                "Last window layout",
                "Arrangement of docked panels at exit",
            ),
            def(
                "user.workspace.flyouts",
                Layer::User,
                "",
                Text,
                t(""),
                "Last flyouts",
                "Panels pinned to a window margin at exit (UI-017)",
            ),
            def(
                "user.session.last_project",
                Layer::User,
                "",
                Text,
                t(""),
                "Last project",
                "Open mode and path of the project open at exit",
            ),
            def(
                "user.session.last_page",
                Layer::User,
                "",
                Text,
                t(""),
                "Last page",
                "Page shown in the graphical editor at exit",
            ),
            def(
                "user.app.version_seen",
                Layer::User,
                "",
                Text,
                t(""),
                "Program version",
                "Version of Seized Schematic that last used these settings",
            ),
            // SYS-002: a known issue is said once per release and system build.
            def(
                "user.app.compatibility_seen",
                Layer::User,
                "",
                Text,
                t(""),
                "Compatibility remark shown",
                "The release and operating system build whose remark was last shown",
            ),
            def(
                "user.recent.projects",
                Layer::User,
                "",
                Text,
                t(""),
                "Recently used projects",
                "Path, open mode and times of recently used projects",
            ),
            def(
                "user.harness.recent_libraries",
                Layer::User,
                "",
                Text,
                t(""),
                "Recent harness libraries",
                "The connection files of recently opened harness libraries, most recent first (HLIB-007)",
            ),
            def(
                "user.harness.pinned_libraries",
                Layer::User,
                "",
                Text,
                t(""),
                "Pinned harness libraries",
                "Harness libraries pinned in the recent list (HLIB-007)",
            ),
            def(
                crate::harness_sync::INTEGRATED_SETTING,
                Layer::User,
                "Harness projects",
                Bool,
                Value::Bool(false),
                "Integrated synchronization with master data",
                "While a library with master data of its own is open, this program keeps both in step; without it a background synchronizer or a service does (HLIB-024, HLIB-066)",
            ),
            def(
                crate::harness_workdesk::GRID_DISTANCE_SETTING,
                Layer::Project,
                "Harness projects",
                Dec,
                Value::Dec(10.0),
                "Workdesk grid distance",
                "The global grid step of workdesks without their own, mm; control points moved in a workdesk snap to it (HPRJ-038)",
            ),
            def(
                crate::harness_board_segments::LENGTHENING_SETTING,
                Layer::Project,
                "Harness projects",
                Dec,
                Value::Dec(2.0),
                "Maximum lengthening coefficient",
                "How many times its length a stretch may be drawn on a nailboard by Shrink segment (HDOC-072)",
            ),
            def(
                crate::harness_workdesk::DIMENSION_VALUE_SETTING,
                Layer::Project,
                "Harness projects",
                Choice(&["segment", "distance"]),
                t("segment"),
                "Active dimensions show",
                "The length along a path segment, in square brackets, or the straight distance between its control points (HPRJ-038)",
            ),
            def(
                crate::harness_preview::LAYOUT_SETTING,
                Layer::Project,
                "Harness projects",
                Choice(&["isometric", "top", "front", "left"]),
                t("isometric"),
                "Preview layout",
                "The view a harness document's preview is drawn in when it has no preview image of its own (HPRJ-097)",
            ),
            def(
                crate::harness_visibility::HOVER_SETTING,
                Layer::User,
                "Harness projects",
                Bool,
                Value::Bool(true),
                "Highlighting",
                "Objects under the mouse in a 3D document are highlighted and show a tooltip (HPRJ-079)",
            ),
            def(
                crate::harness_visibility::TREE_SETTING,
                Layer::User,
                "Harness projects",
                Bool,
                Value::Bool(true),
                "Highlighting from the tree",
                "The object under the mouse in the tree of a 3D window, a nailboard or a cable drawing is highlighted, also while highlighting in the view is off (HLIB-041, HDOC-037)",
            ),
            def(
                crate::harness_part_logic::HANDLE_PREFIX_SETTING,
                Layer::User,
                "Harness library",
                Text,
                t("H"),
                "Prefix of handles",
                "New handles are named with this prefix and a number (HLIB-054)",
            ),
            def(
                crate::harness_part_logic::MOUNTING_PREFIX_SETTING,
                Layer::User,
                "Harness library",
                Text,
                t("MP"),
                "Prefix of mounting points",
                "New mounting points are named with this prefix and a number (HLIB-054)",
            ),
            def(
                crate::harness_part_logic::HANDLE_COLOR_SETTING,
                Layer::User,
                "Harness library",
                Text,
                t("#4d8ce6"),
                "Color of handles",
                "The colour new main handles, handles and mounting points are drawn in (HLIB-054)",
            ),
            def(
                crate::harness_part_logic::HANDLE_SIZE_SETTING,
                Layer::User,
                "Harness library",
                Dec,
                Value::Dec(2.0),
                "Size of handles",
                "The size new main handles, handles and mounting points are drawn in, mm (HLIB-054)",
            ),
            def(
                crate::harness_board_looks::HIGHLIGHT_SETTING,
                Layer::User,
                "Harness projects",
                Int { min: 0, max: 255 },
                Value::Int(crate::harness_board_looks::DEFAULT_HIGHLIGHT),
                "Permanent highlight colour on drawings",
                "The palette colour permanently highlighted objects of nailboards and cable drawings are drawn in, unless they have a project colour (HDOC-066)",
            ),
            def(
                crate::harness_board_print::PAPER_SETTING,
                Layer::User,
                "Harness projects",
                Choice(&crate::paper::NAMES),
                t("A4"),
                "Print frame: paper",
                "The paper of a print frame made new on a nailboard or cable drawing (HDOC-066)",
            ),
            def(
                crate::harness_board_print::LANDSCAPE_SETTING,
                Layer::User,
                "Harness projects",
                Bool,
                Value::Bool(true),
                "Print frame: landscape",
                "A print frame made new lies on its long side (HDOC-066)",
            ),
            def(
                crate::harness_board_print::MARGIN_SETTINGS[0],
                Layer::User,
                "Harness projects",
                Dec,
                Value::Dec(10.0),
                "Print frame: left margin",
                "The left margin of a print frame made new (mm) (HDOC-066)",
            ),
            def(
                crate::harness_board_print::MARGIN_SETTINGS[1],
                Layer::User,
                "Harness projects",
                Dec,
                Value::Dec(10.0),
                "Print frame: right margin",
                "The right margin of a print frame made new (mm) (HDOC-066)",
            ),
            def(
                crate::harness_board_print::MARGIN_SETTINGS[2],
                Layer::User,
                "Harness projects",
                Dec,
                Value::Dec(10.0),
                "Print frame: top margin",
                "The top margin of a print frame made new (mm) (HDOC-066)",
            ),
            def(
                crate::harness_board_print::MARGIN_SETTINGS[3],
                Layer::User,
                "Harness projects",
                Dec,
                Value::Dec(10.0),
                "Print frame: bottom margin",
                "The bottom margin of a print frame made new (mm) (HDOC-066)",
            ),
            def(
                crate::harness_visibility::WHOLE_PATH_SETTING,
                Layer::User,
                "Harness projects",
                Bool,
                Value::Bool(false),
                "Show whole path",
                "A highlighted wire or cable keeps what it is routed in highlighted too (HPRJ-079)",
            ),
            def(
                crate::harness_project::SUPPRESS_RELOAD_WARNING_SETTING,
                Layer::User,
                "Harness projects",
                Bool,
                Value::Bool(false),
                "Suppress warning when reloading",
                "Switching to the structure view takes over other users' changes to the project without saying so (HPRJ-002)",
            ),
            def(
                crate::harness_workdesk::RAYS_SETTING,
                Layer::User,
                "Harness projects",
                Int { min: 4, max: 360 },
                Value::Int(crate::harness_workdesk::DEFAULT_SEGMENTS),
                "Rays of new radial grids",
                "How many rays a new workdesk's radial grid has (HLIB-067)",
            ),
            def(
                crate::harness_special::size_setting(crate::harness_library::ItemType::Capacitor)
                    .expect("a special component"),
                Layer::User,
                "Harness projects",
                Dec,
                Value::Dec(crate::harness_special::DEFAULT_SIZE),
                "Default size of a new capacitor (mm)",
                "The diameter a new capacitor is made with (HLIB-072)",
            ),
            def(
                crate::harness_special::size_setting(crate::harness_library::ItemType::Fuse)
                    .expect("a special component"),
                Layer::User,
                "Harness projects",
                Dec,
                Value::Dec(crate::harness_special::DEFAULT_SIZE),
                "Default size of a new fuse (mm)",
                "The diameter a new fuse is made with (HLIB-072)",
            ),
            def(
                crate::harness_special::size_setting(crate::harness_library::ItemType::Light)
                    .expect("a special component"),
                Layer::User,
                "Harness projects",
                Dec,
                Value::Dec(crate::harness_special::DEFAULT_SIZE),
                "Default size of a new light (mm)",
                "The diameter a new light is made with (HLIB-072)",
            ),
            def(
                crate::harness_special::size_setting(crate::harness_library::ItemType::Resistor)
                    .expect("a special component"),
                Layer::User,
                "Harness projects",
                Dec,
                Value::Dec(crate::harness_special::DEFAULT_SIZE),
                "Default size of a new resistor (mm)",
                "The diameter a new resistor is made with (HLIB-072)",
            ),
            def(
                crate::harness_special::size_setting(crate::harness_library::ItemType::Splice)
                    .expect("a special component"),
                Layer::User,
                "Harness projects",
                Dec,
                Value::Dec(crate::harness_special::DEFAULT_SIZE),
                "Default size of a new splice (mm)",
                "The diameter a new splice is made with (HLIB-072)",
            ),
            def(
                "user.configurator.connection",
                Layer::User,
                "Configurator",
                Text,
                t(""),
                "Model connection",
                "Empty: the model file chosen before; empty: only the system libraries; any: ask at start; else a model file, read-only unless ;mode=read-write follows (ECA-058)",
            ),
            def(
                "user.configurator.model_file",
                Layer::User,
                "Configurator",
                Text,
                t(""),
                "Model file",
                "The model file the configurator opens (ECM-002)",
            ),
            def(
                "user.configurator.history",
                Layer::User,
                "Configurator",
                Text,
                t(""),
                "Model files used before",
                "Newest first, one per line; Switch back-end offers them (ECM-002)",
            ),
            def(
                "user.configurator.perspective",
                Layer::User,
                "Configurator",
                Text,
                t("Configurator Engineering"),
                "Perspective",
                "The configurator workbench reopens in the perspective it was closed in: a predefined one or a saved workspace (ECC-025, ECC-030)",
            ),
            def(
                "user.configurator.log_activities",
                Layer::User,
                "Configurator",
                Int {
                    min: 0,
                    max: 100_000,
                },
                Value::Int(1000),
                "Retained activities",
                "How many actions the message log keeps, the oldest dropped first; 0 keeps every one (ECM-022)",
            ),
            def(
                "user.configurator.log_hours",
                Layer::User,
                "Configurator",
                Int { min: 0, max: 8760 },
                Value::Int(0),
                "Retention time (hours)",
                "How long the message log keeps an action, pruned when new messages arrive; 0 keeps them however old (ECM-022)",
            ),
            def(
                "user.configurator.common_model",
                Layer::User,
                "Configurator",
                Path,
                t(""),
                "Common model",
                "The shared common model's exchange file: publish, fetch and discard work against it (ECM-031)",
            ),
            def(
                "user.configurator.update_plugins",
                Layer::User,
                "Configurator",
                Path,
                t(""),
                "Update plug-ins folder",
                "The folder whose update plug-ins (*.json) rewrite project-change files from older modular-system versions before import (ECM-033)",
            ),
            def(
                "user.configurator.resource_root",
                Layer::User,
                "Configurator/Disciplines",
                Path,
                t("$(DOCUMENTS)/Seized Schematic Resources"),
                "Resource root",
                "The folder relative macro and image folders lie in (ECA-045, ECT-022)",
            ),
            // T11.60 (ECA-020): the configurator's application preferences.
            def(
                crate::config_prefs::EXIT_CONFIRMATION_SETTING,
                Layer::User,
                "Configurator/Application",
                Bool,
                Value::Bool(true),
                "Show the exit confirmation",
                "Closing the program asks first (ECA-020)",
            ),
            def(
                crate::config_prefs::MODEL_IN_TITLE_SETTING,
                Layer::User,
                "Configurator/Application",
                Bool,
                Value::Bool(true),
                "Show the model in the window title",
                "The window title shows the open model file's absolute path (ECA-020)",
            ),
            def(
                crate::config_prefs::DECORATORS_SETTING,
                Layer::User,
                "Configurator/Application",
                Bool,
                Value::Bool(true),
                "Mark libraries and abstract components",
                "The catalogues show a sign at system libraries and at classes that only others derive from (ECA-020)",
            ),
            def(
                crate::config_prefs::PRESELECT_IMPORT_SETTING,
                Layer::User,
                "Configurator/Application",
                Bool,
                Value::Bool(true),
                "Tick everything to import",
                "Importing model data starts with every library and project of the file ticked (ECA-020)",
            ),
            def(
                crate::config_prefs::TEMP_FOLDER_SETTING,
                Layer::User,
                "Configurator/Application",
                Path,
                t(""),
                "Folder for temporary files",
                "Where jobs and generations keep interim results; empty: the folder of the system (ECA-024, ECA-064)",
            ),
            // ECU-002, ADR-0187: the renderer form pages open with.
            def(
                "user.configurator.form_renderer",
                Layer::User,
                "Configurator/Application",
                Choice(&["egui", "html"]),
                t("egui"),
                "Form renderer",
                "egui: form pages open in the window; html: in the system browser, served by the program (ECU-002)",
            ),
            // ECA-021: when configurator tables fit their columns, and to what width.
            def(
                crate::config_prefs::COLUMN_SIZING_SETTING,
                Layer::User,
                "Configurator/Tables",
                Choice(crate::config_prefs::ColumnSizing::KEYS),
                t("on_open"),
                "Fit columns to their content",
                "off: never; on_open: once when the table opens; on_refresh: at every refresh, costly with many formulas (ECA-021)",
            ),
            def(
                crate::config_prefs::PREFERRED_WIDTH_SETTING,
                Layer::User,
                "Configurator/Tables",
                Int { min: 0, max: 2000 },
                Value::Int(0),
                "Preferred column width (px)",
                "Wider columns are shrunk to it first and regain the room left over, the more the more they lost; 0: no limit (ECA-021)",
            ),
            // ECA-022: the validation colours of all configurator editors.
            def(
                crate::config_prefs::ERROR_COLOUR_SETTING,
                Layer::User,
                "Configurator/Colours",
                Color,
                t("#ff9696"),
                "Error colour",
                "Background of a field whose value is invalid, as #rrggbb (ECA-022)",
            ),
            def(
                crate::config_prefs::WARNING_COLOUR_SETTING,
                Layer::User,
                "Configurator/Colours",
                Color,
                t("#fffaa0"),
                "Warning colour",
                "Background of a field with a warning, such as a value outside its list, as #rrggbb (ECA-022)",
            ),
            def(
                crate::config_prefs::INACTIVE_COLOUR_SETTING,
                Layer::User,
                "Configurator/Colours",
                Text,
                t("#969696"),
                "Inactive component colour",
                "Names of project components that are switched off, as #rrggbb (ECA-022)",
            ),
            def(
                crate::config_prefs::CODE_KEYWORD_COLOUR_SETTING,
                Layer::User,
                "Configurator/Colours",
                OptionalColor,
                t(""),
                "Keywords in code",
                "As #rrggbb; empty: the colour of the theme (ECA-022)",
            ),
            def(
                crate::config_prefs::CODE_STRING_COLOUR_SETTING,
                Layer::User,
                "Configurator/Colours",
                OptionalColor,
                t(""),
                "Texts in code",
                "As #rrggbb; empty: the colour of the theme (ECA-022)",
            ),
            def(
                crate::config_prefs::CODE_NUMBER_COLOUR_SETTING,
                Layer::User,
                "Configurator/Colours",
                OptionalColor,
                t(""),
                "Numbers in code",
                "As #rrggbb; empty: the colour of the theme (ECA-022)",
            ),
            def(
                crate::config_prefs::CODE_COMMENT_COLOUR_SETTING,
                Layer::User,
                "Configurator/Colours",
                OptionalColor,
                t(""),
                "Comments in code",
                "As #rrggbb; empty: the colour of the theme (ECA-022)",
            ),
            def(
                crate::config_prefs::XML_COLOUR_SETTINGS[0].0,
                Layer::User,
                "Configurator/Colours",
                Text,
                t(""),
                crate::config_prefs::XML_COLOUR_SETTINGS[0].1,
                "As #rrggbb; empty: the colour of the theme (ECA-022)",
            ),
            def(
                crate::config_prefs::XML_COLOUR_SETTINGS[1].0,
                Layer::User,
                "Configurator/Colours",
                Text,
                t(""),
                crate::config_prefs::XML_COLOUR_SETTINGS[1].1,
                "As #rrggbb; empty: the colour of the theme (ECA-022)",
            ),
            def(
                crate::config_prefs::XML_COLOUR_SETTINGS[2].0,
                Layer::User,
                "Configurator/Colours",
                Text,
                t(""),
                crate::config_prefs::XML_COLOUR_SETTINGS[2].1,
                "As #rrggbb; empty: the colour of the theme (ECA-022)",
            ),
            def(
                crate::config_prefs::XML_COLOUR_SETTINGS[3].0,
                Layer::User,
                "Configurator/Colours",
                Text,
                t(""),
                crate::config_prefs::XML_COLOUR_SETTINGS[3].1,
                "As #rrggbb; empty: the colour of the theme (ECA-022)",
            ),
            def(
                crate::config_prefs::XML_COLOUR_SETTINGS[4].0,
                Layer::User,
                "Configurator/Colours",
                Text,
                t(""),
                crate::config_prefs::XML_COLOUR_SETTINGS[4].1,
                "As #rrggbb; empty: the colour of the theme (ECA-022)",
            ),
            // ECA-024: where the notes dialog starts.
            def(
                crate::config_prefs::NOTES_FOLDER_SETTING,
                Layer::User,
                "Configurator/Disciplines",
                Path,
                t("resources/Notes"),
                "Notes folder",
                "Where choosing a note's document starts: absolute, or relative to the global resource path, else the installation folder (ECA-024, ECA-026)",
            ),
            def(
                crate::config_prefs::TEXT_TYPES_SETTING,
                Layer::User,
                "Configurator/Disciplines",
                Text,
                t("txt text md csv tsv log ini cfg conf json xml yaml yml toml"),
                "Text file types",
                "Extensions of the documents that notes show and edit as text, separated by spaces (ECC-028)",
            ),
            def(
                crate::config_prefs::EDITORS_SETTING,
                Layer::User,
                "Configurator/Disciplines",
                Text,
                t(""),
                "Editors of resources",
                "What opens a component's resource by its file type, separated by semicolons: sschwm=internal; docx=system; txt=/usr/bin/gedit. A type not listed opens in the program when it is a macro or a text, else with what the system opens it with (ECM-010)",
            ),
            def(
                crate::config_prefs::PLC_TOOL_SETTING,
                Layer::User,
                "Configurator/Disciplines",
                Text,
                t(""),
                "PLC tool command",
                "Run after the code of a PLC discipline is generated, to import and compile it in the target tool: the program and its arguments, in quotation marks where they have spaces; {folder} is the folder with the code, {symbols} the symbol table, {project} the project. Empty: none (ECC-015)",
            ),
            def(
                crate::config_prefs::MEDIA_FOLDER_SETTING,
                Layer::User,
                "Configurator/Disciplines",
                Path,
                t("resources/MediaSources"),
                "Media sources folder",
                "Where images are looked for that do not lie beside the model: absolute, or relative to the global resource path, else the installation folder (ECA-026)",
            ),
            def(
                crate::config_prefs::DATA_FOLDER_SETTING,
                Layer::User,
                "Configurator/Disciplines",
                Path,
                t("resources/DataSources"),
                "Data sources folder",
                "Where data files are looked for that do not lie beside the model: absolute, or relative to the global resource path, else the installation folder (ECA-025, ECA-026)",
            ),
            def(
                crate::config_prefs::OFFICE_WARNING_SETTING,
                Layer::User,
                "Configurator/Disciplines",
                Bool,
                Value::Bool(true),
                "Warn of the office suite's quick starter",
                "Before an office database document is opened for editing: the quick starter keeps it locked (ECA-025)",
            ),
            def(
                crate::config_prefs::JAVA_SETTING,
                Layer::User,
                "Configurator/Disciplines",
                Path,
                t(""),
                "Java program",
                "Runs the Java drivers of data sources and reads office databases; a development kit of version 11 or later. Empty: the one on the search path",
            ),
            def(
                crate::config_prefs::LOG_QUERIES_SETTING,
                Layer::User,
                "Configurator/Disciplines",
                Bool,
                Value::Bool(false),
                "Log the queries of data sources",
                "Queries and their errors are written to a file that goes with a problem report (ECA-025)",
            ),
            def(
                crate::config_prefs::PROFILING_SETTING,
                Layer::User,
                "Configurator/Formulas",
                Bool,
                Value::Bool(false),
                "Measure formulas and commands",
                "Those that take longer than the threshold are written to the message log with their time (ECA-028)",
            ),
            def(
                crate::config_prefs::PROFILING_MS_SETTING,
                Layer::User,
                "Configurator/Formulas",
                Int { min: 0, max: 600_000 },
                Value::Int(10),
                "Threshold (ms)",
                "What takes longer is written to the message log (ECA-028)",
            ),
            def(
                crate::config_prefs::INSPECT_BRANCHES_SETTING,
                Layer::User,
                "Configurator/Formulas",
                Bool,
                Value::Bool(true),
                "Inspect branches that do not apply",
                "The inspector evaluates and shows, in grey, what a condition leaves out as well; off: such a branch reads Not evaluated (ECA-028)",
            ),
            def(
                crate::config_prefs::OBSERVE_CONDITIONS_SETTING,
                Layer::User,
                "Configurator/Formulas",
                Bool,
                Value::Bool(true),
                "Observe conditions of parameters",
                "Values breaking the condition of their parameter are marked and logged (ECA-028)",
            ),
            // ECA-028: the formula inspector's depth.
            def(
                crate::config_prefs::INSPECTOR_DEPTH_SETTING,
                Layer::User,
                "Configurator/Formulas",
                Int { min: 0, max: 500 },
                Value::Int(20),
                "Inspector expansion depth",
                "How many levels of a formula the inspector expands; 0: unlimited, slow for large formulas (ECA-028)",
            ),
            // ECA-029: favourites and catalogue order.
            def(
                crate::config_prefs::FAVOURITE_LIBRARIES_SETTING,
                Layer::User,
                "Configurator/Favourites",
                Text,
                t(""),
                "Favourite system libraries",
                "System libraries, comma-separated, the New library form ticks with one click (ECA-029)",
            ),
            def(
                crate::config_prefs::UNITS_ALPHABETICAL_SETTING,
                Layer::User,
                "Configurator/Explorer",
                Bool,
                Value::Bool(true),
                "Units in alphabetical order",
                "Off: units in the order they were made (ECA-029)",
            ),
            def(
                crate::config_prefs::OBJECTS_ALPHABETICAL_SETTING,
                Layer::User,
                "Configurator/Explorer",
                Bool,
                Value::Bool(true),
                "Objects in alphabetical order",
                "Off: classes and other objects in the order they were made (ECA-029)",
            ),
            def(
                crate::config_prefs::FILTER_CONFLICT_SETTING,
                Layer::User,
                "Configurator/Explorer",
                Bool,
                Value::Bool(true),
                "Report objects the filter hides",
                "Going to an object the view filter hides, or synchronizing one, says so (ECA-029)",
            ),
            def(
                crate::config_prefs::MAX_EDITORS_SETTING,
                Layer::User,
                "Configurator/Explorer",
                Int { min: 0, max: 100 },
                Value::Int(0),
                "Component editors open at most",
                "Opening another closes the one opened first that has no unsaved changes; 0: no limit (ECA-023)",
            ),
            def(
                crate::config_prefs::CLOSE_EDITORS_SETTING,
                Layer::User,
                "Configurator/Explorer",
                Bool,
                Value::Bool(false),
                "Close all editors when another project is selected",
                "Leave it off to compare projects; editors with unsaved changes stay open (ECA-029)",
            ),
            // ECA-032: the log file sink.
            def(
                crate::config_prefs::LOG_FILE_SETTING,
                Layer::User,
                "Configurator/Logging",
                Path,
                t(""),
                "Log file",
                "The file the configurator's messages are also written to; empty: none (ECA-032)",
            ),
            def(
                crate::config_prefs::LOG_LAYOUT_SETTING,
                Layer::User,
                "Configurator/Logging",
                Text,
                t(crate::config_prefs::DEFAULT_LAYOUT),
                "Layout pattern",
                "%d or %d{yyyy-MM-dd HH:mm:ss} the time, %c the component, %m the message, %n a line break (ECA-032)",
            ),
            def(
                crate::config_prefs::LOG_MAX_KB_SETTING,
                Layer::User,
                "Configurator/Logging",
                Int {
                    min: 0,
                    max: 1_000_000,
                },
                Value::Int(1024),
                "Maximum log file size (kB)",
                "A full log file is renamed with .1 and a new one started; 0: no limit (ECA-032)",
            ),
            def(
                crate::config_prefs::LOG_ROLLING_SETTING,
                Layer::User,
                "Configurator/Logging",
                Path,
                t(""),
                "Rolling log file",
                "A new file for every period: %d{yyyy-MM-dd_HH-mm} in the path becomes the time, so its last part sets the period, and / in it makes folders; empty: none (ECA-032)",
            ),
            def(
                crate::config_prefs::LOG_ROLLING_LAYOUT_SETTING,
                Layer::User,
                "Configurator/Logging",
                Text,
                t(crate::config_prefs::DEFAULT_LAYOUT),
                "Layout pattern of the rolling log file",
                "As the layout pattern of the log file (ECA-032)",
            ),
            def(
                crate::config_prefs::LOG_CONSOLE_SETTING,
                Layer::User,
                "Configurator/Logging",
                Bool,
                Value::Bool(false),
                "Write to the console",
                "Messages also go to the console the program was started from (ECA-032)",
            ),
            def(
                crate::config_prefs::LOG_CONSOLE_LAYOUT_SETTING,
                Layer::User,
                "Configurator/Logging",
                Text,
                t(crate::config_prefs::DEFAULT_LAYOUT),
                "Layout pattern of the console",
                "As the layout pattern of the log file (ECA-032)",
            ),
            def(
                crate::config_prefs::LOG_STRUCTURE_SETTING,
                Layer::User,
                "Configurator/Logging",
                Text,
                t(""),
                "Explain the structure of disciplines",
                "Disciplines, comma-separated, whose generation logs every plug and socket with its value and the components it could not attach; schematic is one, * is all (ECA-032)",
            ),
            def(
                "user.configurator.reuse_project",
                Layer::User,
                "Configurator",
                Bool,
                Value::Bool(false),
                "Reuse the generated project",
                "A later generation keeps the generated project and replaces only the pages it generates (ECA-027, ECU-061)",
            ),
            def(
                "user.configurator.continue_on_error",
                Layer::User,
                "Configurator/Schematic generation",
                Bool,
                Value::Bool(true),
                "Continue generation on errors",
                "A page or fragment that cannot be generated is reported and left out; off, the generation stops at the first (ECA-027)",
            ),
            def(
                "user.configurator.keep_anchor_texts",
                Layer::User,
                "Configurator/Schematic generation",
                Bool,
                Value::Bool(false),
                "Keep plug and socket texts",
                "Generated pages keep the texts that say where fragments are placed (ECA-027)",
            ),
            def(
                "user.configurator.keep_window_macro_boxes",
                Layer::User,
                "Configurator/Schematic generation",
                Bool,
                Value::Bool(false),
                "Keep macro boxes of window and page macros",
                "Generated pages keep the macro boxes in the window and page macros they are made of (ECA-027, ECM-043)",
            ),
            def(
                "user.configurator.keep_symbol_macro_boxes",
                Layer::User,
                "Configurator/Schematic generation",
                Bool,
                Value::Bool(false),
                "Keep macro boxes of symbol macros",
                "Generated pages keep the macro boxes in the symbol macros they are made of (ECA-027, ECM-043)",
            ),
            def(
                "user.configurator.group_macros",
                Layer::User,
                "Configurator/Schematic generation",
                Bool,
                Value::Bool(false),
                "Make generated macros groups",
                "Each generated fragment is one group (ECA-027)",
            ),
            def(
                "user.configurator.delete_placeholders",
                Layer::User,
                "Configurator/Schematic generation",
                Bool,
                Value::Bool(false),
                "Delete placeholder objects after generation",
                "Generated pages keep none of the macros' placeholder objects; the way back from a fragment to its component goes through them (ECA-027, ECM-046)",
            ),
            def(
                "user.configurator.global_resource_path",
                Layer::User,
                "Configurator",
                Text,
                t(""),
                "Global resource path",
                "The folder of the global resources scripts read with getGlobalResourcePath() (ECS-028)",
            ),
            def(
                "user.configurator.start_editor",
                Layer::User,
                "Configurator",
                Text,
                t(""),
                "Form UI at start",
                "The form page opened at start, as AbsoluteComponentPath#Page:formId; it wins over the two settings below (ECA-060)",
            ),
            def(
                "user.configurator.start_component",
                Layer::User,
                "Configurator",
                Text,
                t(""),
                "Form UI component at start",
                "The project component whose form page opens at start, by absolute name (ECA-060)",
            ),
            def(
                "user.configurator.start_form",
                Layer::User,
                "Configurator",
                Text,
                t(""),
                "Form UI page at start",
                "The id of the form page opened at start (ECA-060)",
            ),
            // T11.57: mails, support and the information portal (ECU-080, ECC-036, ECC-037).
            def(
                "user.mail.relay_command",
                Layer::User,
                "Mail",
                Text,
                t(""),
                "Mail relay command",
                "The program (with its arguments) that receives each mail as a MIME message on its input, such as /usr/sbin/sendmail -t (ECU-080)",
            ),
            def(
                "user.support.address",
                Layer::User,
                "Mail",
                Text,
                t(""),
                "Support address",
                "Where support requests go unless the model names its own address (ECA-050)",
            ),
            def(
                "user.help.information_portal",
                Layer::User,
                "User interface",
                Text,
                t("https://seizedsoftware.com"),
                "Information portal",
                "The online information site the Help menu opens (ECC-037)",
            ),
            // T11.56: the desktop's job server worker (ECA-030); the token comes from the
            // environment (SEIZED_TOKEN), never from a settings file.
            def(
                "user.jobserver.server",
                Layer::User,
                "Job server",
                Text,
                t(""),
                "Job server",
                "The job server's address the worker connects to (its private alias)",
            ),
            def(
                "user.jobserver.worker.autostart",
                Layer::User,
                "Job server",
                Bool,
                Value::Bool(false),
                "Start the worker automatically",
                "Start the worker with the program; jobs whose triggers match start at once (ECA-030)",
            ),
            def(
                "user.jobserver.worker.definitions",
                Layer::User,
                "Job server",
                Text,
                t(""),
                "Job definitions folder",
                "The folder of the worker's job definitions; a network share is fine (ECA-030)",
            ),
            def(
                "user.jobserver.worker.slots",
                Layer::User,
                "Job server",
                Int { min: 1, max: 99 },
                Value::Int(1),
                "Parallel jobs",
                "How many jobs the worker runs at once (ECA-030)",
            ),
            def(
                "user.jobserver.worker.repository",
                Layer::User,
                "Job server",
                Text,
                t(""),
                "Repository folder",
                "The base of the definitions' relative folders and models; a network share is fine (ECA-030)",
            ),
            def(
                "user.jobserver.worker.success",
                Layer::User,
                "Job server",
                Text,
                t(""),
                "Success folder",
                "Where jobs without a trigger of their own are filed when they succeed",
            ),
            def(
                "user.jobserver.worker.failed",
                Layer::User,
                "Job server",
                Text,
                t(""),
                "Failed folder",
                "Where jobs without a trigger of their own are filed when they fail",
            ),
            // ECA-013: what the joint job server of this configuration answers over HTTPS with.
            def(
                "user.jobserver.https.key_store",
                Layer::User,
                "Job server",
                SettingType::Path,
                t(""),
                "HTTPS support: key store file",
                "The PKCS#12 key store (.p12, .pfx) with the certificate of a job server on this computer; it applies when the job server is started again",
            ),
            def(
                "user.jobserver.https.password",
                Layer::User,
                "Job server",
                SettingType::Secret,
                t(""),
                "HTTPS support: password",
                "The password of the key store; it is stored encrypted",
            ),
            def(
                "user.configurator.form_perspective",
                Layer::User,
                "Configurator",
                Bool,
                Value::Bool(false),
                "Form UI perspective",
                "Show only the form page opened at start, full screen; F11 switches to the normal view and back (ECU-003)",
            ),
            def(
                "user.configurator.xslt_processor",
                Layer::User,
                "Configurator",
                Text,
                t("xsltproc"),
                "XSLT processor",
                "The program that applies an import's stylesheet, called with the stylesheet and the input file (ADR-0179)",
            ),
            def(
                "user.configurator.properties",
                Layer::User,
                "Configurator",
                Text,
                t(""),
                "Simulated call properties",
                "Properties a web call would pass to the model, one key=value per line; property(key) reads them (ECF-026)",
            ),
            def(
                "user.configurator.pool_initial",
                Layer::User,
                "Configurator",
                Int { min: 0, max: 1000 },
                Value::Int(1),
                "Pool: initial size",
                "Connections a data source's pool opens at once (ECA-025)",
            ),
            def(
                "user.configurator.pool_minimum",
                Layer::User,
                "Configurator",
                Int { min: 0, max: 1000 },
                Value::Int(0),
                "Pool: minimum size",
                "Connections a pool keeps open however idle (ECA-025)",
            ),
            def(
                "user.configurator.pool_maximum",
                Layer::User,
                "Configurator",
                Int { min: 1, max: 1000 },
                Value::Int(3),
                "Pool: maximum size",
                "Connections a pool opens at most; a further query waits (ECA-025)",
            ),
            def(
                "user.configurator.pool_increment",
                Layer::User,
                "Configurator",
                Int { min: 1, max: 1000 },
                Value::Int(2),
                "Pool: growth increment",
                "Connections a pool opens at once when it grows (ECA-025)",
            ),
            def(
                "user.configurator.pool_idle_seconds",
                Layer::User,
                "Configurator",
                Int { min: 0, max: 86400 },
                Value::Int(300),
                "Pool: maximum idle time (s)",
                "How long an unused connection stays open (ECA-025)",
            ),
            def(
                "user.configurator.pool_age_seconds",
                Layer::User,
                "Configurator",
                Int {
                    min: 0,
                    max: 604800,
                },
                Value::Int(28800),
                "Pool: maximum connection age (s)",
                "How long a connection lives; 0 for ever (ECA-025)",
            ),
            def(
                "user.configurator.pool_attempts",
                Layer::User,
                "Configurator",
                Int { min: 0, max: 100 },
                Value::Int(5),
                "Pool: connection attempts",
                "Attempts before a connection fails; 0 for ever (ECA-025)",
            ),
            def(
                "user.configurator.pool_pause_ms",
                Layer::User,
                "Configurator",
                Int { min: 0, max: 60000 },
                Value::Int(1000),
                "Pool: pause between attempts (ms)",
                "The wait between connection attempts (ECA-025)",
            ),
            def(
                crate::harness_part_extras::EDIT_FREE_SETTING,
                Layer::User,
                "Harness projects",
                Bool,
                Value::Bool(true),
                "Editable free properties",
                "Free properties can be added and changed: of harness library parts (HPRT-006) and on nailboards and cable drawings (HDOC-007)",
            ),
            def(
                crate::harness_translation::FILE_SETTING,
                Layer::User,
                "Harness projects",
                Text,
                t(""),
                "Translation file",
                "The file of translations for harness reports and drawings: one column per language (HDOC-049, HDOC-063)",
            ),
            def(
                crate::harness_reports::HEADER_SETTING,
                Layer::User,
                "Harness projects",
                Bool,
                Value::Bool(true),
                "Export report header",
                "New reports write a header row in their txt and csv exports (HDOC-067)",
            ),
            def(
                crate::harness_project::FILE_INDEX_SEPARATOR_SETTING,
                Layer::User,
                "Harness projects",
                Text,
                t("_"),
                "File index separator",
                "Between a file's name and the index that makes it unique in the project folder; characters a file name cannot hold become _ (HDOC-061)",
            ),
            def(
                crate::harness_project::BACKUP_MODE_SETTING,
                Layer::User,
                "Harness projects",
                Choice(&["off", "simple", "advanced"]),
                t("off"),
                "Auto backup",
                "Simple: a restore point when a harness project is opened; advanced: also every interval while it is open (HDOC-063)",
            ),
            def(
                crate::harness_project::BACKUP_INTERVAL_SETTING,
                Layer::User,
                "Harness projects",
                Int { min: 1, max: 1440 },
                Value::Int(10),
                "Auto backup interval (minutes)",
                "How often the advanced auto backup makes a restore point (HDOC-063)",
            ),
            def(
                "user.harness.remembered_passwords",
                Layer::User,
                "",
                Text,
                t(""),
                "Remembered harness library passwords",
                "Per connection file, the stored hash of a library whose password is remembered; never the password (ADR-0153)",
            ),
            def(
                "user.recent.pinned",
                Layer::User,
                "",
                Text,
                t(""),
                "Pinned projects",
                "Projects pinned in the Open view",
            ),
            def(
                "user.scripts.loaded",
                Layer::User,
                "",
                Text,
                t(""),
                "Loaded scripts",
                "The script files loaded again at every start (AUTO-015, ADR-0093)",
            )
            .indexed(),
            def(
                "user.plugins.loaded",
                Layer::User,
                "",
                Text,
                t(""),
                "Loaded plugins",
                "The plugin files loaded again at every start (API-002, ADR-0096)",
            )
            .indexed(),
            def(
                "user.addons.registered",
                Layer::User,
                "",
                Text,
                t(""),
                "Registered add-ons",
                "The descriptors of the registered add-ons (API-005, ADR-0096)",
            )
            .indexed(),
            def(
                "user.addons.listed",
                Layer::User,
                "",
                Text,
                t(""),
                "Listed add-ons",
                "The add-ons the add-on manager lists, each with the version last registered (UI-054, ADR-0220)",
            )
            .indexed(),
            def(
                "company.addons.auto_dir",
                Layer::Company,
                "Paths",
                Path,
                t(""),
                "Add-ons for automatic registration",
                "A folder whose add-ons are registered at start when new (UI-054)",
            ),
            // UI-002: off by default, since the check reaches a server (SYS-017).
            def(
                crate::releases::CHECK_SETTING,
                Layer::Company,
                "Management",
                Bool,
                Value::Bool(false),
                "Check for a new version",
                "At every start, read the release list and say when a newer version exists; nothing about you or your projects is sent (UI-002)",
            ),
            def(
                crate::releases::ADDRESS_SETTING,
                Layer::Company,
                "Management",
                Text,
                t(crate::releases::DEFAULT_ADDRESS),
                "Address of the release list",
                "Where the check and the download manager read releases, tools and add-ons (https)",
            ),
            // MD-012: the preferred standards for inserting schematic macros.
            def(
                crate::part_macro::COMPANY_SETTING,
                Layer::Project,
                "Management",
                Text,
                t(""),
                "Company standard",
                "Parts' schematic macros of this company standard are inserted first (MD-012)",
            ),
            def(
                crate::part_macro::GENERATION_COMPANY_SETTING,
                Layer::Project,
                "Management",
                Text,
                t(""),
                "Generating schematic macros: company standard",
                "Macro projects: written into every generated schematic macro; a company standard or a standard, not both (MD-012)",
            ),
            def(
                crate::part_macro::GENERATION_STANDARD_SETTING,
                Layer::Project,
                "Management",
                Choice(&crate::part_macro::Standard::KEYS),
                t(""),
                "Generating schematic macros: standard",
                "Macro projects: written into every generated schematic macro when no company standard is given (MD-012)",
            ),
            def(
                crate::part_macro::STANDARD_SETTING,
                Layer::Project,
                "Management",
                Choice(&crate::part_macro::Standard::KEYS),
                t(""),
                "Standard",
                "Else parts' schematic macros of this standard are inserted (MD-012)",
            ),
            // RTE-019: ducts this close join in the routing path network (ADR-0121).
            def(
                crate::routing3d::TOLERANCE_SETTING,
                Layer::Project,
                "3D routing",
                Dec,
                Value::Dec(crate::routing3d::DEFAULT_TOLERANCE),
                "Distance tolerance for adjoining wire ducts",
                "Duct ends at most this far apart (mm) are joined in the routing path network",
            ),
            def(
                crate::bending::TABLES_SETTING,
                Layer::Company,
                "Copper bending",
                Text,
                t(""),
                "Bending tables",
                "The bending tables per material thickness: corrections by bending radius and angle (MFG-028)",
            ),
            def(
                crate::copper::INHERIT_SETTING,
                Layer::User,
                "Copper bending",
                Bool,
                Value::Bool(true),
                "Automatic multiple cut-out",
                "A busbar placed on another busbar's leg takes over the cut-outs below it (MFG-027)",
            ),
            def(
                crate::copper::UPDATE_SETTING,
                Layer::User,
                "Copper bending",
                Bool,
                Value::Bool(true),
                "Automatically update multiple cut-outs",
                "Cut-outs taken over follow every change below them; else they wait for the command Update multiple cut-outs (MFG-027)",
            ),
            def(
                crate::machining::ZERO_HORIZONTAL_SETTING,
                Layer::Project,
                "Machining",
                Choice(&["left", "right"]),
                t("left"),
                "Zero position, horizontal",
                "The side a horizontal length-variable item's drilling pattern is measured from in NC exports (MFG-003)",
            ),
            def(
                crate::machining::ZERO_VERTICAL_SETTING,
                Layer::Project,
                "Machining",
                Choice(&["top", "bottom"]),
                t("top"),
                "Zero position, vertical",
                "The side a vertical length-variable item's drilling pattern is measured from in NC exports (MFG-003)",
            ),
            def(
                crate::drilling_frame::LAYER_SETTINGS[0].0,
                Layer::Project,
                "NC-DXF",
                Text,
                t("NC_ITEMS"),
                "Layer for items",
                "The layer a drilling pattern frame's item outlines are drawn on (MFG-038)",
            ),
            def(
                crate::drilling_frame::LAYER_SETTINGS[1].0,
                Layer::Project,
                "NC-DXF",
                Text,
                t("NC_DRILL"),
                "Layer for drill holes",
                "The layer a drilling pattern frame's drill holes are drawn on (MFG-038)",
            ),
            def(
                crate::drilling_frame::LAYER_SETTINGS[2].0,
                Layer::Project,
                "NC-DXF",
                Text,
                t("NC_THREAD"),
                "Layer for threaded holes",
                "The layer a drilling pattern frame's threaded holes are drawn on (MFG-038)",
            ),
            def(
                crate::drilling_frame::LAYER_SETTINGS[3].0,
                Layer::Project,
                "NC-DXF",
                Text,
                t("NC_OUTLINE"),
                "Layer for outlines",
                "The layer a drilling pattern frame's user outlines are drawn on (MFG-038)",
            ),
            // RTE-033, RTE-034.
            def(
                crate::wirefab::MACHINE_SETTINGS[0].1,
                Layer::Company,
                "Wire fabrication",
                Bool,
                Value::Bool(true),
                crate::wirefab::MACHINE_SETTINGS[0].0.label(),
                "Wires can be exported for this machine",
            ),
            def(
                crate::wirefab::MACHINE_SETTINGS[1].1,
                Layer::Company,
                "Wire fabrication",
                Bool,
                Value::Bool(true),
                crate::wirefab::MACHINE_SETTINGS[1].0.label(),
                "Wires can be exported for this machine",
            ),
            def(
                crate::wirefab::MACHINE_SETTINGS[2].1,
                Layer::Company,
                "Wire fabrication",
                Bool,
                Value::Bool(true),
                crate::wirefab::MACHINE_SETTINGS[2].0.label(),
                "Wires can be exported for this machine",
            ),
            def(
                crate::wirefab::MACHINE_SETTINGS[3].1,
                Layer::Company,
                "Wire fabrication",
                Bool,
                Value::Bool(true),
                crate::wirefab::MACHINE_SETTINGS[3].0.label(),
                "Wires can be exported for this machine",
            ),
            def(
                crate::wirefab::MACHINE_SETTINGS[4].1,
                Layer::Company,
                "Wire fabrication",
                Bool,
                Value::Bool(true),
                crate::wirefab::MACHINE_SETTINGS[4].0.label(),
                "Wires can be exported for this machine",
            ),
            def(
                crate::wirefab::MACHINE_SETTINGS[5].1,
                Layer::Company,
                "Wire fabrication",
                Bool,
                Value::Bool(true),
                crate::wirefab::MACHINE_SETTINGS[5].0.label(),
                "Wires can be exported for this machine",
            ),
            def(
                crate::wirefab::SCHEMES_SETTING,
                Layer::User,
                "",
                Text,
                t(""),
                "Wire fabrication schemes",
                "The scheme each machine was exported with last",
            ),
            // RTE-005 (ADR-0137): the legacy termination procedure and dual sleeves.
            def(
                crate::wirefab_machine::CATEGORY_TERMINATIONS_SETTING,
                Layer::Project,
                "Wire termination processing",
                Text,
                t(""),
                "Termination by connection category",
                "category code=termination pairs separated by semicolons, used where a connection point pattern names no termination",
            ),
            def(
                crate::wirefab_machine::DEFAULT_TERMINATION_SETTING,
                Layer::Project,
                "Wire termination processing",
                Text,
                t(""),
                "Default termination",
                "The termination of connection points without a category",
            ),
            def(
                crate::wirefab_machine::DUAL_SLEEVE_SETTING,
                Layer::Project,
                "Wire termination processing",
                Choice(&["always", "when_prescribed", "never"]),
                t("when_prescribed"),
                "Use of dual sleeves",
                "When two wires at one connection point get a dual sleeve at export",
            ),
            // HLIB-055, HPRJ-041 (ADR-0161).
            def(
                crate::harness_doc_exchange::NOT_EXPORTED_SETTING,
                Layer::Project,
                "Data exchange",
                Text,
                t(""),
                "Item types not 3D exportable by default",
                "Item type keys, comma-separated, whose placements are left out of 3D exports unless their own 3D exportable flag is set",
            ),
            def(
                crate::harness_doc_exchange::STEP_PROTOCOL_SETTING,
                Layer::Project,
                "Data exchange",
                Choice(&["AP242", "AP214", "AP203"]),
                t("AP242"),
                "STEP application protocol",
                "The protocol 3D windows and harness 3D documents are exported to STEP in",
            ),
            def(
                crate::route_control3d::FILL_LIMIT_SETTING,
                Layer::Project,
                "3D routing",
                Dec,
                Value::Dec(80.0),
                "Fill capacity limit",
                "A duct or path filled to this percentage or more shows red",
            ),
            def(
                crate::route_control3d::FILL_ALERT_SETTING,
                Layer::Project,
                "3D routing",
                Dec,
                Value::Dec(70.0),
                "Fill capacity warning at",
                "A duct or path filled to this percentage or more shows yellow",
            ),
            // RTE-016, RTE-017 (ADR-0133).
            def(
                crate::routing_aids3d::CUTOUT_EXTRA_SETTING,
                Layer::Project,
                "3D routing",
                Dec,
                Value::Dec(2.0),
                "Extra length wiring cut-outs",
                "Added once per connection passing a wiring cut-out without an extra length of its own (mm)",
            ),
            def(
                crate::routing_aids3d::ORTHOGONAL_RANGES_SETTING,
                Layer::Project,
                "3D routing",
                Bool,
                Value::Bool(false),
                "Orthogonal routing in routing ranges",
                "Connections cross routing ranges along their axes instead of directly",
            ),
            // RTE-027: points without a connection point pattern.
            def(
                crate::route3d::WITHOUT_PATTERN_SETTING,
                Layer::Project,
                "3D routing",
                Choice(&[crate::route3d::BY_POSITION, crate::route3d::BY_MAXIMUM]),
                t(crate::route3d::BY_POSITION),
                "Length without a connection point pattern",
                "Where a device has no connection point pattern: position derives each point's place and direction from its designation, maximum tries both directions and takes the longest routing track",
            ),
            // RTE-027 (ADR-0238).
            def(
                crate::route3d::BENDING_RADIUS_SETTING,
                Layer::Project,
                "3D routing",
                Bool,
                Value::Bool(false),
                "Include minimum bending radius in length calculation",
                "Each 90° bend shortens a connection as a quarter circle of its part's minimum bending radius does; connections whose part has none stay as they are",
            ),
            def(
                crate::route3d::DIAGONAL_SETTING,
                Layer::Project,
                "3D routing",
                Dec,
                Value::Dec(0.0),
                "Diagonal connection form from cross-section",
                "Electrical connections of this cross-section (mm²) or more enter the routing path network diagonally instead of at right angles; 0: none do",
            ),
            // P3D-048: STEP import into a macro project (ADR-0120).
            def(
                crate::placement3d::IMPORT_DEFINITION_SETTING,
                Layer::Project,
                "3D import",
                Text,
                t(crate::panel_layout::PLACEMENT),
                "Function definition",
                "The function definition every imported 3D object is given",
            ),
            def(
                crate::placement3d::IMPORT_DETAIL_SETTING,
                Layer::Project,
                "3D import",
                Int { min: 1, max: 5 },
                Value::Int(3),
                "Degree of detailing",
                "1 coarse (fast import, coarse roundings) to 5 fine (slow, large models)",
            ),
            def(
                crate::placement3d::IMPORT_SEPARATE_SETTING,
                Layer::Project,
                "3D import",
                Bool,
                Value::Bool(false),
                "Separate items",
                "Each object of the file its own logic item; assemblies are always separated",
            ),
            def(
                crate::placement3d::IMPORT_CORRECT_NORMALS_SETTING,
                Layer::Project,
                "3D import",
                Bool,
                Value::Bool(false),
                "Correct normal vectors and orientation",
                "Closed objects facing inward are turned round so they render opaque; not with Separate items",
            ),
            def(
                "project.language.source",
                Layer::Project,
                "Translation",
                Text,
                t("en"),
                "Source language",
                "Language in which project texts are written",
            ),
            // GED-048, CON-010: how the project displays connection junctions.
            def(
                crate::connection_symbol::DISPLAY_SETTING,
                Layer::Project,
                "Graphical editing",
                Choice(&[
                    crate::connection_symbol::DISPLAY_TARGETS,
                    crate::connection_symbol::DISPLAY_POINTS,
                    crate::connection_symbol::DISPLAY_AS_DRAWN,
                ]),
                t(crate::connection_symbol::DISPLAY_AS_DRAWN),
                "Display connection junctions as",
                "With target specification: T-nodes, double junctions and jumpers show the order of their targets; point wiring: always dots; as drawn: as chosen at insertion",
            ),
            // GED-048: the text settings of the project's graphical editing.
            def(
                crate::boxes::RECESS_SETTING,
                Layer::Project,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Structure boxes with a recess for their DT",
                "The outline of a rectangular structure box leaves out its upper left corner, where its identifiers stand (EDT-029)",
            ),
            def(
                "project.graphics.text_box_width",
                Layer::Project,
                "Graphical editing",
                Dec,
                Value::Dec(0.0),
                "Text box width",
                "Width of text boxes in mm; 0 fits the box to its text",
            ),
            def(
                "project.graphics.text_box_height",
                Layer::Project,
                "Graphical editing",
                Dec,
                Value::Dec(0.0),
                "Text box height",
                "Height of text boxes in mm; 0 fits the box to its text",
            ),
            def(
                "project.graphics.min_font_size",
                Layer::Project,
                "Graphical editing",
                Dec,
                // ISO 3098: 1.8 mm is the smallest standard lettering height.
                Value::Dec(1.8),
                "Min. font size for check",
                "Texts smaller than this (mm), also after fitting, are reported as too small",
            ),
            def(
                crate::symbol::ROTATED_DESIGNATIONS_SETTING,
                Layer::Project,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Display rotated connection point designation",
                "Connection point designations take their symbol's placement turned by 90° (newer DIN practice)",
            ),
            def(
                crate::path_text::EXTEND_SETTING,
                Layer::Project,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Extend path function text on the schematic path",
                "A component takes a path function text anywhere in its path (its field when the frame has rows and columns), not only straight above or below it",
            ),
            def(
                crate::path_text::REVERSE_SETTING,
                Layer::Project,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Path function text along the connection direction first",
                "Device and PLC connection points look for their path function text along their connection direction before against it",
            ),
            def(
                crate::path_text::PLC_EXTENDED_SETTING,
                Layer::Project,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Extended adoption of path function texts by PLC connection points",
                "PLC connection points take a path function text anywhere in their path, against their connection direction first, then from the paths before it",
            ),
            def(
                crate::qr::ENCODING_SETTING,
                Layer::Project,
                "Graphical editing",
                Choice(crate::qr::ENCODINGS),
                t("UTF-8"),
                "QR code encoding",
                "How QR codes encode their text: UTF-8, or Shift JIS for Japanese",
            ),
            // GED-067: defaults for new dimensions; changing them leaves existing ones as
            // they are (but for the incremental start value).
            def(
                "project.dimensioning.font",
                Layer::Project,
                "Dimensioning",
                Int { min: 1, max: 10 },
                Value::Int(1),
                "Font",
                "Font slot of dimension values",
            ),
            def(
                "project.dimensioning.text_distance",
                Layer::Project,
                "Dimensioning",
                Dec,
                Value::Dec(1.0),
                "Distance to dimension line",
                "Space between the value and its dimension line in mm",
            ),
            def(
                "project.dimensioning.unit",
                Layer::Project,
                "Dimensioning",
                Choice(crate::dimension::UNITS),
                t("mm"),
                "Unit",
                "Unit lengths are dimensioned in",
            ),
            def(
                "project.dimensioning.display_units",
                Layer::Project,
                "Dimensioning",
                Bool,
                Value::Bool(false),
                "Display units",
                "Show the unit after the value",
            ),
            def(
                "project.dimensioning.two_units",
                Layer::Project,
                "Dimensioning",
                Bool,
                Value::Bool(false),
                "Display two units",
                "Show inches in brackets after the metric value",
            ),
            def(
                "project.dimensioning.precision",
                Layer::Project,
                "Dimensioning",
                Int { min: 0, max: 6 },
                Value::Int(2),
                "Precision",
                "Decimal places of dimension values",
            ),
            def(
                "project.dimensioning.suppress_zero",
                Layer::Project,
                "Dimensioning",
                Bool,
                Value::Bool(true),
                "Suppress zero",
                "Leave trailing zeros of the decimals out",
            ),
            def(
                "project.dimensioning.fraction",
                Layer::Project,
                "Dimensioning",
                Bool,
                Value::Bool(false),
                "Display value as fraction",
                "Exact halves, quarters, eighths and sixteenths read as fractions",
            ),
            def(
                "project.dimensioning.horizontal_value",
                Layer::Project,
                "Dimensioning",
                Bool,
                Value::Bool(false),
                "Horizontal dimension value",
                "Values read horizontally whatever the direction of the dimension",
            ),
            def(
                "project.dimensioning.value_in_line",
                Layer::Project,
                "Dimensioning",
                Bool,
                Value::Bool(false),
                "Value centred in dimension line",
                "The value sits in the middle of its line, horizontally, interrupting it",
            ),
            def(
                "project.dimensioning.help_extension",
                Layer::Project,
                "Dimensioning",
                Dec,
                Value::Dec(2.0),
                "Extension of help line",
                "How far help lines reach past the dimension line in mm",
            ),
            def(
                "project.dimensioning.termination",
                Layer::Project,
                "Dimensioning",
                Choice(&["Arrow", "Open arrow", "Slash", "Dot", "No termination"]),
                t("Arrow"),
                "Line termination",
                "How dimension lines end",
            ),
            def(
                "project.dimensioning.interrupted",
                Layer::Project,
                "Dimensioning",
                Bool,
                Value::Bool(true),
                "Line interrupted by value",
                "A value centred in its line leaves a gap in it",
            ),
            def(
                crate::dimension::INCREMENTAL_START_SETTING,
                Layer::Project,
                "Dimensioning",
                Bool,
                Value::Bool(false),
                "Display start value for incremental dimension",
                "Incremental dimensions also show 0 at their start, existing ones too",
            ),
            def(
                "user.display.project_groups",
                Layer::User,
                "Display/Project groups",
                ProjectGroups,
                t(""),
                "Project groups",
                "Five project groups with a colour that marks their projects' navigators, settings and editors, and additional navigators for the projects of one group",
            ),
            def(
                "project.type",
                Layer::Project,
                "General",
                Choice(&["schematic", "macro", "harness"]),
                Value::Text(String::new()),
                "Project type",
                "Schematic project, macro project or harness project: macro projects author macros in macro boxes, without connections across pages (MAC-002); harness projects hold variants with 3D and 2D harness documents (ADR-0155)",
            ),
            def(
                "user.macros.include_nested_boxes",
                Layer::User,
                "Graphical editing/Macros",
                Bool,
                Value::Bool(true),
                "Include nested macro boxes when inserting",
                "An inner macro's connections keep its name in their Macro property; off, they take the outer macro's (MAC-024)",
            ),
            def(
                "user.macros.value_sets_window",
                Layer::User,
                "Graphical editing/Macros",
                Bool,
                Value::Bool(true),
                "Open value set selection: window macros",
                "Inserting window macros, and pasting placeholder objects, opens Assign value set for their placeholders (MAC-024)",
            ),
            def(
                "user.macros.value_sets_page",
                Layer::User,
                "Graphical editing/Macros",
                Bool,
                Value::Bool(true),
                "Open value set selection: page macros",
                "Inserting page macros opens Assign value set for their placeholders; not when pages are pasted (MAC-024)",
            ),
            def(
                "project.macros.insert_macro_boxes",
                Layer::Project,
                "Graphical editing",
                Bool,
                Value::Bool(false),
                "Also insert macro boxes",
                "Schematic projects: inserted window and symbol macros keep their macro boxes, for updating them later, when the box leaves it to the project (GED-048, MAC-004)",
            ),
            def(
                "project.macros.insert_referencing",
                Layer::Project,
                "Graphical editing",
                Bool,
                Value::Bool(true),
                "Insert macros referencing",
                "Macro projects: macros inserted keep their boxes as referencing ones with their source project; off, unchanged and freely editable (GED-048, MAC-002)",
            ),
            def(
                "project.macros.display_block_properties",
                Layer::Project,
                "Display",
                Choice(&["value", "name", "hide"]),
                Value::Text("value".into()),
                "Block properties in macro projects",
                "Macro projects: block properties show their value, their name, or nothing (UI-047)",
            ),
            def(
                "project.macros.display_cross_references",
                Layer::Project,
                "Display",
                Choice(&["value", "name", "hide"]),
                Value::Text("hide".into()),
                "Cross-references in macro projects",
                "Macro projects: cross-references show their value, their name, or nothing (UI-047)",
            ),
            def(
                "project.macros.update_scheme",
                Layer::Project,
                "Graphical editing",
                Text,
                Value::Text(String::new()),
                "Scheme for updating macros",
                "The settings scheme of Update macros and Exchange macro variant (MAC-010); empty: the shipped one",
            ),
            def(
                crate::page::DETACHED_SUBSTRUCTURES_SETTING,
                Layer::Project,
                "Display/Tree structure (pages)",
                Bool,
                Value::Bool(false),
                "Detached representation of substructures",
                "The page tree shows an identifier's substructures as levels of their own (New.2: level New with sublevel 2)",
            ),
            def(
                "project.display.group",
                Layer::Project,
                "Display/Project group",
                ProjectGroup,
                Value::Int(0),
                "Project group",
                "The group the project belongs to: its colour and additional navigators",
            ),
            def(
                "project.display.os_date_format",
                Layer::Project,
                "Display/Date, time and numbers",
                Bool,
                Value::Bool(true),
                "Operating system format",
                "Use the operating system's date and time format instead of the project's own",
            ),
            def(
                "project.display.date_format",
                Layer::Project,
                "Display/Date, time and numbers",
                Choice(crate::datetime::DATE_PATTERNS),
                t("DDMMYYYY"),
                "Date format",
                "Order and length of day, month and year (DMYY gives 5.1.07)",
            ),
            def(
                "project.display.date_separator_1",
                Layer::Project,
                "Display/Date, time and numbers",
                Choice(&[".", "/", "-"]),
                t("."),
                "First date separator",
                "Between the first and second part of the date",
            ),
            def(
                "project.display.date_separator_2",
                Layer::Project,
                "Display/Date, time and numbers",
                Choice(&[".", "/", "-"]),
                t("."),
                "Second date separator",
                "Between the second and third part of the date",
            ),
            def(
                "project.display.time_format",
                Layer::Project,
                "Display/Date, time and numbers",
                Choice(crate::datetime::TIME_PATTERNS),
                t("HHMM"),
                "Time format",
                "Hours, minutes and seconds; lower-case h is a 12-hour clock",
            ),
            def(
                "project.display.time_separator",
                Layer::Project,
                "Display/Date, time and numbers",
                Choice(&[":", " "]),
                t(":"),
                "Time separator",
                "Between hours, minutes and seconds",
            ),
            def(
                "project.display.am_symbol",
                Layer::Project,
                "Display/Date, time and numbers",
                Choice(&["AM", "am", "a.m."]),
                t("AM"),
                "AM symbol",
                "After morning times on a 12-hour clock",
            ),
            def(
                "project.display.pm_symbol",
                Layer::Project,
                "Display/Date, time and numbers",
                Choice(&["PM", "pm", "p.m."]),
                t("PM"),
                "PM symbol",
                "After afternoon times on a 12-hour clock",
            ),
            def(
                "project.display.unit_blank",
                Layer::Project,
                "Display/Date, time and numbers",
                Bool,
                Value::Bool(true),
                "Numbers output unit with blanks",
                "A blank separates a number from its unit (4 kg instead of 4kg)",
            ),
            def(
                "project.page.subpage_mode",
                Layer::Project,
                "Pages",
                Choice(&["none", "lower", "upper", "number"]),
                t("lower"),
                "Subpage character",
                "How subpages are named: none, a/b/c, A/B/C or 1/2/3",
            ),
            def(
                crate::page::MIN_NAME_LENGTH_SETTING,
                Layer::Project,
                "Pages",
                Int { min: 0, max: 32 },
                Value::Int(0),
                "Min. length of page name",
                "Pad page names with leading zeros in reports (0 = off); typed leading zeros are dropped",
            ),
            // PAGE-024, PAGE-006: counting pages per property.
            def(
                crate::page::COUNT_PROPERTY_SETTING,
                Layer::Project,
                "Pages",
                Text,
                t(""),
                "Property for number of pages / page names per property",
                "The page property (its key, such as page_description) pages are compared by when counting them per property (PAGE-006)",
            ),
            def(
                crate::page::COUNT_BEFORE_TOC_SETTING,
                Layer::Project,
                "Pages",
                Bool,
                Value::Bool(false),
                "Count pages before a table of contents",
                "Number of pages / Page names per property runs before a table of contents is generated (PAGE-006)",
            ),
            def(
                "project.page.plot_frame",
                Layer::Project,
                "Pages",
                PlotFrame,
                t(crate::plot_frame::DEFAULT_FRAME),
                "Default plot frame",
                "Plot frame of new pages; it does not change path numbering",
            ),
            // Path numbering (PAGE-024, PRJ-007): a change renumbers nothing until "Update
            // path designations" runs (ADR-0014).
            def(
                crate::plot_frame::MODE_SETTING,
                Layer::Project,
                "Pages/Path numbering",
                Choice(&["page", "project", "structure"]),
                t("page"),
                "Path numbering",
                "Page by page, through the project, or per structure identifier",
            ),
            def(
                crate::plot_frame::LOGIC_ONLY_SETTING,
                Layer::Project,
                "Pages/Path numbering",
                Bool,
                Value::Bool(false),
                "Only logic pages",
                "Only logic pages continue the numbering; the others are numbered per page",
            ),
            def(
                crate::plot_frame::MISSING_PAGES_SETTING,
                Layer::Project,
                "Pages/Path numbering",
                Bool,
                Value::Bool(false),
                "Consider missing page numbers",
                "Missing page numbers reserve the paths of the standard plot frame",
            ),
            def(
                crate::plot_frame::SUBNUMBERS_SETTING,
                Layer::Project,
                "Pages/Path numbering",
                Bool,
                Value::Bool(false),
                "Generate subnumbers for subpages",
                "Subpages repeat their main page's paths with their own suffix (0.A..9.A)",
            ),
            def(
                "project.page.grid_electrical",
                Layer::Project,
                "Pages/Default grid",
                Dec,
                Value::Dec(4.0),
                "Electrical engineering schematics (mm)",
                "Grid of new multi-line and single-line pages when no page of the type is selected",
            ),
            def(
                "project.page.grid_fluid",
                Layer::Project,
                "Pages/Default grid",
                Dec,
                Value::Dec(2.0),
                "Fluid power schematics (mm)",
                "Grid of new fluid power pages when no page of the type is selected",
            ),
            def(
                "project.page.grid_pid",
                Layer::Project,
                "Pages/Default grid",
                Dec,
                Value::Dec(2.5),
                "P&I diagrams (mm)",
                "Grid of new P&ID pages when no page of the type is selected",
            ),
            def(
                "project.page.grid_other",
                Layer::Project,
                "Pages/Default grid",
                Dec,
                Value::Dec(1.0),
                "Other pages (mm)",
                "Grid of new pages of other types when no page of the type is selected",
            ),
            // Page structure (PRJ-026, PRJ-029): changed through the Structure tab of the
            // Information page, which checks that page names stay unique (PRJ-027).
            def(
                "project.structure.page_scheme",
                Layer::Project,
                "",
                Text,
                t(crate::scheme::DEFAULT_SCHEME),
                "Page structure scheme",
                "Name of the page structure scheme the project's structure was taken from",
            ),
            def(
                "project.structure.page_blocks",
                Layer::Project,
                "",
                Text,
                t(
                    "function_designation:identifying,location_designation:identifying,\
                   document_type:identifying,functional_assignment:not_available,\
                   installation_site:not_available,user_defined_structure:not_available",
                ),
                "Page structure",
                "The page blocks with their state, in order",
            ),
            // Device structures (ADR-0023, PRJ-026): one scheme per device category, changed
            // through the Structure tab, which re-displays the devices under them.
            def(
                "project.structure.devices.general",
                Layer::Project,
                "",
                Text,
                t(crate::device_structure::DEFAULT_SCHEME_TEXT),
                "Device structure: general devices",
                "The DT structure blocks of general devices with their state",
            ),
            def(
                "project.structure.devices.terminal_strips",
                Layer::Project,
                "",
                Text,
                t(crate::device_structure::DEFAULT_SCHEME_TEXT),
                "Device structure: terminal strips",
                "The DT structure blocks of terminal strips with their state",
            ),
            def(
                "project.structure.devices.plugs",
                Layer::Project,
                "",
                Text,
                t(crate::device_structure::DEFAULT_SCHEME_TEXT),
                "Device structure: plugs",
                "The DT structure blocks of plugs with their state",
            ),
            def(
                "project.structure.devices.black_boxes",
                Layer::Project,
                "",
                Text,
                t(crate::device_structure::DEFAULT_SCHEME_TEXT),
                "Device structure: black boxes",
                "The DT structure blocks of black boxes with their state",
            ),
            def(
                "project.structure.devices.plc",
                Layer::Project,
                "",
                Text,
                t(crate::device_structure::DEFAULT_SCHEME_TEXT),
                "Device structure: PLC",
                "The DT structure blocks of PLC devices with their state",
            ),
            def(
                "project.structure.devices.cables",
                Layer::Project,
                "",
                Text,
                t(crate::device_structure::DEFAULT_SCHEME_TEXT),
                "Device structure: cables",
                "The DT structure blocks of cables with their state",
            ),
            def(
                "project.structure.devices.interruption_points",
                Layer::Project,
                "",
                Text,
                t(crate::device_structure::DEFAULT_SCHEME_TEXT),
                "Device structure: interruption points",
                "The DT structure blocks of interruption points with their state",
            ),
            def(
                "project.structure.devices.busbars",
                Layer::Project,
                "",
                Text,
                t(crate::device_structure::DEFAULT_SCHEME_TEXT),
                "Device structure: busbars",
                "The DT structure blocks of busbars with their state",
            ),
            def(
                "project.structure.devices.mechanical",
                Layer::Project,
                "",
                Text,
                t(crate::device_structure::DEFAULT_SCHEME_TEXT),
                "Device structure: mechanical devices",
                "The DT structure blocks of mechanical devices with their state",
            ),
            def(
                "project.structure.devices.terminal_strips.superior",
                Layer::Project,
                "",
                Bool,
                Value::Bool(false),
                "Superior: terminal strips",
                "Deprecated: terminal strips typed without the device sign have no structure (X3 stays X3, -X3 is =Z1+A1-X3)",
            ),
            def(
                "project.structure.devices.plugs.superior",
                Layer::Project,
                "",
                Bool,
                Value::Bool(false),
                "Superior: plugs",
                "Deprecated: plugs typed without the device sign have no structure (X3 stays X3, -X3 is =Z1+A1-X3)",
            ),
            def(
                "project.structure.devices.cables.superior",
                Layer::Project,
                "",
                Bool,
                Value::Bool(false),
                "Superior: cables",
                "Deprecated: cables typed without the device sign have no structure (X3 stays X3, -X3 is =Z1+A1-X3)",
            ),
            def(
                "project.structure.devices.interruption_points.superior",
                Layer::Project,
                "",
                Bool,
                Value::Bool(false),
                "Superior: interruption points",
                "Deprecated: interruption points typed without the device sign have no structure (X3 stays X3, -X3 is =Z1+A1-X3)",
            ),
            def(
                NON_STANDARD_STRUCTURE,
                Layer::Project,
                "Compatibility",
                Bool,
                Value::Bool(false),
                "Allow structures that do not conform to the standard",
                "Offers the deprecated superior option of the device structures (PRJ-026)",
            ),
            def(
                "project.structure.sign_functional_assignment",
                Layer::Project,
                "Structure/Display",
                Choice(&["==", "#", "≠"]),
                t("=="),
                "Functional assignment: preceding sign",
                "Sign written before the functional assignment",
            ),
            def(
                "project.structure.sign_user_defined",
                Layer::Project,
                "Structure/Display",
                Text,
                t("#"),
                "User-defined structure: preceding sign",
                "Any sign not used by another block; not / \\ ? : or a blank",
            ),
            def(
                "project.structure.separator_user_defined",
                Layer::Project,
                "Structure/Display",
                Text,
                t("."),
                "User-defined structure: separator",
                "Separates the sub-identifier levels of the user-defined structure",
            ),
            def(
                "project.devices.uppercase",
                Layer::Project,
                "Devices",
                Bool,
                Value::Bool(false),
                "Conversion to upper case",
                "New device tags and structure identifiers are converted to upper case (k1 becomes K1)",
            ),
            def(
                crate::connection::FROM_PLACEMENT_SETTING,
                Layer::Project,
                "Connections",
                Bool,
                Value::Bool(false),
                "Determine source and target from placement",
                "The end placed first graphically (higher, then further left) is the source; off, the smaller device tag is (CON-024)",
            ),
            def(
                crate::distributed::DEFINITION_SETTING,
                Layer::Project,
                "Terminals/Distributed terminals",
                Text,
                Value::Text(String::new()),
                "Function definition",
                "The function definition new distributed terminals take; empty, the terminal symbol's (TRM-019)",
            ),
            def(
                crate::distributed::PLACING_FROM_SETTING,
                Layer::Project,
                "Terminals/Distributed terminals",
                Choice(crate::distributed::PLACING_FROM),
                Value::Text("never".into()),
                "Placing from number of connection points",
                "A terminal with at least this many designated points is placed as distributed terminals (TRM-019, TRM-024)",
            ),
            def(
                crate::distributed::CONNECT_SETTING,
                Layer::Project,
                "Terminals/Distributed terminals",
                Bool,
                Value::Bool(true),
                "Connect associated distributed terminals automatically",
                "Associated distributed terminals are joined by internal jumpers on the connection update, so potentials pass (TRM-019)",
            ),
            def(
                crate::distributed::OPTIMIZE_SETTING,
                Layer::Project,
                "Terminals/Distributed terminals",
                Bool,
                Value::Bool(false),
                "Jumper optimization",
                "Drawn connections between distributed terminals only show that they are connected; saddle jumpers join neighbouring ones (TRM-019)",
            ),
            def(
                crate::jumper::PE_RAIL_SETTING,
                Layer::Project,
                "Connections",
                Bool,
                Value::Bool(false),
                "Automatically connect PE terminals with rail contact",
                "PE terminals with rail contact are joined by direct connections in strip order on the connection update (CON-043)",
            ),
            def(
                crate::net::MANAGE_ALL_SETTING,
                Layer::Project,
                "Connections",
                Bool,
                Value::Bool(false),
                "Manage all net connections in the net definition point",
                "A net definition point with daisy chains also takes over the net's straight lines, which then connect nothing by themselves (CON-043)",
            ),
            def(
                crate::net::MANAGE_SADDLE_SETTING,
                Layer::Project,
                "Connections",
                Bool,
                Value::Bool(false),
                "Manage saddle jumper connection points in the net definition point",
                "The saddle jumper points of a net are listed at its net definition point, whose daisy chains then say which are joined (CON-043). Not together with the jumper optimization of distributed terminals",
            ),
            def(
                crate::jumper::DIRECT_PINS_SETTING,
                Layer::Project,
                "Connections",
                Bool,
                Value::Bool(true),
                "Always generate direct connections at direct connection points of pins",
                "Off, the graphically first connection point decides the connection's type; terminals always decide (CON-043)",
            ),
            def(
                crate::boxes::NEST_STRUCTURE_BOXES,
                Layer::Project,
                "Inheritance",
                Bool,
                Value::Bool(false),
                "Nesting: structure boxes",
                "Nested structure boxes all contribute their identifiers (=A2.A3.A4); off, only the innermost applies (PRJ-033)",
            ),
            def(
                crate::boxes::NEST_GENERAL,
                Layer::Project,
                "Inheritance",
                Bool,
                Value::Bool(true),
                "Nesting: general devices in device boxes",
                "Devices with their own DT in a device box take the box's DT before theirs (PRJ-033)",
            ),
            def(
                crate::boxes::NEST_TERMINALS,
                Layer::Project,
                "Inheritance",
                Bool,
                Value::Bool(true),
                "Nesting: terminal strips in device boxes",
                "Terminals and terminal strip definitions in a device box take the box's DT (PRJ-033)",
            ),
            def(
                crate::boxes::NEST_PLUGS,
                Layer::Project,
                "Inheritance",
                Bool,
                Value::Bool(true),
                "Nesting: plugs in device boxes",
                "Pins and plug definitions in a device box take the box's DT (PRJ-033)",
            ),
            def(
                crate::boxes::NEST_CABLES,
                Layer::Project,
                "Inheritance",
                Bool,
                Value::Bool(true),
                "Nesting: cables in device boxes",
                "Cables and shields in a device box take the box's DT (PRJ-033)",
            ),
            def(
                crate::boxes::NEST_FLUID,
                Layer::Project,
                "Inheritance",
                Bool,
                Value::Bool(true),
                "Nesting: fluid devices in device boxes",
                "General fluid devices in a fluid device box take the box's DT (PRJ-033)",
            ),
            def(
                crate::boxes::NEST_ACROSS_TRADES,
                Layer::Project,
                "Inheritance",
                Bool,
                Value::Bool(false),
                "Nesting: trade-spanning",
                "Electrical devices in a fluid device box take its DT, and fluid devices that of an electrical one; needs the same device structure for both (PRJ-033)",
            ),
            def(
                crate::boxes::NO_FLUID_ADOPTION,
                Layer::Project,
                "Inheritance",
                Bool,
                Value::Bool(false),
                "Disable DT adoption for fluid devices",
                "Fluid functions, fluid PLC functions too, take no DT from the functions and boxes around them: each is entered (PRJ-033, FLU-026)",
            ),
            def(
                crate::boxes::INTERRUPTION_POINTS,
                Layer::Project,
                "Inheritance",
                Bool,
                Value::Bool(false),
                "Inherit device box structures to interruption points",
                "The structure identifiers of device and PLC boxes go to the interruption points inside them (PRJ-033)",
            ),
            def(
                crate::boxes::ALWAYS_NEST,
                Layer::Project,
                "Inheritance",
                Bool,
                Value::Bool(false),
                "Always nest structure identifiers at components",
                "A component's structure identifiers are strung onto its boxes': =.A2-F1 in =A.A1 is =A.A1.A2-F1 (PRJ-033)",
            ),
            def(
                crate::boxes::PAGE_NESTING,
                Layer::Project,
                "Inheritance",
                Bool,
                Value::Bool(false),
                "Page nesting",
                "A component's structure identifiers are strung onto its page's: =DD+EE-M1 on =AB+OC is =AB.DD+OC.EE-M1; a DT marked > stops nesting (PRJ-033)",
            ),
            def(
                "project.devices.hide_brackets",
                Layer::Project,
                "Devices",
                Bool,
                Value::Bool(false),
                "Hide brackets in DT",
                "Device tags are shown without their outermost structuring brackets: W(X1/X2) shows WX1/X2",
            ),
            def(
                crate::master_data::SYNC_SETTING,
                Layer::Project,
                "Master data",
                Bool,
                Value::Bool(false),
                "Synchronize project master data when opening",
                "Opening the project updates its master data from the master data folders: the symbol libraries marked Synchronize, the forms marked Synchronize in the output settings and, with its setting, the plot frames (MD-002)",
            ),
            def(
                crate::master_data::PROPERTIES_SETTING,
                Layer::Project,
                "Master data",
                Bool,
                Value::Bool(true),
                "Use property configurations of forms and plot frames",
                "A form or plot frame taken into the project brings the definitions of the user-defined properties it uses that the project lacks (EDT-058)",
            ),
            def(
                crate::master_data::SYNC_FRAMES_SETTING,
                Layer::Project,
                "Master data",
                Bool,
                Value::Bool(false),
                "Synchronize plot frames",
                "With master data synchronized when opening, the project's plot frames are updated from the plot frames folder too (MD-002)",
            ),
            def(
                crate::boxes::EXTENDED_REFERENCE,
                Layer::Project,
                "",
                Bool,
                Value::Bool(false),
                "Extended reference identification",
                "Devices follow IEC 81346: pages do not structure them and the device sign is always written",
            ),
            def(
                crate::boxes::PRODUCT_ASPECT,
                Layer::Project,
                "Structure/Display",
                Bool,
                Value::Bool(false),
                "Product aspect: use for structuring",
                "With extended reference identification: structure boxes pass their product aspect (-K01) to the devices inside",
            ),
            def(
                "project.structure.separator_product_aspect",
                Layer::Project,
                "Structure/Display",
                Text,
                t("."),
                "Product aspect: separator",
                "Separates the levels of the product aspect (-K01.Q04); with \".\", features using sub-counters conflict",
            ),
            def(
                "project.structure.auto_split_product_aspect",
                Layer::Project,
                "Structure/Display",
                Bool,
                Value::Bool(false),
                "Product aspect: automatic separation when number is followed by letter",
                "-K01Q04S01 is read as -K01, Q04, S01; off, the levels need their separator (-K01.Q04.S01)",
            ),
            // DEV-060: how synchronising a device treats empty and filled values.
            def(
                crate::function::EMPTY_OVERWRITES_SETTING,
                Layer::Project,
                "Devices",
                Bool,
                Value::Bool(false),
                "Empty properties overwrite filled properties",
                "Synchronising a device clears the other functions' values where the source has none",
            ),
            def(
                crate::function::FILLED_OVERWRITES_SETTING,
                Layer::Project,
                "Devices",
                Bool,
                Value::Bool(true),
                "Filled properties overwrite empty properties",
                "Synchronising a device fills the other functions' empty values from the source",
            ),
            def(
                crate::function::PARTS_BY_POSITION_SETTING,
                Layer::Project,
                "Devices",
                Bool,
                Value::Bool(false),
                "Output parts according to position",
                "Reports output a device's parts and part references by their position, also across empty rows; off, one after the other",
            ),
            // CON-036: when connections are updated.
            // CON-009: drawing connection symbols.
            def(
                crate::connection_symbol::DRAW_JUNCTIONS_SETTING,
                Layer::User,
                "Connection symbols",
                Choice(&[
                    crate::connection_symbol::DRAW_TARGETS,
                    crate::connection_symbol::DRAW_POINTS,
                    crate::connection_symbol::DRAW_EITHER,
                ]),
                t(crate::connection_symbol::DRAW_TARGETS),
                "Draw junctions as",
                "With target specification: new junctions specify their targets; point wiring: they are drawn as points; with target specification or as point: a prompt at every insertion, starting from the last choice",
            ),
            def(
                crate::connection_symbol::PROMPT_SETTING,
                Layer::User,
                "Connection symbols",
                Bool,
                Value::Bool(false),
                "Connection symbols with prompt",
                "A dialog asks for the variant and the target specification at every insertion; always on with \"with target specification or as point\". Off, Ctrl and mouse movement page through the variants",
            ),
            def(
                "user.insert.dialog_splicers",
                Layer::User,
                "Connection symbols",
                Bool,
                Value::Bool(true),
                "Property dialog when inserting connection splicers / line connectors",
                "The properties open right after a splicer or line connector is placed (GED-051)",
            ),
            def(
                crate::net::DEACTIVATE_TARGETS_SETTING,
                Layer::User,
                "Connection symbols",
                Bool,
                Value::Bool(false),
                "Deactivate \"Specify targets\" when inserting a net definition point",
                "The junctions of the net lose their targets and are drawn as points; the net definition point keeps the connections as daisy chains (CON-009)",
            ),
            def(
                "user.connection_symbols.carry_designations",
                Layer::User,
                "Connection symbols",
                Bool,
                Value::Bool(false),
                "Carry over connection designations",
                "A connection designation changed by hand is offered to the other connections of its net, signal or potential (CON-009)",
            ),
            def(
                crate::connection::AUTO_UPDATE_SETTING,
                Layer::User,
                "Connections",
                Bool,
                Value::Bool(true),
                "Update connections automatically",
                "After each edit step and when switching to a page whose connections are out of date (CON-036)",
            ),
            def(
                crate::connection::UPDATE_PROJECT_SETTING,
                Layer::User,
                "Connections",
                Bool,
                Value::Bool(true),
                "Manual update: whole project",
                "Update connections covers the whole project; off, only the selected pages or the pages of the selected devices",
            ),
            // DEV-061: the user's device settings.
            def(
                crate::function::RETAIN_VARIANT_SETTING,
                Layer::User,
                "Devices",
                Bool,
                Value::Bool(false),
                "Retain symbol variant when placing devices",
                "Placing functions keeps the variant chosen last for their function category",
            ),
            def(
                crate::function::CONSIDER_DESIGNATIONS_SETTING,
                Layer::User,
                "Devices",
                Bool,
                Value::Bool(false),
                "Take connection point designations into account during device assignment",
                "Where a macro box leaves it to the user: assigning functions through a macro also requires identical connection point designations, and updating macros takes them from the macro file",
            ),
            def(
                crate::function::DROP_JUMPERS_SETTING,
                Layer::User,
                "Devices",
                Bool,
                Value::Bool(false),
                "Delete manual saddle jumpers during copying",
                "Copied terminals lose their manual internal and external saddle jumpers",
            ),
            def(
                "project.dt_check.identifiers.enabled",
                Layer::Project,
                "Devices/Syntax check",
                Bool,
                Value::Bool(false),
                "Check identifier blocks",
                "Check the characters of the structure identifiers of pages and device tags",
            ),
            def(
                "project.dt_check.identifiers.charset",
                Layer::Project,
                "Devices/Syntax check",
                Choice(crate::device_tag::Charset::KEYS),
                t("upper_lower"),
                "Identifier blocks: character set",
                "Numbers only, upper-case letters and numbers, or upper- and lower-case letters and numbers",
            ),
            def(
                "project.dt_check.identifiers.special",
                Layer::Project,
                "Devices/Syntax check",
                Text,
                t("_"),
                "Identifier blocks: valid special characters",
                "Special characters identifier blocks may hold besides the character set",
            ),
            def(
                "project.dt_check.identifiers.text_chars",
                Layer::Project,
                "Devices/Syntax check",
                Text,
                t(""),
                "Identifier blocks: special text characters",
                "Further characters identifier blocks may hold, such as umlauts",
            ),
            def(
                "project.dt_check.identifiers.numbers_only_assignment",
                Layer::Project,
                "Devices/Syntax check",
                Bool,
                Value::Bool(false),
                "Only numbers for higher-level function numbers",
                "Functional assignments hold digits only",
            ),
            def(
                "project.dt_check.devices.enabled",
                Layer::Project,
                "Devices/Syntax check",
                Bool,
                Value::Bool(false),
                "Check electrical device tags",
                "Check the device identifiers and counters, and the whole full device tag",
            ),
            def(
                "project.dt_check.devices.charset",
                Layer::Project,
                "Devices/Syntax check",
                Choice(crate::device_tag::Charset::KEYS),
                t("upper"),
                "Device tag: character set",
                "The characters of device identifiers",
            ),
            def(
                "project.dt_check.devices.special",
                Layer::Project,
                "Devices/Syntax check",
                Text,
                t(""),
                "Device tag: valid special characters",
                "Special characters device identifiers may hold besides the character set",
            ),
            def(
                "project.dt_check.devices.text_chars",
                Layer::Project,
                "Devices/Syntax check",
                Text,
                t(""),
                "Device tag: special text characters",
                "Further characters device identifiers may hold, such as umlauts",
            ),
            def(
                "project.dt_check.devices.prefix",
                Layer::Project,
                "Devices/Syntax check",
                Choice(crate::device_tag::PrefixRule::KEYS),
                t("permitted"),
                "Prefix digits",
                "Whether device identifiers may, must not or must start with digits",
            ),
            def(
                "project.dt_check.counter.charset",
                Layer::Project,
                "Devices/Syntax check",
                Choice(crate::device_tag::Charset::KEYS),
                t("digits"),
                "Count number: character set",
                "The characters of device tag counters",
            ),
            def(
                "project.dt_check.counter.special",
                Layer::Project,
                "Devices/Syntax check",
                Text,
                t(""),
                "Count number: valid special characters",
                "Special characters counters may hold besides the character set",
            ),
            def(
                "project.dt_check.fluid.enabled",
                Layer::Project,
                "Devices/Syntax check/Fluid power",
                Bool,
                Value::Bool(false),
                "Check fluid device tags",
                "Check the device identifiers and counters of fluid devices; always done with the media code as identifier (ISO 1219-2)",
            ),
            def(
                "project.dt_check.fluid.charset",
                Layer::Project,
                "Devices/Syntax check/Fluid power",
                Choice(crate::device_tag::Charset::KEYS),
                t("upper"),
                "Device tag: character set",
                "The characters of the device identifiers of fluid devices",
            ),
            def(
                "project.dt_check.fluid.special",
                Layer::Project,
                "Devices/Syntax check/Fluid power",
                Text,
                t(""),
                "Device tag: valid special characters",
                "Special characters the device identifiers of fluid devices may hold besides the character set",
            ),
            def(
                "project.dt_check.fluid.text_chars",
                Layer::Project,
                "Devices/Syntax check/Fluid power",
                Text,
                t(""),
                "Device tag: special text characters",
                "Further characters the device identifiers of fluid devices may hold, such as umlauts",
            ),
            def(
                "project.dt_check.fluid.prefix",
                Layer::Project,
                "Devices/Syntax check/Fluid power",
                Choice(crate::device_tag::PrefixRule::KEYS),
                t("permitted"),
                "Prefix digits",
                "Whether the device identifiers of fluid devices may, must not or must start with digits; prohibited with the media code as identifier (ISO 1219-2)",
            ),
            def(
                "project.dt_check.fluid.counter.charset",
                Layer::Project,
                "Devices/Syntax check/Fluid power",
                Choice(crate::device_tag::Charset::KEYS),
                t("digits"),
                "Count number: character set",
                "The characters of the counters of fluid devices",
            ),
            def(
                "project.dt_check.fluid.counter.special",
                Layer::Project,
                "Devices/Syntax check/Fluid power",
                Text,
                t(""),
                "Count number: valid special characters",
                "Special characters the counters of fluid devices may hold besides the character set",
            ),
            def(
                "user.structure.new_identifiers",
                Layer::User,
                "Editing/Identifier",
                Choice(&["alphabetical", "end"]),
                t("alphabetical"),
                "New identifiers",
                "Enter new identifiers in alphabetical order, or add them to the end of their block's table",
            ),
            // PRE-042: P&I diagram colouring (ADR-0113).
            def(
                crate::segment_graphics::COLOR_SETTING,
                Layer::Project,
                "P&I diagram",
                Bool,
                Value::Bool(true),
                "Colouring with assigned segment",
                "Components and placements linked to a segment with a colour are drawn in it on P&I pages; off, no segment colours are used (PRE-042)",
            ),
            def(
                crate::segment_graphics::PIPING_COLOR_SETTING,
                Layer::Project,
                "P&I diagram",
                Bool,
                Value::Bool(false),
                "Colouring in pipings (without assigned segment)",
                "Components without a segment of their own take the colour of the piping they lie in; works with the colouring with assigned segment only (PRE-042)",
            ),
            // PRE-042: pipings on P&I diagrams (ADR-0114).
            def(
                crate::piping_drawing::GAPS_SETTING,
                Layer::Project,
                "P&I diagram/Pipings",
                Bool,
                Value::Bool(true),
                "Gaps where connections cross",
                "Of two crossing lines of the same width the vertical one is interrupted, else the thinner one (EN ISO 10628-1); off, gaps are placed by hand (PRE-042)",
            ),
            def(
                crate::piping::LOGIC_SETTING,
                Layer::Project,
                "P&I diagram/Pipings",
                Bool,
                Value::Bool(true),
                "Piping-oriented connection logic",
                "All connections of a piping run in its flow direction, which arrows and symbols follow; off, source and target follow the device tags (PRE-042, PRE-049)",
            ),
            def(
                crate::piping_drawing::ARROWS_SETTING,
                Layer::Project,
                "P&I diagram/Pipings",
                Bool,
                Value::Bool(false),
                "Display direction arrows automatically",
                "Arrows show the flow direction of the pipings; needs the piping-oriented connection logic (PRE-042)",
            ),
            def(
                crate::piping_drawing::ARROW_SYMBOL_SETTING,
                Layer::Project,
                "P&I diagram/Pipings",
                SettingType::ConnectionSymbol(crate::connection_symbol::Kind::DirectionArrow),
                t("Special:21"),
                "Direction arrow symbol",
                "Library:number of the symbol of the automatic direction arrows (PRE-042)",
            ),
            def(
                crate::piping_drawing::ARROW_PLACEMENT_SETTING,
                Layer::Project,
                "P&I diagram/Pipings",
                Choice(&crate::piping_drawing::PLACEMENTS),
                t(crate::piping_drawing::PLACEMENTS[1]),
                "Direction arrow placement",
                "At which end of a line its arrow stands (PRE-042)",
            ),
            def(
                crate::piping_drawing::ARROW_DISTANCE_SETTING,
                Layer::Project,
                "P&I diagram/Pipings",
                SettingType::Length,
                Value::Dec(10.0),
                "Minimum distance of direction arrows",
                "Arrows of one piping closer to each other are left out, at angles and junctions first (PRE-042)",
            ),
            def(
                crate::piping::DIAMETER_UNIT_SETTING,
                Layer::Project,
                "P&I diagram/Pipings",
                Choice(&["mm", "inch", "mm²"]),
                t("mm"),
                "Unit of new piping diameters",
                "The unit a diameter entered at a piping definition point has until another one is chosen (PRE-048)",
            ),
            // PRE-039, PRE-040, NEWS-020: PCT loops (ADR-0113).
            def(
                crate::pct::MEASURANDS_SETTING,
                Layer::Project,
                "Pre-planning/PCT loops/Measurands",
                SettingType::Table(TableOf::Identifiers),
                Value::Text(String::new()),
                "Measurands",
                "The measurand identifiers offered on the PCT loop tab, with their descriptions (PRE-039)",
            ),
            def(
                crate::pct::PROCESSING_SETTING,
                Layer::Project,
                "Pre-planning/PCT loops/Processing functions",
                SettingType::Table(TableOf::Identifiers),
                Value::Text(String::new()),
                "Processing functions",
                "The processing function letters offered on the PCT loop tab, with their descriptions (PRE-039)",
            ),
            def(
                crate::pct::IDENTIFYING_SETTINGS[0],
                Layer::Project,
                "Pre-planning/PCT loops",
                Bool,
                Value::Bool(false),
                "Identifying for PCT loops: technical facility",
                "Loops count per distinct value of the identifying properties, which also take part in finding duplicates (PRE-040)",
            ),
            def(
                crate::pct::IDENTIFYING_SETTINGS[1],
                Layer::Project,
                "Pre-planning/PCT loops",
                Bool,
                Value::Bool(false),
                "Identifying for PCT loops: measurand",
                "Loops count per distinct value of the identifying properties, which also take part in finding duplicates (PRE-040)",
            ),
            def(
                crate::pct::IDENTIFYING_SETTINGS[2],
                Layer::Project,
                "Pre-planning/PCT loops",
                Bool,
                Value::Bool(false),
                "Identifying for PCT loops: processing function",
                "Loops count per distinct value of the identifying properties, which also take part in finding duplicates (PRE-040)",
            ),
            def(
                crate::pct::FUNCTION_IDENTIFYING_SETTINGS[0],
                Layer::Project,
                "Pre-planning/PCT loops",
                Bool,
                Value::Bool(false),
                "Identifying for PCT loop functions: technical facility",
                "Used when the loop number is not transferred: loop functions count per distinct value (NEWS-020)",
            ),
            def(
                crate::pct::FUNCTION_IDENTIFYING_SETTINGS[1],
                Layer::Project,
                "Pre-planning/PCT loops",
                Bool,
                Value::Bool(false),
                "Identifying for PCT loop functions: measurand",
                "Used when the loop number is not transferred: loop functions count per distinct value (NEWS-020)",
            ),
            def(
                crate::pct::FUNCTION_IDENTIFYING_SETTINGS[2],
                Layer::Project,
                "Pre-planning/PCT loops",
                Bool,
                Value::Bool(false),
                "Identifying for PCT loop functions: processing function",
                "Used when the loop number is not transferred: loop functions count per distinct value (NEWS-020)",
            ),
            def(
                crate::pct::TRANSFER_SETTING,
                Layer::Project,
                "Pre-planning/PCT loops",
                Bool,
                Value::Bool(true),
                "Always transfer the loop number to subordinate PCT loop functions",
                "Loop functions take their loop's number, also across planning objects between them (PRE-040, NEWS-020)",
            ),
            def(
                crate::pct::UNIQUE_LEVEL_SETTING,
                Layer::Project,
                "Pre-planning/PCT loops",
                Int { min: 0, max: 99 },
                Value::Int(0),
                "Allow identical designation up to level in tree",
                "0: loop designations are unique project-wide; n: they may repeat in different branches at tree level n, not below one segment of that level (PRE-040)",
            ),
            def(
                crate::pct::FUNCTIONS_IDENTICAL_SETTING,
                Layer::Project,
                "Pre-planning/PCT loops",
                Bool,
                Value::Bool(false),
                "Allow PCT loop functions of identical designation",
                "Off: loop function designations are unique project-wide (PRE-040)",
            ),
            def(
                crate::pct::LEADING_ZEROS_SETTING,
                Layer::Project,
                "Pre-planning/PCT loops",
                Bool,
                Value::Bool(true),
                "Retain leading zeros during numbering",
                "Numbering keeps the width of numbers written with leading zeros",
            ),
            def(
                crate::segment_import::SCHEMES_SETTING,
                Layer::User,
                "Pre-planning import",
                Text,
                Value::Text(String::new()),
                "Field assignment schemes",
                "Which column of a list fills which property of which segment, managed in the import of pre-planning data (PRE-037)",
            ),
            def(
                crate::segment_import::CURRENT_SETTING,
                Layer::User,
                "Pre-planning import",
                Text,
                Value::Text(String::new()),
                "Field assignment scheme",
                "The scheme the import of pre-planning data used last (PRE-037)",
            ),
            // PRE-011: what the pre-planning navigator's tree shows below segments.
            def(
                "user.pre_planning.tree.plc",
                Layer::User,
                "Pre-planning navigator",
                Bool,
                Value::Bool(true),
                "PLC addresses",
                "Show the PLC addresses below their segment",
            ),
            def(
                "user.pre_planning.tree.templates",
                Layer::User,
                "Pre-planning navigator",
                Bool,
                Value::Bool(true),
                "Function templates",
                "Show the function templates below their segment, those of its part included",
            ),
            def(
                "user.pre_planning.tree.functions",
                Layer::User,
                "Pre-planning navigator",
                Bool,
                Value::Bool(false),
                "Functions",
                "Show the functions of the detailed planning linked to a segment below it",
            ),
            def(
                "user.pre_planning.tree.structure_boxes",
                Layer::User,
                "Pre-planning navigator",
                Bool,
                Value::Bool(true),
                "Structure boxes",
                "Show the structure boxes of a segment on P&I diagram pages below it",
            ),
            def(
                "user.pre_planning.tree.connection_links",
                Layer::User,
                "Pre-planning navigator",
                Bool,
                Value::Bool(false),
                "Links to cable and piping planning objects",
                "Show cable and piping planning objects as links below their source segment",
            ),
            def(
                "user.pre_planning.tree.pages",
                Layer::User,
                "Pre-planning navigator",
                Bool,
                Value::Bool(false),
                "Pages",
                "Show the pages of a segment below it",
            ),
            def(
                "user.pre_planning.tree.documents",
                Layer::User,
                "Pre-planning navigator",
                Bool,
                Value::Bool(false),
                "External documents",
                "Show the external documents of a segment below it",
            ),
            // PRE-041: the pre-planning depth rules (ADR-0113).
            def(
                crate::planning_depth::SETTING,
                Layer::Project,
                "Pre-planning/Depth",
                SettingType::Table(TableOf::DepthRules),
                Value::Text(String::new()),
                "Pre-planning depth",
                "Rows of a name, a segment definition (or basic kind, or empty for all) and up to ten mandatory properties; check runs report segments lacking one",
            ),
            // PRE-038: the general pre-planning settings (ADR-0113).
            def(
                crate::xref::PREFIX_SETTINGS[3].1,
                Layer::Project,
                "Pre-planning",
                Text,
                t(""),
                "Prefix: pre-planning page",
                "Before each cross-reference to a pre-planning page",
            ),
            def(
                crate::xref::PREFIX_SETTINGS[4].1,
                Layer::Project,
                "Pre-planning",
                Text,
                t(""),
                "Prefix: P&I diagram",
                "Before each cross-reference to a P&I diagram page",
            ),
            def(
                crate::planning::DEVICE_PROTECTION_SETTING,
                Layer::Project,
                "Pre-planning",
                Bool,
                Value::Bool(false),
                "Device protection when creating functions",
                "Functions linked to planning objects get device protection when placed, assigned or generated: their parts cannot change and they cannot be deleted (PRE-038, PRE-033)",
            ),
            def(
                crate::planning::PAGE_PROTECTION_SETTING,
                Layer::Project,
                "Pre-planning",
                Bool,
                Value::Bool(false),
                "Change protection when creating pages",
                "Pages generated from the macros of planning objects are change-protected; they change only through Update detailed planning (PRE-038, DEV-062)",
            ),
            def(
                crate::planning::SEVERAL_MACROS_SETTING,
                Layer::Project,
                "Pre-planning",
                Bool,
                Value::Bool(false),
                "Place several macros on one page",
                "Generate new page from macro places macros side by side until a page is full, instead of one per page (PRE-038, PRE-025)",
            ),
            def(
                crate::planning::MARGIN_SETTING,
                Layer::Project,
                "Pre-planning",
                Dec,
                Value::Dec(20.0),
                "Distance to margin (mm)",
                "Where the first macro on a generated page starts (PRE-038)",
            ),
            def(
                crate::planning::SPACING_SETTING,
                Layer::Project,
                "Pre-planning",
                Dec,
                Value::Dec(10.0),
                "Space between macros (mm)",
                "The gap between macros placed on one page (PRE-038)",
            ),
            def(
                crate::planning::BELOW_SETTING,
                Layer::Project,
                "Pre-planning",
                Bool,
                Value::Bool(false),
                "Place macros below each other",
                "With several macros on one page, they are stacked downwards and the spacing applies in Y (PRE-038)",
            ),
            def(
                crate::planning::ONLY_STRUCTURE_SETTING,
                Layer::Project,
                "Pre-planning",
                Bool,
                Value::Bool(false),
                "Take into account only structure identifiers of structure segments",
                "A planning object's own structure identifiers go only to the functions matching its templates; off, they name the generated pages and go to every function of its macro as well (PRE-038, PRE-025)",
            ),
            def(
                crate::planning::KEEP_PAGE_NAMES_SETTING,
                Layer::Project,
                "Pre-planning",
                Bool,
                Value::Bool(false),
                "Keep page names when inserting page macros",
                "Pages from the page macros of planning objects keep their names; off, they are named from 1. A name taken already is always numbered on (PRE-038)",
            ),
            // GED-090: operational sequence sheets (ADR-0116).
            def(
                crate::sequence::SYMBOL_LIBRARY_SETTING,
                Layer::Project,
                "Operational sequence sheets",
                Text,
                t(crate::sequence::LIBRARY),
                "Symbol library for property placement",
                "The library of the special symbol functional placing uses: the delivered one, or one of the project's with special symbols of your own (GED-087)",
            ),
            def(
                crate::sequence::SYMBOL_NUMBER_SETTING,
                Layer::Project,
                "Operational sequence sheets",
                Int { min: 1, max: 32_000 },
                Value::Int(1),
                "Symbol number",
                "The special symbol decides which property texts are placed and where. Of the delivered library: 1 text-based, 2 symbol-based, 3 GRAFCET (GED-087)",
            ),
            def(
                crate::sequence::SYMBOL_VARIANT_SETTING,
                Layer::Project,
                "Operational sequence sheets",
                Choice(&["A", "B", "C", "D", "E", "F", "G", "H"]),
                t("A"),
                "Variant",
                "Of the delivered special symbols A and B place every text, C the device tag only, D the variable only (GED-089)",
            ),
            def(
                crate::sequence::SYMBOL_GRAPHIC_SETTING,
                Layer::Project,
                "Operational sequence sheets",
                Bool,
                Value::Bool(false),
                "Functional placing with symbol graphic",
                "Placing a function functionally adds its symbol graphic to its property texts; macros are always drawn (GED-090)",
            ),
            def(
                crate::sequence::TARGET_WIDTH_SETTING,
                Layer::Project,
                "Operational sequence sheets",
                Dec,
                Value::Dec(0.0),
                "Target width (mm)",
                "The largest width of a placed symbol graphic; larger graphics are reduced, never enlarged; 0 is no limit (GED-090)",
            ),
            def(
                crate::sequence::TARGET_HEIGHT_SETTING,
                Layer::Project,
                "Operational sequence sheets",
                Dec,
                Value::Dec(0.0),
                "Target height (mm)",
                "The largest height of a placed symbol graphic; 0 is no limit (GED-090)",
            ),
            def(
                crate::sequence::POSITION_X_SETTING,
                Layer::Project,
                "Operational sequence sheets",
                Dec,
                Value::Dec(0.0),
                "Position X (mm)",
                "The symbol graphic's offset from the property placement's insertion point (GED-090)",
            ),
            def(
                crate::sequence::POSITION_Y_SETTING,
                Layer::Project,
                "Operational sequence sheets",
                Dec,
                Value::Dec(0.0),
                "Position Y (mm)",
                "The symbol graphic's offset from the property placement's insertion point (GED-090)",
            ),
            def(
                "project.structure.auto_split",
                Layer::Project,
                "Structure/Display",
                Bool,
                Value::Bool(false),
                "Automatic separation when number is followed by letter",
                "A digit followed by a letter starts a new sub-identifier level: A1.A2.A3 is written A1A2A3",
            ),
        ] {
            r.declare(d);
        }
        // UI-052, ADR-0223: remote control of this instance by other programs.
        for d in [
            def(
                "station.remote.enabled",
                Layer::Station,
                "Remote access",
                Bool,
                Value::Bool(false),
                "Allow remote access",
                "Other programs with a token run actions in this program while it is open (UI-052)",
            ),
            def(
                "station.remote.ports",
                Layer::Station,
                "Remote access",
                Text,
                Value::Text(String::new()),
                "Ports",
                "The first free one is taken, so that several open programs each get their own, for example 8080, 8090-8093; empty for 49152 to 65535 (ECA-054)",
            ),
            def(
                "station.remote.interface",
                Layer::Station,
                "Remote access",
                Text,
                Value::Text("127.0.0.1".into()),
                "Interface",
                "The address the program listens on; anything but 127.0.0.1 lets other computers reach it",
            ),
            def(
                "station.remote.local_profile",
                Layer::Station,
                "Remote access",
                Choice(&["read", "edit", "files", "external"]),
                Value::Text("edit".into()),
                "Profile of your own programs",
                "What programs you run on this computer may do without a token from the list",
            ),
        ] {
            r.declare(d);
        }
        for d in crate::harness_prefs::defs()
            .into_iter()
            .chain(crate::harness_exchange_prefs::defs())
            .chain(crate::harness_unit_prefs::defs())
            .chain(crate::harness_project_prefs::defs())
        {
            r.declare(d);
        }
        // MCP-001, ADR-0194: the server agents reach the open project through.
        for d in [
            def(
                "user.mcp.enabled",
                Layer::User,
                "AI agents (MCP)",
                Bool,
                Value::Bool(false),
                "Run the MCP server",
                "Agents connect to the open project through the Model Context Protocol (MCP-001)",
            ),
            def(
                "user.mcp.port",
                Layer::User,
                "AI agents (MCP)",
                Int {
                    min: 0,
                    max: 65_535,
                },
                Value::Int(0),
                "Port",
                "The HTTP port; 0 takes a free one, shown in the status bar",
            ),
            def(
                "user.mcp.interface",
                Layer::User,
                "AI agents (MCP)",
                Text,
                Value::Text("127.0.0.1".into()),
                "Interface",
                "The address the server listens on; anything but 127.0.0.1 lets other computers reach it",
            ),
            def(
                "user.mcp.tokens",
                Layer::User,
                "AI agents (MCP)",
                Text,
                Value::Text(String::new()),
                "Tokens",
                "One client per line, agents and programs with remote access alike: its name, the hash of its bearer token and its profile (read, edit, files, external; edit when left out); a token typed here is replaced by its hash; delete a line to revoke it",
            ),
            def(
                "user.mcp.stdio_profile",
                Layer::User,
                "AI agents (MCP)",
                Choice(&["read", "edit", "files", "external"]),
                Value::Text("edit".into()),
                "Profile of stdio clients",
                "What a client connected through seized-schematic --mcp may do (MCP-010)",
            ),
            def(
                "user.mcp.confirm_delete_over",
                Layer::User,
                "AI agents (MCP)",
                Int {
                    min: 0,
                    max: 100_000,
                },
                Value::Int(20),
                "Ask before deleting more than",
                "An agent deleting more objects than this at once waits for your answer (MCP-010)",
            ),
        ] {
            r.declare(d);
        }
        // CON-038, ADR-0253: smart connect's settings, per trade.
        for (trade, page, scheme) in [
            (
                crate::check::Trade::ElectricalEngineering,
                "Smart connect/Electrical engineering",
                crate::smart_connect::ONE_POINT_SCHEME,
            ),
            (
                crate::check::Trade::FluidPower,
                "Smart connect/Fluid power",
                crate::smart_connect::ONE_POINT_SCHEME,
            ),
            (
                crate::check::Trade::ProcessEngineering,
                "Smart connect/Process engineering",
                crate::smart_connect::TWO_POINT_SCHEME,
            ),
        ] {
            let k = crate::smart_connect::keys(trade);
            for d in [
                def(
                    k.scheme,
                    Layer::Project,
                    page,
                    InterruptionScheme,
                    t(scheme),
                    "Interruption point symbol scheme",
                    "The symbols, property arrangements and distances of the interruption points smart connect makes on pages of this trade (CON-038)",
                ),
                def(
                    k.min_digits,
                    Layer::Project,
                    page,
                    Int { min: 0, max: 9 },
                    Value::Int(0),
                    "Minimum number of digits",
                    "The digits of the interruption point names smart connect and \"Find new DT\" make; 0 is variable (CON-038)",
                ),
                def(
                    k.filler,
                    Layer::Project,
                    page,
                    Text,
                    t("0"),
                    "Filler character",
                    "What pads a name to the minimum number of digits (CON-038)",
                ),
                def(
                    k.alphanumeric,
                    Layer::Project,
                    page,
                    Bool,
                    Value::Bool(false),
                    "Alphanumeric counter",
                    "Names count over the character set like spreadsheet columns instead of digits (CON-038)",
                ),
                def(
                    k.characters,
                    Layer::Project,
                    page,
                    Text,
                    t("ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
                    "Counter character set",
                    "The characters the alphanumeric counter counts over (CON-038)",
                ),
            ] {
                r.declare(d);
            }
        }
        // ECC-047, ADR-0200: the feature modules, switched for the whole installation.
        for f in &crate::features::FEATURES {
            r.declare(def(
                f.setting,
                Layer::Company,
                "Features",
                Bool,
                Value::Bool(f.default),
                f.label,
                "The module is on in this installation: the window offers its commands and pages (ECC-047)",
            ));
        }
        // HDOC-051, HDOC-067 (ADR-0170): each report type's external processor, a user
        // setting only.
        for rt in crate::harness_reports::ReportType::ALL {
            let p = crate::harness_report_keywords::processor_settings(rt);
            r.declare(def(
                p.program,
                Layer::User,
                "Harness projects/External report processing",
                Text,
                t(""),
                p.program_label,
                "The program reports of this type are exported through: it is given the report's XML file, the output file and the arguments (HDOC-051)",
            ));
            r.declare(def(
                p.arguments,
                Layer::User,
                "Harness projects/External report processing",
                Text,
                t(""),
                p.arguments_label,
                "Further arguments for the program, after the XML and output files; double quotes group (HDOC-051)",
            ));
        }
        // PDAT-029: what the bill of materials and the part reports include.
        for c in crate::bom::Category::ALL {
            r.declare(def(
                c.setting(),
                Layer::Project,
                "Parts/Bill of materials",
                Bool,
                Value::Bool(true),
                c.label(),
                "The bill of materials and the parts lists include these (PDAT-029)",
            ));
        }
        // RTE-028: the global extra length of 3D routed connections, for each trade.
        for ((_, absolute, percent), (length_label, percent_label)) in
            crate::route3d::EXTRA_LENGTHS.into_iter().zip([
                (
                    "Extra length, electrical engineering (absolute)",
                    "Extra length, electrical engineering (%)",
                ),
                (
                    "Extra length, hydraulics (absolute)",
                    "Extra length, hydraulics (%)",
                ),
                (
                    "Extra length, pneumatics (absolute)",
                    "Extra length, pneumatics (%)",
                ),
                (
                    "Extra length, cooling (absolute)",
                    "Extra length, cooling (%)",
                ),
                (
                    "Extra length, lubrication (absolute)",
                    "Extra length, lubrication (%)",
                ),
                (
                    "Extra length, cooling lubricant (absolute)",
                    "Extra length, cooling lubricant (%)",
                ),
                (
                    "Extra length, gas engineering (absolute)",
                    "Extra length, gas engineering (%)",
                ),
                (
                    "Extra length, process engineering (absolute)",
                    "Extra length, process engineering (%)",
                ),
            ])
        {
            for (key, label, help) in [
                (
                    absolute,
                    length_label,
                    "Added to the length of every routed connection of the trade (mm, two decimals); negative values shorten",
                ),
                (
                    percent,
                    percent_label,
                    "Whole percent of each routed connection's length added to it; negative ones for electrical engineering only",
                ),
            ] {
                r.declare(def(
                    key,
                    Layer::Project,
                    "3D routing",
                    Dec,
                    Value::Dec(0.0),
                    label,
                    help,
                ));
            }
        }
        for (key, name, help) in [
            (
                crate::bom::HARNESS_ASSEMBLY_SETTING,
                "Wire harness assembly parts",
                "The first part of a wire harness or cable unit definition, its assembly part (CAB-070)",
            ),
            (
                crate::bom::HARNESS_COMPONENTS_SETTING,
                "Wire harness component parts",
                "The further parts of harness and cable unit definitions, and the parts of functions with a harness or cable unit name, with their category's setting (CAB-070)",
            ),
        ] {
            r.declare(def(
                key,
                Layer::Project,
                "Parts/Bill of materials",
                Bool,
                Value::Bool(true),
                name,
                help,
            ));
        }
        r.declare(def(
            crate::bom::COMBINE_SETTING,
            Layer::Project,
            "Parts/Bill of materials",
            Bool,
            Value::Bool(false),
            "Combine parts of a device",
            "A device's references of one part are one line, their quantities added up: a strip's terminals, a cable's connections (PDAT-029)",
        ));
        r.declare(def(
            crate::bom::SPARES_SETTING,
            Layer::Project,
            "Parts/Bill of materials",
            Bool,
            Value::Bool(true),
            "Spares",
            "Devices none of whose functions is placed are in the bill of materials and the parts lists (FUN-053)",
        ));
        // The ten font slots (GED-053): texts refer to a slot; the project's entry wins
        // where its font is installed.
        for (k, label) in crate::text::FONT_LABELS.iter().enumerate() {
            r.declare(def(
                crate::text::COMPANY_FONTS[k],
                Layer::Company,
                "Graphical editing/Fonts",
                Font,
                t(""),
                label,
                "Font of this slot for every project; empty for the built-in font",
            ));
            r.declare(def(
                crate::text::PROJECT_FONTS[k],
                Layer::Project,
                "Graphical editing/Fonts",
                Font,
                t(""),
                label,
                "Font of this slot in this project; empty or not installed: the company's",
            ));
        }
        r.declare_connections();
        r.declare_interruption_points();
        r.declare_cross_references();
        r.declare_contact_images();
        r.declare_online_numbering();
        // NUM-025: the preceding sign per device group.
        for (path, (_, group)) in crate::device_tag::PRECEDING_SIGN_SETTINGS
            .iter()
            .zip(crate::numbering::GROUPS)
        {
            r.declare(def(
                path,
                Layer::Project,
                "Devices/Preceding sign",
                SettingType::Bool,
                Value::Bool(true),
                group,
                "Its displayed device tags carry their preceding sign (-M1, else M1)",
            ));
        }
        r
    }

    /// The project's online numbering (NUM-022, NUM-023, NUM-031, ADR-0038).
    fn declare_online_numbering(&mut self) {
        use crate::numbering as n;
        use SettingType::*;
        const PAGE: &str = "Numbering/Online";
        let t = |s: &str| Value::Text(s.into());
        for d in vec![
            def(
                n::NEW_MODE_SETTING,
                Layer::Project,
                PAGE,
                Choice(n::NEW_MODES),
                t("number"),
                "On symbol insertion",
                "New devices: empty field (no DT), number, or number with a \"?\" flag for later renumbering",
            ),
            def(
                n::COPY_MODE_SETTING,
                Layer::Project,
                PAGE,
                Choice(n::COPY_MODES),
                t("number"),
                "On insertion of macros and copies",
                "Do not modify, number, number with a \"?\" flag, or ask with the insertion mode dialog",
            ),
            def(
                n::NUMBER_PREFIX_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(false),
                "Number prefix if existing",
                "Copies of a device with a prefix get the next prefix (M1 becomes 1M1, 2M1, …) in groups that keep their prefix",
            ),
            def(
                n::NESTED_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(true),
                "Number nested components",
                "Components belonging to a superior component are numbered too",
            ),
            def(
                n::GROUPS_SETTING,
                Layer::Project,
                PAGE,
                Text,
                t(""),
                "Numbering formats",
                "Per device group whether it is numbered and its DT format (edited in the numbering formats dialog)",
            ),
            def(
                n::DESIGNATIONS_SETTING,
                Layer::Project,
                PAGE,
                Text,
                t(""),
                "Connection point designations",
                "Per function definition up to ten designation sets, the first a new function's (edited in the designations dialog)",
            ),
            def(
                n::ONLINE_SCHEMES_SETTING,
                Layer::Project,
                PAGE,
                Text,
                t(""),
                "Numbering format schemes",
                "Named sets of the device groups' formats (edited in the numbering formats dialog)",
            ),
            def(
                crate::numbering_offline::FORMATS_SETTING,
                Layer::Project,
                "Numbering/Offline",
                Text,
                t(""),
                "Offline numbering formats",
                "Named formats offline numbering offers per identifier (edited in the numbering dialog)",
            ),
            def(
                crate::numbering_offline::ROWS_SETTING,
                Layer::Project,
                "Numbering/Offline",
                Text,
                t(""),
                "Offline numbering",
                "Per identifier the format, start value, increment and options the numbering dialog last used",
            ),
            // MFG-034, ADR-0130.
            def(
                crate::list_import::DEVICE_SCHEMES_SETTING,
                Layer::Project,
                "Import/Device lists",
                Text,
                t(""),
                "Device list field assignment schemes",
                "Named schemes assigning the columns of imported device lists to properties",
            ),
            def(
                crate::list_import::CONNECTION_SCHEMES_SETTING,
                Layer::Project,
                "Import/Device lists",
                Text,
                t(""),
                "Connection list field assignment schemes",
                "Named schemes assigning the columns of imported wiring lists to properties",
            ),
            def(
                crate::plc_numbering::SCHEMES_SETTING,
                Layer::Project,
                "Numbering/PLC data",
                Text,
                t(""),
                "PLC-data numbering schemes",
                "Named schemes of format groups numbering terminals, pins and devices from their PLC connection points",
            ),
            def(
                crate::plc_numbering::CURRENT_SETTING,
                Layer::Project,
                "Numbering/PLC data",
                Text,
                t("Default"),
                "PLC-data numbering scheme",
                "The scheme Number using PLC data uses",
            ),
            def(
                crate::parts_tree::ALL_LANGUAGES_SETTING,
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(true),
                "Include all languages in search",
                "Find in parts management matches translated texts in every language, not only the dialog language (NEWS-006)",
            ),
            def(
                crate::parts::SET_ORIGIN_SETTING,
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(true),
                "Set origin database",
                "New parts note the parts database they were created in (NEWS-005)",
            ),
            def(
                "user.parts.database",
                Layer::User,
                "Parts",
                Path,
                t(""),
                "Parts database",
                "The central parts database file (PART-002)",
            ),
            def(
                "user.parts.source",
                Layer::User,
                "Parts",
                Choice(&["file", "server", "cloud", "library"]),
                t("file"),
                "Parts data source",
                "The parts database is a file, lies on an SQL Server (PART-001, ADR-0105), is a cloud parts database worked on in a local copy (CLD-038, ADR-0149) or a parts library collection, write-protected (CLD-065, ADR-0150)",
            ),
            def(
                "user.parts.show_portal",
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(true),
                "Display the parts catalog portal",
                "Part selection offers the parts catalog portal when signed in and modification during selection is allowed (PART-002, PART-034)",
            ),
            def(
                "user.parts.library_collection",
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Library collection",
                "The parts library collection used as the parts source, by its id (CLD-065, ADR-0150)",
            ),
            def(
                "user.parts.library_scheme",
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Directory scheme for library macros",
                "The directory scheme whose macros folder takes the macros of the library collection in use (CLD-065)",
            ),
            def(
                "user.parts.cloud_database",
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Cloud parts database",
                "The cloud parts database used as the parts source, by its id (CLD-038, ADR-0149)",
            ),
            def(
                "user.parts.sql_server",
                Layer::User,
                "Parts",
                Text,
                t(""),
                "SQL Server",
                "The server of the parts database: host, host,port or host\\instance,port (ADR-0105)",
            ),
            def(
                "user.parts.sql_catalog",
                Layer::User,
                "Parts",
                Text,
                t(""),
                "SQL Server database",
                "The database (catalog) holding the parts (ADR-0105)",
            ),
            def(
                "user.parts.sql_login",
                Layer::User,
                "Parts",
                Choice(&["integrated", "server"]),
                t("integrated"),
                "SQL Server login",
                "The operating system's login (Windows) or a server login with user and password; the password is never stored (ADR-0105)",
            ),
            def(
                "user.parts.sql_user",
                Layer::User,
                "Parts",
                Text,
                t(""),
                "SQL Server user",
                "The user of a server login (ADR-0105)",
            ),
            def(
                "user.parts.selection.source",
                Layer::User,
                "Parts",
                Choice(&["same", "file", "server"]),
                t("same"),
                "Part selection: data source",
                "Part selection finds its parts in the database of parts management, in a file or on an SQL Server of its own (PART-003, ADR-0271)",
            ),
            def(
                "user.parts.selection.database",
                Layer::User,
                "Parts",
                Path,
                t(""),
                "Part selection: parts database",
                "The parts database file of part selection (PART-003)",
            ),
            def(
                "user.parts.selection.sql_server",
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Part selection: SQL Server",
                "The server of part selection's database (PART-003)",
            ),
            def(
                "user.parts.selection.sql_catalog",
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Part selection: SQL Server database",
                "The database (catalog) part selection finds its parts in (PART-003)",
            ),
            def(
                "user.parts.selection.sql_login",
                Layer::User,
                "Parts",
                Choice(&["integrated", "server"]),
                t("integrated"),
                "Part selection: SQL Server login",
                "The operating system's login (Windows) or a server login; the password is never stored (PART-003)",
            ),
            def(
                "user.parts.selection.sql_user",
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Part selection: SQL Server user",
                "The user of a server login (PART-003)",
            ),
            def(
                "user.parts.tree_configuration",
                Layer::User,
                "Parts",
                Text,
                t(crate::scheme::DEFAULT_SCHEME),
                "Tree configuration",
                "The tree configuration scheme of the parts editor (PART-006)",
            ),
            def(
                crate::part_structure::SUMMARIZE_SETTING,
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(false),
                "Summarize function templates automatically",
                "An assembly's or module's templates follow each change to its positions (PART-021)",
            ),
            def(
                "user.parts.tree_linked_objects",
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(false),
                "Expand tree with linked objects",
                "The accessory lists and placements a part uses show beneath it (PART-004)",
            ),
            def(
                "user.parts.find_properties",
                Layer::User,
                "Parts",
                Text,
                t(&crate::parts_tree::FIND_KEYS.join(",")),
                "Properties Find searches",
                "The properties the parts editor's Find searches, in order (PART-007)",
            ),
            def(
                "user.parts.overview_properties",
                Layer::User,
                "Parts",
                Text,
                t(&crate::parts_tree::OVERVIEW_KEYS.join(",")),
                "Overview properties",
                "The properties the parts editor's Overview tab shows, in order (PART-017)",
            ),
            def(
                "user.parts.prefilter",
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Pre-filtering",
                "The parts filter every part chooser applies (PART-034)",
            ),
            def(
                "user.parts.prefilter_in_editor",
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(false),
                "Also apply in parts management",
                "The pre-filter applies in the parts editor too (PART-034)",
            ),
            // TRN-001, TRN-005…007 (ADR-0091): the dictionary and its lookup.
            def(
                crate::dictionary::CURRENT_SETTING,
                Layer::User,
                "Translation",
                Path,
                t(""),
                "Dictionary",
                "The dictionary file used for translation (TRN-001)",
            ),
            def(
                crate::dictionary::SOURCE_SETTING,
                Layer::User,
                "Translation",
                Choice(&crate::dictionary::SOURCES),
                t(crate::dictionary::SOURCE_FILE),
                "Dictionary location",
                "Whether the dictionary is a file or a database on an SQL Server (TRN-001)",
            ),
            def(
                crate::dictionary::SQL_SERVER_SETTING,
                Layer::User,
                "Translation",
                Text,
                t(""),
                "SQL Server of the dictionary",
                "The server of the dictionary's database: host, host,port, host\\instance or host\\instance,port (TRN-001)",
            ),
            def(
                crate::dictionary::SQL_CATALOG_SETTING,
                Layer::User,
                "Translation",
                Text,
                t(""),
                "Database of the dictionary",
                "The database (catalog) holding the dictionary (TRN-001)",
            ),
            def(
                crate::dictionary::SQL_LOGIN_SETTING,
                Layer::User,
                "Translation",
                Choice(&["integrated", "server"]),
                t("integrated"),
                "Login of the dictionary",
                "The operating system's login (Windows) or a server login with user and password; the password is never stored (ADR-0262)",
            ),
            def(
                crate::dictionary::SQL_USER_SETTING,
                Layer::User,
                "Translation",
                Text,
                t(""),
                "User of the dictionary",
                "The user of a server login (TRN-001)",
            ),
            def(
                crate::dictionary::RECENT_SERVERS_SETTING,
                Layer::User,
                "",
                Text,
                t(""),
                "Recent dictionary databases",
                "The dictionary databases used last, one a line (TRN-001)",
            ),
            def(
                crate::dictionary::RECENT_SETTING,
                Layer::User,
                "",
                Text,
                t(""),
                "Recent dictionaries",
                "The recently opened dictionary files, one a line (TRN-001)",
            ),
            def(
                crate::dictionary::NUMBERS_AS_TEXT_SETTING,
                Layer::User,
                "Translation",
                Bool,
                Value::Bool(false),
                "Treat numbers as text",
                "Texts of digits alone are looked up in the dictionary instead of kept (TRN-007)",
            ),
            def(
                crate::dictionary::DECIMAL_NUMBERS_SETTING,
                Layer::User,
                "Translation",
                Bool,
                Value::Bool(false),
                "Detect decimal numbers",
                "Signs, comma, point and slash belong to a number, so one placeholder covers 2.5 and -12 (TRN-007)",
            ),
            def(
                crate::dictionary::APPEND_NEW_SETTING,
                Layer::User,
                "Translation",
                Bool,
                Value::Bool(true),
                "Append new translations",
                "An import adds the keywords the dictionary lacks (TRN-014)",
            ),
            def(
                crate::dictionary::EXISTING_SETTING,
                Layer::User,
                "Translation",
                Choice(&crate::dictionary::Existing::KEYS),
                t("keep"),
                "Existing translations",
                "What an import does with a keyword translated otherwise: overwrite, keep, prompt or add another meaning (TRN-014)",
            ),
            def(
                crate::cleanup::LAST_SCHEME_SETTING,
                Layer::Project,
                "",
                Text,
                t(""),
                "Clean-up scheme",
                "The clean-up scheme last used (PRJ-044)",
            ),
            def(
                crate::compress::LAST_SCHEME_SETTING,
                Layer::Project,
                "",
                Text,
                t(""),
                "Compression scheme",
                "The compression scheme last used (PRJ-040)",
            ),
            def(
                crate::translation::LANGUAGES_SETTING,
                Layer::Project,
                "Translation",
                Text,
                t(""),
                "Translation languages",
                "The languages the project is translated into, comma-separated, the source language among them (TRN-017)",
            ),
            def(
                crate::translation::DISPLAY_LANGUAGES_SETTING,
                Layer::Project,
                "Translation",
                Text,
                t(""),
                "Display languages",
                "The languages pages show, in order, comma-separated, at most five; dialog for the dialog language; empty for the dialog language (TRN-018)",
            ),
            def(
                crate::translation::PDF_LANGUAGES_SETTING,
                Layer::Project,
                "Translation",
                Text,
                t(""),
                "PDF output languages",
                "The languages PDF export outputs instead of the display languages, in order, comma-separated; empty for the display languages (PAGE-050)",
            ),
            def(
                crate::translation::VARIABLE_LANGUAGE_SETTING,
                Layer::Project,
                "Translation",
                Text,
                t("display1"),
                "One language (variable)",
                "The language of texts showing one language: a language, dialog, or display1 to display5 (TRN-018)",
            ),
            def(
                crate::translation::SHOW_MISSING_SETTING,
                Layer::Project,
                "Translation",
                Bool,
                Value::Bool(false),
                "Display missing translations",
                "A text lacking a display language shows the info text instead (TRN-018)",
            ),
            def(
                crate::translation::MISSING_TEXT_SETTING,
                Layer::Project,
                "Translation",
                Text,
                t("???"),
                "Info text for missing translations",
                "Shown where a display language is missing; empty draws an empty line (TRN-018)",
            ),
            def(
                crate::translation::ON_INPUT_SETTING,
                Layer::Project,
                "Translation",
                Bool,
                Value::Bool(false),
                "Translate on input",
                "Texts are translated from the dictionary as they are typed (TRN-017)",
            ),
            def(
                crate::dictionary::AUTOCOMPLETE_SETTING,
                Layer::User,
                "Translation",
                Bool,
                Value::Bool(false),
                "AutoComplete",
                "Typed words are completed from the dictionary (TRN-021)",
            ),
            def(
                crate::dictionary::AUTOCORRECT_SETTING,
                Layer::User,
                "Translation",
                Bool,
                Value::Bool(false),
                "AutoCorrect",
                "Typed source texts get the dictionary's AutoCorrect replacements (TRN-011)",
            ),
            def(
                crate::translation::MATCH_CASE_SETTING,
                Layer::Project,
                "Translation",
                Bool,
                Value::Bool(true),
                "Match case",
                "Automatic translation finds keywords only in the same letter case (TRN-017)",
            ),
            def(
                crate::translation::CHANGE_TRANSLATED_SETTING,
                Layer::Project,
                "Translation",
                Bool,
                Value::Bool(false),
                "Change translated texts",
                "A translation run replaces existing translations (TRN-017)",
            ),
            def(
                crate::translation::LETTER_CASE_SETTING,
                Layer::Project,
                "Translation",
                Choice(&crate::translation::LetterCase::KEYS),
                t("translation_as_dictionary"),
                "Letter case",
                "The letter case of translated (or all) texts (TRN-019)",
            ),
            def(
                crate::translation::TEXT_BREAKS_SETTING,
                Layer::Project,
                "Translation",
                Bool,
                Value::Bool(true),
                "Text-based line breaks",
                "In word segmentation a line break between source words falls between their translations (TRN-020)",
            ),
            def(
                crate::translation::FREE_TEXTS_SETTING,
                Layer::Project,
                "Translation",
                Bool,
                Value::Bool(true),
                "Translate free texts",
                "Translation runs translate free texts (TRN-023)",
            ),
            def(
                crate::translation::EXCLUDED_PAGE_TYPES_SETTING,
                Layer::Project,
                "",
                Text,
                t(""),
                "Page types not translated",
                "Edited in the translation settings (TRN-024)",
            ),
            def(
                crate::translation::EXCLUDED_PROPERTIES_SETTING,
                Layer::Project,
                "",
                Text,
                t(""),
                "Properties not translated",
                "Edited in the translation settings (TRN-023)",
            ),
            def(
                crate::dictionary::SEGMENTATION_SETTING,
                Layer::Project,
                "Translation",
                Choice(&crate::dictionary::Segmentation::KEYS),
                t("word"),
                "Segmentation",
                "The unit texts are looked up in: word, sentence or entire entry (TRN-006)",
            ),
            def(
                crate::dictionary::REMOVE_END_MARK_SETTING,
                Layer::Project,
                "Translation",
                Bool,
                Value::Bool(true),
                "Remove end-of-sentence character",
                "A trailing period, exclamation or question mark is left out of the lookup (TRN-005)",
            ),
            def(
                crate::dictionary::SEPARATORS_SETTING,
                Layer::Project,
                "Translation",
                Text,
                t(""),
                "Additional word separators",
                "Characters that split compound words in word segmentation, e.g. -/ (TRN-006)",
            ),
            // PART-035: the parts translation settings, the user's in every project.
            def(
                crate::part_translation::LANGUAGES_SETTING,
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Translation languages",
                "The languages part texts are translated into, comma-separated (PART-035)",
            ),
            def(
                crate::part_translation::SOURCE_SETTING,
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Translation source language",
                "The language part texts are written in; empty for the dialog language (PART-035)",
            ),
            // TRN-022: the project-independent translation settings, for part texts.
            def(
                crate::part_translation::SEGMENTATION_SETTING,
                Layer::User,
                "Parts",
                Choice(&crate::dictionary::Segmentation::KEYS),
                t("word"),
                "Translation segmentation",
                "The unit part texts are looked up in: word, sentence or entire entry (TRN-022)",
            ),
            def(
                crate::part_translation::REMOVE_END_MARK_SETTING,
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(true),
                "Remove end-of-sentence character",
                "A trailing mark is left out of part text lookups (TRN-022)",
            ),
            def(
                crate::part_translation::SEPARATORS_SETTING,
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Additional word separators",
                "Characters that split compound words of part texts (TRN-022)",
            ),
            def(
                crate::part_translation::MATCH_CASE_SETTING,
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(true),
                "Match case",
                "Part texts find keywords only in the same letter case (TRN-022)",
            ),
            def(
                crate::part_translation::CHANGE_TRANSLATED_SETTING,
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(false),
                "Change translated texts",
                "Translating parts replaces existing translations (TRN-022)",
            ),
            def(
                crate::part_translation::LETTER_CASE_SETTING,
                Layer::User,
                "Parts",
                Choice(&crate::translation::LetterCase::KEYS),
                t("translation_as_dictionary"),
                "Letter case",
                "The letter case of translated (or all) part texts (TRN-022)",
            ),
            def(
                crate::part_translation::TEXT_BREAKS_SETTING,
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(true),
                "Text-based line breaks",
                "In word segmentation a break between source words falls between their translations (TRN-022)",
            ),
            def(
                crate::part_translation::ON_INPUT_SETTING,
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(false),
                "Translate on input",
                "Part texts are translated from the dictionary as they are typed (TRN-022)",
            ),
            def(
                crate::part_translation::PROPERTIES_SETTING,
                Layer::User,
                "Parts",
                Text,
                t(&crate::part_translation::DEFAULT_PROPERTIES.join(",")),
                "Translated part properties",
                "The multilingual part properties that are translated, comma-separated (PART-035)",
            ),
            def(
                crate::part_data::CATEGORIES_SETTING,
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Own connection categories",
                "Connection categories added to the built-in list, one per line (PART-029)",
            ),
            def(
                crate::part_lists::PROCESSING_SETTING,
                Layer::Company,
                "Parts",
                Text,
                t(""),
                "Own termination processing types",
                "Types added to the built-in list, with number, key and texts (NEWS-025)",
            ),
            def(
                "user.parts.apply_part_data",
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(false),
                "Apply new part data without asking",
                "Differences between a selected part and its function are resolved by taking the part's values (FUN-050)",
            ),
            def(
                crate::check::SCHEME_SETTING,
                Layer::Project,
                "Messages",
                Text,
                t(crate::scheme::DEFAULT_SCHEME),
                "Check scheme",
                "The check scheme project checks use (RPT-003)",
            ),
            def(
                crate::check::LIMIT_SETTING,
                Layer::Project,
                "Messages",
                Int {
                    min: 1,
                    max: 10_000,
                },
                Value::Int(10_000),
                "Max. number of check run messages",
                "At most this many messages of check runs are stored (RPT-003)",
            ),
            def(
                crate::report::OUTPUT_SETTING,
                Layer::Project,
                "Reports/Output to pages",
                Text,
                t("{}"),
                "Output to pages",
                "Form, page sorting and page names of each report type (RPT-020, MD-011)",
            ),
            // RPT-021: restricting the strips and plugs reported.
            def(
                crate::report::MIN_TERMINALS_SETTING,
                Layer::Project,
                "Reports/Display and output",
                Int { min: 0, max: 9999 },
                Value::Int(0),
                "Restrict output of terminal strips: from number of terminals",
                "Terminal strips with fewer terminals are left out of terminal reports; 0 outputs all (RPT-021)",
            ),
            def(
                crate::report::MIN_MALE_PINS_SETTING,
                Layer::Project,
                "Reports/Display and output",
                Int { min: 0, max: 9999 },
                Value::Int(0),
                "Restrict output of plugs: from number of male pins",
                "Plugs with fewer male pins are left out of plug reports; 0 outputs all (RPT-021)",
            ),
            def(
                crate::report::MIN_CABLE_CONNECTIONS_SETTING,
                Layer::Project,
                "Reports/Display and output",
                Int { min: 0, max: 9999 },
                Value::Int(0),
                "Restrict output of cables: from number of connections",
                "Cables with fewer connections are left out of cable reports; 0 outputs all (RPT-021)",
            ),
            def(
                crate::report::CONNECTION_ENDS_SETTING,
                Layer::Project,
                "Reports/Display and output",
                Bool,
                Value::Bool(false),
                "Apply source/target of cable connections from connections",
                "Cable diagrams show each connection's own source and target; off, its ends in the cable's direction (RPT-021)",
            ),
            // CAB-032: the cable-related parts new part reports output.
            def(
                crate::report::CABLE_PARTS_SETTING,
                Layer::Project,
                "Reports/Parts",
                Bool,
                Value::Bool(true),
                "Cable parts",
                "New parts lists and summarized parts lists output these (CAB-032): Parts of cables and shields",
            ),
            def(
                crate::report::CABLE_PROJECT_PARTS_SETTING,
                Layer::Project,
                "Reports/Parts",
                Bool,
                Value::Bool(true),
                "Cable project parts",
                "New parts lists and summarized parts lists output these (CAB-032): The cable project parts the length summation made (CAB-031)",
            ),
            def(
                crate::report::CONNECTION_PARTS_SETTING,
                Layer::Project,
                "Reports/Parts",
                Bool,
                Value::Bool(true),
                "Connection parts",
                "New parts lists and summarized parts lists output these (CAB-032): Parts of connections outside cables, from definition points or unplaced connections",
            ),
            def(
                crate::report::CABLE_CONNECTION_PARTS_SETTING,
                Layer::Project,
                "Reports/Parts",
                Bool,
                Value::Bool(true),
                "Cable connection parts",
                "New parts lists and summarized parts lists output these (CAB-032): Parts of the connections of cables",
            ),
            def(
                crate::report::GLOBAL_EDITING_SETTING,
                Layer::User,
                "Reports",
                Bool,
                Value::Bool(true),
                "Edit report entries globally",
                "A double-click on a report entry edits the page, function, connection or part it was read from and updates the report; off, it opens the placeholder text, whose changes the next update discards (EDT-061)",
            ),
            def(
                crate::report::UPDATE_ON_OPEN_SETTING,
                Layer::User,
                "Reports",
                Bool,
                Value::Bool(false),
                "Update reports when opening pages",
                "Opening a report page updates its report first; this slows opening pages (RPT-032)",
            ),
            def(
                crate::report::UPDATE_ON_OUTPUT_SETTING,
                Layer::User,
                "Reports",
                Bool,
                Value::Bool(false),
                "Update reports when printing/exporting",
                "Printing and exporting pages run the project reports first, templates included (MAC-025)",
            ),
            def(
                crate::report::REPLACE_INDIVIDUAL_SETTING,
                Layer::Project,
                "Reports/Display and output",
                Text,
                t(""),
                "Use for individual connections",
                "What terminal and plug diagrams show for an individual connection instead of its properties; empty shows them (RPT-021)",
            ),
            def(
                crate::report::REPLACE_CABLE_SETTING,
                Layer::Project,
                "Reports/Display and output",
                Text,
                t(""),
                "Use for cable connections",
                "What terminal and plug diagrams show for a cable connection instead of its properties; empty shows them (RPT-021)",
            ),
            def(
                crate::report::VARIABLE_VALUES_SETTING,
                Layer::Project,
                "Reports/Display and output",
                Translated,
                t("Variable"),
                "Replace variable values with",
                "What a summarized parts list whose form replaces variable values shows for a property bound to a placeholder object with several value sets (RPT-021)",
            ),
            def(
                crate::report::IDENTICAL_SETTING,
                Layer::Project,
                "Reports/Display and output",
                Text,
                t("="),
                "Replace identical texts by",
                "What stands in place of a text identical to the one in the row above, where a placeholder asks for it (RPT-021)",
            ),
            def(
                crate::report::TYPE_ORDER_SETTING,
                Layer::Project,
                "Reports/Output to pages",
                Text,
                t(""),
                "Report type order",
                "The order project reports generate report types in, one per line; the table of contents is always last (RPT-020)",
            ),
            def(
                crate::report::GROUP_OFFSET_SETTING,
                Layer::Project,
                "Reports/Display and output",
                Int {
                    min: 0,
                    max: 100_000,
                },
                Value::Int(0),
                "Start page offset for output groups",
                "From the second output group on, each group's report starts this many pages further (numeric page names; RPT-021)",
            ),
            def(
                "project.device_selection.only_main",
                Layer::Project,
                "Parts/Device selection",
                Bool,
                Value::Bool(false),
                "Only consider main function",
                "Parts matching the main function are offered whatever their auxiliary functions (FUN-040)",
            ),
            def(
                "project.device_selection.minimize_unused",
                Layer::Project,
                "Parts/Device selection",
                Bool,
                Value::Bool(false),
                "Minimize unused functions",
                "Parts leaving more unused templates than the maximum are not offered (FUN-040)",
            ),
            def(
                "project.device_selection.max_unused",
                Layer::Project,
                "Parts/Device selection",
                Int { min: 0, max: 99 },
                Value::Int(0),
                "Maximum number of unused functions",
                "With unused functions minimized, at most this many templates stay unused (FUN-040)",
            ),
            def(
                "project.device_selection.always_show",
                Layer::Project,
                "Parts/Device selection",
                Bool,
                Value::Bool(true),
                "Display even if only one part matches",
                "Off, a single matching part is taken without the dialog (FUN-040)",
            ),
            def(
                "project.device_selection.automatic",
                Layer::Project,
                "Parts/Device selection",
                Bool,
                Value::Bool(false),
                "Automatic device selection",
                "Devices whose part suits them are skipped, typed parts completed; the dialog opens only when a choice is needed (FUN-040)",
            ),
            def(
                "project.device_selection.change_symbol",
                Layer::Project,
                "Parts/Device selection",
                Bool,
                Value::Bool(false),
                "Change symbol if function differs",
                "A function of another definition than its template takes the template's definition and symbol (FUN-040)",
            ),
            def(
                "project.device_insertion.required_accessories",
                Layer::Project,
                "Parts/Device selection",
                Bool,
                Value::Bool(false),
                "Add required accessories automatically",
                "Inserting or generating a device adds its part's required accessories (FUN-025, PART-022)",
            ),
            def(
                "project.device_insertion.consider_macro",
                Layer::Project,
                "Parts/Device selection",
                Bool,
                Value::Bool(false),
                "Consider macro when generating devices",
                "A new device in a navigator gets every function of its part's schematic macro unplaced; off, only the main function (DEV-060)",
            ),
            def(
                "project.device_insertion.select_accessories",
                Layer::Project,
                "Parts/Device selection",
                Bool,
                Value::Bool(false),
                "Start device selection for selectable accessories",
                "Inserting a device whose part offers accessories to choose opens device selection (DEV-060)",
            ),
            def(
                "project.device_selection.overwrite",
                Layer::Project,
                "Parts/Device selection",
                Bool,
                Value::Bool(true),
                "Overwrite old parts with current selection",
                "The chosen part replaces the device's parts; off, it is added (FUN-040)",
            ),
            def(
                "project.device_selection.use_function_data",
                Layer::Project,
                "Parts/Device selection",
                Bool,
                Value::Bool(true),
                "Use available function data as criteria",
                "Designations and technical characteristics narrow the parts and are kept; off, the templates' overwrite them (FUN-040)",
            ),
            def(
                "user.parts.auto_filter",
                Layer::User,
                "Parts",
                Text,
                t(""),
                "Automatic filter",
                "The automatic filter's applied properties per kind of function (FUN-041)",
            ),
            // PART-025: the project's answer for assemblies and modules set "from settings".
            def(
                crate::report::BREAK_UP_PARTS_LIST_SETTING,
                Layer::Project,
                "Parts/Part assemblies",
                Int { min: 0, max: 9 },
                Value::Int(0),
                "Break up in parts list up to level",
                "Assemblies and modules set \"from settings\" are output as their positions in parts lists, to this depth; 0 keeps them as one line (PART-025)",
            ),
            def(
                crate::report::BREAK_UP_SUMMARIZED_SETTING,
                Layer::Project,
                "Parts/Part assemblies",
                Int { min: 0, max: 9 },
                Value::Int(0),
                "Break up in summarized parts list up to level",
                "Assemblies and modules set \"from settings\" are output as their positions in summarized parts lists, to this depth; 0 keeps them as one line (PART-025)",
            ),
            def(
                "project.parts.preselection",
                Layer::Project,
                "Parts",
                Text,
                t(""),
                "Preselection list",
                "The list of parts part and device selection are restricted to (FUN-042)",
            ),
            def(
                "user.parts.edit_variants_together",
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(false),
                "Edit the variants of a node together",
                "Edit the variants of a node together (PART-002)",
            ),
            def(
                "user.parts.expand_linked_objects",
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(false),
                "Expand the tree with linked objects",
                "Expand the tree with linked objects (PART-002)",
            ),
            def(
                "user.parts.summarize_function_templates",
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(false),
                "Summarize function templates automatically",
                "Summarize function templates automatically (PART-002)",
            ),
            def(
                "user.parts.break_up_assemblies",
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(false),
                "Break up assemblies during part selection",
                "Break up assemblies during part selection (PART-002)",
            ),
            def(
                "user.parts.modify_during_selection",
                Layer::User,
                "Parts",
                Bool,
                Value::Bool(false),
                "Modification allowed during selection",
                "Modification allowed during selection (PART-002)",
            ),
            def(
                crate::subclass::SCHEMES_SETTING,
                Layer::Project,
                "Numbering/Online",
                Text,
                t(""),
                "Identifier subclass schemes",
                "Named tables of identifier subclasses with their task, product examples and comment",
            ),
            def(
                crate::subclass::CURRENT_SETTING,
                Layer::Project,
                "Numbering/Online",
                Text,
                t("Default"),
                "Identifier subclasses",
                "The identifier subclass scheme the displayed DT field offers",
            ),
            def(
                crate::connection_numbering::SCHEMES_SETTING,
                Layer::Project,
                "Numbering/Connections",
                Text,
                t(""),
                "Connection numbering schemes",
                "Named schemes of filter, placement, format groups and display (edited in the connection numbering dialog)",
            ),
            def(
                crate::plc_address::SCHEMES_SETTING,
                Layer::Project,
                "Devices/PLC",
                Text,
                t(""),
                "PLC-specific settings",
                "Named schemes of identifiers, data types, increments and address formats (PLC-058)",
            ),
            def(
                crate::global::COPY_EMPTY_SETTING,
                Layer::Project,
                "Devices",
                Bool,
                Value::Bool(false),
                "Synchronize empty properties",
                "Synchronizing representations clears values the source representation lacks (EDT-063)",
            ),
            def(
                crate::plc_symbolic::USE_ADDRESS_SETTING,
                Layer::Project,
                "Devices/PLC",
                Bool,
                Value::Bool(false),
                "Use address if search for symbolic address is unsuccessful",
                "A point whose target tracking finds nothing takes its address as its determined symbolic address (PLC-025)",
            ),
            def(
                crate::plc_symbolic::TREAT_EQUALLY_SETTING,
                Layer::Project,
                "Devices/PLC",
                Bool,
                Value::Bool(false),
                "Treat sensors and actuators equally",
                "Target tracking ends at the first sensor or actuator, whichever kind (PLC-025)",
            ),
            def(
                crate::plc_import::ASSIGN_IDENTIFIER_SETTING,
                Layer::Project,
                "Devices/PLC",
                Bool,
                Value::Bool(false),
                "Assign identifier during import",
                "A new device without a device tag in the imported PLC file is named after the identifier set of online numbering (?A1); off: numbered only (?1) (PLC-025)",
            ),
            def(
                crate::plc_generation::INTERRUPTION_SETTING,
                Layer::Project,
                "Devices/PLC",
                Text,
                t(""),
                "Interruption macro for rack layout",
                "The macro of the Generate PLC schematic dialog whose variant E ends a full rack overview page and variant F begins the next (PLC-025)",
            ),
            def(
                crate::plc_address::PROJECT_SCHEME_SETTING,
                Layer::Project,
                "Devices/PLC",
                Text,
                t("Default"),
                "PLC-specific settings of CPUs without their own",
                "The scheme addressing uses for CPUs that name none (PLC-025)",
            ),
            def(
                crate::cable::FROM_CONNECTIONS_SETTING,
                Layer::Project,
                "Connections/Cables",
                Bool,
                Value::Bool(false),
                "Cable source / target from cable connections",
                "A cable takes the source and target of its first connection instead of the rules",
            ),
            def(
                crate::cable_auto::IGNORE_NESTED_SETTING,
                Layer::Project,
                "Connections/Cables",
                Bool,
                Value::Bool(false),
                "Ignore subordinate DTs for nested targets",
                "A cable between devices nested in boxes runs between the boxes (-U1 to -U2)",
            ),
            def(
                crate::cable_auto::BY_NAVIGATOR_SETTING,
                Layer::Project,
                "Connections/Cables",
                Bool,
                Value::Bool(false),
                "Source / target by cable navigator sequence",
                "A cable's first connection is the first in the cable navigator, not the graphically first",
            ),
            def(
                crate::cable_auto::GENERATION_SCHEMES_SETTING,
                Layer::Project,
                "Connections/Cables",
                Text,
                t(""),
                "Cable generation schemes",
                "Named schemes of automatic cable generation",
            ),
            def(
                crate::cable_auto::GENERATION_SETTING,
                Layer::Project,
                "Connections/Cables",
                Text,
                t("Default"),
                "Cable generation scheme",
                "The scheme Generate cables uses",
            ),
            def(
                crate::cable_auto::NUMBERING_SCHEMES_SETTING,
                Layer::Project,
                "Connections/Cables",
                Text,
                t(""),
                "Cable numbering schemes",
                "Named formats and sequences of cable numbering",
            ),
            def(
                crate::cable_auto::NUMBERING_SETTING,
                Layer::Project,
                "Connections/Cables",
                Text,
                t("Default"),
                "Cable numbering scheme",
                "The scheme Number cables uses",
            ),
            def(
                crate::cable::POINT_SYMBOL_SETTINGS[0],
                Layer::Project,
                "Connections/Cables",
                SettingType::ConnectionSymbol(crate::connection_symbol::Kind::DefinitionPoint),
                t("Special:7"),
                "Definition point symbol (multi-line)",
                "Library:number of the symbol of definition points placed by cable definition lines and automatic generation on multi-line pages",
            ),
            def(
                crate::cable::POINT_SYMBOL_SETTINGS[1],
                Layer::Project,
                "Connections/Cables",
                SettingType::ConnectionSymbol(crate::connection_symbol::Kind::DefinitionPoint),
                t("Special:7"),
                "Definition point symbol (single-line)",
                "Library:number of the symbol of definition points placed by cable definition lines and automatic generation on single-line pages",
            ),
            def(
                crate::cable::POINT_SYMBOL_SETTINGS[2],
                Layer::Project,
                "Connections/Cables",
                SettingType::ConnectionSymbol(crate::connection_symbol::Kind::DefinitionPoint),
                t("Special:7"),
                "Definition point symbol in shields (multi-line)",
                "Library:number of the symbol of definition points placed by shields on multi-line pages",
            ),
            def(
                crate::cable::POINT_SYMBOL_SETTINGS[3],
                Layer::Project,
                "Connections/Cables",
                SettingType::ConnectionSymbol(crate::connection_symbol::Kind::DefinitionPoint),
                t("Special:7"),
                "Definition point symbol in shields (single-line)",
                "Library:number of the symbol of definition points placed by shields on single-line pages",
            ),
            def(
                crate::cable::POINT_SYMBOL_SETTINGS[4],
                Layer::Project,
                "Devices/Conduit",
                SettingType::ConnectionSymbol(crate::connection_symbol::Kind::DefinitionPoint),
                t("Special:7"),
                "Default symbol of conduit definition points",
                "Library:number of the symbol of definition points placed by conduit definition lines (FLU-033)",
            ),
            def(
                crate::cable::LENGTH_UNIT_SETTING,
                Layer::Project,
                "Connections/Cables",
                Choice(&crate::cable::LENGTH_UNITS),
                t("m"),
                "Measuring unit for cable length",
                "The unit of cable lengths entered without one, where lengths are added up and in reports; the schematic's entries stay as they are (CAB-019)",
            ),
            def(
                crate::cable::CROSS_SECTION_BLANK_SETTING,
                Layer::Project,
                "Connections/Cables",
                Bool,
                Value::Bool(true),
                "Cross-sections with blank character",
                "A blank between a cable's cross-section and its unit in the combined properties (4x1.5 mm²)",
            ),
            def(
                crate::cable::LENGTH_BLANK_SETTING,
                Layer::Project,
                "Connections/Cables",
                Bool,
                Value::Bool(true),
                "Lengths with blank character",
                "A blank between a cable's length and its unit in the combined properties (20 m)",
            ),
            def(
                crate::cable::PLUG_SEQUENCE_SETTING,
                Layer::Project,
                "Connections/Cables",
                Bool,
                Value::Bool(false),
                "Always sort cable connections according to plug sequence",
                "A cable from a non-plug to a plug lists its connections in the plug's pin order",
            ),
            def(
                crate::cable_parts::STANDARD_SETTING,
                Layer::Project,
                "Cables",
                Text,
                t(""),
                "Standard cable",
                "The part whose conductors a newly drawn cable gives the connections it crosses (CAB-013)",
            ),
            def(
                crate::cable_parts::STANDARD_VARIANT_SETTING,
                Layer::Project,
                "Cables",
                Text,
                t(""),
                "Standard cable variant",
                "The variant of the standard cable (CAB-013)",
            ),
            def(
                crate::hose::SCHEMES_SETTING,
                Layer::User,
                "Add-ons/Hose line configurator",
                Text,
                t(""),
                "Hose line configuration schemes",
                "Nominal diameters, manufacturers, fittings, hose groups and assignments, free properties and the type code format of the hose line configurator (FLU-048)",
            ),
            def(
                crate::hose::CURRENT_SETTING,
                Layer::User,
                "Add-ons/Hose line configurator",
                Text,
                t(crate::hose::DEFAULT_SCHEME),
                "Hose line configuration scheme",
                "The scheme the hose line configurator uses (FLU-048)",
            ),
            def(
                crate::cable_parts::SCHEMES_SETTING,
                Layer::User,
                "Cables",
                Text,
                t(""),
                "Automatic cable selection schemes",
                "Preselection lists and spare rules automatic cable selection follows (CAB-025)",
            ),
            def(
                crate::cable_parts::CURRENT_SETTING,
                Layer::User,
                "Cables",
                Text,
                t(crate::cable_parts::DEFAULT_SCHEME),
                "Automatic cable selection scheme",
                "The scheme automatic cable selection used last (CAB-024)",
            ),
            def(
                crate::terminal_numbering::SCHEMES_SETTING,
                Layer::User,
                "Terminals/Numbering",
                Text,
                t(""),
                "Terminal numbering schemes",
                "Named designation sources for numbering terminals: the online format or a table of designations",
            ),
            def(
                crate::terminal_numbering::CURRENT_SETTING,
                Layer::User,
                "Terminals/Numbering",
                Text,
                t("Numeric"),
                "Terminal numbering scheme",
                "The scheme the terminal numbering dialog uses",
            ),
            def(
                crate::strip_edit::COLUMN_SCHEMES_SETTING,
                Layer::User,
                "Terminals/Edit terminal strip",
                Text,
                t(""),
                "Column schemes",
                "Named sets of the columns the Edit terminal strip dialog shows, in order",
            ),
            def(
                crate::strip_edit::COLUMN_SCHEME_SETTING,
                Layer::User,
                "Terminals/Edit terminal strip",
                Text,
                t("Default"),
                "Column scheme",
                "The column scheme the Edit terminal strip dialog shows",
            ),
            def(
                crate::connection_numbering::CURRENT_SETTING,
                Layer::Project,
                "Numbering/Connections",
                Text,
                t("Default"),
                "Connection numbering scheme",
                "The scheme the connection numbering commands use",
            ),
            def(
                n::DESIGNATION_FORMATS_SETTING,
                Layer::Project,
                PAGE,
                Text,
                t(""),
                "Designation formats",
                "Per connection point group (terminals, pins, device and busbar connection points) whether new ones are numbered and their format",
            ),
            def(
                n::PLC_ADDRESSES_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(true),
                "PLC addresses",
                "New PLC connection points take the next free address of their CPU",
            ),
            def(
                n::ADOPT_DESIGNATIONS_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(false),
                "Adopt connection point designations",
                "A component adopting a DT in the search direction takes the device's next free connection point designations (compatibility)",
            ),
            def(
                n::SORT_CODES_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(true),
                "Terminal sort codes",
                "New terminals of a strip with sort codes take the next sort code, so they go to its end",
            ),
            def(
                n::PROTECT_TERMINALS_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(true),
                "Do not modify PE, N and SH terminals",
                "PE, N and SH terminals keep their designations",
            ),
            def(
                n::PROTECT_PINS_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(true),
                "Do not modify PE, N and SH pins",
                "PE, N and SH pins keep their designations",
            ),
            def(
                n::IDENTIFIER_SET_SETTING,
                Layer::Project,
                PAGE,
                Text,
                t(n::LEGACY_IDENTIFIER_SET),
                "Identifier set",
                "The identifier set new devices take their identifiers from (chosen in the identifiers dialog)",
            ),
            def(
                n::IDENTIFIER_SCHEMES_SETTING,
                Layer::Project,
                PAGE,
                Text,
                t(""),
                "Identifier set schemes",
                "The project's identifier sets: per function definition the identifiers of new devices, the first the default (edited in the identifiers dialog)",
            ),
        ] {
            self.declare(d);
        }
    }

    /// The project's contact image settings (EDT-015, EDT-017).
    fn declare_contact_images(&mut self) {
        use crate::contact_image as ci;
        use SettingType::*;
        let t = |s: &str| Value::Text(s.into());
        for d in [
            def(
                ci::NO_LABEL_SETTING,
                Layer::Project,
                "Cross-references/General",
                Text,
                t("NO"),
                "Label of normally open contacts",
                "Heads the normally open side of a contact image in tabular form",
            ),
            def(
                ci::NC_LABEL_SETTING,
                Layer::Project,
                "Cross-references/General",
                Text,
                t("NC"),
                "Label of normally closed contacts",
                "Heads the normally closed side of a contact image in tabular form",
            ),
            def(
                ci::WIDTH_SETTING,
                Layer::Project,
                "Cross-references/General",
                Dec,
                Value::Dec(20.0),
                "Contact image width",
                "Width of a contact image's cross (mm) without a variable length",
            ),
            def(
                ci::HEIGHT_SETTING,
                Layer::Project,
                "Cross-references/General",
                Dec,
                Value::Dec(16.0),
                "Contact image height",
                "Height of a contact image's cross (mm) without a variable length",
            ),
            def(
                ci::IN_PATH_ROTATION_SETTING,
                Layer::Project,
                "Cross-references/Contact image in path",
                Dec,
                Value::Dec(0.0),
                "Rotation angle",
                "Contact images in paths are turned by this angle",
            ),
            def(
                ci::ON_COMPONENT_ROTATION_SETTING,
                Layer::Project,
                "Cross-references/Contact image on component",
                Dec,
                Value::Dec(0.0),
                "Rotation angle",
                "Contact images on components are turned by this angle",
            ),
        ] {
            self.declare(d);
        }
        for (path, page) in [
            (
                ci::IN_PATH_FORM_SETTING,
                "Cross-references/Contact image in path",
            ),
            (
                ci::ON_COMPONENT_FORM_SETTING,
                "Cross-references/Contact image on component",
            ),
        ] {
            self.declare(def(
                path,
                Layer::Project,
                page,
                Form(ci::FORM_TYPE),
                Value::Text(String::new()),
                "Embedded form",
                "A distributed device list form drawn as the contact image instead of the options below; empty: the default image",
            ));
        }
        for (paths, page) in [
            (
                ci::IN_PATH_SETTINGS,
                "Cross-references/Contact image in path",
            ),
            (
                ci::ON_COMPONENT_SETTINGS,
                "Cross-references/Contact image on component",
            ),
        ] {
            for (path, (name, label, description)) in paths.iter().zip(ci::FLAGS) {
                self.declare(def(
                    path,
                    Layer::Project,
                    page,
                    Bool,
                    Value::Bool(name == "variable_cross"),
                    label,
                    description,
                ));
            }
        }
    }

    /// The project's device cross-reference settings (EDT-011, EDT-015, EDT-018).
    fn declare_cross_references(&mut self) {
        use crate::xref as x;
        use SettingType::*;
        const GENERAL: &str = "Cross-references/General";
        const DISPLAY: &str = "Cross-references/Display";
        let t = |s: &str| Value::Text(s.into());
        let b = Value::Bool;
        for d in vec![
            def(
                x::BY_COLUMN_SETTING,
                Layer::Project,
                GENERAL,
                Bool,
                b(false),
                "By column",
                "Several references run down in columns; off, along rows",
            ),
            def(
                x::PER_LINE_SETTING,
                Layer::Project,
                GENERAL,
                Int { min: 1, max: 99 },
                Value::Int(1),
                "Number per row / column",
                "References per row (or column); above 1 they form a matrix",
            ),
            def(
                x::BEFORE_PAGE_SETTING,
                Layer::Project,
                GENERAL,
                Text,
                t("/"),
                "Separator ahead of the page",
                "Written before each reference's page",
            ),
            def(
                x::PAGE_COLUMN_SETTING,
                Layer::Project,
                GENERAL,
                Text,
                t("."),
                "Separator between page and column",
                "Between the page and its column",
            ),
            def(
                x::COLUMN_ROW_SETTING,
                Layer::Project,
                GENERAL,
                Text,
                t("."),
                "Separator between column and row",
                "Between the column and the row",
            ),
            def(
                x::ROWS_SETTING,
                Layer::Project,
                GENERAL,
                Bool,
                b(false),
                "Show row",
                "References name the plot frame row too, where the frame numbers its rows",
            ),
            def(
                x::SWAP_SETTING,
                Layer::Project,
                GENERAL,
                Bool,
                b(false),
                "Swap row and column",
                "Page, row, column instead of page, column, row (20.1.A becomes 20.A.1)",
            ),
            def(
                x::FULL_STRUCTURE_SETTING,
                Layer::Project,
                GENERAL,
                Bool,
                b(false),
                "Display full structure identifier",
                "References name the page with the structure identifiers that differ from the referencing page's",
            ),
            def(
                x::WITHOUT_PAGE_SETTING,
                Layer::Project,
                GENERAL,
                Bool,
                b(false),
                "Without page number",
                "References name column and row only",
            ),
            def(
                x::SUPPRESS_IDENTICAL_PAGE_SETTING,
                Layer::Project,
                GENERAL,
                Bool,
                b(false),
                "Suppress identical page",
                "A reference to the referencing component's own page names column and row only",
            ),
            def(
                x::KEEP_PAGE_SEPARATOR_SETTING,
                Layer::Project,
                GENERAL,
                Bool,
                b(true),
                "Always display separator before page",
                "The separator ahead of the page stays when the page is left out",
            ),
            def(
                x::PARENTHESES_SETTING,
                Layer::Project,
                GENERAL,
                Bool,
                b(false),
                "Put cross-reference in parentheses",
                "Each reference in parentheses",
            ),
            def(
                x::ABBREVIATE_DTS_SETTING,
                Layer::Project,
                GENERAL,
                Bool,
                b(false),
                "Apply abbreviation rules to DTs",
                "DTs in references leave out the structure identifiers equal to the referencing page's; only without the full structure identifier",
            ),
            def(
                x::SUPPRESS_DOCUMENT_TYPE_SEPARATOR_SETTING,
                Layer::Project,
                GENERAL,
                Bool,
                b(false),
                "Suppress document type separator",
                "The document type is written without its sign in full page names",
            ),
            def(
                x::PREFIX_SETTINGS[0].1,
                Layer::Project,
                GENERAL,
                Text,
                t(""),
                "Prefix: multi-line",
                "Before each reference to a main function on a multi-line page",
            ),
            def(
                x::PREFIX_SETTINGS[1].1,
                Layer::Project,
                GENERAL,
                Text,
                t(""),
                "Prefix: single-line",
                "Before each reference to a main function on a single-line page",
            ),
            def(
                x::PREFIX_SETTINGS[2].1,
                Layer::Project,
                GENERAL,
                Text,
                t(""),
                "Prefix: overview",
                "Before each reference to a main function on an overview page",
            ),
            def(
                x::DEVICE_TAG_LIST_MARKER_SETTING,
                Layer::Project,
                GENERAL,
                Text,
                t(""),
                "Marker: device tag list",
                "Before each reference to a device tag list entry (EDT-011)",
            ),
            def(
                crate::fluid_tag::MEDIA_CODE_SETTING,
                Layer::Project,
                "Devices/Fluid power",
                Bool,
                b(false),
                "Use trade identifier as identifier (media code)",
                "Fluid devices are tagged after ISO 1219-2: media code, circuit number and item number, such as P0.1 (FLU-017)",
            ),
            def(
                crate::fluid_tag::NUMBER_CIRCUIT_SETTING,
                Layer::Project,
                "Devices/Fluid power",
                Bool,
                b(false),
                "Number circuit number if existing",
                "Pasted and inserted fluid devices keep their item number and take the next free circuit numbers; off, they keep their circuit and take the next free item numbers (FLU-019)",
            ),
            def(
                crate::fluid_tag::SHOW_MEDIA_CODE_SETTING,
                Layer::Project,
                "Devices/Fluid power",
                Bool,
                b(true),
                "Show identifier (media code) in the graphic",
                "Off, fluid devices show 0.1 for P0.1 in the drawing; dialogs and full DTs keep the media code (FLU-017)",
            ),
            def(
                x::PANEL_LAYOUT_MARKER_SETTING,
                Layer::Project,
                GENERAL,
                Text,
                t(""),
                "Marker: panel layout",
                "Before each reference between a main function and its part placements on mounting panels (EDT-010)",
            ),
            def(
                x::ADDITIONAL_SETTING,
                Layer::Project,
                DISPLAY,
                SettingType::Table(TableOf::AdditionalReferences),
                t(""),
                "Additional representation types",
                "Which representation type refers to which exact counterpart in an additional type, or back; without a row there is no reference (EDT-006)",
            ),
            def(
                x::ADDITIONAL_PREFIX_SETTINGS[0].1,
                Layer::Project,
                GENERAL,
                Text,
                t(""),
                "Prefix: additional representation multi-line",
                "Before each cross-reference to a function placed again in this representation type (EDT-006)",
            ),
            def(
                x::ADDITIONAL_PREFIX_SETTINGS[1].1,
                Layer::Project,
                GENERAL,
                Text,
                t(""),
                "Prefix: additional representation fluid power",
                "Before each cross-reference to a function placed again in this representation type (EDT-006)",
            ),
            def(
                x::ADDITIONAL_PREFIX_SETTINGS[2].1,
                Layer::Project,
                GENERAL,
                Text,
                t(""),
                "Prefix: additional representation P&I diagram",
                "Before each cross-reference to a function placed again in this representation type (EDT-006)",
            ),
            def(
                x::OUTSIDE_PAIRS[0].to_mounting_panel,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Multi-line to mounting panel",
                "Main functions of this representation type refer to their part placements on mounting panels (EDT-010)",
            ),
            def(
                x::PRE_PLANNING_SETTING,
                Layer::Project,
                DISPLAY,
                Bool,
                b(true),
                "Pre-planning pages",
                "Segments placed on pre-planning pages refer to their other placements and linked functions, and those refer back",
            ),
            def(
                x::PANDI_SETTING,
                Layer::Project,
                DISPLAY,
                Bool,
                b(true),
                "P&I diagrams",
                "Segments placed on P&I diagram pages refer to their other placements and linked functions, and those refer back",
            ),
            def(
                x::PRE_PLANNING_REPORTS_SETTING,
                Layer::Project,
                DISPLAY,
                Bool,
                b(true),
                "Pre-planning reports",
                "The first placement of a segment refers to the report pages it is listed on; the others too, when auxiliary functions refer to the device tag list",
            ),
            def(
                x::OUTSIDE_PAIRS[1].to_mounting_panel,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Single-line to mounting panel",
                "Main functions of this representation type refer to their part placements on mounting panels (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[2].to_mounting_panel,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Overview to mounting panel",
                "Main functions of this representation type refer to their part placements on mounting panels (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[3].to_mounting_panel,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Fluid power to mounting panel",
                "Main functions of this representation type refer to their part placements on mounting panels (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[4].to_mounting_panel,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "P&I diagram to mounting panel",
                "Main functions of this representation type refer to their part placements on mounting panels (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[0].from_mounting_panel,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Mounting panel to multi-line",
                "Part placements on mounting panels refer to their main function of this representation type (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[1].from_mounting_panel,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Mounting panel to single-line",
                "Part placements on mounting panels refer to their main function of this representation type (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[2].from_mounting_panel,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Mounting panel to overview",
                "Part placements on mounting panels refer to their main function of this representation type (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[3].from_mounting_panel,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Mounting panel to fluid power",
                "Part placements on mounting panels refer to their main function of this representation type (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[4].from_mounting_panel,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Mounting panel to P&I diagram",
                "Part placements on mounting panels refer to their main function of this representation type (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[0].to_device_tag_list,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Multi-line to device tag list",
                "Main functions of this representation type whose cross-reference display is \"always\" refer to their device tag list entries (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[1].to_device_tag_list,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Single-line to device tag list",
                "Main functions of this representation type whose cross-reference display is \"always\" refer to their device tag list entries (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[2].to_device_tag_list,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Overview to device tag list",
                "Main functions of this representation type whose cross-reference display is \"always\" refer to their device tag list entries (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[3].to_device_tag_list,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Fluid power to device tag list",
                "Main functions of this representation type whose cross-reference display is \"always\" refer to their device tag list entries (EDT-010)",
            ),
            def(
                x::OUTSIDE_PAIRS[4].to_device_tag_list,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "P&I diagram to device tag list",
                "Main functions of this representation type whose cross-reference display is \"always\" refer to their device tag list entries (EDT-010)",
            ),
            def(
                x::DEVICE_TAG_LIST_AUXILIARY_SETTING,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Auxiliary functions to device tag list",
                "The auxiliary functions of a device refer to its device tag list entries too (EDT-010)",
            ),
            def(
                x::MULTI_TO_SINGLE_SETTING,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Multi-line to single-line",
                "Multi-line functions refer to the single-line functions of their device",
            ),
            def(
                x::SINGLE_TO_MULTI_SETTING,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Single-line to multi-line",
                "Single-line functions refer to the multi-line functions of their device",
            ),
            def(
                x::OVERVIEW_TO_SCHEMATIC_SETTING,
                Layer::Project,
                DISPLAY,
                Bool,
                b(true),
                "From overview to schematic",
                "Overview functions refer to the schematic functions of their device",
            ),
            def(
                x::SCHEMATIC_TO_OVERVIEW_SETTING,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "From schematic to overview",
                "Schematic functions refer to the overview functions of their device",
            ),
            def(
                x::AT_SUPPLY_POINTS_SETTING,
                Layer::Project,
                DISPLAY,
                Bool,
                b(true),
                "At supply connection points",
                "PLC supply connection points refer between overview and schematic",
            ),
            def(
                x::FIRST_ONLY_SETTING,
                Layer::Project,
                DISPLAY,
                Bool,
                b(false),
                "Only show first cross-reference of each representation type",
                "A list keeps the first reference of each representation type",
            ),
        ] {
            self.declare(d);
        }
    }

    /// The project's settings of interruption point cross-references (EDT-016).
    fn declare_interruption_points(&mut self) {
        use crate::interruption as ip;
        use SettingType::*;
        const PAGE: &str = "Cross-references/Interruption points";
        for d in vec![
            def(
                ip::DISPLAY_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(true),
                "Display cross-reference",
                "Interruption points show where their partners lie; the options below depend on it",
            ),
            def(
                ip::PAGE_NAMES_ONLY_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(false),
                "Page names only",
                "Cross-references name the page without its column (7.8 becomes 7)",
            ),
            def(
                ip::FULL_STRUCTURE_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(false),
                "Full structure identifier",
                "Cross-references name the page with its structure identifiers",
            ),
            def(
                ip::BY_COLUMN_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(false),
                "Star list by column",
                "A star source lists its references down in columns; off, along rows",
            ),
            def(
                ip::PER_LINE_SETTING,
                Layer::Project,
                PAGE,
                Int { min: 1, max: 99 },
                Value::Int(4),
                "Number per row / column",
                "References per row (or column) of a star source's list",
            ),
            def(
                ip::TARGET_AT_PAIR_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(false),
                "Display target at pair",
                "A pair's reference shows the functions its partner's connections reach",
            ),
            def(
                ip::TARGET_AT_STAR_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(false),
                "Display target at star",
                "A star's references show the functions each point's connections reach",
            ),
            def(
                ip::TARGET_BELOW_SETTING,
                Layer::Project,
                PAGE,
                Bool,
                Value::Bool(false),
                "Display target below the cross-reference",
                "The targets go below their reference; off, beside it",
            ),
            def(
                ip::SEPARATOR_SETTING,
                Layer::Project,
                PAGE,
                Text,
                Value::Text("/".into()),
                "Separator",
                "Between an interruption point and its cross-references",
            ),
        ] {
            self.declare(d);
        }
    }

    /// The project's connection settings (T4.4: CON-024, CON-030…032, CON-042).
    fn declare_connections(&mut self) {
        use crate::connection_data as cd;
        use SettingType::*;
        let t = |s: &str| Value::Text(s.into());
        const CROSS_UNITS: &[&str] = &[
            "As in project",
            "mm²",
            "AWG",
            "mm",
            "kcmil",
            "MCM",
            "inch",
            "µm",
            "µm²",
            "Undefined",
        ];
        const LENGTH_UNITS: &[&str] = &[
            "As in project",
            "mm",
            "cm",
            "dm",
            "m",
            "km",
            "ft",
            "yd",
            "inch",
            "mil",
        ];
        const PAGE: &str = "Connections/Properties";
        let defaults = [
            def(
                "project.connections.defaults.electrical.cross_section",
                Layer::Project,
                PAGE,
                Text,
                t(""),
                "Cross-section / diameter",
                "Electrical engineering: the cross-section new connections get (CON-042)",
            ),
            def(
                "project.connections.defaults.electrical.cross_section_unit",
                Layer::Project,
                PAGE,
                Choice(CROSS_UNITS),
                t("As in project"),
                "Cross-section / diameter: unit",
                "Its unit; \"as in project\" takes the project's",
            ),
            def(
                "project.connections.defaults.electrical.alternative",
                Layer::Project,
                PAGE,
                Text,
                t(""),
                "Alternative cross-section / diameter",
                "Kept apart from parts, for parallel units such as AWG beside mm²",
            ),
            def(
                "project.connections.defaults.electrical.alternative_unit",
                Layer::Project,
                PAGE,
                Choice(CROSS_UNITS),
                t("AWG"),
                "Alternative cross-section / diameter: unit",
                "The alternative's unit",
            ),
            def(
                "project.connections.defaults.electrical.length",
                Layer::Project,
                PAGE,
                Dec,
                Value::Dec(0.0),
                "Length",
                "The length new connections get; 0 for none",
            ),
            def(
                "project.connections.defaults.electrical.length_unit",
                Layer::Project,
                PAGE,
                Choice(LENGTH_UNITS),
                t("As in project"),
                "Length: unit",
                "Its unit; \"as in project\" takes the project's",
            ),
            def(
                "project.connections.defaults.electrical.type_designation",
                Layer::Project,
                PAGE,
                Text,
                t(""),
                "Type designation",
                "The connection type designation; a selected part overrides it",
            ),
            def(
                "project.connections.defaults.electrical.wire_termination_processing_source",
                Layer::Project,
                PAGE,
                Text,
                t(""),
                "Wire termination processing (source)",
                "How the source end is processed",
            ),
            def(
                "project.connections.defaults.electrical.wire_termination_processing_target",
                Layer::Project,
                PAGE,
                Text,
                t(""),
                "Wire termination processing (target)",
                "How the target end is processed",
            ),
            def(
                "project.connections.defaults.electrical.sleeve_cross_section_source",
                Layer::Project,
                PAGE,
                Dec,
                Value::Dec(0.0),
                "Sleeve cross-section (source)",
                "The wire end sleeve at the source; 0 for none",
            ),
            def(
                "project.connections.defaults.electrical.sleeve_cross_section_target",
                Layer::Project,
                PAGE,
                Dec,
                Value::Dec(0.0),
                "Sleeve cross-section (target)",
                "The wire end sleeve at the target; 0 for none",
            ),
            def(
                "project.connections.defaults.electrical.stripping_length_source",
                Layer::Project,
                PAGE,
                Dec,
                Value::Dec(0.0),
                "Stripping length (source)",
                "Stripping length at the source in mm; 0 for none",
            ),
            def(
                "project.connections.defaults.electrical.stripping_length_target",
                Layer::Project,
                PAGE,
                Dec,
                Value::Dec(0.0),
                "Stripping length (target)",
                "Stripping length at the target in mm; 0 for none",
            ),
            def(
                "project.connections.defaults.electrical.part_number",
                Layer::Project,
                PAGE,
                Text,
                t(""),
                "Part number",
                "The part of new individual connections: a wire without length or price (CON-042)",
            ),
        ];
        debug_assert!(
            defaults
                .iter()
                .zip(cd::DEFAULT_SETTINGS)
                .all(|(d, (suffix, ..))| {
                    d.path.strip_prefix(cd::DEFAULTS_PREFIX) == Some(suffix)
                })
        );
        for d in defaults {
            self.declare(d);
        }
        // FLU-029, CON-042: a fluid trade's and process engineering's own defaults.
        macro_rules! of_trade {
            ($key:literal, $page:literal) => {
                [
                    def(
                        concat!("project.connections.defaults.", $key, ".cross_section"),
                        Layer::Project,
                        $page,
                        Text,
                        t(""),
                        "Cross-section / diameter",
                        "The diameter the trade's connections get without a definition point giving one (FLU-029)",
                    ),
                    def(
                        concat!("project.connections.defaults.", $key, ".cross_section_unit"),
                        Layer::Project,
                        $page,
                        Choice(CROSS_UNITS),
                        t("mm"),
                        "Cross-section / diameter: unit",
                        "Its unit; \"as in project\" takes the project's",
                    ),
                    def(
                        concat!("project.connections.defaults.", $key, ".alternative"),
                        Layer::Project,
                        $page,
                        Text,
                        t(""),
                        "Alternative cross-section / diameter",
                        "Kept apart from parts, for parallel units such as inch beside mm",
                    ),
                    def(
                        concat!("project.connections.defaults.", $key, ".alternative_unit"),
                        Layer::Project,
                        $page,
                        Choice(CROSS_UNITS),
                        t("inch"),
                        "Alternative cross-section / diameter: unit",
                        "The alternative's unit",
                    ),
                    def(
                        concat!("project.connections.defaults.", $key, ".length"),
                        Layer::Project,
                        $page,
                        Dec,
                        Value::Dec(0.0),
                        "Length",
                        "The length the trade's connections get; 0 for none",
                    ),
                    def(
                        concat!("project.connections.defaults.", $key, ".length_unit"),
                        Layer::Project,
                        $page,
                        Choice(LENGTH_UNITS),
                        t("As in project"),
                        "Length: unit",
                        "Its unit; \"as in project\" takes the project's",
                    ),
                    def(
                        concat!("project.connections.defaults.", $key, ".type_designation"),
                        Layer::Project,
                        $page,
                        Text,
                        t(""),
                        "Type designation",
                        "The connection type designation; a selected part overrides it",
                    ),
                ]
            };
        }
        for (path, page, default) in [
            (
                "project.connections.defaults.hydraulics.definition",
                "Connections/Properties/Hydraulics",
                "pipe",
            ),
            (
                "project.connections.defaults.pneumatics.definition",
                "Connections/Properties/Pneumatics",
                "tube",
            ),
            (
                "project.connections.defaults.cooling.definition",
                "Connections/Properties/Cooling",
                "tube",
            ),
            (
                "project.connections.defaults.lubrication.definition",
                "Connections/Properties/Lubrication",
                "tube",
            ),
            (
                "project.connections.defaults.cooling_lubricant.definition",
                "Connections/Properties/Cooling lubricant",
                "tube",
            ),
            (
                "project.connections.defaults.gas_engineering.definition",
                "Connections/Properties/Gas engineering",
                "tube",
            ),
        ] {
            self.declare(def(
                path,
                Layer::Project,
                page,
                Choice(&crate::fluid_line::DEFINITIONS),
                t(default),
                "Function definition",
                "What the trade's connections are without a definition point giving one: tube, pipe or hose (FLU-029)",
            ));
        }
        for d in [
            of_trade!("hydraulics", "Connections/Properties/Hydraulics"),
            of_trade!("pneumatics", "Connections/Properties/Pneumatics"),
            of_trade!("cooling", "Connections/Properties/Cooling"),
            of_trade!("lubrication", "Connections/Properties/Lubrication"),
            of_trade!(
                "cooling_lubricant",
                "Connections/Properties/Cooling lubricant"
            ),
            of_trade!("gas_engineering", "Connections/Properties/Gas engineering"),
            of_trade!(
                "process_engineering",
                "Connections/Properties/Process engineering"
            ),
        ]
        .into_iter()
        .flatten()
        {
            self.declare(d);
        }
        for d in [
            def(
                cd::LENGTH_UNIT_SETTING,
                Layer::Project,
                "Connections/Units",
                Choice(&LENGTH_UNITS[1..]),
                t("m"),
                "Length unit of the project",
                "Lengths \"as in project\" are in this unit; reports show lengths in it (CON-031)",
            ),
            def(
                cd::CROSS_SECTION_UNIT_SETTING,
                Layer::Project,
                "Connections/Units",
                Choice(&CROSS_UNITS[1..9]),
                t("mm²"),
                "Cross-section unit of the project",
                "Cross-sections \"as in project\" are in this unit (CON-031)",
            ),
            def(
                cd::MULTI_LINE_VARIANT_SETTING,
                Layer::Project,
                "Connections/Default symbols",
                Choice(&[cd::MATCHING_THE_LINE, "A", "B"]),
                t(cd::MATCHING_THE_LINE),
                "Connection definition point, multi-line",
                "The variant of the definition points placed by hand on multi-line pages: A beside vertical lines, B above horizontal ones; automatic placement always matches the line (CON-044)",
            ),
            def(
                cd::SINGLE_LINE_VARIANT_SETTING,
                Layer::Project,
                "Connections/Default symbols",
                Choice(&[cd::MATCHING_THE_LINE, "A", "B"]),
                t(cd::MATCHING_THE_LINE),
                "Connection definition point, single-line",
                "The variant of the definition points placed by hand on single-line pages (CON-044)",
            ),
            def(
                cd::LINE_BY_POTENTIAL_SETTING,
                Layer::Project,
                "Cables/General",
                Bool,
                Value::Bool(false),
                "Potential-oriented line representation",
                "Autoconnecting lines take their potential's line format, not their cable's (CAB-019)",
            ),
            def(
                cd::POTENTIAL_VARIANT_SETTING,
                Layer::Project,
                "Connections/Default symbols",
                Choice(&[cd::MATCHING_THE_LINE, "A", "B"]),
                t(cd::MATCHING_THE_LINE),
                "Potential definition point",
                "The variant of the potential definition points placed by hand, on any page (CON-044)",
            ),
            def(
                cd::NET_VARIANT_SETTING,
                Layer::Project,
                "Connections/Default symbols",
                Choice(&[cd::MATCHING_THE_LINE, "A", "B"]),
                t(cd::MATCHING_THE_LINE),
                "Net definition point",
                "The variant of the net definition points placed by hand, on any page (CON-044)",
            ),
            def(
                cd::COLOR_TABLE_SETTING,
                Layer::Project,
                "",
                Text,
                t(cd::DEFAULT_COLOR_TABLE),
                "Connection colours",
                "Colour codes with their names in each language and display colour (CON-030)",
            ),
            def(
                cd::CROSS_SECTION_TABLE_SETTING,
                Layer::Project,
                "",
                Text,
                t(cd::DEFAULT_CROSS_SECTION_TABLE),
                "Cross-sections / diameters",
                "The cross-sections offered for selection, with their units (CON-032)",
            ),
        ] {
            self.declare(d);
        }
    }
}

/// The name of the node under each layer that holds the definitions of the settings code
/// declared (ADR-0100): `user.declared.demo.test` defines `user.demo.test`.
pub const DECLARED_NODE: &str = "declared";

/// The kind of a setting declared by code (API-027).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeclaredKind {
    Bool,
    Int,
    Double,
    String,
}

impl DeclaredKind {
    pub fn from_key(key: &str) -> Option<Self> {
        match key.to_ascii_lowercase().as_str() {
            "bool" => Some(Self::Bool),
            "int" | "integer" => Some(Self::Int),
            "double" | "dec" => Some(Self::Double),
            "string" | "text" => Some(Self::String),
            _ => None,
        }
    }
}

/// The definition of a setting declared by code (API-027), stored as JSON under the
/// layer's [`DECLARED_NODE`] so that it exists again after a restart.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Declaration {
    pub kind: DeclaredKind,
    /// The default as text, parsed as the kind parses values; empty for the kind's own.
    #[serde(default)]
    pub default: String,
    /// The values allowed for a string setting; empty for any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed: Vec<String>,
    /// The range of an int setting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<(i64, i64)>,
    #[serde(default)]
    pub indexed: bool,
}

/// Whether [`Settings::add`] leaves an existing run-time setting as it is (the creation
/// flag "insert" of API-027) or replaces its definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddMode {
    Insert,
    Overwrite,
}

impl Declaration {
    pub fn new(kind: DeclaredKind) -> Self {
        Self {
            kind,
            default: String::new(),
            allowed: Vec::new(),
            range: None,
            indexed: false,
        }
    }

    /// The declaration that copies `d` (merging nodes): types that only carry text become
    /// strings, so a copy keeps its values but not their meaning.
    fn of(d: &SettingDef) -> Self {
        let (kind, allowed, range) = match &d.kind {
            SettingType::Bool => (DeclaredKind::Bool, Vec::new(), None),
            SettingType::Int { min, max } => (DeclaredKind::Int, Vec::new(), Some((*min, *max))),
            SettingType::ProjectGroup => (
                DeclaredKind::Int,
                Vec::new(),
                Some((0, crate::project_groups::GROUPS as i64)),
            ),
            SettingType::Dec | SettingType::Length => (DeclaredKind::Double, Vec::new(), None),
            SettingType::Choice(c) => (
                DeclaredKind::String,
                c.iter().map(|c| c.to_string()).collect(),
                None,
            ),
            _ => (DeclaredKind::String, Vec::new(), None),
        };
        Self {
            kind,
            default: value_text(&d.default),
            allowed,
            range,
            indexed: d.indexed,
        }
    }

    /// The setting type; an existing choice list with the same values is reused, so a
    /// redeclaration leaks nothing.
    fn kind(&self, existing: Option<&SettingType>) -> SettingType {
        match self.kind {
            DeclaredKind::Bool => SettingType::Bool,
            DeclaredKind::Int => {
                let (min, max) = self.range.unwrap_or((i64::MIN, i64::MAX));
                SettingType::Int { min, max }
            }
            DeclaredKind::Double => SettingType::Dec,
            DeclaredKind::String if self.allowed.is_empty() => SettingType::Text,
            DeclaredKind::String => match existing {
                Some(SettingType::Choice(c)) if c.iter().eq(self.allowed.iter()) => {
                    SettingType::Choice(c)
                }
                _ => SettingType::Choice(Box::leak(
                    self.allowed
                        .iter()
                        .map(|a| &*Box::leak(a.clone().into_boxed_str()))
                        .collect::<Vec<&'static str>>()
                        .into_boxed_slice(),
                )),
            },
        }
    }

    fn default_value(&self, path: &str, kind: &SettingType) -> Result<Value, SettingError> {
        let probe = SettingDef {
            kind: kind.clone(),
            ..def(
                "",
                Layer::User,
                "",
                SettingType::Text,
                Value::Bool(false),
                "",
                "",
            )
        };
        let text = if self.default.is_empty() {
            match kind {
                SettingType::Bool => "false".to_string(),
                SettingType::Int { min, max } => 0.clamp(*min, *max).to_string(),
                SettingType::Dec => "0".into(),
                SettingType::Choice(c) => c.first().copied().unwrap_or_default().into(),
                _ => String::new(),
            }
        } else {
            self.default.clone()
        };
        probe.parse_text(&text).map_err(|e| match e {
            SettingError::WrongType { expected, .. } => SettingError::WrongType {
                path: path.into(),
                expected,
            },
            SettingError::OutOfRange {
                value, min, max, ..
            } => SettingError::OutOfRange {
                path: path.into(),
                value,
                min,
                max,
            },
            SettingError::NotAChoice { value, choices, .. } => SettingError::NotAChoice {
                path: path.into(),
                value,
                choices,
            },
            other => other,
        })
    }
}

/// A setting value as the settings dialog and the exchange file write it.
pub fn value_text(v: &Value) -> String {
    match v {
        Value::Text(s) => s.clone(),
        Value::Int(i) => i.to_string(),
        Value::Dec(d) => d.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.as_text().unwrap_or_default().to_string(),
    }
}

/// The store key of the definition of run-time setting `path`.
fn declaration_key(path: &str) -> Option<String> {
    let (layer, rest) = path.split_once('.')?;
    Some(format!("{layer}.{DECLARED_NODE}.{rest}"))
}

/// The setting a definition key of `layer`'s store declares, if it is one.
fn declared_path(layer: Layer, key: &str) -> Option<String> {
    let rest = key
        .strip_prefix(layer.key())?
        .strip_prefix('.')?
        .strip_prefix(DECLARED_NODE)?
        .strip_prefix('.')?;
    Some(format!("{}.{rest}", layer.key()))
}

/// The settings and sub-nodes directly under a node (API-027), by full path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Node {
    pub settings: Vec<String>,
    pub nodes: Vec<String>,
}

/// Values of one layer's store (missing paths resolve to their default). Index n > 0 of an
/// indexed setting is stored under `path[n]` (ADR-0100).
pub type LayerValues = BTreeMap<String, Value>;

/// The store key of value `index` of setting `path` (ADR-0100).
pub fn index_key(path: &str, index: usize) -> String {
    if index == 0 {
        path.to_string()
    } else {
        format!("{path}[{index}]")
    }
}

/// A store key's setting path and index: `a.b[2]` is (`a.b`, 2).
pub fn split_index(key: &str) -> (&str, usize) {
    if let Some(open) = key
        .strip_suffix(']')
        .and_then(|k| k.rfind('[').map(|i| (k, i)))
        && let Ok(n) = open.0[open.1 + 1..].parse::<usize>()
    {
        return (&key[..open.1], n);
    }
    (key, 0)
}

/// Resolves settings across the four layer stores.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub registry: SettingsRegistry,
    stores: BTreeMap<Layer, LayerValues>,
    /// The values the startup file sets (ADR-0182): above every stored layer, never written.
    overrides: BTreeMap<String, Value>,
    dirty: BTreeMap<Layer, bool>,
    /// Counts the changes of any value, so that what is derived from settings (the page
    /// content the editor caches) knows when to derive again.
    revision: u64,
}

impl Settings {
    pub fn new(registry: SettingsRegistry) -> Self {
        Self {
            registry,
            stores: BTreeMap::new(),
            overrides: BTreeMap::new(),
            dirty: BTreeMap::new(),
            revision: 0,
        }
    }

    /// Replaces a layer's stored values (after loading it). Unknown or invalid entries are
    /// dropped and returned, so a damaged file never breaks startup.
    pub fn load_layer(&mut self, layer: Layer, values: LayerValues) -> Vec<String> {
        let mut rejected = Vec::new();
        let mut clean = LayerValues::new();
        // The settings code declared go first, so that their values are known (ADR-0100);
        // those of the store loaded before are forgotten.
        self.registry.forget_declared(layer);
        let (declarations, values): (Vec<_>, Vec<_>) = values
            .into_iter()
            .partition(|(k, _)| declared_path(layer, k).is_some());
        for (k, v) in declarations {
            let path = declared_path(layer, &k).expect("partitioned above");
            let ok = v
                .as_text()
                .and_then(|t| serde_json::from_str::<Declaration>(t).ok())
                .is_some_and(|d| self.registry.declare_runtime(&path, &d).is_ok());
            if ok {
                clean.insert(k, v);
            } else {
                rejected.push(k);
            }
        }
        for (k, v) in values {
            let (path, index) = split_index(&k);
            match self.registry.get(path) {
                Some(d)
                    if d.layer == layer && (index == 0 || d.indexed) && d.validate(&v).is_ok() =>
                {
                    clean.insert(k, v);
                }
                _ => rejected.push(k),
            }
        }
        self.stores.insert(layer, clean);
        self.dirty.insert(layer, false);
        self.revision += 1;
        rejected
    }

    pub fn layer_values(&self, layer: Layer) -> LayerValues {
        self.stores.get(&layer).cloned().unwrap_or_default()
    }

    /// Sets `path` from the startup file (ADR-0182): its value from now on, whatever the
    /// layers store, and a write to it is refused.
    pub fn set_override(&mut self, path: &str, value: Value) -> Result<(), SettingError> {
        let d = self
            .registry
            .get(path)
            .ok_or_else(|| SettingError::Unknown(path.into()))?;
        d.validate(&value)?;
        self.overrides.insert(path.to_string(), value);
        self.revision += 1;
        Ok(())
    }

    /// Makes `value` the default of `path` for this installation (ADR-0226): what a setting
    /// nobody changed holds and what resetting it returns to. An indexed setting's further
    /// values have no defaults.
    pub fn set_default(&mut self, path: &str, value: Value) -> Result<(), SettingError> {
        let d = self
            .registry
            .get_mut(path)
            .ok_or_else(|| SettingError::Unknown(path.into()))?;
        d.validate(&value)?;
        d.default = value;
        self.revision += 1;
        Ok(())
    }

    /// Whether the startup file sets `path` (ADR-0182): its page shows it read-only.
    pub fn overridden(&self, path: &str) -> bool {
        self.overrides.contains_key(path)
    }

    pub fn get(&self, path: &str) -> Result<&Value, SettingError> {
        if let Some(v) = self.overrides.get(path) {
            return Ok(v);
        }
        let d = self
            .registry
            .get(path)
            .ok_or_else(|| SettingError::Unknown(path.into()))?;
        Ok(self
            .stores
            .get(&d.layer)
            .and_then(|s| s.get(path))
            .unwrap_or(&d.default))
    }

    pub fn text(&self, path: &str) -> String {
        self.get(path)
            .ok()
            .and_then(Value::as_text)
            .unwrap_or_default()
            .to_string()
    }

    pub fn int(&self, path: &str) -> i64 {
        self.get(path).ok().and_then(Value::as_int).unwrap_or(0)
    }

    pub fn dec(&self, path: &str) -> f64 {
        self.get(path).ok().and_then(Value::as_dec).unwrap_or(0.0)
    }

    pub fn bool(&self, path: &str) -> bool {
        self.get(path)
            .ok()
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    pub fn set(&mut self, path: &str, value: Value) -> Result<(), SettingError> {
        if self.overridden(path) {
            return Err(SettingError::Overridden(path.into()));
        }
        let d = self
            .registry
            .get(path)
            .ok_or_else(|| SettingError::Unknown(path.into()))?;
        d.validate(&value)?;
        let layer = d.layer;
        let store = self.stores.entry(layer).or_default();
        if value == d.default {
            store.remove(path);
        } else {
            store.insert(path.into(), value);
        }
        self.dirty.insert(layer, true);
        self.revision += 1;
        Ok(())
    }

    /// Whether value `index` of setting `path` is stored (not its default).
    pub fn stored(&self, path: &str, index: usize) -> bool {
        self.registry.get(path).is_some_and(|d| {
            self.stores
                .get(&d.layer)
                .is_some_and(|s| s.contains_key(&index_key(path, index)))
        })
    }

    /// How many values setting `path` has (API-025): one for a plain setting; an indexed one
    /// has its first value (stored or default) and those stored after it.
    pub fn count(&self, path: &str) -> Result<usize, SettingError> {
        let d = self
            .registry
            .get(path)
            .ok_or_else(|| SettingError::Unknown(path.into()))?;
        if !d.indexed {
            return Ok(1);
        }
        let store = self.stores.get(&d.layer);
        Ok((1..)
            .take_while(|i| store.is_some_and(|s| s.contains_key(&index_key(path, *i))))
            .count()
            + 1)
    }

    /// Value `index` of setting `path` (API-025); past the count an error.
    pub fn get_at(&self, path: &str, index: usize) -> Result<&Value, SettingError> {
        let count = self.count(path)?;
        if index >= count {
            return Err(SettingError::Index {
                path: path.into(),
                index,
                count,
            });
        }
        if index == 0 {
            return self.get(path);
        }
        let d = self.registry.get(path).expect("counted above");
        Ok(self
            .stores
            .get(&d.layer)
            .and_then(|s| s.get(&index_key(path, index)))
            .expect("within the count"))
    }

    /// Sets value `index` of setting `path` (API-025): one within the count is replaced, one
    /// at the count appended; further out is an error.
    pub fn set_at(&mut self, path: &str, index: usize, value: Value) -> Result<(), SettingError> {
        if index == 0 {
            return self.set(path, value);
        }
        let count = self.count(path)?;
        let d = self.registry.get(path).expect("counted above");
        if !d.indexed || index > count {
            return Err(SettingError::Index {
                path: path.into(),
                index,
                count,
            });
        }
        d.validate(&value)?;
        let layer = d.layer;
        self.stores
            .entry(layer)
            .or_default()
            .insert(index_key(path, index), value);
        self.dirty.insert(layer, true);
        self.revision += 1;
        Ok(())
    }

    /// Removes value `index` of setting `path` (API-025): the later values move down one.
    /// Removing the only value returns the setting to its default.
    pub fn remove_at(&mut self, path: &str, index: usize) -> Result<(), SettingError> {
        let count = self.count(path)?;
        if index >= count {
            return Err(SettingError::Index {
                path: path.into(),
                index,
                count,
            });
        }
        let layer = self.registry.get(path).expect("counted above").layer;
        let values: Vec<Value> = (0..count)
            .map(|i| self.get_at(path, i).cloned())
            .collect::<Result<_, _>>()?;
        let store = self.stores.entry(layer).or_default();
        for i in 1..count {
            store.remove(&index_key(path, i));
        }
        store.remove(path);
        for (i, v) in values
            .into_iter()
            .enumerate()
            .filter(|(i, _)| *i != index)
            .map(|(_, v)| v)
            .enumerate()
        {
            store.insert(index_key(path, i), v);
        }
        self.dirty.insert(layer, true);
        self.revision += 1;
        Ok(())
    }

    /// The default of setting `path` (API-027).
    pub fn default_of(&self, path: &str) -> Result<&Value, SettingError> {
        self.registry
            .get(path)
            .map(|d| &d.default)
            .ok_or_else(|| SettingError::Unknown(path.into()))
    }

    /// Value `index` of text setting `path` with its path variables expanded (API-027).
    pub fn expanded(
        &self,
        path: &str,
        index: usize,
        vars: &PathVars,
    ) -> Result<String, SettingError> {
        let text = value_text(self.get_at(path, index)?);
        vars.expand(&text).map_err(|e| SettingError::Variable {
            path: path.into(),
            name: e.0,
        })
    }

    /// Declares a setting from code (API-027, ADR-0100): `path` is `<layer>.<module>…<name>`.
    /// The definition is stored in the layer, so the setting exists after a restart. With
    /// [`AddMode::Insert`] an existing run-time setting stays as it is; with
    /// [`AddMode::Overwrite`] its definition is replaced and values it no longer accepts are
    /// dropped. Built-in settings cannot be declared. Returns whether anything changed.
    pub fn add(
        &mut self,
        path: &str,
        declaration: &Declaration,
        mode: AddMode,
    ) -> Result<bool, SettingError> {
        let segments: Vec<&str> = path.split('.').collect();
        let layer = Layer::ALL
            .into_iter()
            .find(|l| segments.first() == Some(&l.key()));
        let valid = segments.len() >= 2
            && segments[1] != DECLARED_NODE
            && segments.iter().all(|s| {
                !s.is_empty() && !s.chars().any(|c| c.is_whitespace() || "[]".contains(c))
            });
        let (Some(layer), true) = (layer, valid) else {
            return Err(SettingError::InvalidPath(path.into()));
        };
        if self.registry.get(path).is_some() {
            if !self.registry.is_declared(path) {
                return Err(SettingError::BuiltIn(path.into()));
            }
            if mode == AddMode::Insert {
                return Ok(false);
            }
        }
        self.registry.declare_runtime(path, declaration)?;
        let d = self.registry.get(path).expect("declared above").clone();
        // The stored values the new definition still accepts stay, renumbered without gaps
        // (only the first when it is no longer indexed).
        let store = self.stores.entry(layer).or_default();
        let mut kept: Vec<(usize, Value)> = store
            .iter()
            .filter(|(k, _)| split_index(k).0 == path)
            .map(|(k, v)| (split_index(k).1, v.clone()))
            .collect();
        kept.sort_by_key(|(i, _)| *i);
        store.retain(|k, _| split_index(k).0 != path);
        let limit = if d.indexed { usize::MAX } else { 1 };
        for (i, v) in kept
            .into_iter()
            .map(|(_, v)| v)
            .filter(|v| d.validate(v).is_ok())
            .take(limit)
            .enumerate()
        {
            store.insert(index_key(path, i), v);
        }
        store.insert(
            declaration_key(path).expect("validated above"),
            Value::Text(serde_json::to_string(declaration).expect("plain data")),
        );
        self.dirty.insert(layer, true);
        self.revision += 1;
        Ok(true)
    }

    /// The settings and sub-nodes directly under node `prefix` (API-027), in declaration
    /// order. Nodes are path prefixes: a sub-node exists while a setting lies below it.
    pub fn node(&self, prefix: &str) -> Node {
        let prefix = prefix.trim_end_matches('.');
        let mut node = Node::default();
        for d in self.registry.iter() {
            let Some(rest) = d
                .path
                .strip_prefix(prefix)
                .and_then(|r| r.strip_prefix('.'))
            else {
                continue;
            };
            match rest.split_once('.') {
                None => node.settings.push(d.path.to_string()),
                Some((sub, _)) => {
                    let full = format!("{prefix}.{sub}");
                    if !node.nodes.contains(&full) {
                        node.nodes.push(full);
                    }
                }
            }
        }
        node
    }

    /// Every setting below node `prefix`, at any depth (API-027).
    pub fn node_settings(&self, prefix: &str) -> Vec<String> {
        let prefix = format!("{}.", prefix.trim_end_matches('.'));
        self.registry
            .iter()
            .filter(|d| d.path.starts_with(&prefix))
            .map(|d| d.path.to_string())
            .collect()
    }

    /// Copies every setting below node `from` to the same relative path below `to`
    /// (API-027: a template structure copied into a new node). Missing targets are
    /// declared as run-time settings like their sources. Returns the settings copied.
    pub fn merge(&mut self, from: &str, to: &str) -> Result<usize, SettingError> {
        let from = from.trim_end_matches('.');
        let to = to.trim_end_matches('.');
        let sources = self.node_settings(from);
        for source in &sources {
            let target = format!("{to}{}", &source[from.len()..]);
            if self.registry.get(&target).is_none() {
                let d = Declaration::of(self.registry.get(source).expect("listed above"));
                self.add(&target, &d, AddMode::Insert)?;
            }
            let values = self.values(source)?;
            self.set_values(&target, values)?;
        }
        Ok(sources.len())
    }

    /// The values of indexed setting `path` (API-025), in index order.
    pub fn values(&self, path: &str) -> Result<Vec<Value>, SettingError> {
        (0..self.count(path)?)
            .map(|i| self.get_at(path, i).cloned())
            .collect()
    }

    /// Replaces the values of indexed setting `path`; none returns it to its default.
    pub fn set_values(&mut self, path: &str, values: Vec<Value>) -> Result<(), SettingError> {
        while self.count(path)? > 1 {
            let last = self.count(path)? - 1;
            self.remove_at(path, last)?;
        }
        if values.is_empty() {
            self.reset(path);
            return Ok(());
        }
        for (i, v) in values.into_iter().enumerate() {
            self.set_at(path, i, v)?;
        }
        Ok(())
    }

    /// Changes with every value set, loaded or reset.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The value another setting fixes for `path`, while it does: shown locked in the
    /// settings and used instead of the stored one. CON-009: "with target specification or
    /// as point" always prompts.
    pub fn forced(&self, path: &str) -> Option<Value> {
        use crate::connection_symbol as cs;
        if path == cs::PROMPT_SETTING && self.text(cs::DRAW_JUNCTIONS_SETTING) == cs::DRAW_EITHER {
            return Some(Value::Bool(true));
        }
        // PRE-042: arrows need the piping-oriented logic, the colours of pipings those of
        // segments.
        use crate::piping_drawing as pd;
        if path == pd::ARROWS_SETTING && !self.bool(crate::piping::LOGIC_SETTING) {
            return Some(Value::Bool(false));
        }
        if [
            pd::ARROW_SYMBOL_SETTING,
            pd::ARROW_PLACEMENT_SETTING,
            pd::ARROW_DISTANCE_SETTING,
        ]
        .contains(&path)
            && !self.bool(crate::piping::LOGIC_SETTING)
        {
            return self.get(path).ok().cloned();
        }
        use crate::segment_graphics as sg;
        if path == sg::PIPING_COLOR_SETTING && !self.bool(sg::COLOR_SETTING) {
            return Some(Value::Bool(false));
        }
        // FLU-018: with the media code as identifier, fluid DTs are checked and take no prefix.
        if self.bool(crate::fluid_tag::MEDIA_CODE_SETTING) {
            match path {
                "project.dt_check.fluid.enabled" => return Some(Value::Bool(true)),
                "project.dt_check.fluid.prefix" => return Some(Value::Text("forbidden".into())),
                _ => {}
            }
        }
        // HDOC-064: the single graphics settings only at the user's own level.
        if crate::view3d_settings::custom_only(path)
            && self.text(crate::view3d_settings::PERFORMANCE_SETTING)
                != crate::view3d_settings::CUSTOM
        {
            return self.registry.get(path).map(|d| d.default.clone());
        }
        // UI-051: more detail of 3D models only at Very high performance.
        (path == crate::view3d_settings::DETAIL_SETTING
            && !crate::view3d_settings::detail_offered(self))
        .then_some(Value::Bool(false))
    }

    /// Resets one setting, or a whole group by prefix, to defaults (UI-043).
    pub fn reset(&mut self, prefix: &str) {
        for (layer, store) in &mut self.stores {
            let before = store.len();
            // What code declared stays declared; only values return to their defaults.
            store.retain(|k, _| {
                let path = split_index(k).0;
                declared_path(*layer, k).is_some()
                    || !(path == prefix || path.starts_with(&format!("{prefix}.")))
            });
            if store.len() != before {
                self.dirty.insert(*layer, true);
                self.revision += 1;
            }
        }
    }

    pub fn is_dirty(&self, layer: Layer) -> bool {
        self.dirty.get(&layer).copied().unwrap_or(false)
    }

    pub fn mark_saved(&mut self, layer: Layer) {
        self.dirty.insert(layer, false);
    }
}

/// Values for `$(NAME)` path variables (UI-038).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PathVars {
    vars: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownVariable(pub String);

impl fmt::Display for UnknownVariable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown path variable $({})", self.0)
    }
}

impl std::error::Error for UnknownVariable {}

impl PathVars {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, name: &str, value: impl Into<String>) -> &mut Self {
        self.vars.insert(name.to_ascii_uppercase(), value.into());
        self
    }

    /// Adds `DATE` (YYYYMMDD) and `TIME` (HHMMSS) for the given instant (UTC).
    pub fn set_clock(&mut self, unix_secs: i64) -> &mut Self {
        let compact = crate::datetime::DateTimeFormat::custom(&crate::datetime::FormatSpec {
            date: "YYYYMMDD",
            separators: ["", ""],
            time: "HHMMSS",
            time_separator: "",
            am: "",
            pm: "",
        })
        .expect("known patterns");
        let (date, time) = (compact.date(unix_secs), compact.time(unix_secs));
        self.set("DATE", date).set("TIME", time)
    }

    pub fn names(&self) -> impl Iterator<Item = (&str, &str)> {
        self.vars.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Replaces every `$(NAME)`. `$(ENVVAR_X)` reads environment variable `X` via `env`.
    pub fn expand_with(
        &self,
        text: &str,
        env: impl Fn(&str) -> Option<String>,
    ) -> Result<String, UnknownVariable> {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(start) = rest.find("$(") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            let Some(end) = after.find(')') else {
                out.push_str(&rest[start..]);
                return Ok(out);
            };
            let name = &after[..end];
            let upper = name.to_ascii_uppercase();
            let value = if let Some(var) = upper.strip_prefix("ENVVAR_") {
                env(&name[7..]).or_else(|| env(var))
            } else {
                self.vars.get(&upper).cloned()
            };
            out.push_str(&value.ok_or_else(|| UnknownVariable(name.into()))?);
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    pub fn expand(&self, text: &str) -> Result<String, UnknownVariable> {
        self.expand_with(text, |k| std::env::var(k).ok())
    }

    /// A file reference with its variables replaced (PAGE-011, GED-046); one naming an
    /// unknown variable stays as written, so it reads as a missing file, not an error.
    pub fn expand_reference(&self, reference: &str) -> String {
        if !reference.contains("$(") {
            return reference.to_string();
        }
        self.expand(reference)
            .unwrap_or_else(|_| reference.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings::new(SettingsRegistry::standard())
    }

    #[test]
    fn a_translated_setting_keeps_its_lines_and_languages() {
        // RPT-021: the replacement text is a translatable text of several lines. One typed
        // before it was translatable counts for every language.
        let (en, de) = (Lang::new("en"), Lang::new("de"));
        let old = translations("Variable", &en);
        assert_eq!(old.get(&de, &en), Some("Variable"));
        let mut texts = old;
        texts.set(de.clone(), "Je nach\nVariante");
        let back = translations(&translations_text(&texts), &en);
        assert_eq!(back.get(&de, &en), Some("Je nach\nVariante"));
        assert_eq!(back.get(&en, &en), Some("Variable"));
        assert_eq!(translations_text(&MlText::default()), "");
    }

    #[test]
    fn a_setting_declared_by_code_survives_a_restart() {
        // API-027 acceptance: create a user setting, set and read it. The definition is
        // stored with the values, so a fresh registry loading the store knows it again.
        let mut s = Settings::new(SettingsRegistry::standard());
        let mut d = Declaration::new(DeclaredKind::String);
        d.allowed = vec!["red".into(), "green".into()];
        d.default = "green".into();
        assert!(s.add("user.demo.test", &d, AddMode::Insert).unwrap());
        assert_eq!(
            s.default_of("user.demo.test").unwrap(),
            &Value::Text("green".into())
        );
        s.set("user.demo.test", Value::Text("red".into())).unwrap();
        assert!(matches!(
            s.set("user.demo.test", Value::Text("blue".into())),
            Err(SettingError::NotAChoice { .. })
        ));
        // Inserting again leaves it; a built-in setting or the reserved node is refused.
        assert!(
            !s.add(
                "user.demo.test",
                &Declaration::new(DeclaredKind::Bool),
                AddMode::Insert
            )
            .unwrap()
        );
        assert!(matches!(
            s.add("user.gui.language", &d, AddMode::Insert),
            Err(SettingError::BuiltIn(_))
        ));
        for bad in [
            "user",
            "user.declared.x",
            "nowhere.x",
            "user..x",
            "user.a[1]",
        ] {
            assert!(
                matches!(
                    s.add(bad, &d, AddMode::Insert),
                    Err(SettingError::InvalidPath(_))
                ),
                "{bad}"
            );
        }
        let stored = s.layer_values(Layer::User);
        let mut again = Settings::new(SettingsRegistry::standard());
        assert!(again.load_layer(Layer::User, stored.clone()).is_empty());
        assert_eq!(again.text("user.demo.test"), "red");
        // A reset returns the value to its default but keeps the setting.
        again.reset("user");
        assert_eq!(again.text("user.demo.test"), "green");
        // Loading another store forgets it.
        again.load_layer(Layer::User, LayerValues::new());
        assert!(again.registry.get("user.demo.test").is_none());
        // Overwriting the definition drops the values it no longer accepts.
        s.add(
            "user.demo.test",
            &Declaration::new(DeclaredKind::Bool),
            AddMode::Overwrite,
        )
        .unwrap();
        assert!(!s.stored("user.demo.test", 0));
        assert!(!s.bool("user.demo.test"));
    }

    #[test]
    fn a_node_merged_from_a_template_takes_typed_settings() {
        // API-027 acceptance: create a node by merging a template node and set three typed
        // settings in it.
        let mut s = Settings::new(SettingsRegistry::standard());
        let mut int = Declaration::new(DeclaredKind::Int);
        int.range = Some((0, 10));
        int.default = "3".into();
        s.add("user.demo.template.count", &int, AddMode::Insert)
            .unwrap();
        s.add(
            "user.demo.template.on",
            &Declaration::new(DeclaredKind::Bool),
            AddMode::Insert,
        )
        .unwrap();
        s.add(
            "user.demo.template.sub.factor",
            &Declaration::new(DeclaredKind::Double),
            AddMode::Insert,
        )
        .unwrap();
        s.set("user.demo.template.count", Value::Int(5)).unwrap();
        let node = s.node("user.demo.template");
        assert_eq!(
            node.settings,
            ["user.demo.template.count", "user.demo.template.on"]
        );
        assert_eq!(node.nodes, ["user.demo.template.sub"]);
        assert_eq!(s.merge("user.demo.template", "user.demo.copy").unwrap(), 3);
        assert_eq!(s.int("user.demo.copy.count"), 5);
        assert!(matches!(
            s.set("user.demo.copy.count", Value::Int(11)),
            Err(SettingError::OutOfRange { .. })
        ));
        s.set("user.demo.copy.count", Value::Int(7)).unwrap();
        s.set("user.demo.copy.on", Value::Bool(true)).unwrap();
        s.set("user.demo.copy.sub.factor", Value::Dec(1.5)).unwrap();
        assert_eq!(s.int("user.demo.template.count"), 5);
        assert_eq!(s.dec("user.demo.copy.sub.factor"), 1.5);
        assert_eq!(s.node_settings("user.demo.copy").len(), 3);
        // A built-in node copies into run-time settings of the same kinds.
        let n = s.merge("user.gui", "user.demo.gui").unwrap();
        assert_eq!(n, s.node_settings("user.gui").len());
        assert_eq!(
            s.text("user.demo.gui.language"),
            s.text("user.gui.language")
        );
    }

    #[test]
    fn expanded_values_replace_path_variables() {
        let mut s = Settings::new(SettingsRegistry::standard());
        s.add(
            "user.demo.dir",
            &Declaration::new(DeclaredKind::String),
            AddMode::Insert,
        )
        .unwrap();
        s.set("user.demo.dir", Value::Text("$(MD)/x".into()))
            .unwrap();
        let mut vars = PathVars::new();
        vars.set("MD", "/data");
        assert_eq!(s.expanded("user.demo.dir", 0, &vars).unwrap(), "/data/x");
        s.set("user.demo.dir", Value::Text("$(NOPE)".into()))
            .unwrap();
        assert!(matches!(
            s.expanded("user.demo.dir", 0, &vars),
            Err(SettingError::Variable { .. })
        ));
    }

    #[test]
    fn indexed_values_shift_down_and_reading_past_the_count_fails() {
        // API-025 acceptance: a removed value of an indexed setting moves the later ones down;
        // reading past the count is an error. The values survive a store round trip.
        let mut reg = SettingsRegistry::standard();
        reg.declare(
            def(
                "company.demo.fonts",
                Layer::Company,
                "",
                SettingType::Text,
                Value::Text("Arial".into()),
                "Fonts",
                "",
            )
            .indexed(),
        );
        let mut s = Settings::new(reg);
        let font = |s: &Settings, i| {
            s.get_at("company.demo.fonts", i)
                .unwrap()
                .as_text()
                .unwrap()
                .to_string()
        };
        assert_eq!(s.count("company.demo.fonts").unwrap(), 1);
        for (i, f) in ["Arial", "Courier", "Verdana"].iter().enumerate() {
            s.set_at("company.demo.fonts", i, Value::Text((*f).into()))
                .unwrap();
        }
        assert_eq!(s.count("company.demo.fonts").unwrap(), 3);
        assert!(matches!(
            s.set_at("company.demo.fonts", 5, Value::Text("x".into())),
            Err(SettingError::Index { .. })
        ));
        s.remove_at("company.demo.fonts", 1).unwrap();
        assert_eq!(s.count("company.demo.fonts").unwrap(), 2);
        assert_eq!(font(&s, 1), "Verdana", "shifted down");
        assert!(matches!(
            s.get_at("company.demo.fonts", 2),
            Err(SettingError::Index { count: 2, .. })
        ));
        let stored = s.layer_values(Layer::Company);
        let mut again = Settings::new(s.registry.clone());
        assert!(again.load_layer(Layer::Company, stored).is_empty());
        assert_eq!(font(&again, 1), "Verdana");
        // A plain setting has one value.
        assert_eq!(s.count("user.gui.language").unwrap(), 1);
        assert!(
            s.set_at("user.gui.language", 1, Value::Text("de".into()))
                .is_err()
        );
    }

    #[test]
    fn input_box_transparency_stops_at_85_percent() {
        // GED-052 acceptance: 90 is rejected.
        let mut s = Settings::new(SettingsRegistry::standard());
        assert!(matches!(
            s.set("user.graphics.input_box_transparency", Value::Int(90)),
            Err(SettingError::OutOfRange { .. })
        ));
        s.set("user.graphics.input_box_transparency", Value::Int(85))
            .unwrap();
    }

    #[test]
    fn defaults_and_set_validate() {
        let mut s = settings();
        assert_eq!(s.text("user.gui.language"), "en");
        s.set("user.gui.language", Value::Text("de".into()))
            .unwrap();
        assert_eq!(s.text("user.gui.language"), "de");
        assert!(s.is_dirty(Layer::User));
        assert!(!s.is_dirty(Layer::Project));
        assert!(matches!(
            s.set("user.gui.language", Value::Text("xx".into())),
            Err(SettingError::NotAChoice { .. })
        ));
        assert!(matches!(
            s.set("user.display.decimals", Value::Int(9)),
            Err(SettingError::OutOfRange { .. })
        ));
        assert!(matches!(
            s.set("user.display.decimals", Value::Text("2".into())),
            Err(SettingError::WrongType { .. })
        ));
        assert!(matches!(s.get("nope"), Err(SettingError::Unknown(_))));
    }

    #[test]
    fn parse_text_by_type() {
        let r = SettingsRegistry::standard();
        let d = r.get("user.session.restore").unwrap();
        assert_eq!(d.parse_text("no").unwrap(), Value::Bool(false));
        let d = r.get("user.display.decimals").unwrap();
        assert_eq!(d.parse_text(" 3 ").unwrap(), Value::Int(3));
        assert!(d.parse_text("9").is_err());
        let d = r.get("user.gui.language").unwrap();
        assert!(d.parse_text("de").is_ok() && d.parse_text("xx").is_err());
    }

    #[test]
    fn layers_are_separate_and_reset_works() {
        let mut s = settings();
        s.set("user.display.length_unit", Value::Text("in".into()))
            .unwrap();
        s.set("user.display.decimals", Value::Int(4)).unwrap();
        s.set("project.page.subpage_mode", Value::Text("number".into()))
            .unwrap();
        assert_eq!(s.layer_values(Layer::User).len(), 2);
        assert_eq!(s.layer_values(Layer::Project).len(), 1);
        s.reset("user.display");
        assert_eq!(s.text("user.display.length_unit"), "mm");
        assert_eq!(s.int("user.display.decimals"), 2);
        assert_eq!(s.text("project.page.subpage_mode"), "number");
    }

    #[test]
    fn load_layer_drops_bad_entries() {
        let mut s = settings();
        let mut v = LayerValues::new();
        v.insert("user.gui.language".into(), Value::Text("fr".into()));
        v.insert("user.gui.language_typo".into(), Value::Text("fr".into()));
        v.insert("user.display.decimals".into(), Value::Text("x".into()));
        v.insert(
            "project.page.subpage_mode".into(),
            Value::Text("upper".into()),
        );
        let mut rejected = s.load_layer(Layer::User, v);
        rejected.sort();
        assert_eq!(
            rejected,
            [
                "project.page.subpage_mode",
                "user.display.decimals",
                "user.gui.language_typo"
            ]
        );
        assert_eq!(s.text("user.gui.language"), "fr");
    }

    #[test]
    fn path_variables_expand() {
        let mut v = PathVars::new();
        v.set("project_name", "Plant").set_clock(1_800_000_000);
        let env = |k: &str| (k == "HOME").then(|| "/home/x".to_string());
        assert_eq!(
            v.expand_with("$(ENVVAR_HOME)/out/$(DATE)/$(PROJECT_NAME).pdf", env)
                .unwrap(),
            "/home/x/out/20270115/Plant.pdf"
        );
        assert_eq!(v.expand_with("$(TIME)", env).unwrap(), "080000");
        assert_eq!(
            v.expand_with("a/$(MISSING)/b", env),
            Err(UnknownVariable("MISSING".into()))
        );
        assert_eq!(v.expand_with("no vars $(", env).unwrap(), "no vars $(");
    }
}
