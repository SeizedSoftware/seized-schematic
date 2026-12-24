//! What a macro file gives a schematic component besides its variables (T14.26; spec ECM-043,
//! ECM-046, ECA-038, ECA-041): the parameters choosing its variant and representation type,
//! with the values the file offers, and the placeholders whose value set a parameter names.

use crate::config_model as cm;
use crate::config_resource::Offered;
use crate::function::Representation;
use crate::macros::Variant;
use crate::object::Object;

/// The representation types a parameter names (ECA-041), in the mapping list's order.
const TYPES: [Representation; 12] = [
    Representation::MultiLine,
    Representation::SingleLine,
    Representation::PairCrossReference,
    Representation::Overview,
    Representation::Graphical,
    Representation::PanelLayout,
    Representation::PAndI,
    Representation::FluidPower,
    Representation::Topology,
    Representation::Functional,
    Representation::PrePlanning,
    Representation::FluidFunctionOverview,
];

/// The names of [`TYPES`] a new model has (ECA-041): the German list.
pub const DEFAULT_TYPE_NAMES: &str = "Allpolig,Einpolig,Paarquerverweis,Übersicht,Grafik,Schaltschrankaufbau,Fließschema,Allpolig Fluid,Topologie,Funktional,Vorplanung,Funktionsübersicht Fluid";

/// How a macro's variants are written in the variant parameter (ECA-038).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Enumeration {
    /// A, B, C …
    #[default]
    Letters,
    /// 1, 2, 3 …
    Numbers,
    /// Either.
    Mixed,
}

impl Enumeration {
    /// The model variable's value; not set, variants are letters as in the macro file.
    pub fn of(text: &str) -> Enumeration {
        match text.trim().to_lowercase().as_str() {
            "numeric" => Enumeration::Numbers,
            "mixed" => Enumeration::Mixed,
            _ => Enumeration::Letters,
        }
    }

    /// Variant `letter` as written.
    fn labels(self, letter: char) -> Vec<String> {
        let number = (letter as u32)
            .checked_sub('A' as u32)
            .map(|n| (n + 1).to_string());
        match self {
            Enumeration::Letters => vec![letter.to_string()],
            Enumeration::Numbers => number.into_iter().collect(),
            Enumeration::Mixed => std::iter::once(letter.to_string()).chain(number).collect(),
        }
    }
}

/// How the parameters of a model name a macro's variant.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Naming {
    /// The variant parameter's name; empty: none.
    pub variant: String,
    /// The representation type parameter's name; empty: none.
    pub representation: String,
    pub enumeration: Enumeration,
    /// The names of [`TYPES`], in their order.
    pub type_names: Vec<String>,
}

impl Naming {
    /// The mapping list `text` (ECA-041), comma-separated.
    pub fn parse_type_names(text: &str) -> Vec<String> {
        text.split(',').map(|t| t.trim().to_string()).collect()
    }

    fn type_name(&self, code: i64) -> Option<String> {
        let r = Representation::from_code(code)?;
        let k = TYPES.iter().position(|t| *t == r)?;
        Some(
            self.type_names
                .get(k)
                .filter(|n| !n.is_empty())
                .cloned()
                .unwrap_or_else(|| r.label().to_string()),
        )
    }

    /// The code of representation type `name`: by the mapping list, else by its own name.
    pub fn type_code(&self, name: &str) -> Option<i64> {
        let same = |a: &str| a.to_lowercase() == name.trim().to_lowercase();
        TYPES
            .iter()
            .enumerate()
            .find(|(k, r)| self.type_names.get(*k).is_some_and(|n| same(n)) || same(r.label()))
            .map(|(_, r)| r.code())
    }

    /// The parameters a window macro of `variants` offers (ECM-043): its variant and its
    /// representation type, each with the values the file has and the first as default.
    pub fn offered(&self, variants: &[Variant]) -> Vec<Offered> {
        let mut out = Vec::new();
        let mut add = |name: &str, choices: Vec<String>, comment: &str| {
            if !name.is_empty()
                && let Some(first) = choices.first()
            {
                out.push(Offered {
                    name: name.to_string(),
                    ty: "String".into(),
                    default: first.clone(),
                    comment: comment.into(),
                    choices,
                    kind: None,
                });
            }
        };
        add(
            &self.variant,
            variants
                .iter()
                .flat_map(|v| self.enumeration.labels(v.letter))
                .collect(),
            "The macro variant (ECA-041)",
        );
        let mut types: Vec<String> = Vec::new();
        for n in variants
            .iter()
            .filter_map(|v| self.type_name(v.representation?))
        {
            if !types.contains(&n) {
                types.push(n);
            }
        }
        add(
            &self.representation,
            types,
            "The macro's representation type (ECA-041)",
        );
        out
    }

