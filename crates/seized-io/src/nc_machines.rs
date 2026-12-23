//! NC machine files (T8.25, ADR-0140; spec MFG-007, MFG-012, MFG-013): one file per machined
//! field from its plan. The Perforex files are plain text in a documented layout of our own,
//! and the Steinhauer file is ISO G-code. Neither is verified against the machine software
//! (ADR-0140), so a post-processor may stand between them and the machine.

use seized_core::format::Choice;
use seized_core::machining::Field;
use seized_core::nc_machines::{
    self as nc, BcFormat, Decimal, PerforexScheme, Plan, SteinhauerScheme, Work,
};

/// The header of a Perforex file (MFG-011): each machine field with its value.
pub type Header = Vec<(nc::Field, String)>;

/// The centre of the arc from `a` to `b` with DXF bulge `bulge`.
pub fn arc_center(a: (f64, f64), b: (f64, f64), bulge: f64) -> (f64, f64) {
    let sweep = 4.0 * bulge.atan();
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let chord = dx.hypot(dy).max(1e-12);
    let r = chord / (2.0 * (sweep / 2.0).sin());
    let h = r * (sweep / 2.0).cos();
    let (mx, my) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    (mx - h * dy / chord, my + h * dx / chord)
}

/// A name as an upper-case tag: "Main program name" is MAIN_PROGRAM_NAME.
fn tag(name: &str) -> String {
    name.to_uppercase().replace(' ', "_")
}

fn n(x: f64) -> String {
    Decimal::Point.number(x)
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
            Work::Mill {
                contour: v,
                tool,
                fins,
                pierce,
            } => {
                contour += 1;
                out.push_str(&format!(
                    "[CONTOUR {contour}]\nNAME={name}_{contour}\nTOOL={tool}\n"
                ));
                if let Some(p) = pierce {
                    out.push_str(&format!("PIERCE={},{}\n", n(p.0), n(p.1)));
                }
                for (x, y, b) in v {
                    out.push_str(&format!("V {},{},{}\n", n(*x), n(*y), n(*b)));
                }
                for f in fins {
                    out.push_str(&format!(
                        "FIN {},{},{}{}\n",
                        n(f.0),
                        n(f.1),
                        n(s.fins.width),
                        if laser {
                            format!(",{}", n(s.fins.height))
                        } else {
                            String::new()
                        }
                    ));
                }
                out.push_str("[END]\n");
            }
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
    for w in &plan.work {
        match w {
            Work::Drill { at, tool: t, .. } | Work::Thread { at, tool: t, .. } => {
                change(&mut out, *t);
                let (zh, zl) = tool(*t).map_or((5.0, -5.0), |t| (t.z_high, t.z_low[1]));
                let cycle = if matches!(w, Work::Thread { .. }) {
                    "G84"
                } else {
                    "G81"
                };
                out.push_str(&format!(
                    "{cycle} X{} Y{} Z{} R{}\nG80\n",
                    n(at.0),
                    n(at.1),
                    n(zl),
                    n(zh)
                ));
            }
            Work::Program { at, name } => {
                out.push_str(&format!("G00 X{} Y{}\nL {name}\n", n(at.0), n(at.1)))
            }
            Work::Mill {
                contour,
                tool: t,
                fins,
                ..
            } => {
                change(&mut out, *t);
                let (zh, zl) = tool(*t).map_or((5.0, -4.0), |t| (t.z_high, t.z_low[0]));
                let Some(first) = contour.first() else {
                    continue;
                };
                for f in fins {
                    out.push_str(&format!(
                        "; FIN X{} Y{} W{}\n",
                        n(f.0),
                        n(f.1),
                        n(s.fins.width)
                    ));
                }
                out.push_str(&format!(
                    "G00 X{} Y{} Z{}\nG01 Z{}\n",
                    n(first.0),
                    n(first.1),
                    n(zh),
                    n(zl)
                ));
                for k in 0..contour.len() {
                    let (x, y, b) = contour[k];
                    let (nx, ny, _) = contour[(k + 1) % contour.len()];
                    if b.abs() < 1e-12 {
                        out.push_str(&format!("G01 X{} Y{}\n", n(nx), n(ny)));
                    } else {
                        let c = arc_center((x, y), (nx, ny), b);
                        out.push_str(&format!(
                            "{} X{} Y{} I{} J{}\n",
                            if b > 0.0 { "G03" } else { "G02" },
                            n(nx),
                            n(ny),
                            n(c.0 - x),
                            n(c.1 - y)
                        ));
                    }
                }
                out.push_str(&format!("G00 Z{}\n", n(zh)));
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
        assert_eq!(text.matches("; FIN").count(), 6, "{text}");
    }

    #[test]
    fn a_perforex_lc_file_has_its_pierce_points() {
        // MFG-012 AC: the pierce points 3 mm inside the contour.
        let mut s = PerforexScheme::lc();
        s.laser = Some(3.0);
        let f = field();
        let p = plan(&f.features, &s.rules(), &mut |_| None);
        let header = vec![(nc::Field::MainProgramName, "P".to_string())];
        let text = String::from_utf8(perforex(&f, &p, &s, &header, 0)).unwrap();
        // The rectangle's first edge runs along y = 140 from x = 150 to 450: pierce at
        // (300, 143).
        assert!(text.contains("PIERCE=300,143"), "{text}");
        assert!(text.contains("MAIN_PROGRAM_NAME=P"));
        assert!(text.contains("NAME=LC_MP1"));
    }

    #[test]
    fn arc_centres_from_bulges() {
        // A half circle from (-5, 0) to (5, 0) counter-clockwise: centre at the origin.
        let c = arc_center((-5.0, 0.0), (5.0, 0.0), 1.0);
        assert!(c.0.abs() < 1e-9 && c.1.abs() < 1e-9, "{c:?}");
    }
}
