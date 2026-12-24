//! The PLC parameter types of the configurator (ECM-015, ADR-0188): whole numbers in their
//! range, the text formats of dates, times and pointers, addresses and block names.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};

use crate::config_component::Datum;

/// How values of a PLC type are held and checked.
#[derive(Clone, Copy)]
enum Form {
    Bit,
    /// A whole number between two bounds.
    Whole(i128, i128),
    Float,
    Text(fn(&str) -> bool),
    /// A process image address of an area and width, or a value that fits the width.
    Address(Area, Width),
    /// A block number (`DB10`) or its symbolic name, by its letters.
    Block(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Area {
    Input,
    Output,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Width {
    Bit,
    Byte,
    Word,
    Double,
}

/// The longest PLC `STRING`.
pub const STRING_MAX: usize = 254;

const TYPES: &[(&str, Form)] = &[
    ("BOOL", Form::Bit),
    ("BYTE", Form::Whole(0, 0xFF)),
    ("WORD", Form::Whole(0, 0xFFFF)),
    ("DWORD", Form::Whole(0, 0xFFFF_FFFF)),
    ("LWORD", Form::Whole(0, u64::MAX as i128)),
    ("SINT", Form::Whole(i8::MIN as i128, i8::MAX as i128)),
    ("INT", Form::Whole(i16::MIN as i128, i16::MAX as i128)),
    ("DINT", Form::Whole(i32::MIN as i128, i32::MAX as i128)),
    ("USINT", Form::Whole(0, u8::MAX as i128)),
    ("UINT", Form::Whole(0, u16::MAX as i128)),
    ("UDINT", Form::Whole(0, u32::MAX as i128)),
    ("ULINT", Form::Whole(0, u64::MAX as i128)),
    ("CHAR", Form::Whole(0, 0xFF)),
    ("REAL", Form::Float),
    ("LREAL", Form::Float),
    ("STRING", Form::Text(|s| s.chars().count() <= STRING_MAX)),
    ("DATE", Form::Text(date)),
    ("TIME", Form::Text(time)),
    ("TIME_OF_DAY", Form::Text(time_of_day)),
    ("TOD", Form::Text(time_of_day)),
    ("DT", Form::Text(date_and_time)),
    ("DATE_AND_TIME", Form::Text(date_and_time)),
    ("S5TIME", Form::Text(s5time)),
    ("COUNTER", Form::Whole(0, 999)),
    ("TIMER", Form::Text(timer)),
    ("POINTER", Form::Text(pointer)),
    ("ANY", Form::Text(any)),
    ("INPUT_BIT", Form::Address(Area::Input, Width::Bit)),
    ("INPUT_BYTE", Form::Address(Area::Input, Width::Byte)),
    ("INPUT_WORD", Form::Address(Area::Input, Width::Word)),
    ("INPUT_DWORD", Form::Address(Area::Input, Width::Double)),
    ("OUTPUT_BIT", Form::Address(Area::Output, Width::Bit)),
    ("OUTPUT_BYTE", Form::Address(Area::Output, Width::Byte)),
    ("OUTPUT_WORD", Form::Address(Area::Output, Width::Word)),
    ("OUTPUT_DWORD", Form::Address(Area::Output, Width::Double)),
    ("BLOCK_DB", Form::Block("DB")),
    ("BLOCK_FB", Form::Block("FB")),
    ("BLOCK_FC", Form::Block("FC")),
    ("BLOCK_SDB", Form::Block("SDB")),
];

fn form(ty: &str) -> Option<Form> {
    TYPES.iter().find(|(n, _)| *n == ty).map(|(_, f)| *f)
}

/// The names of the PLC types.
pub fn names() -> impl Iterator<Item = &'static str> {
    TYPES.iter().map(|(n, _)| *n)
}

pub fn is(ty: &str) -> bool {
    form(ty).is_some()
}

/// Whether values of `ty` are numbers, for what a formula offers on them.
pub fn is_number(ty: &str) -> bool {
    matches!(form(ty), Some(Form::Whole(..) | Form::Float))
}

/// Literal `t` as a value of `ty`; none when `ty` is no PLC type.
pub(crate) fn parse(ty: &str, t: &str) -> Option<Result<Datum, String>> {
    let form = form(ty)?;
    let bad = || format!("{t} is no {ty}");
    Some(match form {
        Form::Bit => bit(t).map(Datum::Bool).ok_or_else(bad),
        // The counter constant is written C#127 too.
        Form::Whole(lo, hi) => {
            let digits = if ty == "COUNTER" {
                prefixed(t, &["C"])
            } else {
                t
            };
            match integer(digits) {
                None => Err(bad()),
                Some(v) if v < lo || v > hi => Err(format!("{t} is out of the range of {ty}")),
                Some(v) => Ok(Datum::whole(v)),
            }
        }
        Form::Float => t.parse().map(Datum::Real).map_err(|_| bad()),
        Form::Address(_, w) => match (w, integer(t)) {
            (Width::Bit, Some(0 | 1)) => Ok(Datum::Bool(t == "1")),
            (Width::Bit, _) if bit(t).is_some() => Ok(Datum::Bool(t.eq_ignore_ascii_case("true"))),
            (_, Some(v)) if width_holds(w, v) => Ok(Datum::whole(v)),
            (_, Some(_)) => Err(format!("{t} is out of the range of {ty}")),
            _ if fits(form, &Datum::Str(t.into())) => Ok(Datum::Str(t.into())),
            _ => Err(bad()),
        },
        Form::Text(_) | Form::Block(_) => {
            let d = Datum::Str(t.trim_matches('\'').to_string());
            if fits(form, &d) {
                Ok(d)
            } else if ty == "STRING" {
                Err(format!("{ty} holds at most {STRING_MAX} characters"))
            } else {
                Err(bad())
            }
        }
    })
}

/// Whether `d` is a value of `ty`; none when `ty` is no PLC type.
pub(crate) fn accepts(ty: &str, d: &Datum) -> Option<bool> {
    form(ty).map(|f| fits(f, d))
}

fn fits(form: Form, d: &Datum) -> bool {
    match (form, d) {
        (Form::Bit, Datum::Bool(_)) => true,
        (Form::Whole(lo, hi), d) => d.as_whole().is_some_and(|v| v >= lo && v <= hi),
        (Form::Float, d) => d.number().is_some(),
        (Form::Text(ok), Datum::Str(s)) => ok(s),
        (Form::Address(_, Width::Bit), Datum::Bool(_)) => true,
        (Form::Address(area, width), Datum::Str(s)) => address(s, area, width),
        (Form::Address(_, width), d) => d.as_whole().is_some_and(|v| width_holds(width, v)),
        (Form::Block(letters), Datum::Str(s)) => block(s, letters),
        _ => false,
    }
}

fn bit(t: &str) -> Option<bool> {
    match t {
        "true" | "TRUE" | "1" => Some(true),
        "false" | "FALSE" | "0" => Some(false),
        _ => None,
    }
}

/// An IEC integer literal: decimal, `16#FF`, `2#1010` or `8#17`, `_` separators allowed.
fn integer(t: &str) -> Option<i128> {
    let t = t.replace('_', "");
    let (radix, digits) = match t.split_once('#') {
        Some((r, d)) => (r.parse().ok().filter(|r| (2..=36).contains(r))?, d),
        None => (10, t.as_str()),
    };
    i128::from_str_radix(digits, radix).ok()
}

/// A word may be read signed or unsigned (ECM-015).
fn width_holds(w: Width, v: i128) -> bool {
    match w {
        Width::Bit => (0..=1).contains(&v),
        Width::Byte => (0..=0xFF).contains(&v),
        Width::Word => (i16::MIN as i128..=0xFFFF).contains(&v),
        Width::Double => (i32::MIN as i128..=0xFFFF_FFFF).contains(&v),
    }
}

/// `t` without a leading `NAME#` of `names`, in any case.
fn prefixed<'a>(t: &'a str, names: &[&str]) -> &'a str {
    match t.split_once('#') {
        Some((p, rest)) if names.iter().any(|n| n.eq_ignore_ascii_case(p)) => rest,
        _ => t,
    }
}

