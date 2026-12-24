//! Model variables (T11.59, ADR-0182; spec ECA-033, ECA-035, ECA-048): the settings a model
//! carries for everyone who uses it, stored on the model's root object. This catalogue is the
//! one list of them: the editor shows it as a tree, and the `.mdv` exchange file reads and
//! writes its values.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::config_model as cm;
use crate::object::Document;
use crate::value::Value;

/// What a model variable holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Bool,
    Int {
        min: i64,
        max: i64,
    },
    /// One of the texts given.
    Choice(&'static [&'static str]),
    /// A password: stored encrypted with this installation's key, never shown, and left out
    /// of an export, where nobody else could read it.
    Secret,
}

/// What stands before a password typed in the editor and not encrypted yet.
pub const TYPED: &str = "typed:";

/// A model variable: its key on the model root, where the editor's tree shows it, its
/// label, kind and default, and whether it is obsolete (kept for older models, ECA-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelVariable {
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: Kind,
    pub default: &'static str,
    pub obsolete: bool,
}

/// The variable making activation formulas positive (ECA-048): true, a component is
/// enabled when its formula gives true; false (the default), it is disabled then.
pub const POSITIVE_LOGIC_KEY: &str = "config_model.positive_logic";

/// The variable giving projects the explicit variant update (ECU-084) unless they say
/// otherwise themselves.
pub const EXPLICIT_VARIANTS_KEY: &str = "config_model.explicit_variants";

/// The tokens around a replace variable's name in the blocks of a new PLC discipline.
pub const PLC_REPLACE_START_KEY: &str = "config_model.plc_replace_start";
pub const PLC_REPLACE_END_KEY: &str = "config_model.plc_replace_end";

/// The password of the parts database's user (ECA-043).
pub const PARTS_PASSWORD_KEY: &str = "config_model.parts_db_password";

/// The obsolete default office version of new spreadsheet data sources (ECA-035).
pub const OFFICE_VERSION_KEY: &str = "config_model.office_version";

