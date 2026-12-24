//! Paper formats (spec PAGE-052, HDOC-047): their names and sizes, and what a printer's driver
//! calls them.

/// Paper formats (PAGE-052): name and size in mm, portrait.
pub const FORMATS: [(&str, f64, f64); 11] = [
    ("A0", 841.0, 1189.0),
    ("A1", 594.0, 841.0),
    ("A2", 420.0, 594.0),
    ("A3", 297.0, 420.0),
    ("A4", 210.0, 297.0),
    ("A5", 148.0, 210.0),
    ("ANSI A", 216.0, 279.0),
    ("ANSI B", 279.0, 432.0),
    ("ANSI C", 432.0, 559.0),
    ("ANSI D", 559.0, 864.0),
    ("ANSI E", 864.0, 1118.0),
];

/// The formats' names.
pub const NAMES: [&str; FORMATS.len()] = {
    let mut out = [""; FORMATS.len()];
    let mut k = 0;
    while k < FORMATS.len() {
        out[k] = FORMATS[k].0;
        k += 1;
    }
    out
};

/// How far two sizes of one paper may lie apart (mm): formats in inches are named by rounded
/// millimetres.
const TOLERANCE: f64 = 1.5;

/// The size of format `name`, portrait.
pub fn size_of(name: &str) -> Option<(f64, f64)> {
    FORMATS
        .iter()
        .find(|(n, _, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, w, h)| (*w, *h))
}

fn same(a: (f64, f64), b: (f64, f64)) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
    let up = |(w, h): (f64, f64)| (w.min(h), w.max(h));
    let (a, b) = (up(a), up(b));
    near(a.0, b.0) && near(a.1, b.1)
}

/// The format of `size`, whichever way it lies; none for a user-defined one.
pub fn name_of(size: (f64, f64)) -> Option<&'static str> {
    FORMATS
        .iter()
        .find(|(_, w, h)| same((*w, *h), size))
        .map(|(n, _, _)| *n)
}

/// The size of the paper a printer's driver calls `choice` ("A4", "Letter",
/// "iso_a4_210x297mm", "w612h792", "Custom.210x297mm"), portrait or as it names it.
pub fn of_driver(choice: &str) -> Option<(f64, f64)> {
    let named = |n: &str| {
        let n = n.to_ascii_lowercase();
        match n.as_str() {
            "letter" => Some((215.9, 279.4)),
            "legal" => Some((215.9, 355.6)),
            "tabloid" | "ledger" => Some((279.4, 431.8)),
            _ => match n.strip_prefix("ansi") {
                Some(x) => size_of(&format!("ANSI {}", x.trim())),
                None => size_of(&n),
            },
        }
    };
    let measured = |n: &str| {
        let n = n.rsplit('_').next()?;
        let n = n.strip_prefix("Custom.").unwrap_or(n);
        let (n, unit) = if let Some(x) = n.strip_suffix("mm") {
            (x, 1.0)
        } else if let Some(x) = n.strip_suffix("in") {
            (x, 25.4)
        } else {
            // PostScript points.
            let (w, h) = n.strip_prefix('w')?.split_once('h')?;
            let point = |v: &str| v.parse::<f64>().ok().map(|v| v * 25.4 / 72.0);
            return Some((point(w)?, point(h)?));
        };
        let (w, h) = n.split_once('x')?;
        let mm = |v: &str| v.parse::<f64>().ok().map(|v| v * unit);
        Some((mm(w)?, mm(h)?))
    };
    // "A4.Borderless" is A4.
    named(choice)
        .or_else(|| measured(choice))
        .or_else(|| named(choice.split('.').next()?))
}

/// The one of a driver's `choices` that is paper of `size`.
pub fn choice_for(choices: &[String], size: (f64, f64)) -> Option<&String> {
    choices
        .iter()
        .find(|c| of_driver(c).is_some_and(|s| same(s, size)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_driver_s_paper_names_are_understood() {
        // HDOC-047: paper size in step with the driver's.
        let a4 = (210.0, 297.0);
        for n in [
            "A4",
            "a4",
            "iso_a4_210x297mm",
            "Custom.210x297mm",
            "A4.Borderless",
        ] {
            assert_eq!(of_driver(n), Some(a4), "{n}");
        }
        for n in ["Letter", "na_letter_8.5x11in", "w612h792", "AnsiA"] {
            assert_eq!(name_of(of_driver(n).unwrap()), Some("ANSI A"), "{n}");
        }
        assert_eq!(of_driver("Env10"), None);
        let choices: Vec<String> = ["Letter", "A3", "iso_a4_210x297mm"]
            .map(String::from)
            .into();
        assert_eq!(choice_for(&choices, (297.0, 210.0)), Some(&choices[2]));
        assert_eq!(choice_for(&choices, (100.0, 100.0)), None);
        assert_eq!(name_of((123.0, 45.0)), None);
    }
}
