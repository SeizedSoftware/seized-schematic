//! NC machine files (T8.25, ADR-0140; spec MFG-007, MFG-012, MFG-013): one file per machined
//! field from its plan. The Perforex files are plain text in a documented layout of our own,
//! and the Steinhauer file is ISO G-code. Neither is verified against the machine software
//! (ADR-0140), so a post-processor may stand between them and the machine.

use std::collections::BTreeMap;

use seized_core::format::Choice;
use seized_core::machining::{Field, Vertex};
use seized_core::milling::Step;
use seized_core::nc_machines::{
    self as nc, BcFormat, Decimal, PerforexScheme, Plan, SteinhauerScheme, Work,
};
use seized_geom::{Point, pt};

/// The header of a Perforex file (MFG-011): each machine field with its value.
pub type Header = Vec<(nc::Field, String)>;

/// A name as an upper-case tag: "Main program name" is MAIN_PROGRAM_NAME.
fn tag(name: &str) -> String {
    name.to_uppercase().replace(' ', "_")
}

fn n(x: f64) -> String {
    Decimal::Point.number(x)
}

fn vertices(out: &mut String, v: &[Vertex]) {
    for (x, y, b) in v {
        out.push_str(&format!("V {},{},{}\n", n(*x), n(*y), n(*b)));
    }
}

/// A Perforex BC / LC file of `field` (MFG-007, MFG-012): its header fields, the material
/// number, the tools, then the part: a length-variable item's cut length (Secarex), or the
/// field's drill holes, threads, contours with fins and pierce points, and program calls.
pub fn perforex(
    field: &Field,
    plan: &Plan,
    s: &PerforexScheme,
    header: &Header,
    material: usize,
) -> Vec<u8> {
    let laser = s.laser.is_some();
    let mut out = String::new();
    let family = if laser {
        "Perforex LC / Secarex"
    } else {
        "Perforex BC / Secarex"
    };
    out.push_str(&format!(
        "; Seized Schematic NC export, {family} (layout of ADR-0140)\n[HEADER]\nFORMAT={}\n",
        s.format().name()
    ));
    for (f, v) in header {
        out.push_str(&format!("{}={v}\n", tag(f.name())));
    }
    out.push_str(&format!(
        "MATERIAL={}\nMATERIAL_NAME={}\n",
        material + 1,
        s.materials.get(material).map_or("", String::as_str)
    ));
    if let Some(d) = s.laser {
        out.push_str(&format!("START_HOLE_DISTANCE={}\n", n(d)));
    }
    out.push_str("[TOOLS]\n");
    for t in &s.tools {
        out.push_str(&format!(
            "T{}={} D{} ZH{} ZL{}/{} PILOT{}{}\n",
            t.number,
            tag(t.kind().name()),
            n(t.diameter),
            n(t.z_high),
            n(t.z_low[0]),
            n(t.z_low[1]),
            t.pilot,
            if t.active { "" } else { " INACTIVE" }
        ));
    }
    let name = format!("{}{}", s.prefix, field.label);
    out.push_str(&format!(
        "[PART]\nNAME={name}\nSIZE={},{}\n",
        n(field.size.0),
        n(field.size.1)
    ));
    if field.surface.is_none() {
        // Secarex cuts length-variable items to length, without hole coordinates.
        out.push_str(&format!("[CUT]\nLENGTH={}\n", n(field.size.0)));
        return out.into_bytes();
    }
    if !laser {
        // P3D-021: the processing centres keep off these.
        for [x, y, w, h] in &field.restricted {
            out.push_str(&format!(
                "KEEP_OFF {},{},{},{}\n",
                n(*x),
                n(*y),
                n(*w),
                n(*h)
            ));
        }
    }
    let mut contour = 0;
    for w in &plan.work {
        match w {
            Work::Drill { at, diameter, tool } => out.push_str(&format!(
                "DRILL T{tool} X{} Y{} D{}\n",
                n(at.0),
                n(at.1),
                n(*diameter)
            )),
            Work::Thread { at, diameter, tool } => out.push_str(&format!(
                "THREAD T{tool} X{} Y{} M{}\n",
                n(at.0),
                n(at.1),
                n(*diameter)
            )),
            Work::Program { at, name } => {
                out.push_str(&format!("CALL {name} X{} Y{}\n", n(at.0), n(at.1)))
            }
            Work::Mill(m) => {
                contour += 1;
                out.push_str(&format!(
                    "[CONTOUR {contour}]\nNAME={name}_{contour}\nTOOL={}\n",
                    m.tool
                ));
                if let Some(p) = m.pierce {
                    out.push_str(&format!("PIERCE={},{}\n", n(p.0), n(p.1)));
                }
                out.push_str(&format!("START={},{}\n", n(m.start.0), n(m.start.1)));
                vertices(&mut out, &m.contour);
                for f in &m.fins {
                    out.push_str(&format!(
                        "FIN {},{},{}{}\n",
                        n(f.at.x),
                        n(f.at.y),
                        n(f.width),
                        if laser {
                            format!(",{}", n(s.fins.height))
                        } else {
                            String::new()
                        }
                    ));
                }
                if s.fins.rework.as_ref().is_some_and(|r| r.m50) && !m.fins.is_empty() {
                    out.push_str("M50\n");
                }
                out.push_str("[END]\n");
            }
        }
    }
    let rework = s.fins.rework.as_ref().filter(|r| !r.integrated);
    if let Some(r) = rework.filter(|_| !plan.rework.is_empty()) {
        // MFG-010: the second program goes along the exact contours, only where fins stood.
        out.push_str(&format!(
            "[PART]\nNAME={name}{}\nSIZE={},{}\n",
            r.suffix,
            n(field.size.0),
            n(field.size.1)
        ));
        for w in &plan.rework {
            let k = w.of + 1;
            out.push_str(&format!(
                "[CONTOUR {k}]\nNAME={name}_{k}{}\nTOOL={}\n",
                r.suffix, w.tool
            ));
            vertices(&mut out, &w.contour);
            for (a, b) in &w.places {
                out.push_str(&format!(
                    "TRACE {},{} {},{}\n",
                    n(a.0),
                    n(a.1),
                    n(b.0),
                    n(b.1)
                ));
            }
            out.push_str("[END]\n");
        }
    }
    // DOS machine software reads 8-bit text; anything else is written as UTF-8.
    if s.format() == BcFormat::Dos {
        return out
            .chars()
            .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
            .collect();
    }
    out.into_bytes()
}

