//! Bending files (T8.27 part 2, ADR-0141; spec MFG-032, MFG-047): the copper NC XML of one
//! rail and the pipe-bending XML of one pipe, in documented layouts of our own (not
//! verified against the machines' software, ADR-0141).

use seized_core::bending_export::{CopperItem, PipeItem, round};
use seized_core::format::Choice;

/// `s` with XML's special characters escaped.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn n(x: f64) -> String {
    seized_core::nc_machines::Decimal::Point.number(x)
}

/// The copper NC XML of `item` (MFG-032): software and project, material, dimensions, the
/// unfolded length, the bendings in order and the punchings.
pub fn copper_xml(item: &CopperItem, project: &str) -> Vec<u8> {
    let u = &item.unfold;
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!-- Seized Schematic copper NC export (layout of ADR-0141) -->\n\
         <CopperItem software=\"{} {}\" project=\"{}\" name=\"{}\">\n  \
         <Material>{}</Material>\n  \
         <Rail width=\"{}\" thickness=\"{}\" length=\"{}\"/>\n  <Bendings>\n",
        seized_core::APP_NAME,
        env!("CARGO_PKG_VERSION"),
        esc(project),
        esc(&item.name),
        esc(&item.material),
        n(item.width),
        n(item.thickness),
        n(u.length)
    );
    for b in &u.bends {
        out.push_str(&format!(
            "    <Bending position=\"{}\" angle=\"{}\" radius=\"{}\" direction=\"{}\" style=\"{}\"/>\n",
            n(b.at),
            n(b.angle.abs()),
            n(b.radius),
            if b.angle >= 0.0 { "up" } else { "down" },
            if b.edgewise { "edgewise" } else { "flat" }
        ));
    }
    out.push_str("  </Bendings>\n  <Punchings>\n");
    for c in &item.punchings {
        let dims: Vec<String> = c.dimensions.iter().map(|d| n(*d)).collect();
        out.push_str(&format!(
            "    <Punching type=\"{}\" x=\"{}\" y=\"{}\" angle=\"{}\" d1=\"{}\" d2=\"{}\" d3=\"{}\"{}/>\n",
            esc(c.kind.name()),
            n(c.at.0),
            n(c.at.1),
            n(if round(c) { 0.0 } else { c.angle }),
            dims[0],
            dims[1],
            dims[2],
            if c.outline.is_empty() {
                String::new()
            } else {
                format!(" outline=\"{}\"", esc(&c.outline))
            }
        ));
    }
    out.push_str("  </Punchings>\n</CopperItem>\n");
    out.into_bytes()
}

/// The pipe-bending XML of `pipe` (MFG-047): its part's diameter and wall thickness, its
/// points and each elbow's radius; the
/// machine's software computes the sawing length and the bend data.
pub fn pipe_xml(pipe: &PipeItem, project: &str) -> Vec<u8> {
    let measure = |name: &str, v: Option<f64>| {
        v.map_or_else(String::new, |v| format!(" {name}=\"{}\"", n(v)))
    };
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!-- Seized Schematic pipe-bending export (layout of ADR-0141) -->\n\
         <Pipe software=\"{} {}\" project=\"{}\" name=\"{}\"{}{}>\n  <Points>\n",
        seized_core::APP_NAME,
        env!("CARGO_PKG_VERSION"),
        esc(project),
        esc(&pipe.name),
        measure("diameter", pipe.diameter),
        measure("wallThickness", pipe.wall)
    );
    for p in &pipe.points {
        out.push_str(&format!(
            "    <Point x=\"{}\" y=\"{}\" z=\"{}\"/>\n",
            n(p.x),
            n(p.y),
            n(p.z)
        ));
    }
    out.push_str("  </Points>\n  <Elbows>\n");
    for (k, r) in pipe.radii.iter().enumerate() {
        out.push_str(&format!(
            "    <Elbow point=\"{}\" radius=\"{}\"/>\n",
            k + 2,
            n(*r)
        ));
    }
    out.push_str("  </Elbows>\n</Pipe>\n");
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::bending::{Unfold, UnfoldBend};
    use seized_core::drilling::{Cutout, DrillType, Subtype};
    use seized_geom::view3d::v3;

    #[test]
    fn copper_and_pipe_files() {
        let item = CopperItem {
            name: "W1 <A>".into(),
            material: "Cu".into(),
            width: 30.0,
            thickness: 5.0,
            unfold: Unfold {
                length: 482.5,
                width: 30.0,
                bends: vec![UnfoldBend {
                    at: 200.0,
                    extents: (190.0, 210.0),
                    note: "UP 90° R10".into(),
                    angle: 90.0,
                    radius: 10.0,
                    edgewise: false,
                }],
                cutouts: Vec::new(),
            },
            punchings: vec![Cutout {
                kind: DrillType::Drill,
                subtype: Subtype::Square,
                at: (50.0, 15.0),
                angle: 0.0,
                dimensions: [13.0, 0.0, 0.0],
                outline: String::new(),
                always: false,
            }],
        };
        let text = String::from_utf8(copper_xml(&item, "P")).unwrap();
        assert!(text.contains("name=\"W1 &lt;A&gt;\""), "{text}");
        assert!(text.contains("<Bending position=\"200\" angle=\"90\" radius=\"10\""));
        assert_eq!(text.matches("<Punching ").count(), 1);
        let pipe = PipeItem {
            name: "Pipe 1".into(),
            points: vec![v3(0.0, 0.0, 0.0), v3(100.0, 0.0, 0.0), v3(100.0, 50.0, 0.0)],
            radii: vec![20.0],
            diameter: Some(12.0),
            wall: None,
        };
        let text = String::from_utf8(pipe_xml(&pipe, "P")).unwrap();
        assert_eq!(text.matches("<Point ").count(), 3);
        assert!(text.contains("name=\"Pipe 1\" diameter=\"12\">"), "{text}");
        assert!(text.contains("<Elbow point=\"2\" radius=\"20\"/>"));
    }
}
