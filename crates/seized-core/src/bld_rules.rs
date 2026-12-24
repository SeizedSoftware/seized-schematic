//! The rules of a macro in a Macro Typical (T12.4; spec BLD-010…013): whether it is generated,
//! where it goes, which page-structure identifiers it gets, its ladder number and what its
//! macro variables are bound to, with the evaluation generation runs them through.

use std::collections::BTreeMap;

use seized_geom::{Point, Rect};
use serde::{Deserialize, Serialize};

use crate::bld::{Settings, Typical};
use crate::bld_formula::{self as f, Value};
use crate::bld_typicals::{MacroElement, MacroKind};
use crate::bld_vars::{self, VarType, Variable};

/// Reads a variable's value by name (configuration variables and the built-ins).
pub type Vars<'a> = &'a dyn Fn(&str) -> Option<Value>;

/// Whether a macro (or a group's element, or a script) is used (BLD-010).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "formula")]
pub enum Status {
    /// Always generated, and not offered in the questionnaire.
    #[default]
    Always,
    /// Generated when the formula gives true.
    Dependent(String),
}

impl Status {
    /// Whether it is used with the values `vars` reads.
    pub fn on(&self, vars: Vars<'_>) -> Result<bool, String> {
        match self {
            Status::Always => Ok(true),
            Status::Dependent(text) => f::evaluate(text, vars)?.truth(),
        }
    }
}

/// The direction of sequential placement (BLD-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub const ALL: [Direction; 4] = [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Direction::Left => "Left",
            Direction::Right => "Right",
            Direction::Up => "Up",
            Direction::Down => "Down",
        }
    }
}

/// Where a window or symbol macro is placed (BLD-011). Numbers are written as text, plain or
/// as a formula.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mode")]
pub enum Position {
    /// At the position stored in the macro.
    #[default]
    FromMacro,
    /// Its insertion point at X, Y (mm).
    Absolute { x: String, y: String },
    /// Beside the preceding macro's box, `spacing` mm from its edge in `direction`.
    Sequential {
        direction: Direction,
        spacing: String,
    },
}

/// A position with its numbers worked out, as a generation plan carries it (ADR-0212).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Placement {
    FromMacro,
    Absolute(Point),
    Sequential { direction: Direction, spacing: f64 },
}

impl Position {
    /// The placement with its numbers evaluated over `vars`.
    pub fn resolve(&self, vars: Vars<'_>) -> Result<Placement, String> {
        Ok(match self {
            Position::FromMacro => Placement::FromMacro,
            Position::Absolute { x, y } => {
                Placement::Absolute(Point::new(number(x, vars)?, number(y, vars)?))
            }
            Position::Sequential { direction, spacing } => Placement::Sequential {
                direction: *direction,
                spacing: number(spacing, vars)?,
            },
        })
    }
}

/// A macro's page-structure identifier values (BLD-012).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mode", content = "values")]
pub enum Structure {
    /// The macro's own; no inheritance.
    #[default]
    FromMacro,
    /// By identifier (block key): a fixed value or a formula; an empty one is inherited from
    /// the row above, except in the first row.
    Values(BTreeMap<String, String>),
}

/// What a macro variable is bound to (BLD-013).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum Binding {
    /// A configuration variable's value.
    Variable(String),
    /// A formula's result.
    Formula(String),
    /// A fixed value, not changed in the questionnaire.
    Fixed(String),
}

/// A number written as text: a plain number or a formula.
pub fn number(text: &str, vars: Vars<'_>) -> Result<f64, String> {
    let t = text.trim();
    let v = if f::is_formula(t) {
        f::evaluate(t, vars)?
    } else {
        Value::Float(
            t.replace(',', ".")
                .parse()
                .map_err(|_| format!("{t} is no number"))?,
        )
    };
    match v {
        Value::Int(i) => Ok(i as f64),
        Value::Float(x) => Ok(x),
        other => Err(format!("{other} is no number")),
    }
}

/// A text written as a fixed value or a formula.
pub fn text(text: &str, vars: Vars<'_>) -> Result<String, String> {
    if f::is_formula(text) {
        Ok(f::evaluate(text, vars)?.to_string())
    } else {
        Ok(text.to_string())
    }
}

/// Sets macro `at`'s position (BLD-011): page macros have none, and the first macro cannot be
/// sequential, having nothing before it.
pub fn set_position(t: &mut Typical, at: usize, p: Position) -> Result<(), String> {
    let m = t.macros.get_mut(at).ok_or("There is no such macro")?;
    if m.source.kind == MacroKind::Page && p != Position::FromMacro {
        return Err("Page macros have no position".into());
    }
    if at == 0 && matches!(p, Position::Sequential { .. }) {
        return Err("The first macro cannot be sequential: nothing precedes it".into());
    }
    m.position = p;
    Ok(())
}

