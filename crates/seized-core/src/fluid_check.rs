//! Fluid power checks (T7.13, ADR-0108; spec FLU-040): connection dimensions compared at
//! the ends of fluid connections and direct connections, and the "Fluid power" class's
//! consistency of trades, subtrades and point logic.

use crate::connection::{ConnectionRef, End};
use crate::device_tag::Completion;
use crate::function::Function;
use crate::object::{Document, Object, ObjectId};
use crate::point_logic::PointKind;
use crate::trade::{self, Trade};

/// A function's connection dimensions: one line per connection point, or one line for all.
pub const ALL_KEY: &str = "connection_dimension_all";
/// A connection's, definition point's or conduit's dimension at its source end.
pub const SOURCE_KEY: &str = "connection_dimension_source";
/// A connection's, definition point's or conduit's dimension at its target end.
pub const TARGET_KEY: &str = "connection_dimension_target";

/// The connection definition whose ends must have one dimension (FLU-040).
pub const DIRECT_CONNECTION: &str =
    "general/general_special_functions/connection/connection_definition/direct_connection";

/// `d` as dimensions compare (FLU-040): blanks dropped, except that a run of blanks between
/// two digits (a mixed-fraction thread size such as "1 1/4") is one blank; case kept.
pub fn normalize(d: &str) -> String {
    let chars: Vec<char> = d.trim().chars().collect();
    let mut out = String::new();
    let mut k = 0;
    while k < chars.len() {
        if chars[k].is_whitespace() {
            let start = k;
            while k < chars.len() && chars[k].is_whitespace() {
                k += 1;
            }
            let before = start.checked_sub(1).map(|i| chars[i]);
            let after = chars.get(k).copied();
            if before.is_some_and(|c| c.is_ascii_digit())
                && after.is_some_and(|c| c.is_ascii_digit())
            {
                out.push(' ');
            }
            continue;
        }
        out.push(chars[k]);
        k += 1;
    }
    out
}

/// The dimension of point `point` (1-based) of function `f` (FLU-040): its line of
/// [`ALL_KEY`], or the only line for every point; none when not given.
pub fn function_dimension(f: &Object, point: usize) -> Option<String> {
    let all = f.text(ALL_KEY);
    let lines: Vec<&str> = all.lines().collect();
    let line = match lines.as_slice() {
        [] => return None,
        [one] => *one,
        many => many.get(point.checked_sub(1)?)?,
    };
    let line = line.trim();
    (!line.is_empty()).then(|| line.to_string())
}

fn end_dimension(doc: &Document, e: End) -> Option<(String, &Object)> {
    let f = doc.get(e.function)?;
    Some((function_dimension(f, e.point)?, f))
}

/// A dimension that differs (FLU-040): the connection, the end's function, the line's
/// dimension and the function's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    pub connection: ObjectId,
    pub function: ObjectId,
    pub line: String,
    pub device: String,
}

/// The ends of fluid connections whose own source or target dimension differs from the
/// dimension of the function point there (FLU-040 a).
pub fn end_mismatches<'a>(
    doc: &'a Document,
    connections: impl Iterator<Item = &'a Object>,
) -> Vec<Mismatch> {
    let mut out = Vec::new();
    for o in connections {
        if !crate::fluid_line::trade_of(o).is_fluid() {
            continue;
        }
        let Some(k) = ConnectionRef::of(o) else {
            continue;
        };
        for (end, key) in [(k.source(), SOURCE_KEY), (k.target(), TARGET_KEY)] {
            let line = o.text(key).trim();
            let Some(e) = end else { continue };
            if line.is_empty() {
                continue;
            }
            if let Some((device, f)) = end_dimension(doc, e)
                && normalize(line) != normalize(&device)
            {
                out.push(Mismatch {
                    connection: o.id,
                    function: f.id,
                    line: line.to_string(),
                    device,
                });
            }
        }
    }
    out
}

