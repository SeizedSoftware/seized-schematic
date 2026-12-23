//! Line IDs of ISO 1219-2 (T14.21, ADR-0274; spec FLU-028): an optional line number, a hyphen
//! and the size of the line, such as `2-Ø20`, `1-Ø30x5` and `3-Ø10/6`.

use std::fmt;

use crate::connection_data as cd;
use crate::object::Object;

/// The size a line ID names, in mm as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineSize {
    /// A tube: its nominal size.
    Nominal(String),
    /// A pipe: outside diameter and wall thickness.
    Wall { outside: String, wall: String },
    /// A pipe: outside and inner diameter.
    Inner { outside: String, inner: String },
}

impl LineSize {
    /// Reads `20`, `30x5` or `10/6`, with or without the diameter sign and "mm".
    pub fn parse(text: &str) -> Option<LineSize> {
        let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let text = text.trim_start_matches(['Ø', 'ø', '⌀']);
        let text = text.strip_suffix("mm").unwrap_or(text);
        let number = |t: &str| {
            let value: f64 = t.replace(',', ".").parse().ok()?;
            (value > 0.0 && t.starts_with(|c: char| c.is_ascii_digit())).then(|| t.to_string())
        };
        if let Some((outside, wall)) = text.split_once(['x', 'X', '×']) {
            return Some(LineSize::Wall {
                outside: number(outside)?,
                wall: number(wall)?,
            });
        }
        if let Some((outside, inner)) = text.split_once('/') {
            return Some(LineSize::Inner {
                outside: number(outside)?,
                inner: number(inner)?,
            });
        }
        number(text).map(LineSize::Nominal)
    }

    /// The size connection `o` has by its cross-section / diameter.
    pub fn of(o: &Object) -> Option<LineSize> {
        LineSize::parse(o.text(cd::CROSS_SECTION_KEY))
    }
}

impl fmt::Display for LineSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LineSize::Nominal(size) => write!(f, "Ø{size}"),
            LineSize::Wall { outside, wall } => write!(f, "Ø{outside}x{wall}"),
            LineSize::Inner { outside, inner } => write!(f, "Ø{outside}/{inner}"),
        }
    }
}

/// A line ID. A designation without the diameter sign is none: `2-20` is an ordinary one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineId {
    pub number: Option<String>,
    pub size: LineSize,
}

impl LineId {
    pub fn parse(text: &str) -> Option<LineId> {
        let text = text.trim();
        let at = text.find(['Ø', 'ø', '⌀'])?;
        let number = match text[..at].trim() {
            "" => None,
            n => Some(n.strip_suffix('-')?.trim().to_string()),
        };
        if number
            .as_ref()
            .is_some_and(|n| n.is_empty() || !n.chars().all(|c| c.is_ascii_digit()))
        {
            return None;
        }
        Some(LineId {
            number,
            size: LineSize::parse(&text[at..])?,
        })
    }
}

/// What line `o` is where its line ID says something else: its size, or its kind when a tube's
/// ID stands at a pipe or a pipe's at a tube or hose.
pub fn contradiction(o: &Object) -> Option<String> {
    if !crate::fluid_line::trade_of(o).is_fluid() {
        return None;
    }
    let id = LineId::parse(o.text(cd::DESIGNATION_KEY))?;
    if let Some(size) = LineSize::of(o).filter(|size| *size != id.size) {
        return Some(size.to_string());
    }
    let definition = o.text(crate::connection::DEFINITION_KEY);
    let others: &[&str] = match id.size {
        LineSize::Nominal(_) => &["pipe"],
        _ => &["tube", "hose"],
    };
    others
        .iter()
        .find(|v| crate::fluid_line::definition_key(v) == definition)
        .map(|v| v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::Value;

    #[test]
    fn the_standards_examples_are_read_and_written_back() {
        // FLU-028: "2-Ø20" is a tube, line 2, size 20; "1-Ø30x5" and "3-Ø10/6" are pipes.
        for (text, number, size) in [
            ("2-Ø20", Some("2"), LineSize::Nominal("20".into())),
            (
                "1-Ø30x5",
                Some("1"),
                LineSize::Wall {
                    outside: "30".into(),
                    wall: "5".into(),
                },
            ),
            (
                "3-Ø10/6",
                Some("3"),
                LineSize::Inner {
                    outside: "10".into(),
                    inner: "6".into(),
                },
            ),
            ("Ø12", None, LineSize::Nominal("12".into())),
        ] {
            let id = LineId::parse(text).unwrap();
            assert_eq!(id.number.as_deref(), number);
            assert_eq!(id.size, size);
            assert!(text.ends_with(&size.to_string()));
        }
        for none in ["2-20", "A-Ø20", "-Ø20", "2-Ø", "2-Øx5", "W12", ""] {
            assert_eq!(LineId::parse(none), None, "{none}");
        }
        assert_eq!(
            LineSize::parse("30 x 2,5 mm").unwrap().to_string(),
            "Ø30x2,5"
        );
    }

    #[test]
    fn a_line_id_that_contradicts_its_line_is_found() {
        let line = |id: &str, size: &str, kind: &str| {
            let mut o = Object::new(crate::connection::CLASS);
            for (key, v) in [
                (cd::DESIGNATION_KEY, Value::Text(id.into())),
                (cd::CROSS_SECTION_KEY, Value::Text(size.into())),
                (
                    crate::connection::DEFINITION_KEY,
                    Value::Text(crate::fluid_line::definition_key(kind)),
                ),
                (
                    crate::trade::KEY,
                    Value::Int(crate::format::Choice::code(crate::trade::Trade::Hydraulics)),
                ),
            ] {
                o.props.insert_raw(key, 0, v);
            }
            contradiction(&o)
        };
        assert_eq!(line("1-Ø30x5", "30x5", "pipe"), None);
        assert_eq!(line("1-Ø30x5", "30x4", "pipe").as_deref(), Some("Ø30x4"));
        assert_eq!(line("2-Ø20", "", "pipe").as_deref(), Some("pipe"));
        assert_eq!(line("17", "30x5", "pipe"), None, "no line ID");
    }
}
