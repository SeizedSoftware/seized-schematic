//! The macros a part references (T5.3; spec PART-014, MD-012).
//!
//! A part stores a schematic macro with a preset variant, one per supported standard, and up
//! to ten company-standard rows of (name, macro, preset variant); and a graphical macro with
//! its preset variant. Which schematic macro a placement uses follows the project's
//! preferred standards (MD-012): the company-standard row named like the project's company
//! standard (the topmost on duplicate names), else the macro of the project's standard, else
//! the part's plain schematic macro. Inserting the chosen macro is Phase 6's.

use crate::object::Object;
use crate::value::Value;

pub const SCHEMATIC_KEY: &str = "part.schematic_macro";
pub const SCHEMATIC_VARIANT_KEY: &str = "part.schematic_macro_preset_variant";
/// Hand-written (the catalog has the part reference's only): the 3D macro (PART-014).
pub const GRAPHICAL_KEY: &str = "part.graphical_macro";
pub const GRAPHICAL_VARIANT_KEY: &str = "part.graphical_macro_preset_variant";
pub const COMPANY_NAME_KEY: &str = "part.schematic_macro_name_for_company_standard";
pub const COMPANY_MACRO_KEY: &str = "part.schematic_macro_macro_for_company_standard";
pub const COMPANY_VARIANT_KEY: &str = "part.schematic_macro_preset_variant_for_company_standard";
/// The most company-standard rows a part holds.
pub const COMPANY_ROWS: u16 = 10;

/// The project's preferred company standard for inserting schematic macros (MD-012).
pub const COMPANY_SETTING: &str = "project.management.macro_company_standard";
/// The project's preferred standard for inserting schematic macros (MD-012).
pub const STANDARD_SETTING: &str = "project.management.macro_standard";
/// The standard for generating schematic macros in a macro project (MD-012): a company
/// standard or a standard, never both, written into every generated schematic macro.
pub const GENERATION_COMPANY_SETTING: &str = "project.management.generation_company_standard";
pub const GENERATION_STANDARD_SETTING: &str = "project.management.generation_standard";

/// A standard parts can store a schematic macro for (PART-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standard {
    Iec,
    GbCcc,
    Gost,
    NfpaInch,
    NfpaMm,
}

impl Standard {
    pub const ALL: [Standard; 5] = [
        Standard::Iec,
        Standard::GbCcc,
        Standard::Gost,
        Standard::NfpaInch,
        Standard::NfpaMm,
    ];
    /// The setting's keys: none first, then each standard's.
    pub const KEYS: [&'static str; 6] = ["", "iec", "gb_ccc", "gost", "nfpa_inch", "nfpa_mm"];

    pub fn key(self) -> &'static str {
        Self::KEYS[Self::ALL.iter().position(|s| *s == self).unwrap_or(0) + 1]
    }

    pub fn from_key(key: &str) -> Option<Standard> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// The part's macro and preset variant properties of this standard.
    pub fn keys(self) -> (String, String) {
        (
            format!("{SCHEMATIC_KEY}_{}", self.key()),
            format!("{SCHEMATIC_VARIANT_KEY}_for_{}", self.key()),
        )
    }
}

/// A macro file with its preset variant; `None` is "Undefined" (PART-014): none chosen, or
/// stored before variants existed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroRef {
    pub file: String,
    pub variant: Option<i64>,
}

fn reference(o: &Object, key: &str, variant: &str, slot: u16) -> Option<MacroRef> {
    let file = o.props.get(key, slot).and_then(Value::as_text)?.trim();
    (!file.is_empty()).then(|| MacroRef {
        file: file.to_string(),
        variant: o.props.get(variant, slot).and_then(Value::as_int),
    })
}

/// The company-standard rows of `part`, top to bottom: (name, macro), rows without a macro
/// left out.
pub fn company_rows(part: &Object) -> Vec<(String, MacroRef)> {
    (1..=COMPANY_ROWS)
        .filter_map(|slot| {
            let name = part
                .props
                .get(COMPANY_NAME_KEY, slot)
                .and_then(Value::as_text)
                .unwrap_or("")
                .trim();
            let m = reference(part, COMPANY_MACRO_KEY, COMPANY_VARIANT_KEY, slot)?;
            Some((name.to_string(), m))
        })
        .collect()
}

/// The schematic macro inserting `part` uses under the preferred `company` standard and
/// `standard` (MD-012): the company row of that name, the topmost on duplicates; else the
/// standard's macro; else the plain schematic macro. None when the part stores no macro.
pub fn schematic(part: &Object, company: &str, standard: Option<Standard>) -> Option<MacroRef> {
    let company = company.trim();
    let from_company = (!company.is_empty())
        .then(|| {
            company_rows(part)
                .into_iter()
                .find(|(n, _)| n == company)
                .map(|(_, m)| m)
        })
        .flatten();
    from_company
        .or_else(|| {
            standard.and_then(|s| {
                let (m, v) = s.keys();
                reference(part, &m, &v, 0)
            })
        })
        .or_else(|| reference(part, SCHEMATIC_KEY, SCHEMATIC_VARIANT_KEY, 0))
}

