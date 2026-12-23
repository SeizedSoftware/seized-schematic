//! Table editing of functions (T3.18; spec EDT-045…047, ADR-0030): the per-user schemes that
//! say which properties are columns and whether the device identifier is split over several
//! columns, and the split itself.
//!
//! The device identifier is split by character group (EDT-046): digits, the special
//! characters `= + - _ / : & * ? , . ;`, and everything else. A change of group starts a new
//! part; with fewer columns than parts the surplus goes into the last column. Joining the
//! columns back is plain concatenation, so an unchanged row round-trips exactly.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::object::{Document, Object};
use crate::value::Value;

/// The scheme group of the table-edit schemes for functions (EDT-047: per user).
pub const SCHEME_GROUP: &str = "table_edit.functions";

/// The characters that form a group of their own (EDT-046).
pub const SPECIAL: &str = "=+-_/:&*?,.;";

/// How many indexes of an indexed property table editing offers as columns (NEWS-010), of
/// the thousand supplementary fields a function has.
pub const INDEXED_COLUMNS: u16 = 200;
/// The indexed property of functions table editing offers per index (NEWS-010).
pub const SUPPLEMENTARY_KEY: &str = "supplementary_field";

/// A property column's key and slot (NEWS-010, NEWS-023): `key[n]` is index `n` of an
/// indexed property, a plain key its only value.
pub fn column_key(column: &str) -> (&str, u16) {
    if let Some((key, rest)) = column.split_once('[')
        && let Some(n) = rest.strip_suffix(']')
        && let Ok(slot) = n.parse::<u16>()
    {
        return (key, slot);
    }
    (column, 0)
}

/// The column of index `slot` of indexed property `key`.
pub fn indexed_column(key: &str, slot: u16) -> String {
    format!("{key}[{slot}]")
}

/// A table-edit scheme (EDT-047).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableScheme {
    /// Split the device identifier over the DT columns.
    pub distribute_dt: bool,
    /// The headings of the DT columns; their number is the number of parts.
    pub dt_columns: Vec<String>,
    /// Property keys shown as columns, in order.
    pub columns: Vec<String>,
}

impl Default for TableScheme {
    fn default() -> Self {
        TableScheme {
            distribute_dt: false,
            dt_columns: (1..=5).map(|n| format!("Section {n}")).collect(),
            columns: [
                crate::function::FUNCTION_TEXT_KEY,
                "technical_characteristics",
                "engraving_text",
            ]
            .map(str::to_string)
            .to_vec(),
        }
    }
}

impl TableScheme {
    pub fn to_values(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([
            ("distribute_dt".to_string(), Value::Bool(self.distribute_dt)),
            (
                "dt_columns".to_string(),
                Value::Text(self.dt_columns.join(";")),
            ),
            ("columns".to_string(), Value::Text(self.columns.join(";"))),
        ])
    }

    /// The scheme from its stored values; what is missing keeps the default.
    pub fn from_values(v: &BTreeMap<String, Value>) -> TableScheme {
        let d = TableScheme::default();
        let list = |k: &str| -> Option<Vec<String>> {
            match v.get(k) {
                Some(Value::Text(t)) => Some(
                    t.split(';')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect(),
                ),
                _ => None,
            }
        };
        let dt_columns = list("dt_columns")
            .filter(|c| !c.is_empty())
            .unwrap_or(d.dt_columns);
        TableScheme {
            distribute_dt: match v.get("distribute_dt") {
                Some(Value::Bool(b)) => *b,
                _ => d.distribute_dt,
            },
            dt_columns,
            columns: list("columns").unwrap_or(d.columns),
        }
    }
}

/// The shipped scheme for fluid devices tagged after ISO 1219-2 (FLU-022).
pub const FLUID_SCHEME: &str = "Fluid devices (ISO 1219-2)";

impl TableScheme {
    /// The scheme of fluid devices (FLU-022): the higher-level function number, and the DT
    /// distributed over its media code, circuit and item.
    pub fn fluid() -> TableScheme {
        let mut columns = vec![
            crate::identifier::Block::FunctionDesignation
                .key()
                .to_string(),
        ];
        columns.extend(TableScheme::default().columns);
        TableScheme {
            distribute_dt: true,
            dt_columns: ["Media code", "Circuit number", "Separator", "Item number"]
                .map(str::to_string)
                .to_vec(),
            columns,
        }
    }
}

/// The schemes shipped: Default, and one for fluid devices (FLU-022).
pub fn default_schemes() -> crate::scheme::SchemeSet {
    let mut set = crate::scheme::SchemeSet::new(SCHEME_GROUP, TableScheme::default().to_values());
    set.ship(
        FLUID_SCHEME,
        "Media code, circuit and item number of fluid devices in columns of their own",
        TableScheme::fluid().to_values(),
    );
    set
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Digit,
    Special,
    Other,
}

fn group(c: char) -> Group {
    if c.is_ascii_digit() {
        Group::Digit
    } else if SPECIAL.contains(c) {
        Group::Special
    } else {
        Group::Other
    }
}

