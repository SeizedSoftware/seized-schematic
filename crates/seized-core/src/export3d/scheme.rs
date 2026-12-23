//! The 3D export schemes (P3D-047, MFG-040), per user and stored as JSON. Every option added
//! after ADR-0143 has a default, so schemes saved before ADR-0246 still load.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Format;
use super::ifc::IfcOptions;
use crate::machining::{Naming, Output, Subdirectories};
use crate::value::Value;

/// The application protocol, and for AP214 the stage of the standard, a STEP file names in
/// its header (P3D-047, ADR-0161). The geometry is the same Part 42 entities in all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StepVersion {
    Ap203,
    /// Committee draft.
    Ap214Cd,
    /// Draft international standard.
    Ap214Dis,
    /// International standard.
    Ap214Is,
    #[default]
    Ap242,
}

impl StepVersion {
    pub const ALL: [StepVersion; 5] = [
        StepVersion::Ap203,
        StepVersion::Ap214Cd,
        StepVersion::Ap214Dis,
        StepVersion::Ap214Is,
        StepVersion::Ap242,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StepVersion::Ap203 => "AP203",
            StepVersion::Ap214Cd => "AP214 CD",
            StepVersion::Ap214Dis => "AP214 DIS",
            StepVersion::Ap214Is => "AP214",
            StepVersion::Ap242 => "AP242",
        }
    }

    pub fn from_label(t: &str) -> Option<StepVersion> {
        StepVersion::ALL
            .into_iter()
            .find(|a| a.label().eq_ignore_ascii_case(t.trim()))
    }
}

/// What goes into a STEP file besides the items, and how simply they are drawn (P3D-047,
/// MFG-040).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StepOptions {
    pub version: StepVersion,
    /// Routing paths, routing ranges, wiring cut-outs and restricted areas, as lines.
    pub auxiliary: bool,
    /// Routed connections, with their diameter.
    pub connections: bool,
    /// Every terminal strip as one block.
    pub strips_as_blocks: bool,
    /// 3D macros, rails and wire ducts as cuboids.
    pub macros_as_cuboids: bool,
}

impl Default for StepOptions {
    fn default() -> Self {
        StepOptions {
            version: StepVersion::Ap214Is,
            auxiliary: false,
            connections: false,
            strips_as_blocks: true,
            macros_as_cuboids: true,
        }
    }
}

/// The 3D export scheme (P3D-047), per user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    pub format: Format,
    pub output: Output,
    /// 1: one cuboid of everything; 2: one cuboid per item; 3: the items' meshes.
    pub detail: u8,
    #[serde(default)]
    pub step: StepOptions,
    /// STEP: only what is seen of the closed enclosures.
    #[serde(default = "yes")]
    pub external_only: bool,
    /// STEP: a file per enclosure and free mounting panel.
    #[serde(default = "yes")]
    pub per_enclosure: bool,
    #[serde(default)]
    pub ifc: IfcOptions,
}

fn yes() -> bool {
    true
}

impl Scheme {
    pub fn shipped(format: Format) -> Scheme {
        Scheme {
            format,
            output: Output {
                directory: "$(PROJECT)/3D".into(),
                naming: Naming::ItemDesignation,
                subdirectories: Subdirectories::None,
            },
            detail: if format == Format::Ifc { 2 } else { 3 },
            step: StepOptions::default(),
            external_only: true,
            per_enclosure: true,
            ifc: IfcOptions::default(),
        }
    }

    pub fn group(format: Format) -> String {
        format!("export3d.{}", format.key())
    }

    pub fn to_values(&self) -> BTreeMap<String, Value> {
        to_values(self)
    }

    pub fn from_values(v: &BTreeMap<String, Value>) -> Option<Scheme> {
        from_values(v)
    }
}

/// The design space export scheme (MFG-040), per user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignScheme {
    /// Where the folders go, and how the XML files are named.
    pub output: Output,
    /// The XML lists the placements.
    pub mounting_data: bool,
    /// The XML lists the cut-outs.
    pub nc_data: bool,
    /// How the parts' STEP files are named.
    pub step_naming: Naming,
    pub step: StepOptions,
}

impl Default for DesignScheme {
    fn default() -> Self {
        DesignScheme {
            output: Scheme::shipped(Format::Step).output,
            mounting_data: true,
            nc_data: true,
            step_naming: Naming::ItemDesignation,
            step: StepOptions::default(),
        }
    }
}

impl DesignScheme {
    pub const GROUP: &'static str = "export3d.design_space";
}

/// The AutomationML export scheme of the enclosure machining (MFG-019), per user: only its
/// output, named from properties of the project.
pub const MACHINING_GROUP: &str = "export3d.enclosure_machining";

pub fn shipped_machining() -> Output {
    Output {
        directory: "$(PROJECT)/Production".into(),
        naming: Naming::ItemDesignation,
        subdirectories: Subdirectories::None,
    }
}

/// `scheme` as scheme values.
pub fn to_values(scheme: &impl Serialize) -> BTreeMap<String, Value> {
    BTreeMap::from([(
        "scheme".to_string(),
        Value::Text(serde_json::to_string(scheme).unwrap_or_default()),
    )])
}

/// The scheme in scheme values `v`.
pub fn from_values<T: serde::de::DeserializeOwned>(v: &BTreeMap<String, Value>) -> Option<T> {
    match v.get("scheme")? {
        Value::Text(t) => serde_json::from_str(t).ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scheme_saved_before_the_new_options_still_loads() {
        let old = r#"{"format":"Step","output":{"directory":"D","naming":"Consecutive","subdirectories":"None"},"detail":3}"#;
        let v = BTreeMap::from([("scheme".to_string(), Value::Text(old.into()))]);
        let s = Scheme::from_values(&v).unwrap();
        assert_eq!(s.output.directory, "D");
        assert!(s.external_only && s.per_enclosure && !s.step.auxiliary);
        assert_eq!(Scheme::from_values(&s.to_values()), Some(s));
    }

    #[test]
    fn step_versions_by_label() {
        for v in StepVersion::ALL {
            assert_eq!(StepVersion::from_label(v.label()), Some(v));
        }
        assert_eq!(StepVersion::from_label("ap203"), Some(StepVersion::Ap203));
    }
}
