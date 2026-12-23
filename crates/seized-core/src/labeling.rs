//! Manufacturing data export and labeling (T5.28, ADR-0083; spec RPT-036 to RPT-044,
//! PART-025): the records of a report type written to a file through a scheme of header,
//! label and footer elements, for label printers and external reports.
//!
//! A scheme fixes its report type when it is made (RPT-036). The records are the report's
//! own ([`crate::report::records`]); a property element evaluates a block format on the
//! object of one of the form type's data elements, exactly as a form's placeholder does.
//! The engine is pure: [`run`] gives pages of rows of tokens; [`Output`] turns them into
//! text, spreadsheet rows or XML.

use serde::{Deserialize, Serialize};

use crate::block_format::BlockFormat;
use crate::derived::Context;
use crate::form_fill::Record;
use crate::value::Value;

/// The scheme group of labeling schemes (UI-023: schemes).
pub const SCHEME_GROUP: &str = "labeling.schemes";
/// The scheme value holding a scheme, as JSON.
pub const SCHEME_KEY: &str = "scheme";

/// How long a property's text may be (RPT-039).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Length {
    #[default]
    Unlimited,
    /// Cut after `chars` characters.
    Limited { chars: usize },
    /// Exactly `chars` characters: cut, or padded with blanks on the right, or on the left
    /// when right-aligned.
    Fixed { chars: usize, right: bool },
}

impl Length {
    /// `text` in this length (RPT-039 acceptance: fixed 6, right-aligned, "ab" gives four
    /// leading blanks).
    pub fn apply(self, text: &str) -> String {
        match self {
            Length::Unlimited => text.to_string(),
            Length::Limited { chars } => text.chars().take(chars).collect(),
            Length::Fixed { chars, right } => {
                let cut: String = text.chars().take(chars).collect();
                let pad = " ".repeat(chars - cut.chars().count());
                if right {
                    format!("{pad}{cut}")
                } else {
                    format!("{cut}{pad}")
                }
            }
        }
    }
}

/// A property format element (RPT-039): a block format on the object of a data element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Property {
    /// The data element of the report's form type (FDEF-047).
    pub element: String,
    /// Its index; 0 is the parent: every object of the element, joined by `separator`.
    #[serde(default)]
    pub index: u16,
    pub format: BlockFormat,
    #[serde(default)]
    pub length: Length,
    /// Paragraph markers of the text become line breaks; otherwise blanks.
    #[serde(default)]
    pub line_breaks: bool,
    /// Between the values of index 0.
    #[serde(default)]
    pub separator: String,
    /// The column of the property in a spreadsheet, as the user names it; empty: the
    /// property's key.
    #[serde(default)]
    pub title: String,
    /// The value/unit level (RPT-039, DEV-055): the display unit values are converted to
    /// (none leaves them), its decimals, unpadded with `variable_decimals`, and a zero as
    /// blank.
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub decimals: u8,
    #[serde(default)]
    pub variable_decimals: bool,
    #[serde(default)]
    pub zero_blank: bool,
    /// "Summation in one line" (RPT-039, summarized parts lists): the total of the
    /// property over the part's records, instead of the first record's value.
    #[serde(default)]
    pub sum_in_line: bool,
}

impl Property {
    /// A property `key` of data element `element`, at index 1.
    pub fn of(element: &str, key: &str) -> Property {
        Property {
            element: element.into(),
            index: 1,
            format: BlockFormat::of_property(key),
            length: Length::Unlimited,
            line_breaks: false,
            separator: ", ".into(),
            title: String::new(),
            unit: None,
            decimals: 0,
            variable_decimals: false,
            zero_blank: false,
            sum_in_line: false,
        }
    }

    fn values(&self, ctx: &Context<'_>, r: &Record<'_>) -> Vec<String> {
        let objects = if self.index == 0 {
            r.objects.get(&self.element).cloned().unwrap_or_default()
        } else {
            r.objects_at(&self.element, self.index)
        };
        let format = match r.slots.get(&self.element) {
            Some(slot) => self.format.with_slot(*slot),
            None => self.format.clone(),
        };
        let mut out: Vec<String> = Vec::new();
        for o in objects {
            let t = format.evaluate(ctx, o);
            if !t.is_empty() && !out.contains(&t) {
                out.push(t);
            }
        }
        out
    }

    fn text(&self, ctx: &Context<'_>, r: &Record<'_>) -> String {
        let joined = self
            .values(ctx, r)
            .iter()
            .map(|v| self.shown(v))
            .collect::<Vec<_>>()
            .join(&self.separator);
        let text = if self.line_breaks {
            joined.replace("\r\n", "\n")
        } else {
            joined.replace(['\r', '\n'], " ")
        };
        self.length.apply(&text)
    }

    /// `value` at the element's value/unit level.
    fn shown(&self, value: &str) -> String {
        crate::arrangement::shown_value(
            value,
            self.unit.as_deref(),
            self.decimals,
            self.variable_decimals,
            self.zero_blank,
        )
    }

