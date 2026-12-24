//! How harness windows and documents read and write files (spec HDOC-067, HLIB-069): the
//! settings, declared here, and the values that need more than reading one.

use crate::settings::{Layer, SettingDef, SettingType, Settings};
use crate::value::Value;

pub const DETAIL_SETTING: &str = "user.harness.import.detail";
pub const SPLIT_BODIES_SETTING: &str = "user.harness.import.split_bodies";
pub const SURFACES_SETTING: &str = "user.harness.import.surfaces";
/// Named coordinate systems and planes of a file become reference objects of this size (mm).
pub const COORDINATE_SYSTEMS_SETTING: &str = "user.harness.import.coordinate_systems";
pub const COORDINATE_SYSTEM_SIZE_SETTING: &str = "user.harness.import.coordinate_system_size";
pub const PLANES_SETTING: &str = "user.harness.import.planes";
pub const PLANE_SIZE_SETTING: &str = "user.harness.import.plane_size";
pub const VRML_UNIT_SETTING: &str = "user.harness.import.vrml_unit";
/// What nodes a file leaves without a name are called.
pub const PRODUCT_SETTING: &str = "user.harness.import.product_name";
pub const SOLID_SETTING: &str = "user.harness.import.solid_name";
pub const SURFACE_SETTING: &str = "user.harness.import.surface_name";
pub const KEEP_ORIGINAL_SETTING: &str = "user.harness.import.keep_original";

pub const SHARED_SETTING: &str = "user.harness.export.shared_geometry";
/// How an exported 3D document's paths are written ([`PATHS`]).
pub const PATHS_SETTING: &str = "user.harness.export.paths";
pub const PATHS: [&str; 3] = ["one solid", "one per stretch", "none"];
/// DXF texts have indexed colours only.
pub const INDEXED_COLORS_SETTING: &str = "user.harness.export.indexed_colors";
pub const PREFIX_SETTING: &str = "user.harness.export.file_prefix";
pub const SUFFIX_SETTING: &str = "user.harness.export.file_suffix";
/// What draws the 3D view of an HTML file ([`HTML_ENGINES`]).
pub const HTML_ENGINE_SETTING: &str = "user.harness.export.html_engine";
pub const HTML_ENGINES: [&str; 2] = ["WebGL", "Canvas 2D"];
/// How the pages of a work instruction PDF are laid out (HPRJ-068).
pub const INSTRUCTIONS_PAPER_SETTING: &str = "user.harness.instructions.paper";
pub const INSTRUCTIONS_LANDSCAPE_SETTING: &str = "user.harness.instructions.landscape";
pub const INSTRUCTIONS_PER_PAGE_SETTING: &str = "user.harness.instructions.steps_per_page";
pub const INSTRUCTIONS_BESIDE_SETTING: &str = "user.harness.instructions.picture_beside";
pub const INSTRUCTIONS_FONT_SETTING: &str = "user.harness.instructions.font";
pub const INSTRUCTIONS_SIZE_SETTING: &str = "user.harness.instructions.text_size";
pub const PAPERS: [&str; 3] = ["A4", "A3", "Letter"];

/// The paper of work instructions: width and height in mm.
pub fn instructions_paper(s: &Settings) -> (f64, f64) {
    let (w, h) = match s.text(INSTRUCTIONS_PAPER_SETTING).as_str() {
        "A3" => (297.0, 420.0),
        "Letter" => (215.9, 279.4),
        _ => (210.0, 297.0),
    };
    if s.bool(INSTRUCTIONS_LANDSCAPE_SETTING) {
        (h, w)
    } else {
        (w, h)
    }
}

const VRML_UNITS: [(&str, f64); 4] = [("m", 1000.0), ("cm", 10.0), ("mm", 1.0), ("in", 25.4)];
const VRML_UNIT_NAMES: [&str; 4] = ["m", "cm", "mm", "in"];

