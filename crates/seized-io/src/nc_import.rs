//! Drilling patterns and outlines from machine NC files (T8.22, ADR-0125; spec MFG-036):
//! Perforex and Secarex programs read as ISO/DIN 66025: rapid and linear moves, arcs with
//! centre offsets and drill cycles. A milled closed contour becomes an NC outline with a
//! record for the machine; drill cycles alone are an item's drilling pattern.

use seized_core::outline::{self, Approach, Element, Kind, NcRecord, Outline};
use seized_geom::{Point, pt};

/// What a program holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Program {
    /// The milled elements, in program order.
    pub elements: Vec<Element>,
    /// Drill cycles: position and diameter.
    pub drills: Vec<(Point, f64)>,
    /// Where milling first plunges: the end of the rapid move before the first cut.
    pub plunge: Option<Point>,
    /// The tool diameter last set (`D`).
    pub tool: f64,
}

fn words(line: &str) -> Vec<(char, f64)> {
    // Comments in parentheses or after `;` are dropped.
    let mut text = String::new();
    let mut depth = 0;
    for ch in line.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ';' if depth == 0 => break,
            c if depth == 0 => text.push(c),
            _ => {}
        }
    }
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_ascii_alphabetic() {
            continue;
        }
        let mut num = String::new();
        while let Some(&d) = chars.peek() {
            if d.is_ascii_digit() || d == '.' || d == '-' || d == '+' || d == ',' {
                num.push(if d == ',' { '.' } else { d });
                chars.next();
            } else {
                break;
            }
        }
        if let Ok(v) = num.parse::<f64>() {
            out.push((c.to_ascii_uppercase(), v));
        }
    }
    out
}

/// Reads `text` as a DIN 66025 program (MFG-036).
pub fn parse(text: &str) -> Result<Program, String> {
    let mut p = Program::default();
    let (mut at, mut motion) = (Point::ORIGIN, 0u32);
    let mut cutting = false;
    // A drill cycle stays active until G80 or a motion (DIN 66025: modal).
    let mut drill = false;
    for (n, line) in text.lines().enumerate() {
        let w = words(line);
        if w.is_empty() {
            continue;
        }
        let get = |c: char| w.iter().find(|(k, _)| *k == c).map(|(_, v)| *v);
        if let Some(d) = get('D') {
            p.tool = d;
        }
        for (k, v) in &w {
            if *k == 'G' {
                match *v as u32 {
                    g @ 0..=3 => {
                        motion = g;
                        drill = false;
                    }
                    81..=89 => drill = true,
                    80 => drill = false,
                    _ => {}
                }
            }
        }
        let has_xy = get('X').is_some() || get('Y').is_some();
        if !has_xy {
            continue;
        }
        let to = pt(get('X').unwrap_or(at.x), get('Y').unwrap_or(at.y));
        if drill {
            if p.tool <= 0.0 {
                return Err(format!(
                    "Line {}: a drill cycle without a tool diameter D",
                    n + 1
                ));
            }
            p.drills.push((to, p.tool));
            at = to;
            continue;
        }
        match motion {
            0 => cutting = false,
            1 => {
                if !cutting {
                    p.plunge.get_or_insert(at);
                    cutting = true;
                }
                p.elements.push(Element::Line { a: at, b: to });
            }
            2 | 3 => {
                let (i, j) = (get('I').unwrap_or(0.0), get('J').unwrap_or(0.0));
                if i == 0.0 && j == 0.0 {
                    return Err(format!("Line {}: an arc without I or J", n + 1));
                }
                if !cutting {
                    p.plunge.get_or_insert(at);
                    cutting = true;
                }
                let center = pt(at.x + i, at.y + j);
                let radius = center.distance(at);
                let (a0, a1) = ((at - center).angle(), (to - center).angle());
                // G3 runs counter-clockwise from the start; G2 clockwise, the same arc
                // counter-clockwise from the end.
                let (start, end) = if motion == 3 { (a0, a1) } else { (a1, a0) };
                p.elements.push(Element::Arc {
                    center,
                    radius,
                    start,
                    end,
                });
            }
            _ => {}
        }
        at = to;
    }
    Ok(p)
}

