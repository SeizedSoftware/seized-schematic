//! Device tags (T3.4; spec DEV-032, DEV-042, DEV-059, DEV-068, PDAT-011; ADR-0018).
//!
//! A function stores its DT by structure block, the device identifier included. The full
//! DT shows every block (`=A1+O1-H1`); the displayed DT leaves out the blocks the function
//! shares with its page (`-H1`). The device identifier splits into prefix digits, letters,
//! counter, separator and subcounter (`3K12.1`).

use crate::identifier::{Block, DEVICE_BLOCKS, IdentifierError, Syntax};
use crate::object::Object;
use crate::settings::Settings;

/// The parts of a device identifier (DEV-032).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceIdentifier {
    /// Leading digits.
    pub prefix: String,
    /// The identifier letters (`K`, `M`).
    pub letters: String,
    /// The counter digits.
    pub counter: String,
    /// The character before the subcounter, if any.
    pub separator: String,
    pub subcounter: String,
}

impl DeviceIdentifier {
    /// Split `s`; joining the parts gives `s` back.
    pub fn parse(s: &str) -> DeviceIdentifier {
        let chars: Vec<char> = s.chars().collect();
        let mut i = 0;
        let take = |i: &mut usize, f: &dyn Fn(char) -> bool| {
            let start = *i;
            while *i < chars.len() && f(chars[*i]) {
                *i += 1;
            }
            chars[start..*i].iter().collect::<String>()
        };
        let prefix = take(&mut i, &|c| c.is_ascii_digit());
        let letters = take(&mut i, &|c| !c.is_ascii_digit());
        let counter = take(&mut i, &|c| c.is_ascii_digit());
        let separator = if i < chars.len() && !chars[i].is_alphanumeric() {
            i += 1;
            chars[i - 1].to_string()
        } else {
            String::new()
        };
        let subcounter = chars[i..].iter().collect();
        DeviceIdentifier {
            prefix,
            letters,
            counter,
            separator,
            subcounter,
        }
    }
}

impl std::fmt::Display for DeviceIdentifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}{}{}{}{}",
            self.prefix, self.letters, self.counter, self.separator, self.subcounter
        )
    }
}

/// The project's DT handling (DEV-059).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DtSettings {
    /// New identifiers are converted to upper case.
    pub uppercase: bool,
    /// Structuring brackets are left out where DTs are shown (not where they are edited).
    pub hide_brackets: bool,
    /// The displayed DT carries the device block's sign (`-M1`, else `M1`): resolved for an
    /// object's device group by [`DtSettings::for_object`].
    pub preceding_sign: bool,
    /// The device groups without a preceding sign (NUM-025).
    pub unsigned: Vec<&'static str>,
    /// FLU-017: fluid devices show their DT without the media code (ISO 1219-2 with the
    /// media code hidden in the graphic).
    pub hide_media_code: bool,
}

/// The preceding sign settings of the device groups, in [`crate::numbering::GROUPS`] order
/// (NUM-025).
pub const PRECEDING_SIGN_SETTINGS: [&str; 7] = [
    "project.devices.preceding_sign.general",
    "project.devices.preceding_sign.mechanical",
    "project.devices.preceding_sign.cables",
    "project.devices.preceding_sign.plc",
    "project.devices.preceding_sign.plugs",
    "project.devices.preceding_sign.device_boxes",
    "project.devices.preceding_sign.terminal_strips",
];

impl DtSettings {
    pub fn from_settings(s: &Settings) -> DtSettings {
        DtSettings {
            uppercase: s.bool("project.devices.uppercase"),
            hide_brackets: s.bool("project.devices.hide_brackets"),
            hide_media_code: s.bool(crate::fluid_tag::MEDIA_CODE_SETTING)
                && !s.bool(crate::fluid_tag::SHOW_MEDIA_CODE_SETTING),
            preceding_sign: true,
            // ADR-0024: extended reference identification always writes the sign.
            unsigned: if s.bool(crate::boxes::EXTENDED_REFERENCE) {
                Vec::new()
            } else {
                PRECEDING_SIGN_SETTINGS
                    .iter()
                    .zip(crate::numbering::GROUPS)
                    .filter(|(path, _)| !s.bool(path))
                    .map(|(_, (group, _))| group)
                    .collect()
            },
        }
    }

    /// These settings for object `o`: the preceding sign of its device group (NUM-025).
    pub fn for_object(&self, o: &Object) -> DtSettings {
        let group =
            crate::numbering::group_of(crate::device_structure::DeviceCategory::of_function(o));
        DtSettings {
            preceding_sign: !self.unsigned.contains(&group),
            ..self.clone()
        }
    }
}

