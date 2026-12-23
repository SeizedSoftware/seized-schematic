//! Fluid connections (T7.11, ADR-0108; spec FLU-028…031): a connection's trade derived from
//! its ends, the pipe or tube a fluid trade defaults to, and the line type layers of the
//! pressure / control ports.

use crate::connection::End;
use crate::format::Choice;
use crate::function::Function;
use crate::object::{Document, Object, ObjectId};
use crate::point_logic::{PointKind, Port};
use crate::trade::{self, Trade};
use seized_geom::Point;

/// The trade of a connection between `ends` (FLU-028): with a fluid function at either end,
/// the specific fluid trade of the ends, else fluid power (undefined); none for a connection
/// of no fluid function.
pub fn trade_between(doc: &Document, ends: &[End]) -> Option<Trade> {
    let trades: Vec<Trade> = ends
        .iter()
        .filter_map(|e| doc.get(e.function))
        .map(trade::of)
        .filter(|t| t.is_fluid())
        .collect();
    if trades.is_empty() {
        return None;
    }
    Some(
        trades
            .iter()
            .copied()
            .find(|t| trade::FLUID.contains(t))
            .unwrap_or(Trade::FluidPowerUndefined),
    )
}

/// The trade connection `o` carries (FLU-028); electrical engineering when it has none.
pub fn trade_of(o: &Object) -> Trade {
    o.get(trade::KEY)
        .and_then(crate::value::Value::as_int)
        .and_then(|c| Trade::ALL.iter().copied().find(|t| t.code() == c))
        .unwrap_or(Trade::ElectricalEngineering)
}

/// The project setting of the function definition fluid trade `t` defaults to (FLU-029).
pub fn definition_setting(t: Trade) -> Option<&'static str> {
    Some(match t {
        Trade::Hydraulics => "project.connections.defaults.hydraulics.definition",
        Trade::Pneumatics => "project.connections.defaults.pneumatics.definition",
        Trade::Cooling => "project.connections.defaults.cooling.definition",
        Trade::Lubrication => "project.connections.defaults.lubrication.definition",
        Trade::CoolingLubricant => "project.connections.defaults.cooling_lubricant.definition",
        Trade::GasEngineering => "project.connections.defaults.gas_engineering.definition",
        _ => return None,
    })
}

/// The values of the settings of [`definition_setting`].
pub const DEFINITIONS: [&str; 2] = ["tube", "pipe"];

/// The connection definition of value `v` of a [`definition_setting`].
pub fn definition_key(v: &str) -> String {
    let name = if v == "pipe" { "pipe" } else { "tube" };
    format!("general/general_special_functions/connection/connection_definition/{name}")
}

/// The line type layers of the pressure / control ports (FLU-031), their ids and names,
/// coloured after ISO 1219-1.
pub const PORT_LINES: [(Port, i64, &str, u8); 7] = [
    (
        Port::Pressure,
        220,
        "Symbol graphic.Connections.Fluid.Pressure line",
        4,
    ),
    (
        Port::Control,
        221,
        "Symbol graphic.Connections.Fluid.Control line",
        6,
    ),
    (
        Port::Drain,
        222,
        "Symbol graphic.Connections.Fluid.Drain line",
        150,
    ),
    (
        Port::Reservoir,
        223,
        "Symbol graphic.Connections.Fluid.Reservoir line",
        150,
    ),
    (
        Port::Working,
        224,
        "Symbol graphic.Connections.Fluid.Working line",
        1,
    ),
    (
        Port::ProcessMedium,
        225,
        "Symbol graphic.Connections.Fluid.Process medium line",
        11,
    ),
    (
        Port::HeatingCoolingMedium,
        226,
        "Symbol graphic.Connections.Fluid.Heating / cooling medium line",
        24,
    ),
];

/// The layer of fluid lines between ports `a` and `b` (FLU-031): the line type both share,
/// a pressure line where they differ or are undefined.
pub fn layer_for(a: Port, b: Port) -> i64 {
    let port = if a == b && a != Port::Undefined {
        a
    } else {
        Port::Pressure
    };
    PORT_LINES
        .iter()
        .find(|(p, ..)| *p == port)
        .map_or(PORT_LINES[0].1, |(_, id, ..)| *id)
}

fn end_logic(doc: &Document, e: End) -> Option<crate::point_logic::PointLogic> {
    let f = doc.get(e.function)?;
    Function(f).logic().get(e.point.checked_sub(1)?).cloned()
}

/// The line type layer of each line of the fluid connections of `page` (FLU-031): those
/// whose ends are fluid points, by the ports the ends share.
pub fn line_layers(doc: &Document, page: ObjectId) -> Vec<((Point, Point), i64)> {
    let mut out = Vec::new();
    for (k, lines) in crate::connection::page_courses(doc, page) {
        let Some(c) = crate::connection::ConnectionRef::of(k) else {
            continue;
        };
        let (Some(s), Some(t)) = (c.source(), c.target()) else {
            continue;
        };
        let (Some(a), Some(b)) = (end_logic(doc, s), end_logic(doc, t)) else {
            continue;
        };
        if a.kind != PointKind::Fluid && b.kind != PointKind::Fluid {
            continue;
        }
        let layer = layer_for(a.port, b.port);
        out.extend(lines.into_iter().map(|l| (l, layer)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reservoir_ports_on_both_ends_make_a_light_blue_reservoir_line() {
        // FLU-031: both ends reservoir: the reservoir line; ends that differ: pressure.
        assert_eq!(layer_for(Port::Reservoir, Port::Reservoir), 223);
        assert_eq!(layer_for(Port::Reservoir, Port::Pressure), 220);
        assert_eq!(layer_for(Port::Undefined, Port::Undefined), 220);
        let blue = PORT_LINES
            .iter()
            .find(|(p, ..)| *p == Port::Reservoir)
            .unwrap()
            .3;
        let [r, g, b] = crate::color::rgb(blue, crate::color::Background::White);
        assert!(b > r && g > r, "light blue: {r} {g} {b}");
    }
}