/// Takes a sequential position from the first macro, after others were moved or deleted:
/// nothing precedes it.
pub fn first_stands_alone(t: &mut Typical) {
    if let Some(m) = t.macros.first_mut()
        && matches!(m.position, Position::Sequential { .. })
    {
        m.position = Position::FromMacro;
    }
}

/// Sets macro `at`'s structure identifiers (BLD-012): only those the library offers.
pub fn set_structure(
    t: &mut Typical,
    settings: &Settings,
    at: usize,
    s: Structure,
) -> Result<(), String> {
    if let Structure::Values(values) = &s {
        for k in values.keys() {
            if crate::identifier::Block::ALL.iter().all(|b| b.key() != k) {
                return Err(format!("{k} is no structure identifier"));
            }
            if !settings.structure.is_empty() && !settings.structure.contains(k) {
                return Err(format!("The library does not offer {k}"));
            }
        }
    }
    t.macros
        .get_mut(at)
        .ok_or("There is no such macro")?
        .structure = s;
    Ok(())
}

/// Sets macro `at`'s ladder number (BLD-012): window macros of libraries with ladder logic.
pub fn set_ladder(t: &mut Typical, settings: &Settings, at: usize, n: &str) -> Result<(), String> {
    let m = t.macros.get_mut(at).ok_or("There is no such macro")?;
    if !n.trim().is_empty() && (!settings.ladder_logic || m.source.kind != MacroKind::Window) {
        return Err("Ladder numbers belong to window macros of libraries with ladder logic".into());
    }
    m.ladder = n.trim().to_string();
    Ok(())
}

/// Generates a configuration variable from macro variable `var` of macro `at` (BLD-013,
/// BLD-022): of the macro's name, offering the values its value sets give it, linked to the
/// macro variable and bound to it. A fixed binding offers no generation. The variable's name.
pub fn generate_variable(t: &mut Typical, at: usize, var: &str) -> Result<String, String> {
    let m = t.macros.get(at).ok_or("There is no such macro")?;
    if !m.source.variables().iter().any(|v| v == var) {
        return Err(format!("The macro has no variable {var}"));
    }
    if matches!(m.bindings.get(var), Some(Binding::Fixed(_))) {
        return Err(format!("{var} has a fixed value: nothing to ask for"));
    }
    let selection = m.source.values_of(var);
    let name = std::iter::once(var.to_string())
        .chain((1..).map(|k| format!("{var}_{k}")))
        .find(|n| t.variables.iter().all(|v| &v.name != n) && bld_vars::valid_name(n).is_ok())
        .expect("an unbounded range has a free name");
    t.variables.push(Variable {
        name: name.clone(),
        ty: VarType::Text,
        selection,
        macro_variable: Some(var.to_string()),
        ..Variable::default()
    });
    t.macros[at]
        .bindings
        .insert(var.to_string(), Binding::Variable(name.clone()));
    Ok(name)
}

/// Whether macro variable `var` of macro `at` offers generating a variable (BLD-013 AC).
pub fn offers_generation(m: &MacroElement, var: &str) -> bool {
    !matches!(m.bindings.get(var), Some(Binding::Fixed(_)))
}

/// The values the macro's variables get (BLD-013): from their bindings; unbound ones keep the
/// macro's own.
pub fn bound_values(m: &MacroElement, vars: Vars<'_>) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for (k, b) in &m.bindings {
        let v = match b {
            Binding::Fixed(x) => x.clone(),
            Binding::Formula(x) => text(x, vars)?,
            Binding::Variable(n) => vars(n)
                .ok_or_else(|| format!("{n} has no value"))?
                .to_string(),
        };
        out.insert(k.clone(), v);
    }
    Ok(out)
}

/// The structure identifiers of a run of macros, in order (BLD-012): a macro's own (none)
/// with "from the macro", else its values, an empty one inherited from the row above.
pub fn structures(
    rows: &[&Structure],
    vars: Vars<'_>,
) -> Result<Vec<Option<BTreeMap<String, String>>>, String> {
    let mut out: Vec<Option<BTreeMap<String, String>>> = Vec::new();
    for (k, s) in rows.iter().enumerate() {
        match s {
            Structure::FromMacro => out.push(None),
            Structure::Values(values) => {
                let above = if k > 0 { out[k - 1].clone() } else { None };
                let mut row = BTreeMap::new();
                for (key, v) in values {
                    let v = if v.trim().is_empty() {
                        above
                            .as_ref()
                            .and_then(|a| a.get(key).cloned())
                            .unwrap_or_default()
                    } else {
                        text(v, vars)?
                    };
                    row.insert(key.clone(), v);
                }
                out.push(Some(row));
            }
        }
    }
    Ok(out)
}