impl Default for DtSettings {
    fn default() -> Self {
        DtSettings {
            uppercase: false,
            hide_brackets: false,
            preceding_sign: true,
            unsigned: Vec::new(),
            hide_media_code: false,
        }
    }
}

/// The DT blocks stored on `o` (a function, or a page for its structure).
pub fn blocks_of(o: &Object) -> Vec<(Block, String)> {
    DEVICE_BLOCKS
        .iter()
        .map(|b| (*b, o.text(b.key()).to_string()))
        .collect()
}

/// The full DT of `blocks`.
pub fn full(blocks: &[(Block, String)], syntax: &Syntax) -> String {
    syntax.format_blocks(blocks.iter().map(|(b, v)| (*b, v.as_str())))
}

/// Everything that completes displayed DTs to full DTs in a project (ADR-0021): the
/// identifier syntax, the DT settings, what boxes pass on and which blocks each device
/// category uses (ADR-0023).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Completion {
    pub syntax: Syntax,
    pub dt: DtSettings,
    pub inheritance: crate::boxes::Inheritance,
    pub structures: crate::device_structure::DeviceStructures,
    /// How new devices are numbered (ADR-0038).
    pub online: crate::numbering::Online,
}

impl Completion {
    pub fn new(syntax: Syntax, settings: &crate::settings::Settings) -> Completion {
        Completion {
            syntax,
            dt: DtSettings::from_settings(settings),
            inheritance: crate::boxes::Inheritance::from_settings(settings),
            structures: crate::device_structure::DeviceStructures::from_settings(settings),
            online: crate::numbering::Online::from_settings(settings),
        }
    }
}

/// What completes a component's displayed DT to its full DT (ADR-0021): the structure
/// identifiers around it and the device prefix of the device boxes around it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Context {
    /// The structure blocks around it; a block not named is empty.
    pub blocks: Vec<(Block, String)>,
    /// The device identifiers of the device boxes around it, outermost first, joined by the
    /// device sign's separator (`A1`, `A1-U2`); empty outside boxes.
    pub prefix: String,
    /// The structure blocks its device structure does not use (ADR-0023): never completed,
    /// and left out when typed.
    pub unused: Vec<Block>,
    /// The structure blocks whose typed values are appended to the context's (ADR-0025:
    /// page nesting, always nesting at components).
    pub nests: Vec<Block>,
    /// The deprecated "superior" option (PRJ-026): a DT typed without the device sign has
    /// no structure (`X3` stays `X3`, `-X3` is `=Z1+A1-X3`).
    pub superior: bool,
    /// The `>` marker counts per block (PRJ-032, extended reference identification): a
    /// value marked `=>DD` is complete in its block, and the others still nest.
    pub per_block: bool,
}

impl Context {
    /// The context of page `page` alone (no boxes); none: empty.
    pub fn of_page(page: Option<&Object>) -> Context {
        Context {
            blocks: page.map_or_else(Vec::new, |p| {
                DEVICE_BLOCKS
                    .iter()
                    .filter(|b| **b != Block::Device)
                    .map(|b| (*b, p.text(b.key()).to_string()))
                    .collect()
            }),
            prefix: String::new(),
            unused: Vec::new(),
            nests: Vec::new(),
            superior: false,
            per_block: false,
        }
    }

    /// Its value of structure block `b`.
    pub fn block(&self, b: Block) -> &str {
        self.blocks
            .iter()
            .find(|(k, _)| *k == b)
            .map_or("", |(_, v)| v.as_str())
    }
}

/// The marker before a complete DT (ADR-0025): nothing nests into it or completes it.
pub const COMPLETE: &str = ">";

