//! Identifier subclasses (T4.28; spec NUM-022, NUM-032, DEV-043): a project table of the
//! subclasses of identifiers (KF under K, …) with their task, product examples and a
//! comment, kept as named schemes in the online numbering settings. The displayed DT field
//! offers the subclasses of its identifier, and the subclass selection writes one as a new
//! DT.

use serde::{Deserialize, Serialize};

use crate::numbering::{Scheme as Named, Schemes};
use crate::value::{Lang, MlText};

/// The subclass schemes (TOML, [`crate::numbering::write_schemes`]).
pub const SCHEMES_SETTING: &str = "project.numbering.online.subclass_schemes";
/// The scheme in use.
pub const CURRENT_SETTING: &str = "project.numbering.online.subclass_scheme";
pub const DEFAULT_SCHEME: &str = "Default";

/// One subclass of an identifier.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Subclass {
    /// Its letters, the identifier's first: `KF` under `K`.
    pub subclass: String,
    /// Its purpose or task, e.g. "Processing signals".
    pub task: MlText,
    pub examples: MlText,
    pub comment: MlText,
}

/// A table of subclasses, in its order.
pub type Table = Vec<Subclass>;

/// The project's subclass schemes, with the (empty) default unless it redefines it.
pub fn schemes(s: &crate::settings::Settings) -> Schemes<Table> {
    let mut v: Schemes<Table> = crate::numbering::read_schemes(&s.text(SCHEMES_SETTING));
    v.entry(DEFAULT_SCHEME.to_string()).or_insert(Named {
        description: "No subclasses".into(),
        value: Table::new(),
    });
    v
}

/// The table of the project's current scheme (the default when it is gone).
pub fn current(s: &crate::settings::Settings) -> Table {
    let mut all = schemes(s);
    let name = s.text(CURRENT_SETTING);
    all.remove(name.as_str())
        .or_else(|| all.remove(DEFAULT_SCHEME))
        .map(|n| n.value)
        .unwrap_or_default()
}

/// The subclasses of identifier `letters` (NUM-032: the DT field's menu): those starting
/// with them and longer; every subclass for no letters.
pub fn of_identifier<'a>(table: &'a [Subclass], letters: &str) -> Vec<&'a Subclass> {
    let letters = letters.trim().to_uppercase();
    table
        .iter()
        .filter(|s| {
            let code = s.subclass.to_uppercase();
            letters.is_empty() || (code.starts_with(&letters) && code.len() > letters.len())
        })
        .collect()
}

/// The entry the filter of the subclass selection jumps to (DEV-043): the first subclass
/// starting with `typed`; else the first whose task, examples or comment (in `lang`)
/// contains it; any case.
pub fn find(table: &[Subclass], typed: &str, lang: &Lang) -> Option<usize> {
    let t = typed.trim().to_lowercase();
    if t.is_empty() {
        return None;
    }
    table
        .iter()
        .position(|s| s.subclass.to_lowercase().starts_with(&t))
        .or_else(|| {
            table.iter().position(|s| {
                [&s.task, &s.examples, &s.comment]
                    .iter()
                    .any(|m| text(m, lang).to_lowercase().contains(&t))
            })
        })
}

/// `m` in `lang`, else in any language it has.
pub fn text(m: &MlText, lang: &Lang) -> String {
    m.get(lang, lang)
        .or_else(|| m.0.values().next().map(String::as_str))
        .unwrap_or("")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(code: &str, task: &str) -> Subclass {
        Subclass {
            subclass: code.into(),
            task: MlText::single(Lang::new("en"), task),
            ..Default::default()
        }
    }

    #[test]
    fn a_subclass_appears_under_its_identifier() {
        // NUM-032 acceptance: define subclass KA under K; it appears in the DT field's menu.
        let table = vec![
            sub("KA", "Auxiliary contactor"),
            sub("KF", "Processing signals"),
            sub("QA", "Switching power"),
        ];
        let under_k: Vec<&str> = of_identifier(&table, "K")
            .iter()
            .map(|s| s.subclass.as_str())
            .collect();
        assert_eq!(under_k, ["KA", "KF"]);
        assert!(of_identifier(&table, "KF").is_empty(), "no deeper subclass");
        assert_eq!(of_identifier(&table, "").len(), 3);
    }

    #[test]
    fn the_filter_jumps_by_subclass_then_by_text() {
        // DEV-043: typing jumps to the first subclass starting with it, else to the first
        // entry whose texts contain it.
        let table = vec![
            sub("KA", "Auxiliary contactor"),
            sub("QA", "Switching power"),
        ];
        let en = Lang::new("en");
        assert_eq!(find(&table, "q", &en), Some(1));
        assert_eq!(find(&table, "contactor", &en), Some(0));
        assert_eq!(find(&table, "nothing", &en), None);
        assert_eq!(find(&table, "", &en), None);
    }

    #[test]
    fn schemes_read_back_with_the_default() {
        let mut all = Schemes::<Table>::new();
        all.insert(
            "IEC".into(),
            Named {
                description: String::new(),
                value: vec![sub("KF", "Processing signals")],
            },
        );
        let text = crate::numbering::write_schemes(&all);
        let back: Schemes<Table> = crate::numbering::read_schemes(&text);
        assert_eq!(back, all);
    }
}
