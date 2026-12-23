//! Table filters (T10.68; spec HDOC-019): conditions on a table's columns joined by And and
//! Or in nested groups, for nailboard tables and, later, workdesk and report tables.
//!
//! A cell is a number when it reads as one (a unit after it is allowed, "500 mm"), else
//! text. Equal and Not equal compare text exactly but ignoring case, numbers by value.
//! Less and Greater (and their or-equal forms) only hold for numbers. LIKE matches text
//! against a pattern where `*` is any run of characters and `?` one character. Is blank
//! and Is not blank work on both.
//!
//! A filter is written as text: `Length >= 500 AND Color LIKE R*`, with And binding
//! tighter than Or and parentheses for groups. A condition names a column by its caption;
//! a value with spaces is quoted.

use serde::{Deserialize, Serialize};

/// A comparison (HDOC-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Like,
    NotLike,
    Blank,
    NotBlank,
}

impl Op {
    const WORDS: [(&'static str, Op); 12] = [
        ("<=", Op::LessOrEqual),
        (">=", Op::GreaterOrEqual),
        ("<>", Op::NotEqual),
        ("!=", Op::NotEqual),
        ("=", Op::Equal),
        ("<", Op::Less),
        (">", Op::Greater),
        ("LIKE", Op::Like),
        ("NOT LIKE", Op::NotLike),
        ("IS BLANK", Op::Blank),
        ("IS NOT BLANK", Op::NotBlank),
        ("==", Op::Equal),
    ];

    /// Every operator, with the words a builder shows (HDOC-019).
    pub const ALL: [(Op, &'static str); 10] = [
        (Op::Equal, "Equal"),
        (Op::NotEqual, "Not equal"),
        (Op::Less, "Less"),
        (Op::LessOrEqual, "Less or equal"),
        (Op::Greater, "Greater"),
        (Op::GreaterOrEqual, "Greater or equal"),
        (Op::Like, "Like"),
        (Op::NotLike, "Not like"),
        (Op::Blank, "Is blank"),
        (Op::NotBlank, "Is not blank"),
    ];

    /// Whether the operator is for a column of numbers, or of texts.
    pub fn fits(self, numbers: bool) -> bool {
        match self {
            Op::Less | Op::LessOrEqual | Op::Greater | Op::GreaterOrEqual => numbers,
            Op::Like | Op::NotLike => !numbers,
            _ => true,
        }
    }

    /// Whether the operator takes a value.
    pub fn takes_value(self) -> bool {
        !matches!(self, Op::Blank | Op::NotBlank)
    }
}

/// A filter: a condition, or a group of filters joined by And or Or.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Filter {
    Condition {
        column: String,
        op: Op,
        value: String,
    },
    And(Vec<Filter>),
    Or(Vec<Filter>),
}

/// A cell as a number: its leading number, a unit after it allowed.
pub(crate) fn number(s: &str) -> Option<f64> {
    let t = s.trim().replace(',', ".");
    let end = t
        .char_indices()
        .take_while(|(k, c)| {
            c.is_ascii_digit() || *c == '.' || (*k == 0 && (*c == '-' || *c == '+'))
        })
        .map(|(k, c)| k + c.len_utf8())
        .last()?;
    let rest = t[end..].trim();
    // "12 mm" is a number; "12abc" or "1.2.3" is not.
    if !rest.is_empty()
        && !rest
            .chars()
            .all(|c| c.is_alphabetic() || c == '²' || c == '%')
    {
        return None;
    }
    t[..end].parse().ok()
}

/// Whether `text` matches `pattern`: `*` any run, `?` one character, case ignored.
pub fn like(text: &str, pattern: &str) -> bool {
    fn go(t: &[char], p: &[char]) -> bool {
        match (p.first(), t.first()) {
            (None, _) => t.is_empty(),
            (Some('*'), _) => go(t, &p[1..]) || (!t.is_empty() && go(&t[1..], p)),
            (Some('?'), Some(_)) => go(&t[1..], &p[1..]),
            (Some(a), Some(b)) => a == b && go(&t[1..], &p[1..]),
            (Some(_), None) => false,
        }
    }
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    go(&t, &p)
}

fn holds(op: Op, cell: &str, value: &str) -> bool {
    let (c, v) = (number(cell), number(value));
    match op {
        Op::Blank => cell.trim().is_empty(),
        Op::NotBlank => !cell.trim().is_empty(),
        Op::Equal => match (c, v) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-9,
            _ => cell.trim().to_lowercase() == value.trim().to_lowercase(),
        },
        Op::NotEqual => !holds(Op::Equal, cell, value),
        Op::Like => like(cell.trim(), value.trim()),
        Op::NotLike => !like(cell.trim(), value.trim()),
        Op::Less | Op::LessOrEqual | Op::Greater | Op::GreaterOrEqual => {
            let (Some(a), Some(b)) = (c, v) else {
                return false;
            };
            match op {
                Op::Less => a < b,
                Op::LessOrEqual => a <= b,
                Op::Greater => a > b,
                _ => a >= b,
            }
        }
    }
}

