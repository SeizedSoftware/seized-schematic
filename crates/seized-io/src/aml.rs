//! Enclosure machining as AutomationML (T8.28, ADR-0142; spec AUTO-036): the machining list
//! of enclosures written as a CAEX instance hierarchy (enclosure, machined items, cut-outs),
//! in a documented layout of our own, valid CAEX 2.15 but not verified against the RiPanel processing centre.

use seized_core::drilling::DrillType;
use seized_core::format::Choice;
use seized_core::machining::Field;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn n(x: f64) -> String {
    seized_core::nc_machines::Decimal::Point.number(x)
}

/// One enclosure with its machined fields.
pub struct Enclosure<'a> {
    pub name: String,
    pub fields: Vec<&'a Field>,
}

/// The start of a CAEX 2.15 file for project `project` written at `now` (seconds since the Unix
/// epoch), up to the end of what AutomationML asks to be told about its writer.
pub(crate) fn opening(project: &str, project_id: Option<&str>, now: i64) -> String {
    let (y, m, d, h, min, s) = seized_core::datetime::utc(now);
    let program = env!("CARGO_PKG_VERSION");
    let title = esc(project);
    let id = project_id.map_or_else(String::new, |id| {
        format!("  <WriterProjectID>{}</WriterProjectID>\n    ", esc(id))
    });
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <CAEXFile xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
         xsi:noNamespaceSchemaLocation=\"CAEX_ClassModel_V2.15.xsd\" \
         FileName=\"{title}.aml\" SchemaVersion=\"2.15\">\n  \
         <AdditionalInformation>\n    <WriterHeader>\n      \
         <WriterName>Seized Schematic</WriterName>\n      \
         <WriterID>SeizedSchematic</WriterID>\n      \
         <WriterVendor>Seized Software</WriterVendor>\n      \
         <WriterVendorURL>https://seizedsoftware.com</WriterVendorURL>\n      \
         <WriterVersion>{program}</WriterVersion>\n      \
         <WriterRelease>{program}</WriterRelease>\n      \
         <LastWritingDateTime>{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}Z</LastWritingDateTime>\n      \
         <WriterProjectTitle>{title}</WriterProjectTitle>\n    {id}\
         </WriterHeader>\n  </AdditionalInformation>\n  \
         <AdditionalInformation AutomationMLVersion=\"2.0\"/>\n"
    )
}

/// The library of the classes the machining file's elements refer to.
const LIBRARY: &str = "SeizedSchematicMachining";

