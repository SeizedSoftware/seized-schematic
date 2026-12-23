//! The search syntax of the insert center and parts management (T3.16; spec DEV-010): a
//! blank joins terms (AND), `|` separates alternatives (OR), a leading `-` negates a term,
//! `*` and `?` are wildcards, quotation marks keep a phrase together, and `t:<tag>` asks
//! for a tag. Case-insensitive. Terms match anywhere in a property (a local database's
//! behaviour: `Bus` finds `Interbus`).

/// One term of a query.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Term {
    /// Text found in one of the searched properties.
    Text { pattern: String, negated: bool },
    /// An object's tag, exactly (case-insensitive).
    Tag { name: String, negated: bool },
}

/// A parsed search: alternatives, each a set of terms that must all hold.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    alternatives: Vec<Vec<Term>>,
}

/// The tag prefix of a term (DEV-007).
pub const TAG_PREFIX: &str = "t:";

/// Splits `text` into words, a quoted phrase staying one word (its quotes dropped) and `|`
/// standing alone.
fn words(text: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut was_quoted = false;
    let flush = |word: &mut String, was_quoted: &mut bool, out: &mut Vec<(String, bool)>| {
        if !word.is_empty() || *was_quoted {
            out.push((std::mem::take(word), *was_quoted));
        }
        *was_quoted = false;
    };
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                was_quoted = true;
            }
            '|' if !quoted => {
                flush(&mut word, &mut was_quoted, &mut out);
                out.push(("|".into(), false));
            }
            c if c.is_whitespace() && !quoted => flush(&mut word, &mut was_quoted, &mut out),
            c => word.push(c),
        }
    }
    flush(&mut word, &mut was_quoted, &mut out);
    out
}

impl Query {
    /// Parses `text`; an empty text asks for nothing.
    pub fn parse(text: &str) -> Query {
        let mut alternatives = vec![Vec::new()];
        for (word, quoted) in words(text) {
            if word == "|" && !quoted {
                alternatives.push(Vec::new());
                continue;
            }
            let (negated, rest) = match word.strip_prefix('-') {
                Some(rest) if !quoted && !rest.is_empty() => (true, rest),
                _ => (false, word.as_str()),
            };
            let term = match rest.strip_prefix(TAG_PREFIX) {
                Some(name) if !quoted && !name.is_empty() => Term::Tag {
                    name: name.to_lowercase(),
                    negated,
                },
                _ if rest.is_empty() => continue,
                _ => Term::Text {
                    pattern: rest.to_lowercase(),
                    negated,
                },
            };
            alternatives.last_mut().expect("one at least").push(term);
        }
        alternatives.retain(|a| !a.is_empty());
        Query { alternatives }
    }

    /// Whether the query asks for anything.
    pub fn is_empty(&self) -> bool {
        self.alternatives.is_empty()
    }

    /// Whether an object with searched properties `fields` and tags `tags` matches; an
    /// empty query matches nothing.
    pub fn matches<S: AsRef<str>, T: AsRef<str>>(&self, fields: &[S], tags: &[T]) -> bool {
        self.alternatives.iter().any(|terms| {
            terms.iter().all(|t| match t {
                Term::Text { pattern, negated } => {
                    let found = fields
                        .iter()
                        .any(|f| crate::filter::wildcard(&format!("*{pattern}*"), f.as_ref()));
                    found != *negated
                }
                Term::Tag { name, negated } => {
                    let found = tags.iter().any(|x| x.as_ref().to_lowercase() == *name);
                    found != *negated
                }
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(q: &str, fields: &[&str]) -> bool {
        Query::parse(q).matches(fields, &[] as &[&str])
    }

    #[test]
    fn terms_combine_with_and_or_and_not() {
        // DEV-010: blank AND, | OR, - NOT, * and ?, phrases, case-insensitive, and a term
        // anywhere in a word ("Bus" finds "Interbus").
        let relay = ["K", "Relay coil", "coil_general"];
        assert!(hit("relay", &relay));
        assert!(hit("RELAY COIL", &relay), "both terms");
        assert!(!hit("relay motor", &relay), "AND");
        assert!(hit("motor | relay", &relay), "OR");
        assert!(!hit("relay -coil", &relay), "NOT");
        assert!(hit("relay -motor", &relay));
        assert!(hit("r?lay", &relay));
        assert!(hit("re*oil", &relay));
        assert!(hit("\"relay coil\"", &relay), "a phrase");
        assert!(!hit("\"coil relay\"", &relay), "in its order");
        assert!(hit("bus", &["Interbus"]), "inside a word");
        assert!(!hit("", &relay), "an empty search finds nothing");
        assert!(Query::parse("  | ").is_empty());
    }

    #[test]
    fn a_tag_prefix_asks_for_a_tag() {
        // DEV-007: t:<tag> finds objects with that tag, whatever their properties say.
        let q = Query::parse("t:Motor");
        assert!(q.matches(&["M"], &["motor"]));
        assert!(!q.matches(&["Motor"], &["pump"]), "a tag, not a property");
        assert!(Query::parse("-t:Motor").matches(&["M"], &["pump"]));
        assert!(Query::parse("t:Motor three").matches(&["Three-phase"], &["Motor"]));
        assert!(Query::parse("\"t:Motor\"").matches(&["has t:Motor in it"], &[] as &[&str]));
    }
}