/// Every model variable, in the editor's order. Those naming a parameter hold a name, not a
/// value: a component having a parameter of that name gives the value.
pub const VARIABLES: &[ModelVariable] = &[
    var(
        crate::config_job::JSON_PARAMETER_KEY,
        "Commands",
        Kind::Text,
        "",
        "Job parameter from JSON",
        "The parameter a job's JSON is written into when its command names none (ECA-034)",
    ),
    var(
        "config_model.json_parameter",
        "Commands",
        Kind::Text,
        "JsonData",
        "JSON parameter",
        "The map parameter a JSON file is loaded into when the import names none (ECU-082)",
    ),
    ModelVariable {
        obsolete: true,
        ..var(
            OFFICE_VERSION_KEY,
            "Data sources",
            Kind::Choice(&["2010", "2013", "2016", "2019", "365"]),
            "2016",
            "Default office version",
            "Without effect: kept for older models (ECA-035)",
        )
    },
    var(
        "config_model.global_parameter_unit",
        "Disciplines",
        Kind::Text,
        "",
        "Global parameter unit",
        "The unit, by absolute name, a resource's parameters are looked up in first (ECA-036)",
    ),
    var(
        "config_model.instance_name_parameter",
        "Disciplines",
        Kind::Text,
        "InstanceName",
        "Instance name parameter",
        "A parameter of the schematic naming the generated project when the generation names none (ECA-037)",
    ),
    var(
        "config_model.discipline_name_parameter",
        "Disciplines",
        Kind::Text,
        "",
        "Name parameter in discipline structures",
        "The parameter whose value names the folders and files a text discipline generates; a component without it, or with an empty value, gives its own name (ECM-035)",
    ),
    var(
        "config_model.sort_parameter",
        "Disciplines",
        Kind::Text,
        "SortOrder",
        "Sort order parameter",
        "The parameter whose value orders the fragments on one socket (ECC-012)",
    ),
    var(
        "config_model.default_comment",
        "Disciplines",
        Kind::Text,
        "",
        "Default comment",
        "Shown for every empty comment, never stored (ECA-037)",
    ),
    var(
        "config_model.version_parameter",
        "Disciplines",
        Kind::Text,
        "",
        "Modular system version parameter",
        "The parameter holding the modular system's version (<text>V<major>.<minor>), by absolute name: library.class.parameter; written into project-change files and used to pick update plug-ins (ECM-033)",
    ),
    var(
        "config_model.discipline_parameter_unit",
        "Disciplines/ECAD",
        Kind::Text,
        "",
        "Discipline parameter unit",
        "The unit, by absolute name, a resource's parameters are looked up in next and created in (ECA-036)",
    ),
    var(
        "config_model.create_parameters",
        "Disciplines/ECAD",
        Kind::Bool,
        "true",
        "Create parameters on demand",
        "A parameter a resource names and no unit defines is created in the discipline unit (ECA-036)",
    ),
    var(
        "config_model.create_parameter_units",
        "Disciplines/ECAD",
        Kind::Bool,
        "true",
        "Create parameter units on demand",
        "The discipline parameter unit is created when it is missing (ECA-036)",
    ),
    var(
        "config_model.internal_resources",
        "Disciplines/ECAD",
        Kind::Bool,
        "false",
        "Manage resources internally",
        "New components' resources are stored in the model (ECA-036, ECM-010)",
    ),
    var(
        "config_model.edit_macros_externally",
        "Disciplines/ECAD",
        Kind::Bool,
        "false",
        "Edit macros only externally",
        "Greys out editing a component's macro in this program (ECA-038, ECM-046)",
    ),
    var(
        "config_model.image_folder",
        "Disciplines/ECAD",
        Kind::Text,
        "",
        "Image folder",
        "The configurator's image folder: relative to the resource root, or absolute (ECA-045)",
    ),
    var(
        "config_model.macro_folder",
        "Disciplines/ECAD",
        Kind::Text,
        "",
        "Macro folder",
        "The configurator's macro folder: relative to the resource root and the macros folder, or absolute (ECA-045)",
    ),
    var(
        "config_model.write_macro_structure",
        "Disciplines/ECAD",
        Kind::Bool,
        "false",
        "Write the macro structure",
        "Reading a macro creates a parameter with its structure: its variants, socket and plug texts, variables and value sets (ECA-042)",
    ),
    var(
        "config_model.macro_structure_parameter",
        "Disciplines/ECAD",
        Kind::Text,
        "MacroStructure",
        "Macro structure parameter",
        "The parameter that receives a macro's structure as a list (ECA-042)",
    ),
    var(
        "config_model.property_prefix",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "Prop_",
        "Property parameter prefix",
        "A parameter of the schematic named this and a project property's key sets that property (ECM-041, ADR-0192)",
    ),
    var(
        "config_model.supplementary_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "SupplementaryFields",
        "Supplementary fields parameter",
        "A Map parameter of the schematic from field number to text for the project's supplementary fields (ECM-041)",
    ),
    var(
        "config_model.variant_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "Variant",
        "Variant parameter",
        "The parameter choosing a window macro's variant letter (ECA-041)",
    ),
    var(
        "config_model.representation_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "RepresentationType",
        "Representation type parameter",
        "The parameter choosing a window macro's representation type (ECA-041)",
    ),
    var(
        "config_model.representation_types",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        crate::config_macro::DEFAULT_TYPE_NAMES,
        "Representation type names",
        "Comma-separated names for multi-line, single-line, pair cross-reference, overview, graphic, panel layout, flow chart, multi-line fluid, topology, functional, planning and function overview fluid (ECA-041)",
    ),
    var(
        "config_model.variant_enumeration",
        "Disciplines/ECAD/Schematic generation",
        Kind::Choice(&["", "Alphanumeric", "Numeric", "Mixed"]),
        "",
        "Macro variant enumeration",
        "How the variant parameter writes a macro's variants: as letters, as numbers from 1, or either; empty: as letters (ECA-038)",
    ),
    var(
        "config_model.page_number_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "PageNumber",
        "Page number parameter",
        "The parameter giving a page its number, and a chapter the number its pages begin at (ECM-040, ECM-042)",
    ),
    var(
        "config_model.null_replacement",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "",
        "Null replacement",
        "Generated for every null parameter value, so the generation goes on (ECA-038)",
    ),
    var(
        "config_model.script_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "ScriptPath",
        "Script path parameter",
        "A parameter of the schematic naming a script run after generation (ECA-040)",
    ),
    var(
        "config_model.script_arguments_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "ScriptArguments",
        "Script arguments parameter",
        "A parameter of the schematic with the script's arguments as name-value pairs (ECA-040)",
    ),
    var(
        "config_model.function_designation_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "FunctionDesignation",
        "Function designation parameter",
        "The parameter giving pages and devices their function designation (ECA-039)",
    ),
    var(
        "config_model.location_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "Location",
        "Location parameter",
        "The parameter giving pages and devices their location designation (ECA-039)",
    ),
    var(
        "config_model.installation_site_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "InstallationSite",
        "Installation site parameter",
        "The parameter giving pages and devices their installation site (ECA-039)",
    ),
    var(
        "config_model.functional_assignment_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "FunctionalAssignment",
        "Functional assignment parameter",
        "The parameter giving pages and devices their functional assignment (ECA-039)",
    ),
    var(
        "config_model.document_kind_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "DocumentKind",
        "Document kind parameter",
        "The parameter giving pages their document kind (ECA-039)",
    ),
    var(
        "config_model.user_structure_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "UserStructure",
        "User-defined structure parameter",
        "The parameter giving pages and devices their user-defined structure (ECA-039)",
    ),
    var(
        "config_model.code_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "FunctionCode",
        "Function code parameter",
        "The parameter giving devices their identifier letters (ECA-039)",
    ),
    var(
        "config_model.function_prefix_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "FunctionPrefix",
        "Function prefix parameter",
        "The parameter giving devices their identifier's leading digits (ECA-039)",
    ),
    var(
        "config_model.counter_parameter",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "FunctionCounter",
        "Function counter parameter",
        "The parameter giving devices their identifier's counter (ECA-039)",
    ),
    var(
        "config_model.function_designation_order",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "FunctionDesignationOrder",
        "Function designation order parameter",
        "A list on the schematic ordering the function designations (ECA-046)",
    ),
    var(
        "config_model.location_order",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "LocationOrder",
        "Location order parameter",
        "A list on the schematic ordering the location designations (ECA-046)",
    ),
    var(
        "config_model.installation_site_order",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "InstallationSiteOrder",
        "Installation site order parameter",
        "A list on the schematic ordering the installation sites (ECA-046)",
    ),
    var(
        "config_model.functional_assignment_order",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "FunctionalAssignmentOrder",
        "Functional assignment order parameter",
        "A list on the schematic ordering the functional assignments (ECA-046)",
    ),
    var(
        "config_model.document_kind_order",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "DocumentKindOrder",
        "Document kind order parameter",
        "A list on the schematic ordering the document kinds (ECA-046)",
    ),
    var(
        "config_model.user_structure_order",
        "Disciplines/ECAD/Schematic generation",
        Kind::Text,
        "UserStructureOrder",
        "User-defined structure order parameter",
        "A list on the schematic ordering the user-defined structures (ECA-046)",
    ),
    var(
        "config_model.parts_data_parameter",
        "Disciplines/ECAD/Parts data",
        Kind::Text,
        "PartsData",
        "Parts data parameter",
        "The map parameter receiving the parts data (ECM-050)",
    ),
    var(
        "config_model.parts_filter_parameter",
        "Disciplines/ECAD/Parts data",
        Kind::Text,
        "PartsDataFilter",
        "Parts data filter parameter",
        "The map parameter of property and value filtering the parts data (ECM-050)",
    ),
    var(
        "config_model.parts_mapping_file",
        "Disciplines/ECAD/Parts data",
        Kind::Text,
        "parts/parts.xml",
        "Parts mapping file",
        "The parts package the parts data is written to and synchronized from; relative to the model (ECU-049)",
    ),
    var(
        "config_model.parts_data_source",
        "Disciplines/ECAD/Parts data",
        Kind::Text,
        "",
        "Parts data source",
        "The data source, by absolute name, the parts data is synchronized into (ECU-049)",
    ),
    var(
        "config_model.parts_table",
        "Disciplines/ECAD/Parts data",
        Kind::Text,
        "parts",
        "Parts table",
        "The table of the parts data source (ECU-049)",
    ),
    var(
        "config_model.archive_template",
        "Disciplines/ECAD/Parts data",
        Kind::Text,
        "IEC_bsc",
        "Archive macro project template",
        "Only the bundled template (ECA-044)",
    ),
    var(
        "config_model.part_xml_parameter",
        "Disciplines/ECAD/Parts data",
        Kind::Text,
        "PartXml",
        "Part description parameter",
        "The schematic's parameter with the part description file (ECU-054)",
    ),
    var(
        "config_model.picture_parameter",
        "Disciplines/ECAD/Parts data",
        Kind::Text,
        "PicturePath",
        "Picture path parameter",
        "The schematic's parameter with the part image (ECU-054, ECA-044)",
    ),
    var(
        "config_model.company_code_parameter",
        "Disciplines/ECAD/Parts data",
        Kind::Text,
        "CompanyCode",
        "Company code parameter",
        "The schematic's parameter with the company code (ECU-054)",
    ),
    var(
        "config_model.part_attributes_parameter",
        "Disciplines/ECAD/Parts data",
        Kind::Text,
        "PartAttributes",
        "Part attributes parameter",
        "The schematic's map of part attributes, part_number at least (ECU-055, ECA-044)",
    ),
    var(
        "config_model.macro_path_parameter",
        "Disciplines/ECAD/Parts data",
        Kind::Text,
        "MacroName",
        "Macro path parameter",
        "The schematic's parameter naming the archive's macro (ECU-055, ECA-044)",
    ),
    var(
        "config_model.parts_db_server",
        "Disciplines/ECAD/Parts database",
        Kind::Text,
        "",
        "Parts database server",
        "The SQL server of the parts database; empty: the application's parts database (ECA-043)",
    ),
    var(
        "config_model.parts_db_catalog",
        "Disciplines/ECAD/Parts database",
        Kind::Text,
        "",
        "Parts database catalog",
        "The database of the parts database; empty: the application's (ECA-043)",
    ),
    var(
        "config_model.parts_db_user",
        "Disciplines/ECAD/Parts database",
        Kind::Text,
        "",
        "Parts database user",
        "The SQL user; empty: the Windows login (ECA-043)",
    ),
    var(
        PARTS_PASSWORD_KEY,
        "Disciplines/ECAD/Parts database",
        Kind::Secret,
        "",
        "Parts database password",
        "The SQL user's password, encrypted with this installation's key; the environment variable SEIZED_PARTS_DB_PASSWORD wins over it (ECA-043)",
    ),
    var(
        "config_model.io_direction_parameter",
        "Disciplines/IO",
        Kind::Text,
        "Direction",
        "IO direction parameter",
        "On a connection-point type: I or Q (ADR-0185)",
    ),
    var(
        "config_model.io_bus_type_parameter",
        "Disciplines/IO",
        Kind::Text,
        "BusType",
        "IO bus type parameter",
        "The bus types a terminal registers, the bus type of a sensor or actuator (ECC-017)",
    ),
    var(
        "config_model.io_range_parameter",
        "Disciplines/IO",
        Kind::Text,
        "Range",
        "IO range parameter",
        "The locations a terminal serves (ECC-017)",
    ),
    var(
        "config_model.io_location_parameter",
        "Disciplines/IO",
        Kind::Text,
        "Location",
        "IO location parameter",
        "Where a sensor or actuator is (ECC-017)",
    ),
    var(
        "config_model.io_start_byte",
        "Disciplines/IO",
        Kind::Int { min: 0, max: 65535 },
        "0",
        "IO start byte",
        "The first byte of addresses the IO generator assigns (ADR-0185)",
    ),
    var(
        crate::config_layout3d::ANGLE_UNIT_KEY,
        "Disciplines/3D layout",
        Kind::Choice(&["Degrees", "Radians"]),
        "Degrees",
        "Angle unit",
        "The unit of the angles of the 3D layout generation (ECA-047)",
    ),
    var(
        POSITIVE_LOGIC_KEY,
        "Disciplines/Mechatronic",
        Kind::Bool,
        "false",
        "Activation formulas enable",
        "A component is enabled when its activation formula gives true, instead of disabled (ECA-048)",
    ),
    var(
        EXPLICIT_VARIANTS_KEY,
        "Disciplines/Mechatronic",
        Kind::Bool,
        "false",
        "Explicit variant update",
        "A project that does not say otherwise applies its activation formulas when its variants are updated, not at once (ECU-084)",
    ),
    var(
        PLC_REPLACE_START_KEY,
        "Disciplines/PLC",
        Kind::Text,
        "M8B_",
        "Opening token of replace variables",
        "What stands before the name of a replace variable in the blocks of a new PLC discipline (ECF-044)",
    ),
    var(
        PLC_REPLACE_END_KEY,
        "Disciplines/PLC",
        Kind::Text,
        "_M8E",
        "Closing token of replace variables",
        "What stands after the name of a replace variable in the blocks of a new PLC discipline (ECF-044)",
    ),
    var(
        crate::config_extension::CLASS_LIMIT_KEY,
        "Placeholders",
        Kind::Int {
            min: 0,
            max: 10_000,
        },
        "0",
        "Classes tested for a selection (0: all)",
        "How many classes a placeholder's selection formula is tested on (ECA-049)",
    ),
    var(
        crate::config_extension::CLASS_WARNING_KEY,
        "Placeholders",
        Kind::Int {
            min: 0,
            max: 10_000,
        },
        "100",
        "Classes a selection is warned about (0: never)",
        "From how many classes on an update says that a selection formula can be slow (ECM-024)",
    ),
    var(
        crate::support::SUPPORT_ADDRESS_KEY,
        "Quality feedback report",
        Kind::Text,
        "",
        "Support address",
        "Where support requests go instead of the vendor's address (ECA-050)",
    ),
    var(
        "config_model.name_check",
        "Validation",
        Kind::Choice(crate::config_maintenance::NameCheck::KEYS),
        "Warning",
        "File system name check",
        "How generated names longer than a file name may be are reported: ignore, warning or error (ECA-051)",
    ),
];