fn day(t: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(t, "%Y-%m-%d").ok()
}

fn date(t: &str) -> bool {
    let range = NaiveDate::from_ymd_opt(1990, 1, 1)..=NaiveDate::from_ymd_opt(2168, 12, 31);
    let d = day(prefixed(t, &["D", "DATE"]));
    d.is_some() && range.contains(&d)
}

fn clock(t: &str) -> Option<NaiveTime> {
    // No leap second, and milliseconds at most.
    let (_, fraction) = t.split_once('.').unwrap_or((t, ""));
    (fraction.len() <= 3 && !t.contains(":60"))
        .then(|| NaiveTime::parse_from_str(t, "%H:%M:%S%.f").ok())
        .flatten()
}

fn time_of_day(t: &str) -> bool {
    clock(prefixed(t, &["TOD", "TIME_OF_DAY"])).is_some()
}

fn date_and_time(t: &str) -> bool {
    let t = prefixed(t, &["DT", "DATE_AND_TIME"]);
    let Some((d, c)) = t
        .char_indices()
        .filter(|(_, c)| ['-', ' ', 'T'].contains(c))
        .nth(2)
        .map(|(k, _)| (&t[..k], &t[k + 1..]))
    else {
        return false;
    };
    let Some(at) = day(d).zip(clock(c)).map(|(d, c)| NaiveDateTime::new(d, c)) else {
        return false;
    };
    use chrono::Datelike as _;
    (1990..=2089).contains(&at.year())
}