/// The displayed DT: the blocks that differ from the context's, and always the device
/// identifier (DEV-032: `=AP+ST1-M1` on a page of `=AP+ST1` shows `-M1`); nested values as
/// their part after the context's. When no such form reads back as `blocks`, the complete
/// DT marked `>` (ADR-0025).
pub fn displayed(
    blocks: &[(Block, String)],
    ctx: &Context,
    syntax: &Syntax,
    s: &DtSettings,
) -> String {
    // PRJ-026: a superior device shows without the device sign.
    let structure_empty = blocks
        .iter()
        .all(|(b, v)| *b == Block::Device || v.is_empty());
    let device = blocks
        .iter()
        .find(|(b, _)| *b == Block::Device)
        .map_or("", |(_, v)| v.as_str());
    if ctx.superior
        && structure_empty
        && !device.is_empty()
        && ctx.blocks.iter().any(|(_, v)| !v.is_empty())
    {
        return device.to_string();
    }
    // ADR-0021: the device boxes' part of a nested device identifier is the context's.
    let nested = format!("{}{}", ctx.prefix, syntax.sign(Block::Device));
    let mut complete = false;
    let marked_value = |v: &str| format!("{COMPLETE}{v}");
    let shown: Vec<(Block, std::borrow::Cow<'_, str>)> = blocks
        .iter()
        .filter(|(b, v)| *b == Block::Device || ctx.block(*b) != v)
        .map(|(b, v)| {
            let cv = ctx.block(*b);
            let v = match *b {
                Block::Device if !ctx.prefix.is_empty() && !v.is_empty() => {
                    v.strip_prefix(&nested).unwrap_or_else(|| {
                        complete = true;
                        v
                    })
                }
                Block::Device => v.as_str(),
                // A value the context would fill in.
                _ if v.is_empty() => {
                    complete = true;
                    v
                }
                _ if ctx.nests.contains(b) && !cv.is_empty() => {
                    match v
                        .strip_prefix(cv)
                        .and_then(|rest| rest.strip_prefix(syntax.separator(*b)))
                    {
                        Some(rest) => rest,
                        // PRJ-032: marked in its block alone.
                        None if ctx.per_block => {
                            return (*b, std::borrow::Cow::Owned(marked_value(v)));
                        }
                        None => {
                            complete = true;
                            v
                        }
                    }
                }
                _ => v.as_str(),
            };
            (*b, std::borrow::Cow::Borrowed(v))
        })
        .collect();
    if complete {
        return format!(
            "{COMPLETE}{}",
            syntax.format_blocks(blocks.iter().map(|(b, v)| (*b, v.as_str())))
        );
    }
    let mut text = syntax.format_blocks(shown.iter().map(|(b, v)| (*b, v.as_ref())));
    let sign = syntax.sign(Block::Device);
    if !s.preceding_sign && shown.iter().all(|(b, _)| *b == Block::Device) {
        text = text.strip_prefix(sign).unwrap_or(&text).to_string();
    }
    text
}

/// The DT stored object `o` shows on its page: [`displayed`] in its surroundings, the
/// structuring brackets hidden when the project hides them (DEV-059).
pub fn shown(doc: &crate::object::Document, o: &crate::object::Object, c: &Completion) -> String {
    let mut blocks = blocks_of(o);
    // FLU-017: a fluid device's media code hidden in the graphic.
    if crate::fluid_tag::hides_media_code(o, &c.dt) {
        for (b, v) in &mut blocks {
            if *b == Block::Device {
                *v = crate::fluid_tag::without_media_code(v);
            }
        }
    }
    let dt = displayed(
        &blocks,
        &crate::boxes::context(doc, o, c),
        &c.syntax,
        &c.dt.for_object(o),
    );
    if c.dt.hide_brackets {
        without_brackets(&dt)
    } else {
        dt
    }
}

/// `text` as it is shown with structuring brackets hidden (DEV-059): the outermost pairs
/// go, `W(X1/X2)` shows `WX1/X2` and `W((X1)/(X2))` shows `W(X1)/(X2)`.
pub fn without_brackets(text: &str) -> String {
    let mut depth = 0usize;
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '(' => {
                depth += 1;
                if depth > 1 {
                    out.push(c);
                }
            }
            ')' if depth > 0 => {
                depth -= 1;
                if depth > 0 {
                    out.push(c);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// The blocks a typed displayed DT stands for (DEV-042): the blocks it names, the
/// context's for the others; a value typed in a nesting block appended to the context's
/// (ADR-0025). Marked `>` it is complete: just the blocks it names. Without any sign it is
/// the device identifier. Upper case when the project converts.
pub fn from_displayed(
    text: &str,
    ctx: &Context,
    syntax: &Syntax,
    s: &DtSettings,
) -> Result<Vec<(Block, String)>, IdentifierError> {
    let text = text.trim();
    let (complete, text) = match text.strip_prefix(COMPLETE) {
        Some(rest) => (true, rest.trim_start()),
        None => (false, text),
    };
    let starts_with_sign = DEVICE_BLOCKS
        .iter()
        .any(|b| text.starts_with(syntax.sign(*b)));
    // PRJ-026: typed without any sign, a superior device: no structure, no nesting.
    if ctx.superior && !complete && !starts_with_sign && !text.is_empty() {
        let name = syntax.parse_tag(
            &format!("{}{text}", syntax.sign(Block::Device)),
            &DEVICE_BLOCKS,
        )?;
        let device = name
            .blocks
            .into_iter()
            .find(|(b, _)| *b == Block::Device)
            .map_or_else(String::new, |(_, v)| v);
        let device = if s.uppercase {
            device.to_uppercase()
        } else {
            device
        };
        return Ok(DEVICE_BLOCKS
            .iter()
            .map(|b| {
                (
                    *b,
                    if *b == Block::Device {
                        device.clone()
                    } else {
                        String::new()
                    },
                )
            })
            .collect());
    }
    let typed = if starts_with_sign || text.is_empty() {
        text.to_string()
    } else {
        format!("{}{text}", syntax.sign(Block::Device))
    };
    let mut named = syntax.parse_tag(&typed, &DEVICE_BLOCKS)?.blocks;
    // PRJ-032: per block, a marked value is complete in its block alone; a leading marker
    // marks the first block named.
    let mut marked: Vec<Block> = Vec::new();
    if ctx.per_block {
        for (b, v) in named.iter_mut() {
            if let Some(rest) = v.strip_prefix(COMPLETE) {
                *v = rest.to_string();
                marked.push(*b);
            }
        }
        if complete && let Some((b, _)) = named.iter().find(|(_, v)| !v.is_empty()) {
            marked.push(*b);
        }
    }
    let complete = complete && !ctx.per_block;
    Ok(DEVICE_BLOCKS
        .iter()
        .map(|b| {
            let cv = ctx.block(*b);
            let v = match named.iter().find(|(k, _)| k == b) {
                // ADR-0023: a block the device structure does not use is no part of the DT.
                _ if ctx.unused.contains(b) => String::new(),
                Some((_, v)) if complete || marked.contains(b) => v.clone(),
                // ADR-0021: an entered device identifier nests under the device boxes'.
                Some((_, v)) if *b == Block::Device && !ctx.prefix.is_empty() && !v.is_empty() => {
                    format!("{}{}{v}", ctx.prefix, syntax.sign(Block::Device))
                }
                // ADR-0025: nested under the context's value.
                Some((_, v)) if ctx.nests.contains(b) && !cv.is_empty() && *b != Block::Device => {
                    let sep = syntax.separator(*b);
                    let rest = v.trim_start_matches(sep);
                    if rest.is_empty() {
                        cv.to_string()
                    } else {
                        format!("{cv}{sep}{rest}")
                    }
                }
                Some((_, v)) => v.clone(),
                None if complete || *b == Block::Device => String::new(),
                None => cv.to_string(),
            };
            let v = if s.uppercase { v.to_uppercase() } else { v };
            (*b, v)
        })
        .collect())
}

/// Which characters an identifier may hold (DEV-068).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Charset {
    Digits,
    UpperAndDigits,
    LettersAndDigits,
}

impl Charset {
    pub const KEYS: &'static [&'static str] = &["digits", "upper", "upper_lower"];

    fn of(key: &str) -> Charset {
        match key {
            "digits" => Charset::Digits,
            "upper_lower" => Charset::LettersAndDigits,
            _ => Charset::UpperAndDigits,
        }
    }

    fn allows(self, c: char) -> bool {
        match self {
            Charset::Digits => c.is_ascii_digit(),
            Charset::UpperAndDigits => c.is_ascii_digit() || c.is_ascii_uppercase(),
            Charset::LettersAndDigits => c.is_ascii_alphanumeric(),
        }
    }
}

/// The character rules of one kind of identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    pub charset: Charset,
    /// Special characters allowed besides the set.
    pub special: String,
}

impl Rules {
    /// The character set and special characters under setting path `base`.
    fn read(s: &Settings, base: &str) -> Rules {
        Rules {
            charset: Charset::of(&s.text(&format!("{base}.charset"))),
            special: s.text(&format!("{base}.special")) + &s.text(&format!("{base}.text_chars")),
        }
    }

    /// Positions (in characters) of the characters these rules do not allow; `extra` holds
    /// characters allowed in this place (sub-identifier separators).
    fn invalid(&self, s: &str, extra: &str) -> Vec<usize> {
        s.chars()
            .enumerate()
            .filter(|(_, c)| {
                !self.charset.allows(*c) && !self.special.contains(*c) && !extra.contains(*c)
            })
            .map(|(i, _)| i)
            .collect()
    }
}

/// Prefix digits in device identifiers (DEV-068).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefixRule {
    Permitted,
    Forbidden,
    Compulsory,
}

