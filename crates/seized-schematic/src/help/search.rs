//! Full-text search over the manual (UI-005): every word of the query must appear, exactly,
//! as the start of a word, as a synonym or, failing those, with a typing mistake.

use std::collections::{BTreeMap, BTreeSet};

use super::{Block, Chapter, GENERATED, Manual, Part};
use crate::i18n::I18n;

/// What the "Search in" drop-down restricts the hits to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    All,
    /// The topics of one part, over all chapters.
    Part(Part),
    /// One chapter.
    Chapter(String),
}

impl Category {
    /// Everything, the kinds of page, then the chapters.
    pub fn all(manual: &Manual) -> Vec<Category> {
        [Category::All]
            .into_iter()
            .chain(Part::HEADED.map(Category::Part))
            .chain(
                manual
                    .chapters
                    .iter()
                    .skip(1)
                    .map(|c| Category::Chapter(c.key.clone())),
            )
            .collect()
    }

    pub fn label(&self, i: &I18n, manual: &Manual) -> String {
        match self {
            Category::All => i.tr("Whole manual").to_string(),
            Category::Part(p) => manual.part(*p).to_string(),
            Category::Chapter(key) => manual
                .chapters
                .iter()
                .find(|c| c.key == *key)
                .map_or(key.clone(), |c| c.title().to_string()),
        }
    }

    fn holds(&self, e: &Entry) -> bool {
        match self {
            Category::All => true,
            Category::Part(p) => e.part == *p,
            Category::Chapter(key) => e.chapter == *key,
        }
    }
}

/// A topic as the search sees it.
struct Entry {
    address: String,
    chapter: String,
    part: Part,
    /// Title and text, folded, for quoted phrases.
    text: String,
    /// Tables made from the program's definitions rank below written topics.
    generated: bool,
}

pub struct Index {
    entries: Vec<Entry>,
    /// Folded word → the word as written and the topics holding it (by index) with a weight.
    words: BTreeMap<String, (String, BTreeMap<usize, u32>)>,
    /// Folded word → the other words of its group.
    synonyms: BTreeMap<String, BTreeSet<String>>,
}

/// Lower case, without accents, so that "Übersetzen" and "ubersetzen" are the same.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .flat_map(|c| {
            let s = match c {
                'ä' => "a",
                'ö' => "o",
                'ü' => "u",
                'ß' => "ss",
                'é' | 'è' | 'ê' => "e",
                _ => return vec![c],
            };
            s.chars().collect()
        })
        .collect()
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 1)
}

/// One term of a query.
#[derive(Debug, PartialEq, Eq)]
struct Term {
    text: String,
    phrase: bool,
    without: bool,
}

/// `cable "part selection" -report`: words, quoted phrases, and either with a minus.
fn terms(query: &str) -> Vec<Term> {
    let mut out = Vec::new();
    let mut rest = query.trim_start();
    while !rest.is_empty() {
        let without = rest.starts_with('-');
        rest = rest.trim_start_matches('-');
        if let Some(r) = rest.strip_prefix('"') {
            let (text, r) = r.split_once('"').unwrap_or((r, ""));
            out.push(Term {
                text: fold(text.trim()),
                phrase: true,
                without,
            });
            rest = r.trim_start();
        } else {
            let (text, r) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            out.extend(words(text).map(|w| Term {
                text: fold(w),
                phrase: false,
                without,
            }));
            rest = r.trim_start();
        }
    }
    out.retain(|t| !t.text.is_empty());
    out
}

/// Whether `a` and `b` differ by at most `max` typing mistakes (a wrong, missing, added or
/// swapped letter).
fn close(a: &str, b: &str, max: usize) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > max {
        return false;
    }
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let wrong = usize::from(a[i - 1] != b[j - 1]);
            let mut d = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + wrong);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(before[j - 2] + 1);
            }
            row.push(d);
        }
        before = std::mem::replace(&mut last, row);
    }
    last[b.len()] <= max
}

impl Index {
    /// The index of `chapters`; `synonyms` has one group of words a line, split by commas.
    pub fn new(chapters: &[Chapter], synonyms: &str) -> Index {
        let mut index = Index {
            entries: Vec::new(),
            words: BTreeMap::new(),
            synonyms: BTreeMap::new(),
        };
        for line in synonyms.lines().filter_map(|l| l.strip_prefix("* ")) {
            let group: Vec<String> = line.split(',').map(|w| fold(w.trim())).collect();
            for w in &group {
                let others = group.iter().filter(|o| *o != w).cloned();
                index.synonyms.entry(w.clone()).or_default().extend(others);
            }
        }
        for c in chapters {
            for t in &c.topics {
                let n = index.entries.len();
                index.add(n, &t.title, 20);
                let mut text = fold(&t.title);
                for b in &t.blocks {
                    if let Block::Code(code) = b {
                        index.add(n, code, 1);
                    }
                    for s in b.spans() {
                        let line: String = s.iter().map(super::Span::text).collect();
                        index.add(n, &line, 1);
                        text.push('\n');
                        text.push_str(&fold(&line));
                    }
                }
                index.entries.push(Entry {
                    address: t.address.clone(),
                    chapter: c.key.clone(),
                    part: t.part,
                    text,
                    generated: GENERATED.iter().any(|(k, _)| *k == c.key),
                });
            }
        }
        index
    }

