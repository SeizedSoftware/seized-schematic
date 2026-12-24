//! The parts catalog portal's rules (T9.13, ADR-0151; spec CLD-041 … CLD-050): the portal
//! query, what a part offers, paging, commercial data as CSV and part request drafts.

use crate::cloud::{CatalogPart, DataType, Feedback, PartRequest};

/// One parsed portal query (CLD-042): `+word` must occur, `-word` must not, a quoted phrase
/// must occur and counts double, other words are optional; with no `+` word at least one of the
/// others must occur. Case-insensitive.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    required: Vec<String>,
    excluded: Vec<String>,
    phrases: Vec<String>,
    optional: Vec<String>,
}

impl Query {
    pub fn parse(text: &str) -> Query {
        let mut q = Query::default();
        let mut rest = text.trim();
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('"') {
                let (phrase, tail) = after.split_once('"').unwrap_or((after, ""));
                let phrase = phrase.trim().to_lowercase();
                if !phrase.is_empty() {
                    q.phrases.push(phrase);
                }
                rest = tail.trim_start();
                continue;
            }
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let word = &rest[..end];
            rest = rest[end..].trim_start();
            let (list, w) = match word.chars().next() {
                Some('+') => (&mut q.required, &word[1..]),
                Some('-') => (&mut q.excluded, &word[1..]),
                _ => (&mut q.optional, word),
            };
            let w = w.trim_matches('"').to_lowercase();
            if !w.is_empty() {
                list.push(w);
            }
        }
        q
    }

    pub fn is_empty(&self) -> bool {
        self.required.is_empty()
            && self.excluded.is_empty()
            && self.phrases.is_empty()
            && self.optional.is_empty()
    }

    /// The query's score on `text` (all of a part's searched fields), none when it does not
    /// match.
    pub fn score(&self, text: &str) -> Option<usize> {
        let t = text.to_lowercase();
        if self.excluded.iter().any(|w| t.contains(w.as_str())) {
            return None;
        }
        if !self.required.iter().all(|w| t.contains(w.as_str())) {
            return None;
        }
        if !self.phrases.iter().all(|p| t.contains(p.as_str())) {
            return None;
        }
        let optional = self
            .optional
            .iter()
            .filter(|w| t.contains(w.as_str()))
            .count();
        if self.required.is_empty()
            && self.phrases.is_empty()
            && !self.optional.is_empty()
            && optional == 0
        {
            return None;
        }
        Some(self.required.len() + 2 * self.phrases.len() + optional)
    }
}

/// The text a part is searched in: number, type and order number, manufacturer, product group
/// and designation.
pub fn searched_text(p: &CatalogPart) -> String {
    [
        &p.number,
        &p.type_number,
        &p.order_number,
        &p.manufacturer,
        &p.product_group,
        &p.designation,
    ]
    .iter()
    .map(|s| s.as_str())
    .collect::<Vec<_>>()
    .join(" ")
}

/// Whether the macro viewer is offered (CLD-044): for parts with 2D or 3D graphics only.
pub fn offers_viewer(p: &CatalogPart) -> bool {
    p.data_types
        .iter()
        .any(|d| matches!(d, DataType::Graphics2d | DataType::Graphics3d))
}

/// Whether "Insert macro" is offered (CLD-047): for parts with a logic macro only.
pub fn offers_macro(p: &CatalogPart) -> bool {
    p.data_types.contains(&DataType::LogicMacro)
}