impl Filter {
    /// Whether the row with cells `cells` under captions `header` passes. A condition on a
    /// column the table does not show holds (HDOC-019: expressions apply to visible
    /// columns only).
    pub fn passes(&self, header: &[String], cells: &[String]) -> bool {
        match self {
            Filter::Condition { column, op, value } => {
                match header
                    .iter()
                    .position(|h| h.trim().eq_ignore_ascii_case(column.trim()))
                {
                    Some(k) => holds(*op, cells.get(k).map_or("", String::as_str), value),
                    None => true,
                }
            }
            Filter::And(v) => v.iter().all(|f| f.passes(header, cells)),
            Filter::Or(v) => v.iter().any(|f| f.passes(header, cells)),
        }
    }

    /// `rows` (the first is the header) with only the body rows that pass.
    pub fn apply(&self, rows: Vec<Vec<String>>) -> Vec<Vec<String>> {
        let mut it = rows.into_iter();
        let Some(header) = it.next() else {
            return Vec::new();
        };
        let body: Vec<Vec<String>> = it.filter(|r| self.passes(&header, r)).collect();
        std::iter::once(header).chain(body).collect()
    }

    /// The filter written as text, as [`parse`] reads it.
    pub fn text(&self) -> String {
        let quote = |s: &str| {
            if s.contains(char::is_whitespace) || s.is_empty() {
                format!("\"{s}\"")
            } else {
                s.to_string()
            }
        };
        match self {
            Filter::Condition { column, op, value } => {
                let w = Op::WORDS
                    .iter()
                    .find(|(_, o)| o == op)
                    .map_or("=", |(w, _)| *w);
                if op.takes_value() {
                    format!("{} {w} {}", quote(column), quote(value))
                } else {
                    format!("{} {w}", quote(column))
                }
            }
            Filter::And(v) | Filter::Or(v) => {
                let join = if matches!(self, Filter::And(_)) {
                    " AND "
                } else {
                    " OR "
                };
                v.iter()
                    .map(|f| match f {
                        Filter::Condition { .. } => f.text(),
                        _ => format!("({})", f.text()),
                    })
                    .collect::<Vec<_>>()
                    .join(join)
            }
        }
    }
}

/// The columns of `rows` (the first is the header) and whether each holds numbers: all its
/// filled cells do, and there is one.
pub fn columns(rows: &[Vec<String>]) -> Vec<(String, bool)> {
    let Some((header, body)) = rows.split_first() else {
        return Vec::new();
    };
    header
        .iter()
        .enumerate()
        .map(|(k, h)| {
            let mut filled = body
                .iter()
                .filter_map(|r| r.get(k))
                .filter(|c| !c.trim().is_empty())
                .peekable();
            let numbers = filled.peek().is_some() && filled.all(|c| number(c).is_some());
            (h.clone(), numbers)
        })
        .collect()
}

/// The words of `text`: quoted strings, parentheses and runs of other characters.
fn tokens(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '(' || c == ')' {
            out.push(c.to_string());
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut s = String::new();
            loop {
                match chars.next() {
                    Some('"') => break,
                    Some(x) => s.push(x),
                    None => return Err("A quote is not closed".into()),
                }
            }
            out.push(format!("\"{s}"));
        } else if "<>=!".contains(c) {
            let mut s = String::new();
            while let Some(&x) = chars.peek().filter(|x| "<>=!".contains(**x)) {
                s.push(x);
                chars.next();
            }
            out.push(s);
        } else {
            let mut s = String::new();
            while let Some(&x) = chars.peek() {
                if x.is_whitespace() || x == '(' || x == ')' || "<>=!".contains(x) {
                    break;
                }
                s.push(x);
                chars.next();
            }
            out.push(s);
        }
    }
    Ok(out)
}

/// Reads a filter written as text; an empty text is no filter.
pub fn parse(text: &str) -> Result<Option<Filter>, String> {
    let t = tokens(text)?;
    if t.is_empty() {
        return Ok(None);
    }
    let mut p = Parser { t, at: 0 };
    let f = p.or(0)?;
    if p.at < p.t.len() {
        return Err(format!("Unexpected \"{}\"", p.t[p.at]));
    }
    Ok(Some(f))
}

struct Parser {
    t: Vec<String>,
    at: usize,
}

impl Parser {
    fn peek_word(&self, w: &str) -> bool {
        self.t
            .get(self.at)
            .is_some_and(|x| x.eq_ignore_ascii_case(w))
    }

    fn or(&mut self, depth: usize) -> Result<Filter, String> {
        let mut v = vec![self.and(depth)?];
        while self.peek_word("OR") {
            self.at += 1;
            v.push(self.and(depth)?);
        }
        Ok(if v.len() == 1 {
            v.remove(0)
        } else {
            Filter::Or(v)
        })
    }