    /// The text of one label line made of `records` (RPT-039): with "summation in one
    /// line" the total of the leading numbers of the records' values, else the first
    /// record's text.
    fn line_text(&self, ctx: &Context<'_>, records: &[&Record<'_>]) -> String {
        if !self.sum_in_line || records.len() < 2 {
            return records
                .first()
                .map_or_else(String::new, |r| self.text(ctx, r));
        }
        let total: f64 = records
            .iter()
            .flat_map(|r| self.values(ctx, r))
            .filter_map(|v| leading_number(&v))
            .sum();
        let total = if total.fract().abs() < 1e-9 {
            format!("{}", total as i64)
        } else {
            format!("{total}")
        };
        self.length.apply(&self.shown(&total))
    }

    /// The column title: the user's, else the property's key.
    pub fn heading(&self) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        self.format
            .elements
            .iter()
            .find_map(|e| match e {
                crate::block_format::Element::Property(p) => Some(p.key.clone()),
                _ => None,
            })
            .unwrap_or_else(|| self.element.clone())
    }
}

/// The number `text` begins with ("12.5 m" is 12.5).
fn leading_number(text: &str) -> Option<f64> {
    let t = text.trim();
    let end = t
        .char_indices()
        .take_while(|(k, c)| c.is_ascii_digit() || *c == '.' || (*k == 0 && *c == '-'))
        .last()
        .map(|(k, c)| k + c.len_utf8())?;
    t[..end].parse().ok()
}

/// A calculation element (RPT-040): an expression of properties of a data element's object,
/// numbers, the four operators and parentheses, its result padded and rounded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Calculation {
    pub element: String,
    #[serde(default = "one")]
    pub index: u16,
    /// For example `part.purchase_price_price_unit_currency_1 * (100 - 10) / 100`;
    /// a property is named by its key, with `:slot` for a slotted one.
    pub expression: String,
    /// At least this many digits before the decimal point, padded with `filler`.
    #[serde(default)]
    pub min_digits: usize,
    #[serde(default = "zero_char")]
    pub filler: char,
    #[serde(default)]
    pub decimals: usize,
    /// Never pad decimals, still round.
    #[serde(default)]
    pub variable: bool,
    #[serde(default)]
    pub length: Length,
    #[serde(default)]
    pub title: String,
}

fn one() -> u16 {
    1
}

fn zero_char() -> char {
    '0'
}

impl Calculation {
    /// `x` written as the element says (RPT-040: 4 digits and "0" give 0001).
    pub fn write(&self, x: f64) -> String {
        let scale = 10f64.powi(self.decimals as i32);
        let rounded = (x.abs() * scale).round() / scale;
        let mut s = format!("{rounded:.*}", self.decimals);
        if self.variable && s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        } else if self.filler != '0' && s.contains('.') {
            // Decimals missing in the value are shown with the filler.
            let (int, frac) = s.split_once('.').expect("a decimal point");
            let digits = frac.trim_end_matches('0');
            let pad = self.filler.to_string().repeat(frac.len() - digits.len());
            s = format!("{int}.{digits}{pad}");
        }
        let int_len = s.find('.').unwrap_or(s.len());
        if int_len < self.min_digits {
            s = format!(
                "{}{s}",
                self.filler.to_string().repeat(self.min_digits - int_len)
            );
        }
        if x < 0.0 && rounded != 0.0 {
            s.insert(0, '-');
        }
        self.length.apply(&s)
    }

    fn text(&self, ctx: &Context<'_>, r: &Record<'_>) -> String {
        let Some(o) = r.objects_at(&self.element, self.index).into_iter().next() else {
            return String::new();
        };
        let Ok(expr) = Expr::parse(&self.expression) else {
            return String::new();
        };
        let value = |key: &str, slot: u16| {
            let text = BlockFormat::of_property(key)
                .with_slot(slot)
                .evaluate(ctx, o);
            crate::block_format::leading_number(&text)
        };
        expr.eval(&value)
            .map_or_else(String::new, |x| self.write(x))
    }
}

/// A parsed calculation (RPT-040).
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(f64),
    Property { key: String, slot: u16 },
    Binary(Box<Expr>, crate::block_format::Operator, Box<Expr>),
    Negate(Box<Expr>),
}

impl Expr {
    /// `text` parsed: `*` and `/` before `+` and `-`, left to right, parentheses first.
    pub fn parse(text: &str) -> Result<Expr, String> {
        let tokens = tokenize(text)?;
        let mut at = 0;
        crate::nesting::check_length(tokens.len())?;
        let e = parse_sum(&tokens, &mut at, 0)?;
        if at != tokens.len() {
            return Err(format!("Unexpected {:?}", tokens[at]));
        }
        Ok(e)
    }