/// A duration such as `1d2h3m4s5ms` in milliseconds: units in falling order, each once; the
/// last one may have decimals.
fn duration(t: &str) -> Option<i128> {
    const UNITS: [(&str, i128); 5] = [
        ("d", 86_400_000),
        ("h", 3_600_000),
        ("m", 60_000),
        ("s", 1000),
        ("ms", 1),
    ];
    let t = t.to_ascii_lowercase().replace('_', "");
    let (mut rest, mut total, mut next) = (t.as_str(), 0i128, 0);
    if rest.is_empty() {
        return None;
    }
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        let (n, after) = rest.split_at(digits);
        let letters = after
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(after.len());
        let (unit, after) = after.split_at(letters);
        let at = next + UNITS[next..].iter().position(|(u, _)| *u == unit)?;
        let (whole, fraction) = n.split_once('.').unwrap_or((n, ""));
        if whole.is_empty() || (n.contains('.') && (fraction.is_empty() || !after.is_empty())) {
            return None;
        }
        let ms = UNITS[at].1;
        total = total.checked_add(whole.parse::<i128>().ok()?.checked_mul(ms)?)?;
        if !fraction.is_empty() {
            let scale = 10i128.checked_pow(u32::try_from(fraction.len()).ok()?)?;
            let part = fraction.parse::<i128>().ok()?.checked_mul(ms)?;
            if part % scale != 0 {
                return None;
            }
            total += part / scale;
        }
        (rest, next) = (after, at + 1);
    }
    Some(total)
}

fn time(t: &str) -> bool {
    let t = prefixed(t, &["T", "TIME"]);
    let (sign, t) = match t.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, t),
    };
    duration(t).is_some_and(|ms| i32::try_from(sign * ms).is_ok())
}

fn s5time(t: &str) -> bool {
    // Three digits of 10 ms, 100 ms, 1 s or 10 s: what takes more digits is not exact.
    duration(prefixed(t, &["S5T", "S5TIME"])).is_some_and(|ms| {
        [10, 100, 1000, 10_000]
            .iter()
            .any(|base| ms % base == 0 && ms / base <= 999)
    })
}

/// `letters` and a number up to 65535.
fn numbered(t: &str, letters: &str) -> bool {
    t.get(..letters.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(letters))
        && t[letters.len()..].trim_start().parse::<u16>().is_ok()
}

fn timer(t: &str) -> bool {
    numbered(t, "T")
}

fn block(t: &str, letters: &str) -> bool {
    if t.is_empty() {
        return false;
    }
    // Another kind of block is no name for one of this kind.
    let other = ["DB", "FB", "FC", "SDB", "OB", "SFC", "SFB"]
        .iter()
        .any(|l| *l != letters && numbered(t, l));
    numbered(t, letters) || (!other && t.chars().next().is_some_and(char::is_alphabetic))
}

/// `byte.bit` or `byte` alone.
fn place(t: &str, bits: bool) -> bool {
    match t.split_once('.') {
        Some((byte, b)) => {
            bits && byte.parse::<u16>().is_ok()
                && b.len() == 1
                && matches!(b.as_bytes()[0], b'0'..=b'7')
        }
        None => !bits && t.parse::<u16>().is_ok(),
    }
}

/// `I0.0`, `%IB1`, `IW 2`, `QD4`; the German letters `E` and `A` too.
fn address(t: &str, area: Area, width: Width) -> bool {
    let t = t.trim_start_matches('%').to_ascii_uppercase();
    let letters = match area {
        Area::Input => ['I', 'E'],
        Area::Output => ['Q', 'A'],
    };
    let Some(rest) = t.strip_prefix(letters) else {
        return false;
    };
    let rest = match width {
        Width::Bit => Some(rest.strip_prefix('X').unwrap_or(rest)),
        Width::Byte => rest.strip_prefix('B'),
        Width::Word => rest.strip_prefix('W'),
        Width::Double => rest.strip_prefix('D'),
    };
    rest.is_some_and(|r| place(r.trim_start(), width == Width::Bit))
}