const fn var(
    key: &'static str,
    group: &'static str,
    kind: Kind,
    default: &'static str,
    label: &'static str,
    help: &'static str,
) -> ModelVariable {
    ModelVariable {
        key,
        group,
        label,
        help,
        kind,
        default,
        obsolete: false,
    }
}

/// The variable of key `key`.
pub fn variable(key: &str) -> Option<&'static ModelVariable> {
    VARIABLES.iter().find(|v| v.key == key)
}

impl ModelVariable {
    /// Text `text` as this variable's value, checked against its kind.
    pub fn value_of(&self, text: &str) -> Result<Value, String> {
        let t = text.trim();
        match self.kind {
            Kind::Text => Ok(Value::Text(t.to_string())),
            Kind::Secret if t.starts_with(TYPED) => {
                Err(format!("{}: the password is not encrypted", self.label))
            }
            Kind::Secret => Ok(Value::Text(t.to_string())),
            Kind::Bool => match t.to_lowercase().as_str() {
                "true" => Ok(Value::Bool(true)),
                "false" | "" => Ok(Value::Bool(false)),
                _ => Err(format!("{}: true or false, not {t}", self.label)),
            },
            Kind::Int { min, max } => t
                .parse::<i64>()
                .ok()
                .filter(|n| (min..=max).contains(n))
                .map(Value::Int)
                .ok_or_else(|| format!("{}: a whole number {min} to {max}", self.label)),
            Kind::Choice(choices) => choices
                .iter()
                .find(|c| c.eq_ignore_ascii_case(t))
                .map(|c| Value::Text((*c).to_string()))
                .ok_or_else(|| format!("{}: one of {}", self.label, choices.join(", "))),
        }
    }
}