/// A macro as stored: its insertion point and the box of its content, in mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Footprint {
    pub at: Point,
    pub bounds: Rect,
}

impl Footprint {
    pub fn moved_to(self, at: Point) -> Footprint {
        let (dx, dy) = (at.x - self.at.x, at.y - self.at.y);
        Footprint {
            at,
            bounds: Rect::from_corners(
                Point::new(self.bounds.min.x + dx, self.bounds.min.y + dy),
                Point::new(self.bounds.max.x + dx, self.bounds.max.y + dy),
            ),
        }
    }
}

/// Where each of a run of macros lands (BLD-011): from the macro, at absolute X and Y, or
/// beside the box of the macro before it; coordinates a mode does not set stay the macro's.
pub fn place(rows: &[(Placement, Footprint)]) -> Result<Vec<Footprint>, String> {
    let mut out: Vec<Footprint> = Vec::new();
    for (k, (p, fp)) in rows.iter().enumerate() {
        let placed = match *p {
            Placement::FromMacro => *fp,
            Placement::Absolute(at) => fp.moved_to(at),
            Placement::Sequential { direction, spacing } => {
                let prev = out
                    .get(k.wrapping_sub(1))
                    .ok_or("The first macro cannot be sequential")?
                    .bounds;
                let gap = spacing;
                let b = fp.bounds;
                let (dx, dy) = match direction {
                    Direction::Right => (prev.max.x + gap - b.min.x, 0.0),
                    Direction::Left => (prev.min.x - gap - b.max.x, 0.0),
                    Direction::Up => (0.0, prev.max.y + gap - b.min.y),
                    Direction::Down => (0.0, prev.min.y - gap - b.max.y),
                };
                fp.moved_to(Point::new(fp.at.x + dx, fp.at.y + dy))
            }
        };
        out.push(placed);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bld::TypicalKind;
    use crate::bld_typicals::{MacroPlaceholder, MacroRef};

    fn typical(kinds: &[MacroKind]) -> Typical {
        Typical {
            macros: kinds
                .iter()
                .enumerate()
                .map(|(k, kind)| {
                    MacroElement::new(MacroRef {
                        file: format!("m{k}"),
                        kind: *kind,
                        variant: 'A',
                        placeholders: vec![MacroPlaceholder {
                            name: "#Motor".into(),
                            variables: vec!["Power".into(), "Size".into()],
                            sets: [
                                ("Small", [("Power", "1.5"), ("Size", "S")]),
                                ("Large", [("Power", "7.5"), ("Size", "L")]),
                            ]
                            .into_iter()
                            .map(|(n, v)| {
                                (
                                    n.to_string(),
                                    v.iter()
                                        .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
                                        .collect(),
                                )
                            })
                            .collect(),
                        }],
                    })
                })
                .collect(),
            ..Typical::new(TypicalKind::Macro, "T")
        }
    }

    fn none(_: &str) -> Option<Value> {
        None
    }

    #[test]
    fn three_macros_in_a_row_keep_their_gaps() {
        // BLD-011 AC: macro 2 right of macro 1 at 20 mm, macro 3 right of macro 2 at 30 mm.
        let fp = |x: f64, w: f64| Footprint {
            at: Point::new(x, 100.0),
            bounds: Rect::from_corners(Point::new(x - 2.0, 90.0), Point::new(x - 2.0 + w, 110.0)),
        };
        let seq = |gap: &str| Position::Sequential {
            direction: Direction::Right,
            spacing: gap.into(),
        };
        let (p1, p2, p3) = (Position::FromMacro, seq("20"), seq("=10 * 3"));
        let r = |p: &Position| p.resolve(&none).unwrap();
        let out = place(&[
            (r(&p1), fp(50.0, 40.0)),
            (r(&p2), fp(0.0, 25.0)),
            (r(&p3), fp(0.0, 10.0)),
        ])
        .unwrap();
        assert_eq!(out[0].at, Point::new(50.0, 100.0));
        assert!((out[1].bounds.min.x - (out[0].bounds.max.x + 20.0)).abs() < 1e-9);
        assert!((out[2].bounds.min.x - (out[1].bounds.max.x + 30.0)).abs() < 1e-9);
        assert_eq!(
            out[1].at.y, 100.0,
            "Y stays the macro's in a horizontal run"
        );
        // Absolute, by formula; downward runs.
        let abs = Position::Absolute {
            x: "=60 + (Slot * 15)".into(),
            y: "200".into(),
        };
        let slot = |n: &str| (n == "Slot").then_some(Value::Int(4));
        let down = Position::Sequential {
            direction: Direction::Down,
            spacing: "5".into(),
        };
        let out = place(&[
            (abs.resolve(&slot).unwrap(), fp(0.0, 10.0)),
            (down.resolve(&slot).unwrap(), fp(0.0, 10.0)),
        ])
        .unwrap();
        assert_eq!(out[0].at, Point::new(120.0, 200.0));
        assert!((out[1].bounds.max.y - (out[0].bounds.min.y - 5.0)).abs() < 1e-9);
    }

    #[test]
    fn status_structure_and_ladder_follow_their_rules() {
        // BLD-010 AC: "Do not generate" leaves the macro out.
        let s = Status::Dependent("=sMacroStatus=='Generate'".into());
        let v =
            |x: &'static str| move |n: &str| (n == "sMacroStatus").then(|| Value::Text(x.into()));
        assert!(s.on(&v("Generate")).unwrap());
        assert!(!s.on(&v("Do not generate")).unwrap());
        assert!(Status::Always.on(&none).unwrap());
        // BLD-011: page macros have no position, the first macro cannot be sequential.
        let mut t = typical(&[MacroKind::Window, MacroKind::Page, MacroKind::Window]);
        let seq = Position::Sequential {
            direction: Direction::Right,
            spacing: "5".into(),
        };
        assert!(set_position(&mut t, 0, seq.clone()).is_err());
        assert!(set_position(&mut t, 1, seq.clone()).is_err());
        set_position(&mut t, 2, seq).unwrap();
        // BLD-012: inherited structure values, the element index in a formula.
        let mut settings = Settings::default();
        let page_from = |n: &str| (n == crate::bld_formula::ELEMENT_INDEX).then_some(Value::Int(2));
        let row = |pairs: &[(&str, &str)]| {
            Structure::Values(
                pairs
                    .iter()
                    .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
                    .collect(),
            )
        };
        let r1 = row(&[
            ("function_designation", "A1"),
            ("page_name", "=10 + ElementIndex"),
        ]);
        let r2 = row(&[("function_designation", ""), ("page_name", "20")]);
        let out = structures(&[&r1, &r2, &Structure::FromMacro], &page_from).unwrap();
        let first = out[0].as_ref().unwrap();
        assert_eq!(first["page_name"], "12");
        assert_eq!(
            out[1].as_ref().unwrap()["function_designation"],
            "A1",
            "inherited"
        );
        assert!(out[2].is_none());
        assert!(set_structure(&mut t, &settings, 0, row(&[("nonsense", "x")])).is_err());
        settings.structure = vec!["function_designation".into()];
        assert!(
            set_structure(&mut t, &settings, 0, row(&[("location_designation", "+X")])).is_err()
        );
        set_structure(&mut t, &settings, 0, row(&[("function_designation", "A2")])).unwrap();
        // Ladder numbers: window macros of ladder-logic libraries only.
        assert!(set_ladder(&mut t, &settings, 0, "100").is_err());
        settings.ladder_logic = true;
        set_ladder(&mut t, &settings, 0, "100").unwrap();
        assert!(
            set_ladder(&mut t, &settings, 1, "100").is_err(),
            "a page macro"
        );
    }

    #[test]
    fn macro_variables_bind_to_variables_formulas_or_fixed_values() {
        // BLD-013 AC: a fixed value offers no generate button.
        let mut t = typical(&[MacroKind::Window]);
        t.macros[0]
            .bindings
            .insert("Size".into(), Binding::Fixed("M".into()));
        assert!(!offers_generation(&t.macros[0], "Size"));
        assert!(generate_variable(&mut t, 0, "Size").is_err());
        assert!(offers_generation(&t.macros[0], "Power"));
        let name = generate_variable(&mut t, 0, "Power").unwrap();
        assert_eq!(name, "Power");
        let v = &t.variables[0];
        assert_eq!(v.selection, ["7.5", "1.5"], "the value sets' values");
        assert_eq!(v.macro_variable.as_deref(), Some("Power"));
        assert_eq!(generate_variable(&mut t, 0, "Power").unwrap(), "Power_1");
        // During generation the bound values replace the macro's.
        t.macros[0]
            .bindings
            .insert("Power".into(), Binding::Formula("=Power * 2".into()));
        let vars = |n: &str| (n == "Power").then_some(Value::Float(1.5));
        let values = bound_values(&t.macros[0], &vars).unwrap();
        assert_eq!(values["Power"], "3");
        assert_eq!(values["Size"], "M");
        assert!(generate_variable(&mut t, 0, "Nope").is_err());
    }
}
