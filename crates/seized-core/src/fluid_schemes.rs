//! The schemes delivered for fluid power (T14.21, ADR-0274; spec FLU-032, FLU-038, FLU-039):
//! filters of the navigators, and the filter and sorting of reports.

use crate::cable::ASSOCIATION_KEY;
use crate::filter::{Criterion, Filter, Operator, Row};
use crate::fluid_line::PORT_KEY;
use crate::format::Choice;
use crate::report::ReportSettings;
use crate::trade::{self, Trade};

const FUNCTIONS: &str = "filter.functions";
const CONNECTIONS: &str = "filter.connections";

/// A filter on `key` having one of `values`.
fn any_of(key: &str, values: &[&str]) -> Filter {
    Filter {
        rows: vec![Row::Criterion(Criterion::new(
            key,
            Operator::Equal,
            &values.join(";"),
        ))],
    }
}

/// The delivered filters of scheme group `group`: name, description and filter.
pub fn filters(group: &str) -> Vec<(&'static str, &'static str, Filter)> {
    let definition = |names: &[&str]| any_of(crate::function::DEFINITION_KEY, names);
    let association = |name: &str| any_of(ASSOCIATION_KEY, &[name]);
    match group {
        FUNCTIONS => vec![
            (
                "Conduits and lines",
                "Conduit, piping and hose line definitions",
                definition(&[
                    "Conduit definition",
                    "Piping definition",
                    "Hose line definition",
                ]),
            ),
            (
                "Conduits",
                "Conduit definitions",
                definition(&["Conduit definition"]),
            ),
            (
                "Pipings",
                "Piping definitions",
                definition(&["Piping definition"]),
            ),
            (
                "Hose lines",
                "Hose line definitions",
                definition(&["Hose line definition"]),
            ),
        ],
        CONNECTIONS => vec![
            (
                "Conduit",
                "Connections in a conduit",
                association("Conduit"),
            ),
            (
                "Line",
                "Connections in a piping or hose line",
                association("Line"),
            ),
            (
                "Pipes + tubes",
                "Pipes, tubes and hoses",
                line_kinds(&["pipe", "tube", "hose"]),
            ),
        ],
        _ => Vec::new(),
    }
}

/// Connections of these connection definitions.
fn line_kinds(kinds: &[&str]) -> Filter {
    let patterns: Vec<String> = kinds.iter().map(|k| format!("*/{k}")).collect();
    let patterns: Vec<&str> = patterns.iter().map(String::as_str).collect();
    any_of(crate::connection::DEFINITION_KEY, &patterns)
}

/// The delivered schemes of report type `report_type` (FLU-038): name and settings.
pub fn reports(report_type: &str) -> Vec<(&'static str, ReportSettings)> {
    let scheme = |filter: Filter, sorting: &[&str], page_break: &[&str]| ReportSettings {
        filter: Some(filter),
        sorting: sorting.iter().map(|k| k.to_string()).collect(),
        page_break: page_break.iter().map(|k| k.to_string()).collect(),
        ..ReportSettings::default()
    };
    let fluid: Vec<&str> = trade::FLUID.iter().map(|t| t.name()).collect();
    match report_type {
        crate::report_connections::CONNECTION_LIST => {
            let kind = crate::connection::DEFINITION_KEY;
            vec![
                (
                    "Pipes + tubes",
                    scheme(
                        line_kinds(&["pipe", "tube", "hose"]),
                        &[trade::KEY, kind],
                        &[],
                    ),
                ),
                ("Pipes", scheme(line_kinds(&["pipe"]), &[trade::KEY], &[])),
                (
                    "Tubes",
                    scheme(line_kinds(&["tube", "hose"]), &[trade::KEY], &[]),
                ),
                (
                    "Fluid lines by pressure / control port",
                    scheme(any_of(trade::KEY, &fluid), &[PORT_KEY, trade::KEY], &[]),
                ),
                (
                    "Conduit",
                    scheme(any_of(ASSOCIATION_KEY, &["Conduit"]), &[trade::KEY], &[]),
                ),
            ]
        }
        crate::report_connections::CONDUIT_LINE_PLAN => vec![
            (
                "Conduit",
                scheme(any_of(ASSOCIATION_KEY, &["Conduit"]), &[], &[]),
            ),
            ("Line", scheme(any_of(ASSOCIATION_KEY, &["Line"]), &[], &[])),
        ],
        crate::report::PARTS_LIST | crate::report::DEVICE_TAG_LIST => trade::FLUID
            .iter()
            .map(|t| {
                (
                    t.name(),
                    scheme(any_of(trade::KEY, &[t.name()]), &[trade::SUBTRADE_KEY], &[]),
                )
            })
            .chain([(
                Trade::FluidPower.name(),
                scheme(
                    any_of(trade::KEY, &fluid),
                    &[trade::KEY, trade::SUBTRADE_KEY],
                    &[trade::KEY],
                ),
            )])
            .collect(),
        _ => Vec::new(),
    }
}
