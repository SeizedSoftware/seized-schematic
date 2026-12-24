//! The details of work instructions (HPRJ-068): plain text in which `**…**` is bold, `*…*`
//! italic, `__…__` underlined, and a line beginning with `- ` an item of a list. Kept as the
//! text it is typed in, so that it can be searched, translated and compared like any other.

use serde::Serialize;

/// A piece of a line in one look.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Line {
    /// An item of a list.
    pub item: bool,
    pub runs: Vec<Run>,
}

impl Line {
    /// The line as it is read, without its marks.
    pub fn plain(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
}

/// The marks, the longer one of the same sign first.
pub const BOLD: &str = "**";
pub const ITALIC: &str = "*";
pub const UNDERLINE: &str = "__";
pub const ITEM: &str = "- ";
const MARKS: [&str; 3] = [BOLD, ITALIC, UNDERLINE];

pub fn lines(text: &str) -> Vec<Line> {
    text.lines()
        .map(|l| Line {
            item: l.starts_with(ITEM),
            runs: runs(l),
        })
        .collect()
}

/// A piece of a line as it is typed: its bytes, their look, and whether they are a mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub bytes: std::ops::Range<usize>,
    /// The look; its text is empty.
    pub look: Run,
    pub mark: bool,
}

/// The pieces of `line`, marks included, one after the other. A mark with no other of its
/// kind after it is a sign like any other: `2 * 3` stays what it is.
pub fn spans(line: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut look = Run::default();
    let mut put = |bytes: std::ops::Range<usize>, look: &Run, mark: bool| match out.last_mut() {
        Some(l) if !mark && !l.mark && l.look == *look => l.bytes.end = bytes.end,
        _ => out.push(Span {
            bytes,
            look: look.clone(),
            mark,
        }),
    };
    let mut at = 0;
    if line.starts_with(ITEM) {
        at = ITEM.len();
        put(0..at, &look, true);
    }
    while at < line.len() {
        let rest = &line[at..];
        let Some(m) = MARKS.into_iter().find(|m| rest.starts_with(m)) else {
            let end = at + rest.chars().next().map_or(1, char::len_utf8);
            put(at..end, &look, false);
            at = end;
            continue;
        };
        let after = &rest[m.len()..];
        let on = match m {
            BOLD => &mut look.bold,
            ITALIC => &mut look.italic,
            _ => &mut look.underline,
        };
        // It opens before a word that another one closes.
        let mark = *on || (!after.starts_with(' ') && closes(after, m));
        *on ^= mark;
        put(at..at + m.len(), &look, mark);
        at += m.len();
    }
    out
}

fn runs(line: &str) -> Vec<Run> {
    let text = spans(line).into_iter().filter(|s| !s.mark);
    text.map(|s| Run {
        text: line[s.bytes].to_string(),
        ..s.look
    })
    .collect()
}

/// Whether mark `m` closes in `after`: not right away, and not as part of the longer mark.
fn closes(after: &str, m: &str) -> bool {
    let mut at = 0;
    while let Some(k) = after[at..].find(m) {
        let k = at + k;
        let double = m == ITALIC && after[k..].starts_with(BOLD);
        if k > 0 && !double {
            return true;
        }
        at = k + if double { BOLD.len() } else { m.len() };
    }
    false
}

/// `text` with mark `m` put around the characters `from..to`, or taken off when they stand
/// between two already: the new text and where the characters are then.
pub fn toggled(text: &str, m: &str, from: usize, to: usize) -> (String, usize, usize) {
    let byte = |n: usize| text.char_indices().nth(n).map_or(text.len(), |(k, _)| k);
    let (a, b) = (byte(from.min(to)), byte(from.max(to)));
    let (from, to) = (from.min(to), from.max(to));
    let (before, inner, after) = (&text[..a], &text[a..b], &text[b..]);
    let n = m.chars().count();
    // The stars of bold are not those of italic: one or three of them are.
    let stars = before.len() - before.trim_end_matches(ITALIC).len();
    let bold_only = m == ITALIC && stars == BOLD.len();
    if let (Some(x), Some(y)) = (before.strip_suffix(m), after.strip_prefix(m))
        && !bold_only
    {
        return (format!("{x}{inner}{y}"), from - n, to - n);
    }
    (format!("{before}{m}{inner}{m}{after}"), from + n, to + n)
}

