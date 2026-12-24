//! Texts put together from formulas: the names of the rows of harness trees (spec HDOC-070,
//! HDOC-072) and the property tags of the integration hub (HDOC-071). A template is a row of
//! tags, each a formula in a colour, and separators, which can hide where a value beside them
//! is missing.

use serde::{Deserialize, Serialize};

use crate::formula::{Env, Formula, Opener, evaluate};
use crate::value::Value;

/// One piece of a template, in the order shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Piece {
    Tag {
        formula: Formula,
        /// `#rrggbb`; empty: the colour of the text around it.
        #[serde(default)]
        color: String,
    },
    Separator {
        text: String,
        /// Left out unless values stand on both sides of it.
        hide: bool,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Template(pub Vec<Piece>);

/// What a piece shows: its text and its own colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub text: String,
    pub color: Option<[u8; 3]>,
}

impl Template {
    /// The template a setting holds; nothing when it is empty or does not read.
    pub fn parse(text: &str) -> Option<Template> {
        let t: Template = serde_json::from_str(text).ok()?;
        (!t.0.is_empty()).then_some(t)
    }

    /// As a setting holds it: an empty template as an empty text.
    pub fn to_value(&self) -> Value {
        Value::Text(if self.0.is_empty() {
            String::new()
        } else {
            serde_json::to_string(self).expect("a template serializes")
        })
    }

    /// Whether every tag's formula ends in something that can be shown.
    pub fn check(&self) -> Result<(), String> {
        for p in &self.0 {
            if let Piece::Tag { formula, .. } = p
                && !matches!(formula.output(), Ok(Some(_)))
            {
                return Err(format!("{}: gives no text", formula.describe()));
            }
        }
        Ok(())
    }

    /// The template in words, as a button shows it.
    pub fn describe(&self) -> String {
        let of = |p: &Piece| match p {
            Piece::Tag { formula, .. } => format!("[{}]", formula.describe()),
            Piece::Separator { text, .. } => text.clone(),
        };
        self.0.iter().map(of).collect()
    }

    /// The pieces with a text for what `env` holds. A hiding separator shows once between two
    /// values, however many empty tags lie between them.
    pub fn shown(&self, env: &Env) -> Vec<Shown> {
        let texts: Vec<Option<String>> = self
            .0
            .iter()
            .map(|p| match p {
                Piece::Tag { formula, .. } => evaluate(formula, env)
                    .text(env.format)
                    .filter(|t| !t.is_empty()),
                Piece::Separator { .. } => None,
            })
            .collect();
        let mut out = Vec::new();
        let mut value_before = false;
        for (k, p) in self.0.iter().enumerate() {
            match p {
                Piece::Tag { color, .. } => {
                    if let Some(text) = &texts[k] {
                        value_before = true;
                        out.push(Shown {
                            text: text.clone(),
                            color: crate::config_prefs::parse_colour(color),
                        });
                    }
                }
                Piece::Separator { text, hide } => {
                    if *hide && !(value_before && texts[k..].iter().any(Option::is_some)) {
                        continue;
                    }
                    value_before = false;
                    out.push(Shown {
                        text: text.clone(),
                        color: None,
                    });
                }
            }
        }
        out
    }

    /// All of it as one text.
    pub fn text(&self, env: &Env) -> String {
        self.shown(env).into_iter().map(|s| s.text).collect()
    }
}

/// What a scheme has a template for (HDOC-071), the narrower kinds first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Connection,
    SpecialComponent,
    ConnectableComponent,
    ConnectableObject,
    Part,
}

impl Group {
    pub const ALL: [Group; 5] = [
        Group::Connection,
        Group::SpecialComponent,
        Group::ConnectableComponent,
        Group::ConnectableObject,
        Group::Part,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Group::Connection => "Any connection",
            Group::SpecialComponent => "Any special component",
            Group::ConnectableComponent => "Any connectable component",
            Group::ConnectableObject => "Any connectable object",
            Group::Part => "Any supported part",
        }
    }

    /// The properties its formulas read.
    pub fn opener(self) -> Opener {
        match self {
            Group::Connection => Opener::WireSymbol,
            _ => Opener::Symbol,
        }
    }

    /// The groups an item of type `t` belongs to, the narrowest first.
    pub fn of(t: Option<crate::harness_library::ItemType>, connection: bool) -> Vec<Group> {
        use crate::harness_library::ItemType;
        if connection {
            return vec![Group::Connection];
        }
        let mut out = Vec::new();
        if let Some(t) = t {
            if t.is_special_component() {
                out.push(Group::SpecialComponent);
            }
            // A relay, a protection device, a terminal: wired, but no plug.
            if t.is_device_category() || t == ItemType::Terminal {
                out.push(Group::ConnectableComponent);
            }
            if t.is_connectable() {
                out.push(Group::ConnectableObject);
            }
        }
        out.push(Group::Part);
        out
    }
}

/// A named property tag scheme of the integration hub (HDOC-071).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    pub name: String,
    /// The tooltip where the scheme is chosen.
    #[serde(default)]
    pub description: String,
    /// The most characters a tag shows; 0: all.
    #[serde(default)]
    pub max_length: usize,
    #[serde(default)]
    pub templates: std::collections::BTreeMap<Group, Template>,
}