/// A Steinhauer CNC file of `field` (MFG-013): ISO G-code, numbers with the scheme's decimal
/// separator; holes as G81 cycles, contours as G01/G02/G03 at Z low 1 with fins as comments,
/// program replacements as L calls.
pub fn steinhauer(field: &Field, plan: &Plan, s: &SteinhauerScheme) -> Vec<u8> {
    let d = s.decimal();
    let n = |x: f64| d.number(x);
    let tool = |no: u32| s.tools.iter().find(|t| t.number == no);
    let mut out = format!(
        "; Seized Schematic CNC export, Steinhauer (layout of ADR-0140)\n; FIELD {} {} x {}\nG90 G71\n",
        field.label,
        n(field.size.0),
        n(field.size.1)
    );
    let mut current = 0u32;
    let mut change = |out: &mut String, no: u32| {
        if no != current && no != 0 {
            out.push_str(&format!("T{no} M6\n"));
            current = no;
        }
    };
    let heights = |no: u32| tool(no).map_or((5.0, [-4.0, -5.0]), |t| (t.z_high, t.z_low));
    // MFG-008: each cutter goes to its two depths by turns, which wears it evenly.
    let mut contours: BTreeMap<u32, usize> = BTreeMap::new();
    let xy = |p: Point| format!("X{} Y{}", n(p.x), n(p.y));
    for w in &plan.work {
        match w {
            Work::Drill { at, tool: t, .. } | Work::Thread { at, tool: t, .. } => {
                change(&mut out, *t);
                let (zh, zl) = heights(*t);
                let cycle = if matches!(w, Work::Thread { .. }) {
                    "G84"
                } else {
                    "G81"
                };
                out.push_str(&format!(
                    "{cycle} {} Z{} R{}\nG80\n",
                    xy(pt(at.0, at.1)),
                    n(zl[1]),
                    n(zh)
                ));
            }
            Work::Program { at, name } => {
                out.push_str(&format!("G00 {}\nL {name}\n", xy(pt(at.0, at.1))))
            }
            Work::Mill(m) => {
                if let Some((t, holes)) = &m.pilots {
                    change(&mut out, *t);
                    let (zh, zl) = heights(*t);
                    for h in holes {
                        let at = xy(pt(h.0, h.1));
                        out.push_str(&format!("G81 {at} Z{} R{}\n", n(zl[1]), n(zh)));
                    }
                    out.push_str("G80\n");
                }
                change(&mut out, m.tool);
                let (zh, zl) = heights(m.tool);
                let nth = contours.entry(m.tool).or_default();
                let zl = zl[*nth % 2];
                *nth += 1;
                let mut at = pt(0.0, 0.0);
                for step in &m.path {
                    match *step {
                        Step::Plunge(p) => {
                            out.push_str(&format!("G00 {} Z{}\nG01 Z{}\n", xy(p), n(zh), n(zl)));
                            at = p;
                        }
                        Step::Line(p) => {
                            out.push_str(&format!("G01 {}\n", xy(p)));
                            at = p;
                        }
                        Step::Arc { to, center, ccw } => {
                            let g = if ccw { "G03" } else { "G02" };
                            let c = center - at;
                            out.push_str(&format!("{g} {} I{} J{}\n", xy(to), n(c.x), n(c.y)));
                            at = to;
                        }
                        Step::Lift(p) => {
                            out.push_str(&format!(
                                "G00 Z{}\nG00 {}\nG01 Z{}\n",
                                n(zh),
                                xy(p),
                                n(zl)
                            ));
                            at = p;
                        }
                        Step::Retract(_) => out.push_str(&format!("G00 Z{}\n", n(zh))),
                    }
                }
            }
        }
    }
    out.push_str("M30\n");
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::drilling::{Cutout, DrillType, Subtype};
    use seized_core::machining::Feature;
    use seized_core::nc_machines::{Decimal, plan};

    fn field() -> Field {
        let f = |kind, at, d| Feature {
            cutout: Cutout {
                kind,
                subtype: Subtype::Square,
                at,
                angle: 0.0,
                dimensions: d,
                outline: String::new(),
                always: false,
            },
            item: None,
            mirrored: false,
        };
        Field {
            item: seized_core::object::ObjectId::new(),
            surface: Some(seized_core::object::ObjectId::new()),
            label: "MP1".into(),
            size: (600.0, 400.0),
            features: vec![
                f(DrillType::Drill, (12.5, 20.0), [5.0, 0.0, 0.0]),
                f(DrillType::Rectangle, (300.0, 200.0), [300.0, 120.0, 0.0]),
            ],
            ..Field::default()
        }
    }

    #[test]
    fn steinhauer_writes_its_decimal_separator() {
        // MFG-013 AC: "decimal comma" writes 12,5.
        let s = SteinhauerScheme {
            decimal: Decimal::Comma.code(),
            ..SteinhauerScheme::default()
        };
        let f = field();
        let p = plan(&f.features, &s.rules(), &mut |_| None);
        let text = String::from_utf8(steinhauer(&f, &p, &s)).unwrap();
        assert!(text.contains("X12,5"), "{text}");
        assert!(text.contains("G81") && text.contains("G01") && text.ends_with("M30\n"));
        // Down once at the start and once behind each of the six fins.
        assert_eq!(text.matches("G01 Z").count(), 7, "{text}");
    }

    #[test]
    fn a_perforex_lc_file_has_its_pierce_points() {
        // MFG-012 AC: the pierce points 3 mm inside the contour.
        let mut s = PerforexScheme::lc();
        s.laser = Some(3.0);
        let f = field();
        let p = plan(&f.features, &s.rules(0), &mut |_| None);
        let header = vec![(nc::Field::MainProgramName, "P".to_string())];
        let text = String::from_utf8(perforex(&f, &p, &s, &header, 0)).unwrap();
        // The rectangle's first edge runs along y = 140 from x = 150 to 450: pierce at
        // (300, 143).
        assert!(text.contains("PIERCE=300,143"), "{text}");
        assert!(text.contains("MAIN_PROGRAM_NAME=P"));
        assert!(text.contains("NAME=LC_MP1"));
    }

    #[test]
    fn steinhauer_mills_inside_the_edge_and_leaves_the_fins() {
        // MFG-006, MFG-008, MFG-010, ADR-0251: the 6 mm cutter's middle runs 3 mm inside,
        // 1 mm stays at each fin, and the second contour goes to the other depth.
        let mut f = field();
        f.features.push(f.features[1].clone());
        let s = SteinhauerScheme::default();
        let p = plan(&f.features, &s.rules(), &mut |_| None);
        let text = String::from_utf8(steinhauer(&f, &p, &s)).unwrap();
        // The lower edge lies at y = 140, from 150 to 450, with fins at 250 and 350.
        assert!(
            text.contains(
                "G00 X200 Y143 Z6\nG01 Z-4\nG01 X246.5 Y143\nG00 Z6\nG00 X253.5 Y143\nG01 Z-4"
            ),
            "{text}"
        );
        assert!(text.contains("G01 X447 Y143\nG01 X447"), "{text}");
        assert_eq!(
            text.matches("G01 Z-7").count(),
            text.matches("G01 Z-4").count()
        );
        // Six fins: seven times down for each contour.
        assert_eq!(text.matches("G01 Z").count(), 14, "{text}");
    }

    #[test]
    fn perforex_reworks_fins_and_keeps_off_restricted_areas() {
        // MFG-010, P3D-021.
        let mut f = field();
        f.restricted.push([10.0, 20.0, 30.0, 40.0]);
        let mut s = PerforexScheme::bc();
        s.fins.rework = Some(nc::Rework::default());
        let write = |s: &PerforexScheme| {
            let p = plan(&f.features, &s.rules(0), &mut |_| None);
            String::from_utf8(perforex(&f, &p, s, &Vec::new(), 0)).unwrap()
        };
        let text = write(&s);
        assert!(text.contains("KEEP_OFF 10,20,30,40"), "{text}");
        assert!(text.contains("[PART]\nNAME=BC_MP1_NA\n"), "{text}");
        assert!(text.contains("NAME=BC_MP1_1_NA\nTOOL=2\n"), "{text}");
        assert_eq!(text.matches("TRACE ").count(), 6);
        if let Some(r) = &mut s.fins.rework {
            (r.m50, r.integrated) = (true, true);
        }
        let text = write(&s);
        assert!(text.contains("M50\n") && !text.contains("MP1_NA"), "{text}");
    }
}