    /// The value, with `property(key, slot)` giving the operands' (none: no number, and
    /// the result is none); a division by zero is none.
    pub fn eval(&self, property: &dyn Fn(&str, u16) -> Option<f64>) -> Option<f64> {
        use crate::block_format::Operator as O;
        Some(match self {
            Expr::Number(x) => *x,
            Expr::Property { key, slot } => property(key, *slot)?,
            Expr::Negate(e) => -e.eval(property)?,
            Expr::Binary(a, op, b) => {
                let (a, b) = (a.eval(property)?, b.eval(property)?);
                match op {
                    O::Plus => a + b,
                    O::Minus => a - b,
                    O::Times => a * b,
                    O::Divide => (b != 0.0).then(|| a / b)?,
                }
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Name(String, u16),
    Op(crate::block_format::Operator),
    Open,
    Close,
}

fn tokenize(text: &str) -> Result<Vec<Tok>, String> {
    use crate::block_format::Operator as O;
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k < chars.len() {
        let c = chars[k];
        match c {
            ' ' | '\t' => k += 1,
            '+' => (out.push(Tok::Op(O::Plus)), k += 1).1,
            '-' => (out.push(Tok::Op(O::Minus)), k += 1).1,
            '*' => (out.push(Tok::Op(O::Times)), k += 1).1,
            '/' => (out.push(Tok::Op(O::Divide)), k += 1).1,
            '(' => (out.push(Tok::Open), k += 1).1,
            ')' => (out.push(Tok::Close), k += 1).1,
            c if c.is_ascii_digit() || c == '.' || c == ',' => {
                let start = k;
                while k < chars.len()
                    && (chars[k].is_ascii_digit() || matches!(chars[k], '.' | ','))
                {
                    k += 1;
                }
                let s: String = chars[start..k].iter().collect();
                let x = s
                    .replace(',', ".")
                    .parse::<f64>()
                    .map_err(|_| format!("{s} is no number"))?;
                out.push(Tok::Num(x));
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = k;
                while k < chars.len()
                    && (chars[k].is_alphanumeric() || matches!(chars[k], '_' | '.'))
                {
                    k += 1;
                }
                let key: String = chars[start..k].iter().collect();
                let mut slot = 0;
                if k < chars.len() && chars[k] == ':' {
                    k += 1;
                    let start = k;
                    while k < chars.len() && chars[k].is_ascii_digit() {
                        k += 1;
                    }
                    let s: String = chars[start..k].iter().collect();
                    slot = s
                        .parse()
                        .map_err(|_| format!("{key}: a slot is a number"))?;
                }
                out.push(Tok::Name(key, slot));
            }
            c => return Err(format!("Unexpected '{c}'")),
        }
    }
    Ok(out)
}

fn parse_sum(t: &[Tok], at: &mut usize, depth: usize) -> Result<Expr, String> {
    use crate::block_format::Operator as O;
    let mut e = parse_product(t, at, depth)?;
    while let Some(Tok::Op(op @ (O::Plus | O::Minus))) = t.get(*at) {
        *at += 1;
        e = Expr::Binary(Box::new(e), *op, Box::new(parse_product(t, at, depth)?));
    }
    Ok(e)
}

fn parse_product(t: &[Tok], at: &mut usize, depth: usize) -> Result<Expr, String> {
    use crate::block_format::Operator as O;
    let mut e = parse_operand(t, at, depth)?;
    while let Some(Tok::Op(op @ (O::Times | O::Divide))) = t.get(*at) {
        *at += 1;
        e = Expr::Binary(Box::new(e), *op, Box::new(parse_operand(t, at, depth)?));
    }
    Ok(e)
}

fn parse_operand(t: &[Tok], at: &mut usize, depth: usize) -> Result<Expr, String> {
    crate::nesting::check_depth(depth)?;
    use crate::block_format::Operator as O;
    let tok = t.get(*at).ok_or("The expression ends too early")?;
    *at += 1;
    match tok {
        Tok::Num(x) => Ok(Expr::Number(*x)),
        Tok::Name(key, slot) => Ok(Expr::Property {
            key: key.clone(),
            slot: *slot,
        }),
        Tok::Op(O::Minus) => Ok(Expr::Negate(Box::new(parse_operand(t, at, depth + 1)?))),
        Tok::Open => {
            let e = parse_sum(t, at, depth + 1)?;
            match t.get(*at) {
                Some(Tok::Close) => {
                    *at += 1;
                    Ok(e)
                }
                _ => Err("A parenthesis is not closed".into()),
            }
        }
        other => Err(format!("Unexpected {other:?}")),
    }
}

/// A format element (RPT-037). Which part of the file takes which: property, separator and
/// line break everywhere; the page breaks in the footer; calculation and action in the
/// label.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Element {
    Property(Property),
    Separator {
        text: String,
    },
    LineBreak,
    PageBreak,
    /// A new page when the device tag changes.
    PageBreakAtDt,
    Calculation(Calculation),
    /// A hook for a customer extension: the action of that name (a script's too, ADR-0093),
    /// whose `result` is the text.
    Action {
        name: String,
    },
}

/// Where an element stands (RPT-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Header,
    Label,
    Footer,
}

impl Element {
    /// Whether the element may stand in `part` (RPT-037).
    pub fn allowed_in(&self, part: Part) -> bool {
        match self {
            Element::Property(_) | Element::Separator { .. } | Element::LineBreak => true,
            Element::PageBreak | Element::PageBreakAtDt => part == Part::Footer,
            Element::Calculation(_) | Element::Action { .. } => part == Part::Label,
        }
    }

    /// The element's abbreviation in the selected list and the preview (RPT-038).
    pub fn symbol(&self) -> String {
        match self {
            Element::Property(p) => format!("<{}>", p.heading()),
            Element::Separator { text } => text.replace('\t', "→").replace('\n', "¶"),
            Element::LineBreak => "¶".into(),
            Element::PageBreak => "<page break>".into(),
            Element::PageBreakAtDt => "<page break at DT>".into(),
            Element::Calculation(c) => format!("<{}>", c.title_or("calculation")),
            Element::Action { name } => format!("<action {name}>"),
        }
    }
}

impl Calculation {
    fn title_or(&self, default: &str) -> String {
        if self.title.is_empty() {
            default.into()
        } else {
            self.title.clone()
        }
    }
}

/// The output file's type (RPT-041).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileType {
    #[default]
    Text,
    Spreadsheet,
    Xml,
}

impl FileType {
    pub const ALL: [FileType; 3] = [FileType::Text, FileType::Spreadsheet, FileType::Xml];

    pub fn label(self) -> &'static str {
        match self {
            FileType::Text => "Text",
            FileType::Spreadsheet => "Spreadsheet",
            FileType::Xml => "XML",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            FileType::Text => "txt",
            FileType::Spreadsheet => "xlsx",
            FileType::Xml => "xml",
        }
    }
}