/// What an imported file becomes (MFG-036).
#[derive(Debug, Clone, PartialEq)]
pub enum Imported {
    /// An outline file: an NC outline, its record attached unless refused (the reason).
    Outline(Outline, Option<String>),
    /// An item file: its drilling pattern's holes.
    Holes(Vec<(Point, f64)>),
}

/// The outline or drilling pattern program `p` stands for, with an NC record for
/// `machine` attached to an outline when its plunge point is a valid start point.
pub fn import(p: &Program, machine: &str) -> Result<Imported, String> {
    if p.elements.is_empty() {
        if p.drills.is_empty() {
            return Err("The file holds neither a milled outline nor drill cycles".into());
        }
        return Ok(Imported::Holes(p.drills.clone()));
    }
    let mut o = Outline::new(Kind::Nc);
    o.elements = p.elements.clone();
    let issues = outline::check(&o);
    if !issues.is_empty() {
        return Err(issues.join("; "));
    }
    let refused = match p.plunge {
        Some(start) => outline::add_record(
            &mut o,
            NcRecord {
                machine: machine.to_string(),
                description: String::new(),
                cutter: p.tool,
                approach: Approach::Straight(0.0),
                start,
                drills: p.drills.clone(),
                fins: Vec::new(),
            },
        )
        .err(),
        None => Some("The program does not plunge".into()),
    };
    Ok(Imported::Outline(o, refused))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: &str = "\
% Perforex outline
N10 G0 X50 Y0 D3 (approach)
N20 G1 X100 Y0
N30 G1 Y50
N40 G1 X0
N50 G1 Y0
N60 G1 X50 ; back to the start
N70 G0 X200 Y200
";

    #[test]
    fn an_outline_file_becomes_an_nc_outline_with_its_record() {
        // MFG-036: the milled contour, the record at the plunge point.
        let p = parse(RECT).unwrap();
        assert_eq!(p.elements.len(), 5);
        assert_eq!(p.plunge, Some(pt(50.0, 0.0)));
        assert_eq!(p.tool, 3.0);
        let Imported::Outline(o, refused) = import(&p, "perforex_bc").unwrap() else {
            panic!("an outline");
        };
        assert_eq!(refused, None);
        assert_eq!(o.kind(), Kind::Nc);
        assert_eq!(o.records.len(), 1);
        assert_eq!(o.records[0].start, pt(50.0, 0.0));
    }

    #[test]
    fn arcs_and_drill_cycles_are_read() {
        // A slot milled with G2/G3; an item file of drill cycles.
        let slot = "G0 X0 Y0 D2\nG1 X20\nG3 X20 Y10 I0 J5\nG1 X0\nG3 X0 Y0 I0 J-5\n";
        let p = parse(slot).unwrap();
        let o = {
            let mut o = Outline::new(Kind::Nc);
            o.elements = p.elements.clone();
            o
        };
        assert!(outline::check(&o).is_empty(), "{:?}", outline::check(&o));
        let item = "D5\nG81 X10 Y10\nX20 Y10\nG80\n";
        assert_eq!(
            import(&parse(item).unwrap(), "x").unwrap(),
            Imported::Holes(vec![(pt(10.0, 10.0), 5.0), (pt(20.0, 10.0), 5.0)])
        );
        assert!(parse("G81 X1 Y1").is_err(), "no tool diameter");
        assert!(import(&parse("").unwrap(), "x").is_err());
        // A start point in a corner: the outline comes without a record, and says why.
        let corner = "G0 X0 Y0 D3\nG1 X100\nG1 Y50\nG1 X0\nG1 Y0\n";
        let Imported::Outline(o, refused) = import(&parse(corner).unwrap(), "x").unwrap() else {
            panic!();
        };
        assert!(o.records.is_empty());
        assert!(refused.unwrap().contains("corner"));
    }
}