/// Value `v` as text.
fn text(v: &Value) -> String {
    match v {
        Value::Text(t) => t.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        other => format!("{other:?}"),
    }
}

/// The value of variable `key` in model `doc` as text: the stored one, else the default.
pub fn get(doc: &Document, key: &str) -> String {
    let stored = cm::root(doc).and_then(|r| r.get(key)).map(text);
    stored.unwrap_or_else(|| variable(key).map_or_else(String::new, |v| v.default.to_string()))
}

/// Whether variable `key` is true in model `doc`.
pub fn flag(doc: &Document, key: &str) -> bool {
    get(doc, key) == "true"
}

/// The changes setting the variables of `values` (key → text) in model `doc`; a value equal
/// to the default removes the stored one.
pub fn set(doc: &Document, values: &BTreeMap<String, String>) -> Result<Vec<Change>, String> {
    let root = cm::root(doc).ok_or("The model has no root")?.id;
    values
        .iter()
        .map(|(k, t)| {
            let v = variable(k).ok_or_else(|| format!("There is no model variable {k}"))?;
            let value = v.value_of(t)?;
            Ok(if value == v.value_of(v.default)? {
                Change::SetProp {
                    id: root,
                    key: k.clone(),
                    slot: 0,
                    value: None,
                }
            } else {
                Change::set(root, k, value)
            })
        })
        .collect()
}