/// Splits `identifier` into `columns` parts by character group (EDT-046); the surplus goes
/// into the last column, missing parts are empty. Always `columns` entries (at least one).
pub fn split(identifier: &str, columns: usize) -> Vec<String> {
    let columns = columns.max(1);
    let mut runs: Vec<String> = Vec::new();
    let mut last = None;
    for c in identifier.chars() {
        let g = group(c);
        match runs.last_mut() {
            Some(run) if last == Some(g) => run.push(c),
            _ => runs.push(c.to_string()),
        }
        last = Some(g);
    }
    let mut out: Vec<String> = runs.iter().take(columns).cloned().collect();
    if runs.len() > columns {
        let rest: String = runs[columns..].concat();
        out.last_mut().expect("columns ≥ 1").push_str(&rest);
    }
    out.resize(columns, String::new());
    out
}

/// The identifier the parts make: their concatenation.
pub fn join(parts: &[String]) -> String {
    parts.concat()
}

/// How a component's own arrangement reads in the arrangement column.
pub const OWN_ARRANGEMENT: &str = "User defined";

/// The property arrangement column of component `o` (DEV-040: an alternative way to
/// assign one): the named arrangement it uses, "Default setting", "User defined" for its
/// own, or empty when nothing is chosen. `None` for a function without a symbol.
pub fn arrangement_cell(doc: &Document, o: &Object) -> Option<String> {
    use crate::component::ArrangementChoice;
    let a = crate::component::arrangements(doc, o)?;
    Some(match a.choice {
        ArrangementChoice::Own => OWN_ARRANGEMENT.to_string(),
        ArrangementChoice::Named(name) => name,
        ArrangementChoice::DefaultSetting => crate::symbol::DEFAULT_SETTING.to_string(),
        ArrangementChoice::Automatic => String::new(),
    })
}

/// The changes giving component `o` the arrangement typed in its cell: empty chooses
/// nothing, "Default setting" the placeholders, a name one of the project's arrangements or
/// the symbol's own for its variant; its own arrangement stays as it is.
pub fn arrangement_changes(doc: &Document, o: &Object, text: &str) -> Result<Vec<Change>, String> {
    use crate::component::ArrangementChoice;
    let a = crate::component::arrangements(doc, o)
        .ok_or("The function shows no symbol: it has no property arrangement")?;
    let text = text.trim();
    let choice = match text {
        "" => ArrangementChoice::Automatic,
        OWN_ARRANGEMENT => return Ok(Vec::new()),
        crate::symbol::DEFAULT_SETTING => ArrangementChoice::DefaultSetting,
        name => {
            let known = crate::project_arrangements::for_symbol(doc, &a.symbol)
                .iter()
                .any(|n| n.name == name)
                || a.predefined.iter().any(|(n, _)| n == name);
            if !known {
                return Err(format!(
                    "There is no property arrangement {name} for this symbol variant"
                ));
            }
            ArrangementChoice::Named(name.to_string())
        }
    };
    Ok(crate::component::choice_changes(o, &choice, &a.shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_split_by_character_group() {
        // EDT-046 acceptance: "1V2" under three headings gives 1, V, 2.
        assert_eq!(split("1V2", 3), ["1", "V", "2"]);
        // Surplus parts go into the last column; missing ones are empty.
        assert_eq!(split("0W4", 2), ["0", "W4"]);
        assert_eq!(split("K1", 5), ["K", "1", "", "", ""]);
        assert_eq!(split("K1.2", 5), ["K", "1", ".", "2", ""]);
        assert_eq!(split("", 2), ["", ""]);
        assert_eq!(split("ABC", 0), ["ABC"], "one column at least");
        for id in ["1V2", "K1.2", "Q12-A", "Ü3"] {
            assert_eq!(join(&split(id, 2)), id, "round trip");
            assert_eq!(join(&split(id, 5)), id, "round trip");
        }
    }

    #[test]
    fn schemes_round_trip_through_their_values() {
        let s = TableScheme {
            distribute_dt: true,
            dt_columns: vec!["Circuit".into(), "Code".into(), "Item".into()],
            columns: vec!["technical_characteristics".into()],
        };
        assert_eq!(TableScheme::from_values(&s.to_values()), s);
        assert_eq!(
            TableScheme::from_values(&BTreeMap::new()),
            TableScheme::default()
        );
    }

    #[test]
    fn a_column_names_an_index_of_an_indexed_property() {
        // NEWS-010: supplementary field 150 is a column of its own.
        assert_eq!(
            column_key("supplementary_field[150]"),
            ("supplementary_field", 150)
        );
        assert_eq!(column_key("function_text"), ("function_text", 0));
        assert_eq!(column_key("odd[x]"), ("odd[x]", 0));
        assert_eq!(
            indexed_column(SUPPLEMENTARY_KEY, 150),
            "supplementary_field[150]"
        );
    }
}