/// The file settings of a scheme (RPT-041).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileSettings {
    pub file_type: FileType,
    /// The target file; `$(PROJECT)` and `$(DOC)` are replaced when it runs.
    pub target: String,
    /// A spreadsheet template (RPT-042); empty: a plain workbook.
    pub template: String,
    /// The text file's character set (the assignment lists' sets, PLC-061).
    pub charset: crate::plc_list_format::Charset,
    /// Umlauts and other non-ASCII letters may be written; off, they are transliterated.
    pub umlauts: bool,
}

impl Default for FileSettings {
    fn default() -> Self {
        FileSettings {
            file_type: FileType::Text,
            target: String::new(),
            template: String::new(),
            charset: crate::plc_list_format::Charset::Unicode,
            umlauts: true,
        }
    }
}

/// How a scheme resolves parts (RPT-043, PART-025).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartsSettings {
    pub break_up_assemblies: bool,
    pub break_up_modules: bool,
    /// The depth broken up to (1: one level).
    pub level: i64,
    pub combine: bool,
    /// The part categories output (PDAT-029 categories by key); empty: all.
    pub include: Vec<String>,
    /// CAB-070: wire harness assembly parts and component parts, AND-combined with the
    /// categories.
    pub harness_assembly: bool,
    pub harness_components: bool,
}

impl Default for PartsSettings {
    fn default() -> Self {
        PartsSettings {
            break_up_assemblies: false,
            break_up_modules: false,
            level: 1,
            combine: false,
            include: Vec::new(),
            harness_assembly: true,
            harness_components: true,
        }
    }
}

impl PartsSettings {
    /// The record settings these give `base` (the project's): the break-up layer and the
    /// categories (PART-025: the export's own settings, not the project's).
    pub fn record_settings(
        &self,
        base: &crate::report::RecordSettings,
    ) -> crate::report::RecordSettings {
        let layer = (self.break_up_assemblies || self.break_up_modules)
            .then_some(crate::part_structure::Setting::Yes(self.level.max(1) as u32));
        let categories = if self.include.is_empty() {
            crate::bom::Category::ALL.to_vec()
        } else {
            crate::bom::Category::ALL
                .into_iter()
                .filter(|c| self.include.iter().any(|k| k == c.key()))
                .collect()
        };
        crate::report::RecordSettings {
            break_up: layer,
            break_up_summarized: layer,
            include: crate::bom::Include {
                categories,
                combine: self.combine,
                harness_assembly: self.harness_assembly,
                harness_components: self.harness_components,
                ..crate::bom::Include::default()
            },
            ..base.clone()
        }
    }
}

/// A labeling scheme (RPT-036).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scheme {
    pub description: String,
    /// The report type, fixed on creation.
    pub report_type: String,
    pub header: Vec<Element>,
    pub label: Vec<Element>,
    pub footer: Vec<Element>,
    /// The header and the footer repeat on every page; off, only on the first and last.
    pub header_all_pages: bool,
    pub footer_all_pages: bool,
    /// Labels side by side in a row, and what separates them (RPT-038).
    pub adjacent: usize,
    pub adjacent_separator: String,
    /// Rows of labels per page; a full page starts the next (a new sheet in a workbook).
    pub rows_per_page: usize,
    pub file: FileSettings,
    pub parts: PartsSettings,
}

/// The most rows a page holds (RPT-038: a worksheet's limit with room for header and
/// footer).
pub const MAX_ROWS: usize = 1_048_500;

impl Default for Scheme {
    fn default() -> Self {
        Scheme {
            description: String::new(),
            report_type: String::new(),
            header: Vec::new(),
            label: Vec::new(),
            footer: Vec::new(),
            header_all_pages: false,
            footer_all_pages: false,
            adjacent: 1,
            adjacent_separator: String::new(),
            rows_per_page: MAX_ROWS,
            file: FileSettings::default(),
            parts: PartsSettings::default(),
        }
    }
}

impl Scheme {
    /// A new scheme of `report_type` (RPT-036: the type cannot change afterwards).
    pub fn new(report_type: &str, description: &str) -> Scheme {
        Scheme {
            report_type: report_type.into(),
            description: description.into(),
            ..Scheme::default()
        }
    }

    pub fn to_values(&self) -> std::collections::BTreeMap<String, Value> {
        let mut v = std::collections::BTreeMap::new();
        v.insert(
            SCHEME_KEY.to_string(),
            Value::Text(serde_json::to_string(self).expect("schemes serialize")),
        );
        v
    }

    pub fn from_values(v: &std::collections::BTreeMap<String, Value>) -> Result<Scheme, String> {
        match v.get(SCHEME_KEY).and_then(Value::as_text) {
            Some(t) if !t.is_empty() => serde_json::from_str(t).map_err(|e| e.to_string()),
            _ => Ok(Scheme::default()),
        }
    }

    /// The elements that may not stand where they are (RPT-037), as messages.
    pub fn check(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (part, list, name) in [
            (Part::Header, &self.header, "header"),
            (Part::Label, &self.label, "label"),
            (Part::Footer, &self.footer, "footer"),
        ] {
            for e in list.iter().filter(|e| !e.allowed_in(part)) {
                out.push(format!("{} may not stand in the {name}", e.symbol()));
            }
        }
        for e in &self.label {
            if let Element::Calculation(c) = e
                && let Err(err) = Expr::parse(&c.expression)
            {
                out.push(format!("{}: {err}", c.title_or("calculation")));
            }
        }
        if self.report_type.is_empty() {
            out.push("The scheme has no report type".into());
        }
        out
    }
}