    /// The variant of `variants` that the values of the two parameters choose (ECM-043);
    /// a macro of one variant needs no choice, one of several refuses to guess.
    pub fn choose(
        &self,
        variants: &[Variant],
        variant: Option<&str>,
        representation: Option<&str>,
    ) -> Result<char, String> {
        let given = |t: Option<&str>| t.map(str::trim).filter(|t| !t.is_empty()).map(String::from);
        let (variant, representation) = (given(variant), given(representation));
        let code = match &representation {
            Some(r) => Some(
                self.type_code(r)
                    .ok_or_else(|| format!("there is no representation type {r}"))?,
            ),
            None => None,
        };
        let fitting: Vec<&Variant> = variants
            .iter()
            .filter(|v| code.is_none() || v.representation == code)
            .filter(|v| {
                variant.as_ref().is_none_or(|t| {
                    self.enumeration
                        .labels(v.letter)
                        .iter()
                        .any(|l| l.eq_ignore_ascii_case(t))
                })
            })
            .collect();
        match (fitting.as_slice(), &variant) {
            ([one], _) => Ok(one.letter),
            ([first, ..], Some(_)) => Ok(first.letter),
            ([], _) => Err(match (variant, representation) {
                (Some(v), Some(r)) => format!("no variant {v} of representation type {r}"),
                (Some(v), None) => format!("no variant {v}"),
                (None, Some(r)) => format!("no variant of representation type {r}"),
                (None, None) => "no variant".to_string(),
            }),
            (_, None) => Err(format!(
                "several variants, and no parameter {} says which",
                self.variant
            )),
        }
    }
}

/// The parameter whose value names the value set of placeholder object `o` (ECM-043): what
/// stands in a name of the form `#<Name>`.
pub fn value_set_parameter(o: &Object) -> Option<&str> {
    o.text(crate::placeholder::NAME_KEY)
        .trim()
        .strip_prefix("#<")?
        .strip_suffix('>')
        .map(str::trim)
        .filter(|n| cm::check_name(n).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variants(v: &[(char, Option<Representation>)]) -> Vec<Variant> {
        v.iter()
            .map(|(l, r)| Variant {
                representation: r.map(Representation::code),
                ..Variant::new(*l)
            })
            .collect()
    }

    #[test]
    fn the_parameters_offer_what_the_file_has_and_choose_from_it() {
        // ECA-041 AC, ECM-043, ECA-038.
        let n = Naming {
            variant: "Variant".into(),
            representation: "Type".into(),
            enumeration: Enumeration::Letters,
            type_names: Naming::parse_type_names(DEFAULT_TYPE_NAMES),
        };
        assert_eq!(n.type_names.len(), TYPES.len());
        let v = variants(&[
            ('A', Some(Representation::MultiLine)),
            ('B', Some(Representation::SingleLine)),
            ('C', Some(Representation::SingleLine)),
        ]);
        let o = n.offered(&v);
        assert_eq!(o[0].choices, ["A", "B", "C"]);
        assert_eq!(o[0].default, "A");
        assert_eq!(o[1].choices, ["Allpolig", "Einpolig"]);
        assert_eq!(n.choose(&v, Some("B"), None), Ok('B'));
        assert_eq!(n.choose(&v, Some("C"), Some("Einpolig")), Ok('C'));
        // The type alone chooses when it has one variant, by either name.
        assert_eq!(n.choose(&v, None, Some("multi-line")), Ok('A'));
        assert!(n.choose(&v, None, Some("Einpolig")).is_err());
        assert!(n.choose(&v, Some("A"), Some("Einpolig")).is_err());
        assert!(n.choose(&v, Some("A"), Some("Nonsense")).is_err());
        assert!(n.choose(&v, None, None).unwrap_err().contains("Variant"));
        assert_eq!(n.choose(&v[..1], None, None), Ok('A'));
        let numbers = Naming {
            enumeration: Enumeration::of("Numeric"),
            ..n.clone()
        };
        assert_eq!(numbers.offered(&v)[0].choices, ["1", "2", "3"]);
        assert_eq!(numbers.choose(&v, Some("2"), None), Ok('B'));
        assert!(numbers.choose(&v, Some("B"), None).is_err());
        let mixed = Naming {
            enumeration: Enumeration::of("Mixed"),
            ..n
        };
        assert_eq!(mixed.choose(&v, Some("2"), None), Ok('B'));
        assert_eq!(mixed.choose(&v, Some("b"), None), Ok('B'));
    }

    #[test]
    fn a_placeholder_names_its_value_set_parameter() {
        let mut o = Object::new(crate::placeholder::CLASS);
        for (name, want) in [
            ("#<Voltage>", Some("Voltage")),
            ("Voltage", None),
            ("#<>", None),
        ] {
            o.props.insert_raw(
                crate::placeholder::NAME_KEY,
                0,
                crate::value::Value::Text(name.into()),
            );
            assert_eq!(value_set_parameter(&o), want, "{name}");
        }
    }
}