impl PrefixRule {
    pub const KEYS: &'static [&'static str] = &["permitted", "forbidden", "compulsory"];
}

/// One violation: the identifier, the positions of its invalid characters (empty when the
/// identifier as a whole is wrong) and what is wrong (DEV-069).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub block: Block,
    pub identifier: String,
    pub positions: Vec<usize>,
    /// What is wrong, one sentence each.
    pub messages: Vec<&'static str>,
}

/// The project's DT syntax check (DEV-068, PDAT-011).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxCheck {
    /// Checks identifier blocks of pages and DTs.
    pub identifiers_on: bool,
    pub identifiers: Rules,
    /// Functional assignment numbers hold digits only.
    pub numbers_only_assignment: bool,
    /// How device identifiers of electrical devices are checked (and the whole full DT).
    pub electrical: DeviceRules,
    /// The same for fluid devices, independent of the electrical ones (FLU-018).
    pub fluid: DeviceRules,
}

/// How the device identifiers of one engineering discipline are checked (DEV-068, FLU-018).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceRules {
    pub on: bool,
    pub device: Rules,
    pub prefix: PrefixRule,
    pub counter: Rules,
    /// Tagged after ISO 1219-2, which prohibits a prefix before the media code.
    pub iso_1219: bool,
}

impl DeviceRules {
    /// The rules under setting paths `device` and `counter`.
    fn read(s: &Settings, device: &str, counter: &str) -> DeviceRules {
        DeviceRules {
            on: s.bool(&format!("{device}.enabled")),
            device: Rules::read(s, device),
            prefix: match s.text(&format!("{device}.prefix")).as_str() {
                "forbidden" => PrefixRule::Forbidden,
                "compulsory" => PrefixRule::Compulsory,
                _ => PrefixRule::Permitted,
            },
            counter: Rules {
                charset: Charset::of(&s.text(&format!("{counter}.charset"))),
                special: s.text(&format!("{counter}.special")),
            },
            iso_1219: false,
        }
    }
}