/// `text` with the lines of the characters `from..to` made items of a list, or plain lines
/// when all of them are items: the new text and where the characters are then.
pub fn listed(text: &str, from: usize, to: usize) -> (String, usize, usize) {
    let (from, to) = (from.min(to), from.max(to));
    let mut start = 0;
    let lines: Vec<(&str, bool)> = text
        .split('\n')
        .map(|l| {
            let end = start + l.chars().count();
            let inside = start <= to && end >= from;
            start = end + 1;
            (l, inside)
        })
        .collect();
    let off = lines
        .iter()
        .all(|(l, inside)| !inside || l.starts_with(ITEM));
    let n = ITEM.len();
    let (mut a, mut b, mut at) = (from, to, 0);
    let mut out = Vec::new();
    for (l, inside) in lines {
        let before = l.chars().count();
        let new = match (inside, off) {
            (true, true) => l[n..].to_string(),
            (true, false) if !l.starts_with(ITEM) => format!("{ITEM}{l}"),
            _ => l.to_string(),
        };
        let now = new.chars().count();
        // What stands behind the start of a changed line moves with its text.
        for (x, old) in [(&mut a, from), (&mut b, to)] {
            if old >= at {
                *x = if now >= before {
                    *x + (now - before)
                } else {
                    x.saturating_sub((before - now).min(old - at))
                };
            }
        }
        at += before + 1;
        out.push(new);
    }
    (out.join("\n"), a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(text: &str) -> Vec<(String, String)> {
        lines(text)[0]
            .runs
            .iter()
            .map(|r| {
                let marks = [(r.bold, 'b'), (r.italic, 'i'), (r.underline, 'u')];
                let on = marks.iter().filter(|m| m.0).map(|m| m.1).collect();
                (r.text.clone(), on)
            })
            .collect()
    }

    fn of(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn a_bold_word_can_be_italic_too() {
        let (t, a, b) = toggled("**word**", ITALIC, 2, 6);
        assert_eq!((t.as_str(), a, b), ("***word***", 3, 7));
        let run = &lines(&t)[0].runs;
        assert!(run.len() == 1 && run[0].bold && run[0].italic, "{run:?}");
        assert_eq!(toggled(&t, ITALIC, a, b).0, "**word**");
    }

    #[test]
    fn marks_change_the_look_and_signs_stay_signs() {
        assert_eq!(
            look("Press **in** until it *clicks*."),
            of(&[
                ("Press ", ""),
                ("in", "b"),
                (" until it ", ""),
                ("clicks", "i"),
                (".", "")
            ])
        );
        assert_eq!(
            look("**All *of* it** __now__"),
            of(&[
                ("All ", "b"),
                ("of", "bi"),
                (" it", "b"),
                (" ", ""),
                ("now", "u")
            ])
        );
        for plain in ["2 * 3 * 4", "a * b", "**", "5 ** 2", "__init"] {
            assert_eq!(look(plain), of(&[(plain, "")]), "{plain}");
        }
        let l = lines("- one\n-two\n");
        assert_eq!((l[0].item, l[0].plain()), (true, "one".into()));
        assert_eq!((l[1].item, l[1].plain()), (false, "-two".into()));
    }

    #[test]
    fn a_mark_goes_around_the_chosen_characters_and_off_again() {
        let (t, a, b) = toggled("Prüf das", BOLD, 0, 4);
        assert_eq!((t.as_str(), a, b), ("**Prüf** das", 2, 6));
        let (t, a, b) = toggled(&t, BOLD, a, b);
        assert_eq!((t.as_str(), a, b), ("Prüf das", 0, 4));
    }

    #[test]
    fn lines_become_a_list_and_plain_again() {
        let (t, a, b) = listed("one\ntwo\nthree", 1, 5);
        assert_eq!((t.as_str(), a, b), ("- one\n- two\nthree", 3, 9));
        assert_eq!(listed(&t, a, b), ("one\ntwo\nthree".into(), 1, 5));
        // With one of them an item already, the others follow.
        assert_eq!(listed("- one\ntwo", 0, 9).0, "- one\n- two");
    }

    #[test]
    fn the_spans_cover_the_line_with_its_marks() {
        let line = "- Press **in** 2 * 3";
        let s = spans(line);
        let typed: String = s.iter().map(|s| &line[s.bytes.clone()]).collect();
        assert_eq!(typed, line);
        let marks: Vec<&str> = s
            .iter()
            .filter(|s| s.mark)
            .map(|s| &line[s.bytes.clone()])
            .collect();
        assert_eq!(marks, ["- ", "**", "**"]);
    }
}