/// The rows of page `page` (from 0) of `total` rows at `size` a page: what "Select all"
/// selects (CLD-045).
pub fn page_rows(total: usize, size: usize, page: usize) -> std::ops::Range<usize> {
    let size = size.max(1);
    let start = (page * size).min(total);
    start..(start + size).min(total)
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Commercial data of `parts` as CSV (CLD-048): a header and one row per part.
pub fn commercial_csv(parts: &[CatalogPart]) -> String {
    let mut out = String::from(
        "Manufacturer,Part number,Variant,Type number,Order number,Product group,Designation,Data sheet\r\n",
    );
    for p in parts {
        let row = [
            p.manufacturer.as_str(),
            &p.number,
            &p.variant,
            &p.type_number,
            &p.order_number,
            &p.product_group,
            &p.designation,
            p.data_sheet.as_deref().unwrap_or(""),
        ]
        .map(csv_field)
        .join(",");
        out.push_str(&row);
        out.push_str("\r\n");
    }
    out
}

/// The address to open configurator `url` at (CLD-043): with the part to configure, empty when
/// it begins with key figures, and where it returns to.
pub fn configurator_address(url: &str, part: &str, back: &str) -> String {
    let coded = |t: &str| {
        t.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                    char::from(b).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect::<String>()
    };
    url.replace("{part}", &coded(part))
        .replace("{return}", &coded(back))
}

/// The request a failed search offers (CLD-050): the typed term as the part number, the
/// operators taken off.
pub fn request_from_search(query: &str) -> PartRequest {
    let term = query
        .split_whitespace()
        .filter(|w| !w.starts_with('-'))
        .map(|w| w.trim_start_matches('+').trim_matches('"'))
        .collect::<Vec<_>>()
        .join(" ");
    PartRequest {
        part_number: term,
        ..Default::default()
    }
}

/// What feedback can be about (CLD-049).
pub const FEEDBACK_KINDS: [&str; 5] = [
    "Wrong data",
    "Missing data",
    "Wrong graphics or macro",
    "Question",
    "Other",
];

/// Whether feedback may be submitted (CLD-049): with consent and something to say.
pub fn can_submit(f: &Feedback) -> bool {
    f.consent && !f.kind.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_configurator_is_opened_with_the_part_and_the_way_back() {
        assert_eq!(
            configurator_address(
                "https://acme.example/c?p={part}&back={return}",
                "A/1 b",
                "https://s.example/catalog/#configured="
            ),
            "https://acme.example/c?p=A%2F1%20b&back=https%3A%2F%2Fs.example%2Fcatalog%2F%23configured%3D"
        );
    }

    fn part(number: &str, designation: &str) -> CatalogPart {
        CatalogPart {
            id: number.into(),
            manufacturer: "ACME".into(),
            number: number.into(),
            variant: "1".into(),
            type_number: String::new(),
            order_number: String::new(),
            product_group: String::new(),
            designation: designation.into(),
            data_types: vec![DataType::CommercialData],
            conformant: false,
            data_sheet: None,
            accessories: Vec::new(),
            catalog: String::new(),
            classes: Vec::new(),
        }
    }

    #[test]
    fn plus_requires_minus_excludes_and_plain_words_are_optional() {
        // CLD-042 AC: `valve +fuse -blue` excludes parts with blue and requires fuse.
        let q = Query::parse("valve +fuse -blue");
        assert!(q.score("Valve with fuse").is_some());
        assert!(q.score("fuse holder").is_some(), "valve is optional");
        assert!(q.score("blue valve with fuse").is_none());
        assert!(q.score("valve").is_none(), "fuse is required");
        // The spec's example: the phrase counts double.
        let q = Query::parse("Valve +Fuse \"control unit\" -blue");
        assert!(q.score("fuse").is_none(), "the phrase must occur");
        let s = q.score("valve fuse control unit").unwrap();
        assert_eq!(s, 1 + 2 + 1);
        // Without a + word, one of the others must occur.
        assert!(Query::parse("relay contactor").score("timer").is_none());
        assert!(Query::parse("").is_empty());
    }

    #[test]
    fn pages_offers_csv_requests_and_feedback() {
        // CLD-045 AC: select-all on a 20-row page of 50 yields 20.
        assert_eq!(page_rows(50, 20, 0).len(), 20);
        assert_eq!(page_rows(50, 20, 2), 40..50);
        // CLD-044 and CLD-047: viewer and macro only where the data is.
        let mut p = part("A", "relay");
        assert!(!offers_viewer(&p) && !offers_macro(&p));
        p.data_types
            .extend([DataType::Graphics3d, DataType::LogicMacro]);
        assert!(offers_viewer(&p) && offers_macro(&p));
        // CLD-048 AC: three parts, three data rows.
        let csv = commercial_csv(&[part("A", "x"), part("B", "y, z"), part("C", "say \"hi\"")]);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 4);
        assert!(lines[2].contains("\"y, z\""));
        assert!(lines[3].contains("\"say \"\"hi\"\"\""));
        // CLD-050 AC: a failed search offers a request with the term filled in.
        assert_eq!(request_from_search("3RT2015 -blue").part_number, "3RT2015");
        assert_eq!(request_from_search("+\"KX 12\"").part_number, "KX 12");
        // CLD-049 AC: no submit without consent.
        let mut f = Feedback {
            kind: "Wrong data".into(),
            ..Default::default()
        };
        assert!(!can_submit(&f));
        f.consent = true;
        assert!(can_submit(&f));
    }
}