/// Millimetres in one unit of a VRML file.
pub fn vrml_unit(s: &Settings) -> f64 {
    let unit = s.text(VRML_UNIT_SETTING);
    VRML_UNITS
        .iter()
        .find(|(n, _)| *n == unit)
        .map_or(1000.0, |(_, mm)| *mm)
}

/// The size (mm) reference objects of one kind get, or `None` where `on` leaves them out.
pub fn aid_size(s: &Settings, on: &str, size: &str) -> Option<f64> {
    (s.bool(on) && s.dec(size) > 0.0).then(|| s.dec(size))
}

/// The name of a 2D file made of what is called `name` (HDOC-067).
pub fn file_name_2d(s: &Settings, name: &str) -> String {
    format!("{}{name}{}", s.text(PREFIX_SETTING), s.text(SUFFIX_SETTING))
}

pub fn defs() -> Vec<SettingDef> {
    use SettingType::*;
    let def = |path, page, kind, default, label, description| SettingDef {
        path,
        layer: Layer::User,
        kind,
        default,
        label,
        description,
        page,
        indexed: false,
    };
    let t = |s: &str| Value::Text(s.into());
    const IN: &str = "Harness data exchange/Import";
    const OUT: &str = "Harness data exchange/Export";
    vec![
        def(
            DETAIL_SETTING,
            IN,
            Int { min: 1, max: 5 },
            Value::Int(3),
            "Detail of curved surfaces",
            "How finely curved faces of STEP files are divided, 1 coarse to 5 fine (HLIB-069)",
        ),
        def(
            SPLIT_BODIES_SETTING,
            IN,
            Bool,
            Value::Bool(true),
            "Recognize multi-body solids",
            "Several bodies of one part stay apart and are numbered; else they become one body (HLIB-069)",
        ),
        def(
            SURFACES_SETTING,
            IN,
            Bool,
            Value::Bool(true),
            "Import surfaces",
            "Surface models of STEP files are read beside the solids (HLIB-069)",
        ),
        def(
            COORDINATE_SYSTEMS_SETTING,
            IN,
            Bool,
            Value::Bool(false),
            "Import coordinate systems",
            "Named coordinate systems of STEP files become reference objects, which are never exported (HLIB-069)",
        ),
        def(
            COORDINATE_SYSTEM_SIZE_SETTING,
            IN,
            Dec,
            Value::Dec(20.0),
            "Size of imported coordinate systems (mm)",
            "The length of their axes (HLIB-069)",
        ),
        def(
            PLANES_SETTING,
            IN,
            Bool,
            Value::Bool(false),
            "Import planes",
            "Named planes of STEP files become reference objects, which are never exported (HLIB-069)",
        ),
        def(
            PLANE_SIZE_SETTING,
            IN,
            Dec,
            Value::Dec(50.0),
            "Size of imported planes (mm)",
            "The edge they are drawn with, as a plane has none (HLIB-069)",
        ),
        def(
            VRML_UNIT_SETTING,
            IN,
            Choice(&VRML_UNIT_NAMES),
            t(VRML_UNIT_NAMES[0]),
            "Unit of VRML files",
            "The format prescribes metres; some programs write the unit they draw in, and the file does not say so (HLIB-069)",
        ),
        def(
            PRODUCT_SETTING,
            IN,
            Text,
            t("Product"),
            "Name of products without one",
            "Assemblies the file leaves without a name (HLIB-069)",
        ),
        def(
            SOLID_SETTING,
            IN,
            Text,
            t("Solid"),
            "Name of solids without one",
            "Bodies the file leaves without a name (HLIB-069)",
        ),
        def(
            SURFACE_SETTING,
            IN,
            Text,
            t("Surface"),
            "Name of surfaces without one",
            "Surface models the file leaves without a name (HLIB-069)",
        ),
        def(
            KEEP_ORIGINAL_SETTING,
            IN,
            Bool,
            Value::Bool(false),
            "Keep the original file",
            "An imported 3D model keeps the file it came from, to be saved again unchanged (HDOC-067)",
        ),
        def(
            SHARED_SETTING,
            OUT,
            Bool,
            Value::Bool(true),
            "Write repeated geometry once",
            "STEP and glTF files hold a shape that repeats once and refer to it; some programs read only files without references (HDOC-067)",
        ),
        def(
            PATHS_SETTING,
            OUT,
            Choice(&PATHS),
            t(PATHS[0]),
            "Paths in 3D exports",
            "Whether wires, cables, bundles and ducts of a 3D document are exported, each whole or one solid per stretch between its control points (HDOC-067)",
        ),
        def(
            INDEXED_COLORS_SETTING,
            OUT,
            Bool,
            Value::Bool(true),
            "Text colours as indexed colours",
            "DXF and DWG files hold the nearest indexed colour of each text, which older programs can read; off: the exact colour too (HDOC-067, HLIB-069)",
        ),
        def(
            PREFIX_SETTING,
            OUT,
            Text,
            t(""),
            "Prefix of 2D files",
            "Put before the names of drawings exported from nailboards, cable drawings and 2D windows (HDOC-067)",
        ),
        def(
            SUFFIX_SETTING,
            OUT,
            Text,
            t(""),
            "Suffix of 2D files",
            "Put after the names of drawings exported from nailboards, cable drawings and 2D windows (HDOC-067)",
        ),
        def(
            HTML_ENGINE_SETTING,
            OUT,
            Choice(&HTML_ENGINES),
            t(HTML_ENGINES[0]),
            "Drawing of HTML files",
            "WebGL is fast; Canvas 2D also draws where a browser has no 3D graphics, but slowly in large models (HDOC-067)",
        ),
        def(
            INSTRUCTIONS_PAPER_SETTING,
            OUT,
            Choice(&PAPERS),
            t(PAPERS[0]),
            "Paper of work instructions",
            "The size of the pages of work instructions as PDF (HPRJ-068)",
        ),
        def(
            INSTRUCTIONS_LANDSCAPE_SETTING,
            OUT,
            Bool,
            Value::Bool(false),
            "Work instructions in landscape",
            "The pages of work instructions as PDF lie on their long side (HPRJ-068)",
        ),
        def(
            INSTRUCTIONS_PER_PAGE_SETTING,
            OUT,
            Int { min: 1, max: 6 },
            Value::Int(1),
            "Steps on a page",
            "How many steps of a work instruction share a page of the PDF; one with a long text takes pages of its own (HPRJ-068)",
        ),
        def(
            INSTRUCTIONS_BESIDE_SETTING,
            OUT,
            Bool,
            Value::Bool(false),
            "Picture beside the text",
            "The picture of a step stands beside its text, not below it (HPRJ-068)",
        ),
        def(
            INSTRUCTIONS_FONT_SETTING,
            OUT,
            Font,
            t(""),
            "Font of work instructions",
            "The font of work instructions as PDF; it is embedded in the file (HPRJ-068)",
        ),
        def(
            INSTRUCTIONS_SIZE_SETTING,
            OUT,
            Dec,
            Value::Dec(11.0),
            "Text size of work instructions (pt)",
            "The size of the descriptions; headings are larger (HPRJ-068)",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsRegistry;

    #[test]
    fn units_sizes_and_file_names_follow_the_settings() {
        let mut s = Settings::new(SettingsRegistry::standard());
        assert_eq!(vrml_unit(&s), 1000.0);
        s.set(VRML_UNIT_SETTING, Value::Text("in".into())).unwrap();
        assert_eq!(vrml_unit(&s), 25.4);
        let size = |s: &Settings| aid_size(s, PLANES_SETTING, PLANE_SIZE_SETTING);
        assert_eq!(size(&s), None);
        s.set(PLANES_SETTING, Value::Bool(true)).unwrap();
        assert_eq!(size(&s), Some(50.0));
        assert_eq!(file_name_2d(&s, "Board"), "Board");
        s.set(PREFIX_SETTING, Value::Text("NB_".into())).unwrap();
        s.set(SUFFIX_SETTING, Value::Text("_A".into())).unwrap();
        assert_eq!(file_name_2d(&s, "Board"), "NB_Board_A");
    }
}