/// A piece of output: a value (a property's or calculation's, a cell of its own in a
/// spreadsheet), a literal, or a line break.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Value { name: String, text: String },
    Literal(String),
    Break,
}

/// One page of output (RPT-037).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page {
    /// The device tag the page was started for (RPT-042: the worksheet's name).
    pub name: String,
    pub header: Vec<Token>,
    /// Rows of labels side by side.
    pub rows: Vec<Vec<Vec<Token>>>,
    pub footer: Vec<Token>,
}

/// What a run does besides the scheme (RPT-044).
#[derive(Debug, Clone, PartialEq)]
pub struct RunOptions {
    /// Each label repeated this many times.
    pub label_repeats: usize,
    /// The whole output repeated this many times.
    pub total_repeats: usize,
}

impl Default for RunOptions {
    fn default() -> Self {
        RunOptions {
            label_repeats: 1,
            total_repeats: 1,
        }
    }
}

/// `elements` for record `r` (none for header and footer elements without data) in each
/// of `contexts` (one per output language; values differing per language are joined by a
/// line break).
/// What answers the action elements of a label (RPT-037): the action's name and the
/// label's values so far (heading, text) give the element's text.
pub type ActionHook<'h> = dyn FnMut(&str, &[(String, String)]) -> String + 'h;