/// The `.mdv` file of `values` (ECA-033): a JSON document of variable keys and texts.
pub fn export(values: &BTreeMap<String, String>) -> String {
    let values: BTreeMap<&String, &String> = values
        .iter()
        .filter(|(k, _)| variable(k).is_none_or(|v| v.kind != Kind::Secret))
        .collect();
    let doc = serde_json::json!({
        "format": "seized-model-variables",
        "version": 1,
        "variables": values,
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// The variables of `.mdv` file `text` (ECA-033); unknown keys are refused.
pub fn read(text: &str) -> Result<BTreeMap<String, String>, String> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("The model variables file: {e}"))?;
    if v["format"] != "seized-model-variables" {
        return Err("This is no model variables file".into());
    }
    let vars = v["variables"]
        .as_object()
        .ok_or("The model variables file holds no variables")?;
    vars.iter()
        .map(|(k, val)| {
            let var = variable(k).ok_or_else(|| format!("There is no model variable {k}"))?;
            let t = match val {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            var.value_of(&t)?;
            Ok((k.clone(), t))
        })
        .collect()
}

/// The values an import gives (ECA-033): `current` with those of `imported` overwritten,
/// and, with `reset_others`, every variable not in the file back to its default.
pub fn imported(
    current: &BTreeMap<String, String>,
    imported: &BTreeMap<String, String>,
    reset_others: bool,
) -> BTreeMap<String, String> {
    VARIABLES
        .iter()
        .map(|v| {
            let value = match imported.get(v.key) {
                Some(t) => t.clone(),
                // No file holds a password, so none says that it goes.
                None if reset_others && v.kind != Kind::Secret => v.default.to_string(),
                None => current
                    .get(v.key)
                    .cloned()
                    .unwrap_or_else(|| v.default.to_string()),
            };
            (v.key.to_string(), value)
        })
        .collect()
}

/// Every variable's value in model `doc`.
pub fn all(doc: &Document) -> BTreeMap<String, String> {
    VARIABLES
        .iter()
        .map(|v| (v.key.to_string(), get(doc, v.key)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    #[test]
    fn values_exchange_and_import_modes() {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        assert_eq!(get(&doc, POSITIVE_LOGIC_KEY), "false");
        let mut v = BTreeMap::new();
        v.insert(POSITIVE_LOGIC_KEY.to_string(), "true".to_string());
        v.insert(
            crate::support::SUPPORT_ADDRESS_KEY.to_string(),
            "help@x".to_string(),
        );
        let changes = set(&doc, &v).unwrap();
        apply_raw(&mut doc, changes);
        assert!(flag(&doc, POSITIVE_LOGIC_KEY));
        // ECA-033 AC: export two, change both, import: only those two revert.
        let file = export(&v);
        let mut current = all(&doc);
        current.insert(POSITIVE_LOGIC_KEY.into(), "false".into());
        current.insert(crate::support::SUPPORT_ADDRESS_KEY.into(), "other@x".into());
        current.insert(crate::config_job::JSON_PARAMETER_KEY.into(), "Order".into());
        let back = imported(&current, &read(&file).unwrap(), false);
        assert_eq!(back[POSITIVE_LOGIC_KEY], "true");
        assert_eq!(back[crate::support::SUPPORT_ADDRESS_KEY], "help@x");
        assert_eq!(back[crate::config_job::JSON_PARAMETER_KEY], "Order", "kept");
        // With the reset option, the others go back to their defaults.
        let reset = imported(&current, &read(&file).unwrap(), true);
        assert_eq!(reset[crate::config_job::JSON_PARAMETER_KEY], "");
        // A value equal to the default is not stored.
        let mut d = BTreeMap::new();
        d.insert(POSITIVE_LOGIC_KEY.to_string(), "false".to_string());
        let changes = set(&doc, &d).unwrap();
        apply_raw(&mut doc, changes);
        assert!(cm::root(&doc).unwrap().get(POSITIVE_LOGIC_KEY).is_none());
        // Checks.
        assert!(read("{}").is_err());
        assert!(read(r#"{"format":"seized-model-variables","variables":{"nope":"1"}}"#).is_err());
        let limit = variable(crate::config_extension::CLASS_LIMIT_KEY).unwrap();
        assert!(limit.value_of("-1").is_err());
        assert_eq!(limit.value_of("12"), Ok(Value::Int(12)));
        // ECA-035 AC: the office version is flagged obsolete.
        assert!(variable(OFFICE_VERSION_KEY).unwrap().obsolete);
    }
}
