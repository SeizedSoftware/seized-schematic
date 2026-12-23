//! Fluid connections (T7.11, ADR-0108; spec FLU-028…031): a connection's trade derived from
//! its ends, the pipe or tube a fluid trade defaults to, and the line type layers of the
//! pressure / control ports.

use crate::connection::End;
use crate::connection_data::Defaults;
use crate::format::Choice;
use crate::function::Function;
use crate::object::{Document, Object, ObjectId};
use crate::point_logic::{PointKind, Port};
use crate::settings::Settings;
use crate::trade::{self, Trade};
use crate::value::Value;
use seized_geom::Point;

/// The trade of a connection between `ends` (FLU-028): with a fluid function at either end,
/// the specific fluid trade of the ends, else fluid power (undefined); without one, process
/// engineering where an end is; none for the other connections.
pub fn trade_between(doc: &Document, ends: &[End]) -> Option<Trade> {
    let trades: Vec<Trade> = ends
        .iter()
        .filter_map(|e| doc.get(e.function))
        .map(trade::of)
        .collect();
    let first = |wanted: fn(Trade) -> bool| trades.iter().copied().find(|t| wanted(*t));
    first(|t| trade::FLUID.contains(&t))
        .or_else(|| first(Trade::is_fluid).map(|_| Trade::FluidPowerUndefined))
        .or_else(|| first(|t| t == Trade::ProcessEngineering))
}

/// The trade connection `o` carries (FLU-028); electrical engineering when it has none.
pub fn trade_of(o: &Object) -> Trade {
    o.get(trade::KEY)
        .and_then(Value::as_int)
        .and_then(|c| Trade::ALL.iter().copied().find(|t| t.code() == c))
        .unwrap_or(Trade::ElectricalEngineering)
}

/// The trades with default connection properties of their own (FLU-029) and where the project
/// settings keep them. Process engineering's lines take their definition from their ends.
pub const DEFAULTS: [(Trade, &str); 7] = [
    (
        Trade::Hydraulics,
        "project.connections.defaults.hydraulics.",
    ),
    (
        Trade::Pneumatics,
        "project.connections.defaults.pneumatics.",
    ),
    (Trade::Cooling, "project.connections.defaults.cooling."),
    (
        Trade::Lubrication,
        "project.connections.defaults.lubrication.",
    ),
    (
        Trade::CoolingLubricant,
        "project.connections.defaults.cooling_lubricant.",
    ),
    (
        Trade::GasEngineering,
        "project.connections.defaults.gas_engineering.",
    ),
    (
        Trade::ProcessEngineering,
        "project.connections.defaults.process_engineering.",
    ),
];

/// The defaults of [`DEFAULTS`] as project settings `s` hold them.
pub fn defaults(s: &Settings) -> Vec<(Trade, Defaults)> {
    DEFAULTS
        .into_iter()
        .map(|(t, prefix)| {
            let mut d = Defaults::from_settings(s, prefix);
            if let Ok(Value::Text(v)) = s.get(&format!("{prefix}definition")) {
                d.values.push(definition_default(v));
            }
            (t, d)
        })
        .collect()
}

/// The default that lines are `v`, one of [`DEFINITIONS`].
pub fn definition_default(v: &str) -> (&'static str, Value) {
    (
        crate::connection::DEFINITION_KEY,
        Value::Text(definition_key(v)),
    )
}

/// The values of a fluid trade's function definition setting.
pub const DEFINITIONS: [&str; 3] = ["tube", "pipe", "hose"];

/// The connection definition of value `v` of [`DEFINITIONS`].
pub fn definition_key(v: &str) -> String {
    let name = DEFINITIONS.iter().find(|d| **d == v).unwrap_or(&"tube");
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

/// The pressure / control port of a connection (FLU-027, FLU-031): what its definition point
/// says, else the port both its ends have.
pub const PORT_KEY: &str = "pressure_control_port";

/// The port a stored value names; none for "undefined".
pub fn port_in(v: Option<&Value>) -> Option<Port> {
    v.and_then(Value::as_int)
        .and_then(Port::from_code)
        .filter(|p| *p != Port::Undefined)
}

/// The port the function points at both ends share.
pub fn shared_port(doc: &Document, a: End, b: End) -> Option<Port> {
    let port = |e| end_logic(doc, e).map(|l| l.port);
    port(a).filter(|p| *p != Port::Undefined && port(b) == Some(*p))
}

/// The layer of lines of `port` (FLU-031): pressure lines where nothing names a port.
pub fn layer_for(port: Option<Port>) -> i64 {
    let port = port.unwrap_or(Port::Pressure);
    PORT_LINES
        .iter()
        .find(|(p, ..)| *p == port)
        .map_or(PORT_LINES[0].1, |(_, id, ..)| *id)
}

/// Defaults giving only that lines are `v`.
#[cfg(test)]
pub fn line_default(v: &str) -> Defaults {
    Defaults {
        values: vec![definition_default(v)],
    }
}

fn end_logic(doc: &Document, e: End) -> Option<crate::point_logic::PointLogic> {
    let f = doc.get(e.function)?;
    Function(f).logic().get(e.point.checked_sub(1)?).cloned()
}

/// The line type layer of each line of the fluid connections of `page` (FLU-031): those
/// whose ends are fluid points, by the port of the connection.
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
        let layer = layer_for(port_in(k.get(PORT_KEY)));
        out.extend(lines.into_iter().map(|l| (l, layer)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reservoir_port_makes_a_light_blue_reservoir_line() {
        // FLU-031: a reservoir line; nothing said: a pressure line.
        assert_eq!(layer_for(Some(Port::Reservoir)), 223);
        assert_eq!(layer_for(None), 220);
        let blue = PORT_LINES
            .iter()
            .find(|(p, ..)| *p == Port::Reservoir)
            .unwrap()
            .3;
        let [r, g, b] = crate::color::rgb(blue, crate::color::Background::White);
        assert!(b > r && g > r, "light blue: {r} {g} {b}");
    }
}