/// The graphical (3D) macro of `part` (PART-014); without one, the layout builds a cuboid
/// from its width, height and depth.
pub fn graphical(part: &Object) -> Option<MacroRef> {
    reference(part, GRAPHICAL_KEY, GRAPHICAL_VARIANT_KEY, 0)
}

/// Whether `part` stores any schematic macro: plain, of a standard or of a company standard.
pub fn has_schematic(part: &Object) -> bool {
    schematic(part, "", None).is_some()
        || Standard::ALL
            .into_iter()
            .any(|s| schematic(part, "", Some(s)).is_some())
        || !company_rows(part).is_empty()
}

/// What the editor tells about `part`'s macros without refusing it (PART-014): a module
/// saved without a schematic macro.
pub fn notices(part: &Object) -> Vec<String> {
    let module = part
        .get(crate::parts::RECORD_TYPE_KEY)
        .and_then(Value::as_int)
        == Some(crate::format::Choice::code(
            crate::parts::RecordType::Module,
        ));
    if module && !has_schematic(part) {
        vec![format!(
            "Module {} has no schematic macro",
            crate::parts::Part(part).label()
        )]
    } else {
        Vec::new()
    }
}

/// The company standard names the parts of `doc` use, sorted, each once: the choices of a
/// company-standard row's name (PART-014 "selectable from existing").
pub fn company_names<'a>(parts: impl Iterator<Item = &'a Object>) -> Vec<String> {
    let mut v: Vec<String> = parts
        .flat_map(|o| {
            (1..=COMPANY_ROWS).filter_map(|slot| {
                o.props
                    .get(COMPANY_NAME_KEY, slot)
                    .and_then(Value::as_text)
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .map(str::to_string)
            })
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts;

    fn part(values: &[(&str, u16, Value)]) -> Object {
        let mut o = Object::new(parts::CLASS);
        for (k, slot, v) in values {
            o.props.insert_raw(k, *slot, v.clone());
        }
        o
    }

    fn t(s: &str) -> Value {
        Value::Text(s.into())
    }

    #[test]
    fn the_topmost_company_row_wins_then_the_standard_then_the_plain_macro() {
        // PART-014 acceptance: two rows with the same company standard name: the first
        // macro is used. MD-012 acceptance: with both settings given and both macros
        // stored, the company standard's macro is inserted.
        let p = part(&[
            (SCHEMATIC_KEY, 0, t("plain.ema")),
            (SCHEMATIC_VARIANT_KEY, 0, Value::Int(2)),
            ("part.schematic_macro_iec", 0, t("iec.ema")),
            (COMPANY_NAME_KEY, 1, t("Other")),
            (COMPANY_MACRO_KEY, 1, t("other.ema")),
            (COMPANY_NAME_KEY, 2, t("ACME")),
            (COMPANY_MACRO_KEY, 2, t("acme1.ema")),
            (COMPANY_VARIANT_KEY, 2, Value::Int(3)),
            (COMPANY_NAME_KEY, 3, t("ACME")),
            (COMPANY_MACRO_KEY, 3, t("acme2.ema")),
        ]);
        let m = schematic(&p, "ACME", Some(Standard::Iec)).unwrap();
        assert_eq!(
            m,
            MacroRef {
                file: "acme1.ema".into(),
                variant: Some(3)
            }
        );
        assert_eq!(
            schematic(&p, "Nobody", Some(Standard::Iec)).unwrap().file,
            "iec.ema"
        );
        assert_eq!(
            schematic(&p, "", Some(Standard::Gost)).unwrap(),
            MacroRef {
                file: "plain.ema".into(),
                variant: Some(2)
            },
            "no GOST macro: the plain one"
        );
        assert_eq!(schematic(&part(&[]), "ACME", None), None);
        assert!(has_schematic(&p));
        assert!(notices(&p).is_empty(), "not a module");
        let module = part(&[
            (crate::parts::NUMBER_KEY, 0, t("M1")),
            (crate::parts::RECORD_TYPE_KEY, 0, Value::Int(2)),
        ]);
        assert_eq!(notices(&module).len(), 1);
        let mut with = module.clone();
        with.props
            .insert_raw("part.schematic_macro_gost", 0, t("g.ema"));
        assert!(notices(&with).is_empty());
        assert_eq!(company_names([&p].into_iter()), vec!["ACME", "Other"]);
    }

    #[test]
    fn an_unset_variant_is_undefined_and_keys_round_trip() {
        let p = part(&[(GRAPHICAL_KEY, 0, t("box.e3d"))]);
        assert_eq!(graphical(&p).unwrap().variant, None);
        for s in Standard::ALL {
            assert_eq!(Standard::from_key(s.key()), Some(s));
        }
        assert_eq!(Standard::from_key(""), None);
        assert_eq!(
            Standard::NfpaMm.keys(),
            (
                "part.schematic_macro_nfpa_mm".to_string(),
                "part.schematic_macro_preset_variant_for_nfpa_mm".to_string()
            )
        );
    }
}