impl SyntaxCheck {
    pub fn from_settings(s: &Settings) -> SyntaxCheck {
        let mut fluid = DeviceRules::read(
            s,
            "project.dt_check.fluid",
            "project.dt_check.fluid.counter",
        );
        // FLU-018: the media code mode fixes the prefix rule and is always checked.
        if s.bool(crate::fluid_tag::MEDIA_CODE_SETTING) {
            fluid.on = true;
            fluid.prefix = PrefixRule::Forbidden;
            fluid.iso_1219 = true;
        }
        SyntaxCheck {
            identifiers_on: s.bool("project.dt_check.identifiers.enabled"),
            identifiers: Rules::read(s, "project.dt_check.identifiers"),
            numbers_only_assignment: s.bool("project.dt_check.identifiers.numbers_only_assignment"),
            electrical: DeviceRules::read(
                s,
                "project.dt_check.devices",
                "project.dt_check.counter",
            ),
            fluid,
        }
    }

    /// Violations in the structure identifiers of a page.
    pub fn check_identifiers(&self, blocks: &[(Block, String)], syntax: &Syntax) -> Vec<Violation> {
        if !self.identifiers_on {
            return Vec::new();
        }
        self.structure(blocks, syntax)
    }

    fn structure(&self, blocks: &[(Block, String)], syntax: &Syntax) -> Vec<Violation> {
        let mut out = Vec::new();
        for (b, v) in blocks
            .iter()
            .filter(|(b, v)| *b != Block::Device && !v.is_empty())
        {
            let rules = if *b == Block::FunctionalAssignment && self.numbers_only_assignment {
                Rules {
                    charset: Charset::Digits,
                    special: String::new(),
                }
            } else {
                self.identifiers.clone()
            };
            let positions = rules.invalid(v, syntax.separator(*b));
            if !positions.is_empty() {
                out.push(Violation {
                    block: *b,
                    identifier: v.clone(),
                    positions,
                    messages: vec!["The identifier holds characters that are not permitted"],
                });
            }
        }
        out
    }