/// Where a pointer points: `M 50.0`, `50.0` or `DB10.DBX5.0`.
fn pointed(t: &str) -> bool {
    let t = t.to_ascii_uppercase();
    if t.starts_with("DB") && !t.starts_with("DBX") && !t.starts_with("DIX") {
        return t
            .split_once('.')
            .is_some_and(|(db, at)| numbered(db, "DB") && pointed(at));
    }
    let at = ["DBX", "DIX", "I", "E", "Q", "A", "M", "L", "V", "P"]
        .iter()
        .find_map(|l| t.strip_prefix(l))
        .unwrap_or(&t);
    place(at.trim_start(), true)
}

fn pointer(t: &str) -> bool {
    t.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("P#")) && pointed(t[2..].trim())
}

/// `P#DB10.DBX5.0 BYTE 10`: a place, a type and how often; a block or a timer alone too.
fn any(t: &str) -> bool {
    if timer(t) || numbered(t, "C") || ["DB", "FB", "FC", "SDB"].iter().any(|l| numbered(t, l)) {
        return true;
    }
    let mut words: Vec<&str> = t.split_whitespace().collect();
    let count = words
        .pop()
        .is_some_and(|n| n.parse::<u16>().is_ok_and(|n| n > 0));
    let ty = words.pop().is_some_and(|ty| is(&ty.to_ascii_uppercase()));
    count && ty && pointer(&words.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_keep_every_digit_and_their_range() {
        // ECM-015 AC and the 64-bit types.
        let p = |ty: &str, t: &str| parse(ty, t).unwrap();
        assert!(p("USINT", "300").is_err());
        assert_eq!(p("WORD", "16#FFFF"), Ok(Datum::Int(65535)));
        assert_eq!(
            p("ULINT", "18446744073709551615"),
            Ok(Datum::Whole(u64::MAX.into()))
        );
        assert!(p("ULINT", "18446744073709551616").is_err());
        assert_eq!(
            p("LWORD", "16#0020_0000_0000_0001"),
            Ok(Datum::Whole((1 << 53) + 1))
        );
        assert_eq!(p("COUNTER", "C#999"), Ok(Datum::Int(999)));
        assert!(p("COUNTER", "1000").is_err());
        assert_eq!(p("INPUT_WORD", "-32768"), Ok(Datum::Int(-32768)));
        assert!(p("INPUT_BYTE", "256").is_err());
        assert!(parse("NONE", "1").is_none());
    }

    #[test]
    fn texts_are_checked_by_their_format() {
        for (ty, good, bad) in [
            (
                "DATE",
                &["1990-01-01", "D#2168-12-31", "DATE#2024-02-29"][..],
                &["1989-12-31", "2169-01-01", "2023-02-29", "today"][..],
            ),
            (
                "TIME",
                &[
                    "T#24d20h31m23s647ms",
                    "TIME#-24d20h31m23s648ms",
                    "2.5s",
                    "0ms",
                ],
                &["T#24d20h31m23s648ms", "5", "T#1s2h", "T#1.5h3m", "T#"],
            ),
            (
                "TOD",
                &["TOD#23:59:59.999", "00:00:00"],
                &["24:00:00", "10:00", "10:00:60", "10:00:00.1234"],
            ),
            (
                "DT",
                &["DT#1990-01-01-00:00:00", "2089-12-31-23:59:59.999"],
                &["2090-01-01-00:00:00", "1990-01-01"],
            ),
            (
                "S5TIME",
                &["S5T#2h46m30s", "10ms", "S5TIME#9s990ms"],
                &["2h46m31s", "5ms", "S5T#10s10ms"],
            ),
            ("TIMER", &["T5", "t 5"], &["5", "T"]),
            (
                "POINTER",
                &["P#50.0", "P#M 50.0", "p#DB10.DBX5.7"],
                &["P#50.8", "M50.0", "P#", "P#DB.DBX1.0"],
            ),
            (
                "ANY",
                &["P#DB10.DBX5.0 BYTE 10", "P#M 0.0 INT 1", "DB5"],
                &["P#DB10.DBX5.0", "P#M 0.0 THING 1", "P#M 0.0 BYTE 0"],
            ),
            (
                "INPUT_BIT",
                &["I0.0", "%IX1.7", "E 3.2", "true"],
                &["I0.8", "Q0.0", "IB1"],
            ),
            ("OUTPUT_DWORD", &["QD4", "AD4", "%QD0"], &["QW4", "ID4"]),
            ("BLOCK_DB", &["DB10", "Recipe"], &["FB10", "10", ""]),
            ("BLOCK_SDB", &["SDB1"], &["DB1"]),
        ] {
            for t in good {
                assert!(parse(ty, t).unwrap().is_ok(), "{ty} {t}");
            }
            for t in bad {
                assert!(parse(ty, t).unwrap().is_err(), "{ty} {t}");
                assert_eq!(accepts(ty, &Datum::Str(t.to_string())), Some(false));
            }
        }
    }
}
