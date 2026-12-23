//! Enclosure machining as AutomationML (T8.28, ADR-0142; spec AUTO-036): the machining list
//! of enclosures written as a CAEX instance hierarchy (enclosure, machined items, cut-outs),
//! in a documented layout of our own, not verified against the RiPanel processing centre.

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

/// The AutomationML document of `enclosures` for project `project`.
pub fn machining(project: &str, enclosures: &[Enclosure<'_>]) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!-- Seized Schematic enclosure machining (layout of ADR-0142) -->\n\
         <CAEXFile FileName=\"{}.aml\" SchemaVersion=\"3.0\">\n  \
         <InstanceHierarchy Name=\"{}\">\n",
        esc(project),
        esc(project)
    );
    for e in enclosures {
        out.push_str(&format!(
            "    <InternalElement Name=\"{}\" RefBaseSystemUnitPath=\"Enclosure\">\n",
            esc(&e.name)
        ));
        for f in &e.fields {
            out.push_str(&format!(
                "      <InternalElement Name=\"{}\" RefBaseSystemUnitPath=\"MachinedItem\">\n        \
                 <Attribute Name=\"Width\" Unit=\"mm\"><Value>{}</Value></Attribute>\n        \
                 <Attribute Name=\"Height\" Unit=\"mm\"><Value>{}</Value></Attribute>\n",
                esc(&f.label),
                n(f.size.0),
                n(f.size.1)
            ));
            for (k, feature) in f.features.iter().enumerate() {
                let c = &feature.cutout;
                out.push_str(&format!(
                    "        <InternalElement Name=\"Cutout{}\" RefBaseSystemUnitPath=\"{}\">\n          \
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
    out.push_str("  </InstanceHierarchy>\n</CAEXFile>\n");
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
        };
        let text = machining(
            "P",
            &[Enclosure {
                name: "S1".into(),
                fields: vec![&f],
            }],
        );
        assert_eq!(
            text.matches("RefBaseSystemUnitPath=\"Drill hole\"").count()
                + text.matches("RefBaseSystemUnitPath=\"Drill\"").count(),
            2,
            "{text}"
        );
        assert!(text.contains("<InternalElement Name=\"S1\""));
    }
}