    fn add(&mut self, topic: usize, text: &str, weight: u32) {
        for w in words(text) {
            let (_, topics) = self
                .words
                .entry(fold(w))
                .or_insert_with(|| (w.to_string(), BTreeMap::new()));
            *topics.entry(topic).or_default() += weight;
        }
    }

    /// The topics holding `word`, each with how well it fits.
    fn holding(&self, word: &str) -> BTreeMap<usize, u32> {
        let mut out: BTreeMap<usize, u32> = BTreeMap::new();
        let mut take = |topics: &BTreeMap<usize, u32>, factor: u32| {
            for (t, w) in topics {
                // Many mentions count, but not without end.
                let score = factor * (*w).min(30);
                let best = out.entry(*t).or_default();
                *best = (*best).max(score);
            }
        };
        for (w, (_, topics)) in self.words.range(word.to_string()..) {
            if !w.starts_with(word) {
                break;
            }
            take(topics, if w == word { 8 } else { 4 });
        }
        for s in self.synonyms.get(word).into_iter().flatten() {
            if let Some((_, topics)) = self.words.get(s) {
                take(topics, 3);
            }
        }
        let mistakes = match word.chars().count() {
            0..=3 => 0,
            4..=7 => 1,
            _ => 2,
        };
        if out.is_empty() && mistakes > 0 {
            for (w, (_, topics)) in &self.words {
                if close(w, word, mistakes) {
                    for (t, n) in topics {
                        *out.entry(*t).or_default() += (*n).min(30);
                    }
                }
            }
        }
        out
    }

    /// The addresses of the topics that hold every term of `query`, best first.
    pub fn search(&self, query: &str, category: &Category) -> Vec<String> {
        let terms = terms(query);
        if terms.iter().all(|t| t.without) {
            return Vec::new();
        }
        let mut hits: BTreeMap<usize, u32> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| category.holds(e))
            .map(|(n, _)| (n, 0))
            .collect();
        for t in terms {
            if t.phrase {
                hits.retain(|n, score| {
                    let found = self.entries[*n].text.contains(&t.text);
                    if found && !t.without {
                        *score += 20;
                    }
                    found != t.without
                });
            } else if t.without {
                let exact = self.words.get(&t.text).map(|(_, topics)| topics);
                hits.retain(|n, _| exact.is_none_or(|topics| !topics.contains_key(n)));
            } else {
                let found = self.holding(&t.text);
                hits.retain(|n, score| match found.get(n) {
                    Some(s) => {
                        *score += s;
                        true
                    }
                    None => false,
                });
            }
        }
        let mut hits: Vec<(usize, u32)> = hits.into_iter().collect();
        hits.sort_by_key(|(n, score)| (self.entries[*n].generated, std::cmp::Reverse(*score), *n));
        hits.into_iter()
            .map(|(n, _)| self.entries[n].address.clone())
            .collect()
    }

    /// Words of the manual that complete the query's last word, those of titles and frequent
    /// ones first, only from topics in `category`. The names in the generated tables are no
    /// words to look for, unless their chapter is what is searched.
    pub fn suggestions(&self, query: &str, category: &Category) -> Vec<String> {
        const SHOWN: usize = 8;
        let last = fold(query.rsplit(char::is_whitespace).next().unwrap_or(""));
        let last = last.trim_start_matches(['-', '"']);
        if last.chars().count() < 2 {
            return Vec::new();
        }
        let mut found: Vec<(u32, &str)> = self
            .words
            .range(last.to_string()..)
            .take_while(|(w, _)| w.starts_with(last))
            .filter(|(w, _)| w.as_str() != last)
            .filter_map(|(_, (shown, topics))| {
                let weight: u32 = topics
                    .iter()
                    .filter(|(n, _)| {
                        let e = &self.entries[**n];
                        category.holds(e)
                            && (!e.generated || matches!(category, Category::Chapter(_)))
                    })
                    .map(|(_, w)| *w)
                    .sum();
                (weight > 0).then_some((weight, shown.as_str()))
            })
            .collect();
        found.sort_by_key(|(w, s)| (std::cmp::Reverse(*w), *s));
        found
            .into_iter()
            .take(SHOWN)
            .map(|(_, s)| s.to_lowercase())
            .collect()
    }
}

/// `query` with its last word replaced by `word`.
pub fn complete(query: &str, word: &str) -> String {
    let start = query
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace() || *c == '"')
        .map_or(0, |(n, c)| n + c.len_utf8());
    format!("{}{word} ", &query[..start])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_reads_like_a_web_search() {
        let t = terms("Kabel \"part selection\" -Report");
        assert_eq!(t.len(), 3);
        assert_eq!((t[0].text.as_str(), t[0].phrase), ("kabel", false));
        assert_eq!((t[1].text.as_str(), t[1].phrase), ("part selection", true));
        assert_eq!((t[2].text.as_str(), t[2].without), ("report", true));
    }

    #[test]
    fn typing_mistakes_are_counted() {
        assert!(close("terminal", "termnal", 1)); // missing
        assert!(close("terminal", "temrinal", 1)); // swapped
        assert!(close("terminal", "tarminel", 2));
        assert!(!close("terminal", "tarminel", 1));
        assert!(!close("cable", "table", 0));
    }

    #[test]
    fn completing_replaces_the_last_word() {
        assert_eq!(complete("part sel", "selection"), "part selection ");
        assert_eq!(complete("sel", "selection"), "selection ");
        assert_eq!(complete("\"part sel", "selection"), "\"part selection ");
    }
}