/// The AutomationML document of `enclosures` for project `project`, written at `now`.
pub fn machining(project: &str, enclosures: &[Enclosure<'_>], now: i64) -> String {
    let mut out = opening(project, None, now);
    out.push_str(&format!(
        "  <InstanceHierarchy Name=\"{}\">\n",
        esc(project)
    ));
    for e in enclosures {
        out.push_str(&format!(
            "    <InternalElement Name=\"{}\" RefBaseSystemUnitPath=\"{LIBRARY}/Enclosure\">\n",
            esc(&e.name)
        ));
        for f in &e.fields {
            out.push_str(&format!(
                "      <InternalElement Name=\"{}\" RefBaseSystemUnitPath=\"{LIBRARY}/MachinedItem\">\n        \
                 <Attribute Name=\"Width\" Unit=\"mm\"><Value>{}</Value></Attribute>\n        \
                 <Attribute Name=\"Height\" Unit=\"mm\"><Value>{}</Value></Attribute>\n",
                esc(&f.label),
                n(f.size.0),
                n(f.size.1)
            ));
            for (k, feature) in f.features.iter().enumerate() {
                let c = &feature.cutout;
                out.push_str(&format!(
                    "        <InternalElement Name=\"Cutout{}\" RefBaseSystemUnitPath=\"{LIBRARY}/{}\">\n          \
                     <Attribute Name=\"X\" Unit=\"mm\"><Value>{}</Value></Attribute>\n          \
                     <Attribute Name=\"Y\" Unit=\"mm\"><Value>{}</Value></Attribute>\n          \
                     <Attribute Name=\"Angle\" Unit=\"deg\"><Value>{}</Value></Attribute>\n",
                    k + 1,
                    esc(c.kind.name()),
                    n(c.at.0),
                    n(c.at.1),
                    n(c.angle)
                ));
                for (d, v) in ["Dimension1", "Dimension2", "Dimension3"]
                    .iter()
                    .zip(c.dimensions)
                    .filter(|(_, v)| *v != 0.0)
                {
                    out.push_str(&format!(
                        "          <Attribute Name=\"{d}\" Unit=\"mm\"><Value>{}</Value></Attribute>\n",
                        n(v)
                    ));
                }
                out.push_str("        </InternalElement>\n");
            }
            out.push_str("      </InternalElement>\n");
        }
        out.push_str("    </InternalElement>\n");
    }
    out.push_str(&format!(
        "  </InstanceHierarchy>\n  <SystemUnitClassLib Name=\"{LIBRARY}\">\n"
    ));
    for class in ["Enclosure", "MachinedItem"]
        .into_iter()
        .chain(DrillType::ALL.iter().map(|t| t.name()))
    {
        out.push_str(&format!("    <SystemUnitClass Name=\"{}\"/>\n", esc(class)));
    }
    out.push_str("  </SystemUnitClassLib>\n</CAEXFile>\n");
    out
}

/// The library of the classes of a package's placement files.
const PLACEMENTS: &str = "SeizedSchematicPlacements";

/// The AutomationML document of the items placed in layout space `space` of project
/// `project` (MFG-020), written at `now`: an element per item with its standard `Frame`
/// (metres, and degrees about the fixed axes X, then Y, then Z) in the layout space.
pub fn placements(
    project: &str,
    space: &str,
    items: &[seized_core::production_package::Placement],
    now: i64,
) -> String {
    let mut out = opening(project, None, now);
    out.push_str(&format!("  <InstanceHierarchy Name=\"{}\">\n", esc(space)));
    for p in items {
        out.push_str(&format!(
            "    <InternalElement Name=\"{}\" ID=\"{}\" RefBaseSystemUnitPath=\"{PLACEMENTS}/Placement\">\n",
            esc(&p.name),
            p.id
        ));
        for (name, value) in [
            ("DeviceTag", &p.device_tag),
            ("PartNumber", &p.part),
            ("FunctionDefinition", &p.definition),
        ] {
            if !value.is_empty() {
                out.push_str(&format!(
                    "      <Attribute Name=\"{name}\" AttributeDataType=\"xs:string\"><Value>{}</Value></Attribute>\n",
                    esc(value)
                ));
            }
        }
        if p.length > 0.0 {
            out.push_str(&format!(
                "      <Attribute Name=\"Length\" AttributeDataType=\"xs:double\" Unit=\"mm\"><Value>{}</Value></Attribute>\n",
                n(p.length)
            ));
        }
        let t = p.at.translation;
        let [rx, ry, rz] = p.at.rotation.to_xyz();
        out.push_str("      <Attribute Name=\"Frame\">\n");
        for (name, unit, v) in [
            ("x", "m", t.x / 1000.0),
            ("y", "m", t.y / 1000.0),
            ("z", "m", t.z / 1000.0),
            ("rx", "deg", rx),
            ("ry", "deg", ry),
            ("rz", "deg", rz),
        ] {
            // Millionths: a micrometre, and no "-0".
            let v = (v * 1e6).round() / 1e6 + 0.0;
            out.push_str(&format!(
                "        <Attribute Name=\"{name}\" AttributeDataType=\"xs:double\" Unit=\"{unit}\"><Value>{v}</Value></Attribute>\n"
            ));
        }
        out.push_str("      </Attribute>\n    </InternalElement>\n");
    }
    out.push_str(&format!(
        "  </InstanceHierarchy>\n  <SystemUnitClassLib Name=\"{PLACEMENTS}\">\n    \
         <SystemUnitClass Name=\"Placement\"/>\n  </SystemUnitClassLib>\n</CAEXFile>\n"
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::drilling::{Cutout, DrillType, Subtype};
    use seized_core::machining::Feature;

    #[test]
    fn an_enclosure_with_a_field_and_two_cut_outs() {
        let f = Field {
            item: seized_core::object::ObjectId::new(),
            surface: None,
            label: "MP1".into(),
            size: (600.0, 400.0),
            features: [10.0, 20.0]
                .into_iter()
                .map(|x| Feature {
                    cutout: Cutout {
                        kind: DrillType::Drill,
                        subtype: Subtype::Square,
                        at: (x, 5.0),
                        angle: 0.0,
                        dimensions: [6.0, 0.0, 0.0],
                        outline: String::new(),
                        always: false,
                    },
                    item: None,
                    mirrored: false,
                })
                .collect(),
            ..Field::default()
        };
        let text = machining(
            "P",
            &[Enclosure {
                name: "S1".into(),
                fields: vec![&f],
            }],
            1_793_000_000,
        );
        assert_eq!(
            text.matches("RefBaseSystemUnitPath=\"SeizedSchematicMachining/Drill hole\"")
                .count(),
            2,
            "{text}"
        );
        assert!(text.contains("<InternalElement Name=\"S1\""));
    }
}