impl Scheme {
    /// The template for an item in `groups`, the narrowest that has one.
    pub fn template(&self, groups: &[Group]) -> Option<&Template> {
        groups
            .iter()
            .filter_map(|g| self.templates.get(g))
            .find(|t| !t.0.is_empty())
    }

    /// The tags of an item in `groups` that `env` holds, cut to the longest length.
    pub fn tags(&self, groups: &[Group], env: &Env) -> Vec<Shown> {
        let mut out = self
            .template(groups)
            .map(|t| t.shown(env))
            .unwrap_or_default();
        if self.max_length > 0 {
            for s in &mut out {
                if s.text.chars().count() > self.max_length {
                    s.text = s.text.chars().take(self.max_length).collect::<String>() + "…";
                }
            }
        }
        out
    }
}

/// The schemes a setting or a file holds.
pub fn parse_schemes(text: &str) -> Result<Vec<Scheme>, String> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(text).map_err(|e| e.to_string())
}

/// `schemes` as a setting or a file holds them; every name is given once.
pub fn schemes_text(schemes: &[Scheme]) -> Result<String, String> {
    for (k, s) in schemes.iter().enumerate() {
        if s.name.trim().is_empty() {
            return Err("A scheme needs a name".into());
        }
        if schemes[..k].iter().any(|o| o.name == s.name) {
            return Err(format!("{}: the name is taken", s.name));
        }
        for t in s.templates.values() {
            t.check()?;
        }
    }
    serde_json::to_string_pretty(schemes).map_err(|e| e.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::formula::{Step, Type};
    use crate::object::{Document, Object};
    use crate::value::DisplayFormat;

    /// A format with every setting as delivered.
    pub(crate) fn plain_format() -> DisplayFormat {
        let s = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        DisplayFormat::from_settings(&s, crate::value::Lang::new("en"))
    }

    fn tag(key: &str) -> Piece {
        Piece::Tag {
            formula: Formula {
                steps: vec![Step::Property {
                    scope: crate::formula::Scope::Object,
                    key: key.into(),
                    name: key.into(),
                    ty: Type::Text,
                }],
            },
            color: "#ff0000".into(),
        }
    }

    fn separator(hide: bool) -> Piece {
        Piece::Separator {
            text: "; ".into(),
            hide,
        }
    }

    fn text(t: &Template, values: &[(&'static str, &str)]) -> String {
        let doc = Document::default();
        let mut o = Object::new("x");
        for (k, v) in values {
            o.props.insert_raw(k, 0, Value::Text((*v).into()));
        }
        t.text(&Env {
            doc: &doc,
            object: Some(&o),
            part: None,
            document: None,
            project: None,
            format: &plain_format(),
        })
    }

    #[test]
    fn a_hiding_separator_shows_only_between_two_values() {
        // HDOC-071 AC: a separator that hides when a value beside it is empty.
        let hiding = Template(vec![
            tag("a"),
            separator(true),
            tag("b"),
            separator(true),
            tag("c"),
        ]);
        assert_eq!(
            text(&hiding, &[("a", "1"), ("b", "2"), ("c", "3")]),
            "1; 2; 3"
        );
        assert_eq!(text(&hiding, &[("a", "1"), ("c", "3")]), "1; 3");
        assert_eq!(text(&hiding, &[("b", "2")]), "2");
        assert_eq!(text(&hiding, &[]), "");
        let fixed = Template(vec![tag("a"), separator(false), tag("b")]);
        assert_eq!(text(&fixed, &[("a", "1")]), "1; ");
        let back = hiding.to_value();
        assert_eq!(Template::parse(back.as_text().unwrap()), Some(hiding));
    }

    #[test]
    fn a_scheme_takes_the_narrowest_template_and_cuts_long_tags() {
        use crate::harness_library::ItemType;
        let mut s = Scheme {
            name: "Parts".into(),
            max_length: 3,
            ..Default::default()
        };
        s.templates.insert(Group::Part, Template(vec![tag("a")]));
        s.templates
            .insert(Group::SpecialComponent, Template(vec![tag("b")]));
        let doc = Document::default();
        let mut o = Object::new("x");
        o.props.insert_raw("a", 0, Value::Text("abcdef".into()));
        o.props.insert_raw("b", 0, Value::Text("F1".into()));
        let env = Env {
            doc: &doc,
            object: Some(&o),
            part: None,
            document: None,
            project: None,
            format: &plain_format(),
        };
        let fuse = s.tags(&Group::of(Some(ItemType::Fuse), false), &env);
        assert_eq!(fuse[0].text, "F1");
        assert_eq!(fuse[0].color, Some([255, 0, 0]));
        let part = s.tags(&Group::of(Some(ItemType::Connector), false), &env);
        assert_eq!(part[0].text, "abc…");
        assert!(s.tags(&Group::of(None, true), &env).is_empty());
        let twice = [s.clone(), s.clone()];
        assert!(schemes_text(&twice).is_err());
        let text = schemes_text(&twice[..1]).unwrap();
        assert_eq!(parse_schemes(&text).unwrap(), [s]);
    }
}