    fn and(&mut self, depth: usize) -> Result<Filter, String> {
        let mut v = vec![self.atom(depth)?];
        while self.peek_word("AND") {
            self.at += 1;
            v.push(self.atom(depth)?);
        }
        Ok(if v.len() == 1 {
            v.remove(0)
        } else {
            Filter::And(v)
        })
    }

    fn word(&mut self) -> Result<String, String> {
        let w = self
            .t
            .get(self.at)
            .ok_or("The filter ends too early")?
            .clone();
        self.at += 1;
        Ok(w.strip_prefix('"').map(String::from).unwrap_or(w))
    }

    fn atom(&mut self, depth: usize) -> Result<Filter, String> {
        crate::nesting::check_depth(depth)?;
        if self.peek_word("(") {
            self.at += 1;
            let f = self.or(depth + 1)?;
            if !self.peek_word(")") {
                return Err("A parenthesis is not closed".into());
            }
            self.at += 1;
            return Ok(f);
        }
        let column = self.word()?;
        // The longest operator the next words spell.
        let rest: Vec<String> = self.t[self.at..]
            .iter()
            .take(3)
            .map(|w| w.to_uppercase())
            .collect();
        let (op, used) = Op::WORDS
            .iter()
            .filter_map(|(w, op)| {
                let parts: Vec<&str> = w.split(' ').collect();
                (rest.len() >= parts.len() && parts.iter().zip(&rest).all(|(a, b)| *a == b))
                    .then_some((*op, parts.len()))
            })
            .max_by_key(|(_, n)| *n)
            .ok_or_else(|| format!("No comparison after \"{column}\""))?;
        self.at += used;
        let value = if op.takes_value() {
            self.word()?
        } else {
            String::new()
        };
        Ok(Filter::Condition { column, op, value })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Vec<String>> {
        [
            ["Name", "Length", "Color"],
            ["W1", "600 mm", "RD"],
            ["W2", "400 mm", "RD"],
            ["W3", "800 mm", "BK"],
            ["W4", "500 mm", "RDBU"],
            ["W5", "", "GN"],
        ]
        .iter()
        .map(|r| r.iter().map(|s| s.to_string()).collect())
        .collect()
    }

    fn names(f: &Filter) -> Vec<String> {
        f.apply(rows())
            .into_iter()
            .skip(1)
            .map(|r| r[0].clone())
            .collect()
    }

    #[test]
    fn length_and_colour_leave_the_expected_rows() {
        // T10.68 AC: "Length >= 500 AND Color LIKE R*" leaves the expected rows.
        let f = parse("Length >= 500 AND Color LIKE R*").unwrap().unwrap();
        assert_eq!(names(&f), ["W1", "W4"]);
        assert_eq!(parse(&f.text()).unwrap().unwrap(), f);
    }

    #[test]
    fn operators_groups_and_types() {
        let n = |t: &str| names(&parse(t).unwrap().unwrap());
        assert_eq!(n("Color = rd"), ["W1", "W2"], "case ignored, exact");
        assert_eq!(n("Color <> RD AND Length IS NOT BLANK"), ["W3", "W4"]);
        assert_eq!(n("Length IS BLANK"), ["W5"]);
        assert_eq!(n("Color NOT LIKE R?"), ["W3", "W4", "W5"]);
        // And binds tighter than Or; parentheses group.
        assert_eq!(
            n("Color = BK OR Color = GN AND Length IS BLANK"),
            ["W3", "W5"]
        );
        assert_eq!(n("(Color = BK OR Color = GN) AND Length IS BLANK"), ["W5"]);
        // Greater on text never holds; a hidden column's condition always does.
        assert_eq!(n("Color > 5"), Vec::<String>::new());
        assert_eq!(n("Weight > 5").len(), 5);
        assert_eq!(n("Name = \"W2\""), ["W2"]);
        assert!(parse("Length >=").is_err());
        assert!(parse("(Length > 1").is_err());
        assert_eq!(parse("  ").unwrap(), None);
    }

    #[test]
    fn a_filter_nested_too_deep_is_refused() {
        let nested = |n: usize| parse(&format!("{}A = 1{}", "(".repeat(n), ")".repeat(n)));
        assert!(nested(100).is_ok());
        assert!(nested(100_000).unwrap_err().contains("Nested"));
    }

    #[test]
    fn a_column_of_numbers_is_told_from_one_of_texts() {
        // HDOC-019: the operator list follows the column's type.
        let c = columns(&rows());
        assert_eq!(c[1], ("Length".to_string(), true));
        assert_eq!(c[2], ("Color".to_string(), false));
        assert!(Op::Less.fits(true) && !Op::Less.fits(false) && Op::Like.fits(false));
        assert!(!columns(&rows()[..1])[1].1, "no cell, no numbers");
    }
}