fn tokens(
    contexts: &[Context<'_>],
    elements: &[Element],
    line: &[&Record<'_>],
    actions: &mut ActionHook<'_>,
) -> Vec<Token> {
    let r = line.first().copied();
    let mut out = Vec::new();
    for e in elements {
        match e {
            Element::Property(p) => {
                let text = if line.is_empty() {
                    String::new()
                } else {
                    per_language(contexts, |ctx| p.line_text(ctx, line))
                };
                out.push(Token::Value {
                    name: p.heading(),
                    text,
                });
            }
            Element::Calculation(c) => {
                let text = r.map_or_else(String::new, |r| {
                    per_language(contexts, |ctx| c.text(ctx, r))
                });
                out.push(Token::Value {
                    name: c.title_or("calculation"),
                    text,
                });
            }
            Element::Separator { text } => out.push(Token::Literal(text.clone())),
            Element::LineBreak => out.push(Token::Break),
            Element::Action { name } => {
                let values: Vec<(String, String)> = out
                    .iter()
                    .filter_map(|t| match t {
                        Token::Value { name, text } => Some((name.clone(), text.clone())),
                        _ => None,
                    })
                    .collect();
                let text = actions(name, &values);
                out.push(Token::Value {
                    name: name.clone(),
                    text,
                });
            }
            Element::PageBreak | Element::PageBreakAtDt => {}
        }
    }
    out
}

fn per_language(contexts: &[Context<'_>], f: impl Fn(&Context<'_>) -> String) -> String {
    let mut texts: Vec<String> = Vec::new();
    for ctx in contexts {
        let t = f(ctx);
        if !texts.contains(&t) {
            texts.push(t);
        }
    }
    texts.join("\n")
}

/// The pages `scheme` makes of `records` (RPT-037, RPT-038, RPT-044), the records in their
/// order. `contexts` are the output languages' (at least one); header and footer take
/// their values from the page's first record.
pub fn run(
    contexts: &[Context<'_>],
    scheme: &Scheme,
    records: &[Record<'_>],
    o: &RunOptions,
    actions: &mut ActionHook<'_>,
) -> Vec<Page> {
    let adjacent = scheme.adjacent.max(1);
    let per_page = scheme.rows_per_page.clamp(1, MAX_ROWS);
    let break_at_dt = scheme
        .footer
        .iter()
        .any(|e| matches!(e, Element::PageBreakAtDt));
    let break_each = scheme
        .footer
        .iter()
        .any(|e| matches!(e, Element::PageBreak));
    // RPT-039: a summarized parts list writes one line per part, its records together.
    let mut lines: Vec<Vec<&Record<'_>>> = Vec::new();
    for r in records {
        match lines.last_mut() {
            Some(l)
                if scheme.report_type == crate::report::SUMMARIZED_PARTS_LIST
                    && l[0].group == r.group =>
            {
                l.push(r);
            }
            _ => lines.push(vec![r]),
        }
    }
    // The labels, repeated, grouped by where a page must break.
    type Line<'r, 'a> = &'r [&'r Record<'a>];
    let mut groups: Vec<(String, Vec<Line<'_, '_>>)> = Vec::new();
    for line in &lines {
        let r = line[0];
        for _ in 0..o.label_repeats.max(1) {
            match groups.last_mut() {
                Some((dt, list)) if !break_at_dt || *dt == r.device => list.push(line),
                _ => groups.push((r.device.clone(), vec![line])),
            }
        }
    }
    let mut pages: Vec<(String, Vec<Line<'_, '_>>)> = Vec::new();
    for (dt, list) in groups {
        for chunk in list.chunks(per_page * adjacent) {
            pages.push((dt.clone(), chunk.to_vec()));
        }
    }
    if break_each {
        // RPT-037: a page break after the footer: every row its own page.
        pages = pages
            .into_iter()
            .flat_map(|(dt, list)| {
                list.chunks(adjacent)
                    .map(|c| (dt.clone(), c.to_vec()))
                    .collect::<Vec<_>>()
            })
            .collect();
    }
    if pages.is_empty() {
        pages.push((String::new(), Vec::new()));
    }
    let last = pages.len() - 1;
    let mut out = Vec::new();
    for _ in 0..o.total_repeats.max(1) {
        for (k, (dt, list)) in pages.iter().enumerate() {
            let first: &[&Record<'_>] = list.first().map_or(&[], |l| &l[..1]);
            let header = if k == 0 || scheme.header_all_pages {
                tokens(contexts, &scheme.header, first, actions)
            } else {
                Vec::new()
            };
            let footer = if k == last || scheme.footer_all_pages || break_at_dt || break_each {
                tokens(contexts, &scheme.footer, first, actions)
            } else {
                Vec::new()
            };
            out.push(Page {
                name: dt.clone(),
                header,
                rows: list
                    .chunks(adjacent)
                    .map(|row| {
                        row.iter()
                            .map(|line| tokens(contexts, &scheme.label, line, actions))
                            .collect()
                    })
                    .collect(),
                footer,
            });
        }
    }
    out
}

/// The records `scheme` exports (RPT-043): its report type's, with the scheme's parts
/// settings over the project's `base`.
pub fn records<'a>(
    ctx: &Context<'a>,
    scheme: &Scheme,
    base: &crate::report::RecordSettings,
    settings: &crate::report::ReportSettings,
) -> Vec<Record<'a>> {
    let form = crate::form::Form::new("", &scheme.report_type);
    let items = crate::report::records(
        ctx,
        &scheme.report_type,
        &scheme.parts.record_settings(base),
        &form,
    );
    crate::report::apply_settings(items, settings, &ctx.display)
        .into_iter()
        .map(|i| i.record)
        .collect()
}

/// Tokens as text: values and literals as written, breaks as line breaks.
fn text_of(tokens: &[Token]) -> String {
    let mut s = String::new();
    for t in tokens {
        match t {
            Token::Value { text, .. } | Token::Literal(text) => s.push_str(text),
            Token::Break => s.push('\n'),
        }
    }
    s
}

/// The pages as a text file (RPT-041): header, label rows (adjacent labels joined by the
/// scheme's separator) and footer, a form feed between pages.
pub fn to_text(scheme: &Scheme, pages: &[Page]) -> String {
    let mut out: Vec<String> = Vec::new();
    for p in pages {
        let mut lines: Vec<String> = Vec::new();
        if !p.header.is_empty() {
            lines.push(text_of(&p.header));
        }
        for row in &p.rows {
            let labels: Vec<String> = row.iter().map(|l| text_of(l)).collect();
            lines.push(labels.join(&scheme.adjacent_separator));
        }
        if !p.footer.is_empty() {
            lines.push(text_of(&p.footer));
        }
        out.push(lines.join("\n"));
    }
    let mut text = out.join("\n\u{c}");
    text.push('\n');
    text
}

/// A page's values (RPT-038): the header's, a row per label row with each label's values
/// side by side, the footer's; literals and breaks are formatting a spreadsheet does itself.
pub fn sections(p: &Page) -> (Vec<String>, Vec<Vec<String>>, Vec<String>) {
    let values = |tokens: &[Token]| -> Vec<String> {
        tokens
            .iter()
            .filter_map(|t| match t {
                Token::Value { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    };
    (
        values(&p.header),
        p.rows
            .iter()
            .map(|row| row.iter().flat_map(|l| values(l)).collect())
            .collect(),
        values(&p.footer),
    )
}

/// A page's cells: its [`sections`] one under the other.
pub fn cells(p: &Page) -> Vec<Vec<String>> {
    let (header, labels, footer) = sections(p);
    let mut rows = Vec::new();
    if !header.is_empty() {
        rows.push(header);
    }
    rows.extend(labels);
    if !footer.is_empty() {
        rows.push(footer);
    }
    rows
}

/// The column titles of the label's values, once per adjacent label (RPT-038).
pub fn titles(scheme: &Scheme) -> Vec<String> {
    let one: Vec<String> = scheme
        .label
        .iter()
        .filter_map(|e| match e {
            Element::Property(p) => Some(p.heading()),
            Element::Calculation(c) => Some(c.title_or("calculation")),
            _ => None,
        })
        .collect();
    (0..scheme.adjacent.max(1))
        .flat_map(|_| one.clone())
        .collect()
}

/// The pages as XML (RPT-041): every value by its name.
pub fn to_xml(scheme: &Scheme, pages: &[Page]) -> String {
    let esc = |t: &str| {
        t.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let values = |tokens: &[Token], indent: &str| -> String {
        tokens
            .iter()
            .filter_map(|t| match t {
                Token::Value { name, text } => Some(format!(
                    "{indent}<value name=\"{}\">{}</value>\n",
                    esc(name),
                    esc(text)
                )),
                _ => None,
            })
            .collect()
    };
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<labeling report_type=\"{}\">\n",
        esc(&scheme.report_type)
    );
    for p in pages {
        out.push_str(&format!("  <page name=\"{}\">\n", esc(&p.name)));
        if !p.header.is_empty() {
            out.push_str("    <header>\n");
            out.push_str(&values(&p.header, "      "));
            out.push_str("    </header>\n");
        }
        for row in &p.rows {
            out.push_str("    <row>\n");
            for label in row {
                out.push_str("      <label>\n");
                out.push_str(&values(label, "        "));
                out.push_str("      </label>\n");
            }
            out.push_str("    </row>\n");
        }
        if !p.footer.is_empty() {
            out.push_str("    <footer>\n");
            out.push_str(&values(&p.footer, "      "));
            out.push_str("    </footer>\n");
        }
        out.push_str("  </page>\n");
    }
    out.push_str("</labeling>\n");
    out
}

/// `text` without non-ASCII letters (RPT-041: umlauts not allowed): ä → ae, ß → ss, other
/// letters to their base letter where known, else "?".
pub fn without_umlauts(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            'ä' => s.push_str("ae"),
            'ö' => s.push_str("oe"),
            'ü' => s.push_str("ue"),
            'Ä' => s.push_str("Ae"),
            'Ö' => s.push_str("Oe"),
            'Ü' => s.push_str("Ue"),
            'ß' => s.push_str("ss"),
            'é' | 'è' | 'ê' => s.push('e'),
            'á' | 'à' | 'â' => s.push('a'),
            c if c.is_ascii() || c == '\u{c}' => s.push(c),
            _ => s.push('?'),
        }
    }
    s
}

/// The shipped schemes (RPT-036), by name: device tag labels, terminal labels, wire labels
/// and a parts list.
pub fn shipped() -> Vec<(&'static str, Scheme)> {
    let prop = |element: &str, key: &str| Element::Property(Property::of(element, key));
    let dt = |element: &str| prop(element, crate::derived::DT_FULL_KEY);
    let mut devices = Scheme::new("device_tag_list", "One label per device: its full DT");
    devices.label = vec![dt("record")];
    let mut terminals = Scheme::new(
        "terminal_diagram",
        "One label per terminal: strip and terminal designation",
    );
    terminals.label = vec![
        dt("terminal_strip"),
        Element::Separator { text: ":".into() },
        prop("terminal", crate::terminal::DESIGNATION_KEY),
    ];
    terminals.footer = vec![Element::PageBreakAtDt];
    let mut wires = Scheme::new(
        "connection_list",
        "Wire labels: both ends of every connection",
    );
    wires.label = vec![
        dt("device_source"),
        Element::Separator { text: " / ".into() },
        dt("device_target"),
    ];
    wires.adjacent = 1;
    let mut parts = Scheme::new("parts_list", "Parts with their quantities");
    parts.file.file_type = FileType::Spreadsheet;
    parts.label = vec![
        dt("device"),
        prop("part_reference", crate::part_reference::NUMBER_KEY),
        prop("part_reference", crate::part_reference::COUNT_KEY),
    ];
    vec![
        ("Device tags", devices),
        ("Terminal labels", terminals),
        ("Wire labels", wires),
        ("Parts list", parts),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::identifier::Block;
    use crate::object::{Document, Object};
    use crate::props::PropertyRegistry;

    #[test]
    fn an_expression_nested_too_deep_is_refused() {
        let nested = |open: &str, close: &str, n: usize| {
            Expr::parse(&format!("{}1{}", open.repeat(n), close.repeat(n)))
        };
        assert!(nested("(", ")", 100).is_ok());
        assert!(nested("(", ")", 900).unwrap_err().contains("Nested"));
        assert!(nested("-", "", 1900).unwrap_err().contains("Nested"));
        assert!(nested("(", ")", 100_000).unwrap_err().contains("Longer"));
    }

    #[test]
    fn lengths_and_calculations_format_their_texts() {
        // RPT-039 acceptance: fixed 6, right-aligned, "ab" gives four leading blanks.
        assert_eq!(
            Length::Fixed {
                chars: 6,
                right: true
            }
            .apply("ab"),
            "    ab"
        );
        assert_eq!(
            Length::Fixed {
                chars: 3,
                right: false
            }
            .apply("abcd"),
            "abc"
        );
        assert_eq!(Length::Limited { chars: 2 }.apply("abcd"), "ab");
        // RPT-040: 4 digits with "0" give 0001; decimals rounded or padded.
        let mut c = Calculation {
            element: "record".into(),
            index: 1,
            expression: "1".into(),
            min_digits: 4,
            filler: '0',
            decimals: 0,
            variable: false,
            length: Length::Unlimited,
            title: String::new(),
        };
        assert_eq!(c.write(1.0), "0001");
        c.min_digits = 0;
        c.decimals = 2;
        assert_eq!(c.write(1.006), "1.01");
        c.filler = ' ';
        assert_eq!(c.write(1.5), "1.5 ");
        c.variable = true;
        assert_eq!(c.write(1.5), "1.5");
    }

    #[test]
    fn a_summarized_part_is_one_line_with_its_totals_at_their_unit() {
        // RPT-039: summation in one line gives the total over the part's records (3 m and
        // 5 m of NYM: 8); without it, the first record's. The value/unit level converts.
        let mut doc = Document::new();
        let mut objects = Vec::new();
        for (length, text) in [(3.0, "2500 mm"), (5.0, "500 mm"), (7.0, "0 mm")] {
            let mut o = Object::new(crate::function::CLASS);
            o.props
                .insert_raw(crate::cable::LENGTH_KEY, 0, Value::Dec(length));
            o.props
                .insert_raw("function_text", 0, Value::Text(text.into()));
            objects.push(o.id);
            doc.insert(o);
        }
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let ctx = Context::new(&doc, &settings, fmt);
        let records: Vec<Record<'_>> = objects
            .iter()
            .zip(["NYM", "NYM", "NYY"])
            .map(|(id, group)| {
                let mut r = Record::with("record", doc.get(*id).unwrap());
                r.group = group.into();
                r
            })
            .collect();
        let mut scheme = Scheme::new(crate::report::SUMMARIZED_PARTS_LIST, "Totals");
        let mut length = Property::of("record", crate::cable::LENGTH_KEY);
        length.sum_in_line = true;
        scheme.label = vec![Element::Property(length.clone())];
        let ctxs = [ctx];
        let pages = run(
            &ctxs,
            &scheme,
            &records,
            &RunOptions::default(),
            &mut |_, _| String::new(),
        );
        assert_eq!(to_text(&scheme, &pages), "8\n7\n");
        length.sum_in_line = false;
        scheme.label = vec![Element::Property(length)];
        let pages = run(
            &ctxs,
            &scheme,
            &records,
            &RunOptions::default(),
            &mut |_, _| String::new(),
        );
        assert_eq!(to_text(&scheme, &pages), "3\n7\n");
        // In metres with one decimal; a zero as blank.
        let mut text = Property::of("record", "function_text");
        text.unit = Some("m".into());
        text.decimals = 1;
        text.zero_blank = true;
        let r = &ctxs[0];
        assert!(
            text.text(r, &records[0]).starts_with("2.5"),
            "{}",
            text.text(r, &records[0])
        );
        assert_eq!(text.text(r, &records[2]), "");
    }

    #[test]
    fn a_scheme_writes_labels_side_by_side_with_page_breaks_and_repeats() {
        // RPT-038 acceptance: two adjacent labels with a comma; RPT-037: a page per DT;
        // RPT-044 acceptance: repetitions per label; RPT-040 acceptance: price 200 with
        // discount 10 gives 180.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = Object::new(crate::props::class::PROJECT);
        s.commit_system("root", vec![Change::Insert(root)]).unwrap();
        let def = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == crate::function_definitions::ReportRole::Device && !d.deprecated)
            .unwrap()
            .key
            .clone();
        for dt in ["K1", "K2", "K3"] {
            let mut o = Object::new(crate::function::CLASS);
            o.props
                .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(def.clone()));
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
            o.props
                .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(true));
            s.commit("f", vec![Change::Insert(o)]).unwrap();
        }
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let ctx = Context::new(&s.doc, &settings, fmt);
        let (_, mut scheme) = shipped().remove(0);
        assert!(scheme.check().is_empty());
        scheme.adjacent = 2;
        scheme.adjacent_separator = ",".into();
        let records = records(&ctx, &scheme, &Default::default(), &Default::default());
        assert_eq!(records.len(), 3);
        let ctxs = [ctx];
        let pages = run(
            &ctxs,
            &scheme,
            &records,
            &RunOptions::default(),
            &mut |_, _| String::new(),
        );
        assert_eq!(to_text(&scheme, &pages), "-K1,-K2\n-K3\n");
        // RPT-037: an action element's text is what the hook answers for the label's
        // values so far.
        scheme.adjacent = 1;
        let mut with_action = scheme.clone();
        with_action
            .label
            .push(Element::Separator { text: " ".into() });
        with_action.label.push(Element::Action {
            name: "Check".into(),
        });
        let pages = run(
            &ctxs,
            &with_action,
            &records[..1],
            &RunOptions::default(),
            &mut |name, values| format!("{name}({})", values[0].1),
        );
        assert_eq!(to_text(&with_action, &pages), "-K1 Check(-K1)\n");
        scheme.adjacent = 2;
        // Repeated labels.
        let o = RunOptions {
            label_repeats: 3,
            total_repeats: 1,
        };
        scheme.adjacent = 1;
        let pages = run(&ctxs, &scheme, &records[..1], &o, &mut |_, _| String::new());
        assert_eq!(to_text(&scheme, &pages), "-K1\n-K1\n-K1\n");
        // A page per device tag, a sheet each in a workbook.
        scheme.footer = vec![Element::PageBreakAtDt];
        let pages = run(
            &ctxs,
            &scheme,
            &records,
            &RunOptions::default(),
            &mut |_, _| String::new(),
        );
        assert_eq!(pages.len(), 3);
        assert_eq!(cells(&pages[1]), [vec!["-K2".to_string()]]);
        assert!(to_xml(&scheme, &pages).contains("<value name=\"dt_full\">-K3</value>"));
        // A calculation on the record: price 200 with a discount of 10 %.
        scheme.label = vec![Element::Calculation(Calculation {
            element: "record".into(),
            index: 1,
            expression: "200 * (100 - 10) / 100".into(),
            min_digits: 0,
            filler: '0',
            decimals: 0,
            variable: true,
            length: Length::Unlimited,
            title: "net".into(),
        })];
        scheme.footer.clear();
        let pages = run(
            &ctxs,
            &scheme,
            &records[..1],
            &RunOptions::default(),
            &mut |_, _| String::new(),
        );
        assert_eq!(to_text(&scheme, &pages), "180\n");
        // Schemes round-trip through their values; the shipped wire labels list connections.
        assert_eq!(Scheme::from_values(&scheme.to_values()).unwrap(), scheme);
        assert!(
            shipped()
                .iter()
                .any(|(_, s)| s.report_type == "connection_list")
        );
        assert_eq!(without_umlauts("Schütz"), "Schuetz");
        // Expressions: precedence, parentheses, signs and property operands.
        let e = Expr::parse("2 + 3 * (4 - -1) / price:2").unwrap();
        let v = e.eval(&|k, slot| (k == "price" && slot == 2).then_some(5.0));
        assert_eq!(v, Some(5.0));
        assert!(Expr::parse("(1 + 2").is_err());
        assert!(Expr::parse("1 +").is_err());
    }
}