    /// Violations in the full DT of `o`: its identifier blocks by the identifier rules and its
    /// device identifier by the rules of its discipline, when they are on (DEV-068, FLU-018).
    pub fn check_dt(
        &self,
        o: Option<&Object>,
        blocks: &[(Block, String)],
        syntax: &Syntax,
    ) -> Vec<Violation> {
        let rules = if o.is_some_and(crate::fluid_tag::is_fluid) {
            &self.fluid
        } else {
            &self.electrical
        };
        if !rules.on {
            return self.check_identifiers(blocks, syntax);
        }
        let mut out = self.structure(blocks, syntax);
        let Some((_, id)) = blocks.iter().find(|(b, _)| *b == Block::Device) else {
            return out;
        };
        let d = DeviceIdentifier::parse(id);
        let mut positions = Vec::new();
        let mut message = Vec::new();
        let prefix_len = d.prefix.chars().count();
        match rules.prefix {
            PrefixRule::Forbidden if prefix_len > 0 => {
                positions.extend(0..prefix_len);
                message.push(if rules.iso_1219 {
                    "Wrong structure: no prefix may stand before the media code (ISO 1219-2)"
                } else {
                    "Prefix digits are not permitted"
                });
            }
            PrefixRule::Compulsory if prefix_len == 0 => {
                message.push("Prefix digits are compulsory");
            }
            _ => {}
        }
        let letters_at = prefix_len;
        let bad_letters = rules.device.invalid(&d.letters, "");
        if !bad_letters.is_empty() {
            message.push("The identifier holds characters that are not permitted");
        }
        positions.extend(bad_letters.iter().map(|i| letters_at + i));
        let counter_at = letters_at + d.letters.chars().count();
        let rest = format!("{}{}{}", d.counter, d.separator, d.subcounter);
        let bad_counter = rules.counter.invalid(&rest, &d.separator);
        if !bad_counter.is_empty() {
            message.push("The counter holds characters that are not permitted");
        }
        positions.extend(bad_counter.iter().map(|i| counter_at + i));
        if !message.is_empty() {
            out.push(Violation {
                block: Block::Device,
                identifier: id.clone(),
                positions,
                messages: message,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::Document;
    use crate::value::Value;

    fn page(blocks: &[(Block, &str)]) -> Object {
        let mut p = Object::new(crate::props::class::PAGE);
        for (b, v) in blocks {
            p.props.insert_raw(b.key(), 0, Value::Text((*v).into()));
        }
        p
    }

    fn tag(blocks: &[(Block, &str)]) -> Vec<(Block, String)> {
        DEVICE_BLOCKS
            .iter()
            .map(|b| {
                let v = blocks.iter().find(|(k, _)| k == b).map_or("", |(_, v)| *v);
                (*b, v.to_string())
            })
            .collect()
    }

    #[test]
    fn device_identifiers_split_into_their_parts() {
        let d = DeviceIdentifier::parse("3K12.1");
        assert_eq!(
            (d.prefix.as_str(), d.letters.as_str(), d.counter.as_str()),
            ("3", "K", "12")
        );
        assert_eq!((d.separator.as_str(), d.subcounter.as_str()), (".", "1"));
        for s in ["M1", "3K12.1", "W(X1/X2)", "", "K", "12"] {
            assert_eq!(DeviceIdentifier::parse(s).to_string(), s);
        }
    }

    #[test]
    fn the_displayed_dt_leaves_out_the_pages_structure() {
        // DEV-032 acceptance.
        let s = Syntax::default();
        let p = page(&[
            (Block::FunctionDesignation, "AP"),
            (Block::LocationDesignation, "ST1"),
        ]);
        let t = tag(&[
            (Block::FunctionDesignation, "AP"),
            (Block::LocationDesignation, "ST1"),
            (Block::Device, "M1"),
        ]);
        assert_eq!(full(&t, &s), "=AP+ST1-M1");
        let st = DtSettings::default();
        assert_eq!(displayed(&t, &Context::of_page(Some(&p)), &s, &st), "-M1");
        let no_sign = DtSettings {
            preceding_sign: false,
            ..st.clone()
        };
        assert_eq!(
            displayed(&t, &Context::of_page(Some(&p)), &s, &no_sign),
            "M1"
        );
        let elsewhere = tag(&[
            (Block::FunctionDesignation, "AP"),
            (Block::LocationDesignation, "PT1"),
            (Block::Device, "M1"),
        ]);
        assert_eq!(
            displayed(&elsewhere, &Context::of_page(Some(&p)), &s, &no_sign),
            "+PT1-M1"
        );
    }

    #[test]
    fn a_typed_displayed_dt_takes_the_rest_from_the_page() {
        // DEV-042 acceptance: lamp H1 under A1, location O1; typing +PT1-H1 moves it.
        let s = Syntax::default();
        let st = DtSettings::default();
        let p = page(&[
            (Block::FunctionDesignation, "A1"),
            (Block::LocationDesignation, "O1"),
        ]);
        let t = from_displayed("-H1", &Context::of_page(Some(&p)), &s, &st).unwrap();
        assert_eq!(full(&t, &s), "=A1+O1-H1");
        assert_eq!(displayed(&t, &Context::of_page(Some(&p)), &s, &st), "-H1");
        let moved = from_displayed("+PT1-H1", &Context::of_page(Some(&p)), &s, &st).unwrap();
        assert_eq!(full(&moved, &s), "=A1+PT1-H1");
        assert_eq!(
            full(
                &from_displayed("H2", &Context::of_page(Some(&p)), &s, &st).unwrap(),
                &s
            ),
            "=A1+O1-H2"
        );
        // DEV-059 acceptance: with upper-case conversion "k1" is stored as "K1".
        let upper = DtSettings {
            uppercase: true,
            ..st
        };
        let k = from_displayed("k1", &Context::of_page(Some(&p)), &s, &upper).unwrap();
        assert_eq!(k.last().unwrap().1, "K1");
    }

    #[test]
    fn brackets_hide_by_their_outermost_pairs() {
        assert_eq!(without_brackets("W(X1/X2)"), "WX1/X2");
        assert_eq!(without_brackets("W((X1)/(X2))"), "W(X1)/(X2)");
        assert_eq!(without_brackets("-K1"), "-K1");
    }

    #[test]
    fn find_new_dt_counts_up_within_the_structure() {
        let mut doc = Document::new();
        let s = Syntax::default();
        let mut add = |blocks: &[(Block, &str)]| {
            let mut f = Object::new(crate::function::CLASS);
            for (b, v) in tag(blocks) {
                f.props.insert_raw(b.key(), 0, Value::Text(v));
            }
            doc.insert(f);
        };
        add(&[(Block::LocationDesignation, "S1"), (Block::Device, "K1")]);
        add(&[(Block::LocationDesignation, "S1"), (Block::Device, "K4")]);
        add(&[(Block::LocationDesignation, "S2"), (Block::Device, "K9")]);
        add(&[(Block::LocationDesignation, "S1"), (Block::Device, "M2")]);
        let here = tag(&[(Block::LocationDesignation, "S1")]);
        // ADR-0038: the online numbering engine; NUM-022: the "?" flag and empty fields.
        use crate::numbering::{NewMode, Online, Placement, device_identifier};
        let place = Placement {
            blocks: &here,
            page: None,
            at: None,
        };
        let next =
            |id: &str, online: &Online| device_identifier(&doc, &place, "", id, online, false);
        let mut online = Online::default();
        assert_eq!(next("K", &online).as_deref(), Some("K5"));
        assert_eq!(next("Q", &online).as_deref(), Some("Q1"));
        online.new_mode = NewMode::Flag;
        assert_eq!(next("K", &online).as_deref(), Some("?K5"));
        online.new_mode = NewMode::Empty;
        assert_eq!(next("K", &online), None);
        assert_eq!(
            device_identifier(&doc, &place, "", "K", &online, true).as_deref(),
            Some("K5"),
            "an explicit request numbers anyway"
        );
        let _ = s;
    }

    fn check() -> SyntaxCheck {
        let rules = |charset| Rules {
            charset,
            special: String::new(),
        };
        let device = DeviceRules {
            on: true,
            device: rules(Charset::UpperAndDigits),
            prefix: PrefixRule::Forbidden,
            counter: rules(Charset::Digits),
            iso_1219: false,
        };
        SyntaxCheck {
            identifiers_on: false,
            identifiers: rules(Charset::UpperAndDigits),
            numbers_only_assignment: false,
            electrical: device.clone(),
            fluid: device,
        }
    }

    #[test]
    fn the_syntax_check_finds_invalid_characters() {
        // DEV-068 acceptance: upper case only, prefix forbidden: "3k1" is an error.
        let s = Syntax::default();
        let c = check();
        let v = c.check_dt(None, &tag(&[(Block::Device, "3k1")]), &s);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].positions, vec![0, 1]);
        assert_eq!(
            v[0].messages,
            [
                "Prefix digits are not permitted",
                "The identifier holds characters that are not permitted"
            ]
        );
        assert!(
            c.check_dt(None, &tag(&[(Block::Device, "K1.2")]), &s)
                .is_empty()
        );
        // With the device check on, the identifier blocks are checked too, by their rules.
        let v = c.check_dt(
            None,
            &tag(&[(Block::LocationDesignation, "s1"), (Block::Device, "K1")]),
            &s,
        );
        assert_eq!(
            (v[0].block, v[0].positions.clone()),
            (Block::LocationDesignation, vec![0])
        );
        // Sub-identifier separators are allowed.
        assert!(
            c.check_identifiers(&tag(&[(Block::LocationDesignation, "S1.A")]), &s)
                .is_empty()
        );
        let mut on = c.clone();
        on.identifiers_on = true;
        on.electrical.on = false;
        assert!(
            on.check_identifiers(&tag(&[(Block::LocationDesignation, "S1.A")]), &s)
                .is_empty()
        );
        assert_eq!(
            on.check_identifiers(&tag(&[(Block::LocationDesignation, "Ä1")]), &s)[0].positions,
            vec![0]
        );
        on.identifiers.special = "Ä".into();
        assert!(
            on.check_identifiers(&tag(&[(Block::LocationDesignation, "Ä1")]), &s)
                .is_empty()
        );
    }

    #[test]
    fn a_device_box_nests_the_dts_entered_inside_it() {
        // EDT-020 / EDT-022: -X1 entered inside box -A1 is -A1-X1, shown as -X1 there and
        // as -A1-X1 outside; a nested DT typed in full parses.
        let s = Syntax::default();
        let st = DtSettings::default();
        let inside = Context {
            blocks: Vec::new(),
            prefix: "A1".into(),
            unused: Vec::new(),
            nests: Vec::new(),
            superior: false,
            per_block: false,
        };
        let t = from_displayed("-X1", &inside, &s, &st).unwrap();
        assert_eq!(full(&t, &s), "-A1-X1");
        assert_eq!(displayed(&t, &inside, &s, &st), "-X1");
        assert_eq!(displayed(&t, &Context::default(), &s, &st), "-A1-X1");
        let typed = from_displayed("-U1-H2", &Context::default(), &s, &st).unwrap();
        assert_eq!(full(&typed, &s), "-U1-H2");
        // Moved into -U1 it nests once more (EDT-022 example).
        let shown = displayed(&typed, &Context::default(), &s, &st);
        let u1 = Context {
            blocks: Vec::new(),
            prefix: "U1".into(),
            unused: Vec::new(),
            nests: Vec::new(),
            superior: false,
            per_block: false,
        };
        assert_eq!(
            full(&from_displayed(&shown, &u1, &s, &st).unwrap(), &s),
            "-U1-U1-H2"
        );
    }

    #[test]
    fn the_marker_counts_per_block_with_extended_reference_identification() {
        // PRJ-032: =DD nests under =AB; =>DD is complete in its block while +EE still
        // nests; written back, only the block that cannot nest is marked.
        let s = Syntax::default();
        let st = DtSettings::default();
        let mut ctx = Context {
            blocks: vec![
                (Block::FunctionDesignation, "AB".into()),
                (Block::LocationDesignation, "OC".into()),
            ],
            nests: vec![Block::FunctionDesignation, Block::LocationDesignation],
            per_block: true,
            ..Context::default()
        };
        let nested = from_displayed("=DD+EE-M1", &ctx, &s, &st).unwrap();
        assert_eq!(full(&nested, &s), "=AB.DD+OC.EE-M1");
        let marked = from_displayed("=>DD+EE-M1", &ctx, &s, &st).unwrap();
        assert_eq!(full(&marked, &s), "=DD+OC.EE-M1");
        assert_eq!(displayed(&marked, &ctx, &s, &st), "=>DD+EE-M1");
        assert_eq!(from_displayed("=>DD+EE-M1", &ctx, &s, &st).unwrap(), marked);
        // A leading marker marks the first block named.
        assert_eq!(
            full(&from_displayed(">=DD+EE-M1", &ctx, &s, &st).unwrap(), &s),
            "=DD+OC.EE-M1"
        );
        // Without extended reference identification the marker is the whole tag's.
        ctx.per_block = false;
        assert_eq!(
            full(&from_displayed(">=DD+EE-M1", &ctx, &s, &st).unwrap(), &s),
            "=DD+EE-M1"
        );
        assert_eq!(displayed(&marked, &ctx, &s, &st), ">=DD+OC.EE-M1");
    }

    #[test]
    fn the_preceding_sign_is_set_per_device_group() {
        // NUM-025 acceptance: without the sign for plugs a pin shows X1, a coil still -K1.
        let lib = crate::symbol_starter::library();
        let function = |number: u32, dt: &str| {
            let mut o = Object::new(crate::function::CLASS);
            let key = lib.symbols[&number].function.clone().unwrap();
            o.props
                .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(key));
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
            o
        };
        let (pin, coil) = (function(25, "X1"), function(1, "K1"));
        let mut settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        settings
            .set(PRECEDING_SIGN_SETTINGS[4], Value::Bool(false))
            .unwrap();
        let dt = DtSettings::from_settings(&settings);
        let s = Syntax::default();
        let show =
            |o: &Object| displayed(&blocks_of(o), &Context::default(), &s, &dt.for_object(o));
        assert_eq!(show(&pin), "X1");
        assert_eq!(show(&coil), "-K1");
    }
}