/// Direct connections whose source and target function dimensions differ (FLU-040 b): the
/// connection and the two dimensions.
pub fn direct_mismatches<'a>(
    doc: &'a Document,
    connections: impl Iterator<Item = &'a Object>,
) -> Vec<(ObjectId, String, String)> {
    connections
        .filter(|o| o.text(crate::connection::DEFINITION_KEY) == DIRECT_CONNECTION)
        .filter_map(|o| {
            let k = ConnectionRef::of(o)?;
            let (a, _) = end_dimension(doc, k.source()?)?;
            let (b, _) = end_dimension(doc, k.target()?)?;
            (normalize(&a) != normalize(&b)).then_some((o.id, a, b))
        })
        .collect()
}

fn is_fluid_definition(o: &Object) -> bool {
    trade::of_definition(Function(o).definition_key()) == Trade::FluidPowerUndefined
}

/// Functions of a fluid definition whose trade is not fluid (FLU-040: the "Fluid power"
/// class), with that trade.
pub fn non_fluid_trades<'a>(functions: impl Iterator<Item = &'a Object>) -> Vec<(ObjectId, Trade)> {
    functions
        .filter(|o| is_fluid_definition(o))
        .filter_map(|o| {
            let t = trade::of(o);
            (!t.is_fluid()).then_some((o.id, t))
        })
        .collect()
}

/// Devices whose fluid functions differ in trade or subtrade (FLU-040): the device's tag
/// and its first function.
pub fn mixed_devices(doc: &Document, c: &Completion) -> Vec<(String, ObjectId)> {
    crate::function::devices(doc, c)
        .into_iter()
        .filter(|d| !d.tag.is_empty())
        .filter_map(|d| {
            let fluid: Vec<&Object> = d
                .functions
                .iter()
                .filter_map(|id| doc.get(*id))
                .filter(|o| trade::of(o).is_fluid())
                .collect();
            let first = fluid.first()?;
            let differs = fluid.iter().any(|o| {
                trade::of(o) != trade::of(first)
                    || o.text(trade::SUBTRADE_KEY) != first.text(trade::SUBTRADE_KEY)
            });
            differs.then(|| (d.tag.clone(), first.id))
        })
        .collect()
}

/// Points of fluid functions whose logic is not of the fluid kind (FLU-040): the function
/// and the point (1-based).
pub fn non_fluid_points<'a>(functions: impl Iterator<Item = &'a Object>) -> Vec<(ObjectId, usize)> {
    functions
        .filter(|o| is_fluid_definition(o))
        .flat_map(|o| {
            Function(o)
                .logic()
                .into_iter()
                .enumerate()
                .filter(|(_, l)| l.kind != PointKind::Fluid)
                .map(move |(k, _)| (o.id, k + 1))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blanks_are_ignored_but_case_is_not() {
        // FLU-040 acceptance: "g3/4" against "G3/4" is a mismatch, "G 3/4" is not.
        assert_eq!(normalize("G 3/4"), normalize("G3/4"));
        assert_ne!(normalize("g3/4"), normalize("G3/4"));
        assert_eq!(normalize("1  1/4"), "1 1/4");
        assert_ne!(normalize("1 1/4"), normalize("11/4"));
        assert_eq!(normalize(" M 12 x 1,5 "), "M12x1,5");
    }

    #[test]
    fn one_line_is_every_points_dimension() {
        let mut f = Object::new(crate::function::CLASS);
        f.props
            .insert_raw(ALL_KEY, 0, crate::value::Value::Text("G1/2".into()));
        assert_eq!(function_dimension(&f, 3).as_deref(), Some("G1/2"));
        f.props
            .insert_raw(ALL_KEY, 0, crate::value::Value::Text("G1/2\nG3/8".into()));
        assert_eq!(function_dimension(&f, 2).as_deref(), Some("G3/8"));
        assert_eq!(function_dimension(&f, 3), None);
    }
}
