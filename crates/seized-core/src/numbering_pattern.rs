//! Numbering patterns for generating functions (T3.9; spec FUN-017): a comma-separated
//! list of designations and ranges. A range runs from one designation to another of the
//! same form: `1-8`, `a-d`, `X1-X4`, or a number with a letter suffix, where the letter
//! counts fastest (`2a-8b` is 2a, 2b, 3a, 3b … 8a, 8b). Leading zeros of the start keep
//! the width (`01-10`).

/// A designation split into its form: text before the number, the number's digits and the
/// text after it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Parts {
    prefix: String,
    digits: String,
    suffix: String,
}

impl Parts {
    fn of(s: &str) -> Parts {
        let start = s.find(|c: char| c.is_ascii_digit()).unwrap_or(s.len());
        let end = s[start..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(s.len(), |k| start + k);
        Parts {
            prefix: s[..start].to_string(),
            digits: s[start..end].to_string(),
            suffix: s[end..].to_string(),
        }
    }
}

/// A single letter's successor range `from..=to`, if both are single letters of one case.
fn letters(from: &str, to: &str) -> Option<Vec<String>> {
    let (a, b) = (single(from)?, single(to)?);
    let same_case = a.is_ascii_lowercase() == b.is_ascii_lowercase();
    (a.is_ascii_alphabetic() && b.is_ascii_alphabetic() && same_case && a <= b)
        .then(|| (a..=b).map(String::from).collect())
}

fn single(s: &str) -> Option<char> {
    let mut chars = s.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

/// The designations of `pattern`, in order. Errors name the item that does not parse.
pub fn expand(pattern: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for item in pattern.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let Some((from, to)) = item.split_once('-') else {
            out.push(item.to_string());
            continue;
        };
        let (from, to) = (from.trim(), to.trim());
        let bad = || format!("\"{item}\" is not a range of designations of one form");
        let (a, b) = (Parts::of(from), Parts::of(to));
        if a.digits.is_empty() && b.digits.is_empty() {
            // Letters only: a-d.
            out.extend(letters(from, to).ok_or_else(bad)?);
            continue;
        }
        if a.prefix != b.prefix || a.digits.is_empty() || b.digits.is_empty() {
            return Err(bad());
        }
        let n1: u64 = a.digits.parse().map_err(|_| bad())?;
        let n2: u64 = b.digits.parse().map_err(|_| bad())?;
        if n1 > n2 || n2 - n1 > 10_000 {
            return Err(bad());
        }
        let width = if a.digits.starts_with('0') {
            a.digits.len()
        } else {
            0
        };
        let suffixes: Vec<String> = match (a.suffix.is_empty(), b.suffix.is_empty()) {
            (true, true) => vec![String::new()],
            (false, false) => letters(&a.suffix, &b.suffix).ok_or_else(bad)?,
            _ => return Err(bad()),
        };
        for n in n1..=n2 {
            for s in &suffixes {
                out.push(format!("{}{n:0width$}{s}", a.prefix));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_expands_to_its_designations() {
        // FUN-017 acceptance: 1a,1b,2a-8b gives 16.
        let v = expand("1a,1b,2a-8b").unwrap();
        assert_eq!(v.len(), 16);
        assert_eq!(&v[..5], ["1a", "1b", "2a", "2b", "3a"]);
        assert_eq!(v.last().unwrap(), "8b");
        assert_eq!(expand("1-4").unwrap(), ["1", "2", "3", "4"]);
        assert_eq!(expand("a-c, X1-X2").unwrap(), ["a", "b", "c", "X1", "X2"]);
        assert_eq!(expand("08-11").unwrap(), ["08", "09", "10", "11"]);
        assert_eq!(expand("PE, N").unwrap(), ["PE", "N"]);
        assert!(expand("X1-Y3").is_err());
        assert!(expand("5-2").is_err());
        assert!(expand("1a-3").is_err());
        assert_eq!(expand("").unwrap(), Vec::<String>::new());
    }
}
