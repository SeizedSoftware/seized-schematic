//! Structure identifiers (T1.11; spec PRJ-028, PDAT-001).
//!
//! Full page names and device tags are built from identifier blocks, each written with a
//! preceding sign: `=AP+ST1/6` is the page `6` under function designation `AP` and location
//! designation `ST1`; `=AP+ST1-F6` is device `F6` there. A block's value splits at the
//! sub-identifier separator into a main identifier and up to a block-specific number of
//! sub-identifier levels (`=A.B.C`: main `A`, level 1 `B`, level 2 `C`). Leading and middle
//! levels may be empty (`==.S1`, `==M..S2`); a trailing level may not.
//!
//! The higher-level function number block (fluid power, user-defined sign) comes with fluid
//! power in Phase 7.

use std::fmt;

/// An identifier block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Block {
    FunctionalAssignment,
    FunctionDesignation,
    InstallationSite,
    LocationDesignation,
    DocumentType,
    UserDefined,
    Device,
    /// The object a page documents (PRJ-029, ADR-0026): another block's identifier with
    /// its sign, or free text; it has no sign of its own.
    ObjectIdentifier,
}

/// Blocks of a full page name, in their default order.
pub const PAGE_BLOCKS: [Block; 7] = [
    Block::ObjectIdentifier,
    Block::FunctionalAssignment,
    Block::FunctionDesignation,
    Block::InstallationSite,
    Block::LocationDesignation,
    Block::DocumentType,
    Block::UserDefined,
];

/// Blocks of a device tag, in their default order (document type is for pages only).
pub const DEVICE_BLOCKS: [Block; 6] = [
    Block::FunctionalAssignment,
    Block::FunctionDesignation,
    Block::InstallationSite,
    Block::LocationDesignation,
    Block::UserDefined,
    Block::Device,
];

impl Block {
    pub const ALL: [Block; 8] = [
        Block::FunctionalAssignment,
        Block::FunctionDesignation,
        Block::InstallationSite,
        Block::LocationDesignation,
        Block::DocumentType,
        Block::UserDefined,
        Block::Device,
        Block::ObjectIdentifier,
    ];

    /// Key of the property that holds the block's value.
    pub const fn key(self) -> &'static str {
        match self {
            Block::FunctionalAssignment => "functional_assignment",
            Block::FunctionDesignation => "function_designation",
            Block::InstallationSite => "installation_site",
            Block::LocationDesignation => "location_designation",
            Block::DocumentType => "document_type",
            Block::UserDefined => "user_defined_structure",
            Block::Device => "device_identifier",
            // The catalog's `object_identifier` is the page's internal id.
            Block::ObjectIdentifier => "page_object_identifier",
        }
    }

    pub fn from_key(key: &str) -> Option<Block> {
        Self::ALL.into_iter().find(|b| b.key() == key)
    }

    /// English name for people (translated by the caller).
    pub fn label(self) -> &'static str {
        match self {
            Block::FunctionalAssignment => "Functional assignment",
            Block::FunctionDesignation => "Function designation",
            Block::InstallationSite => "Installation site",
            Block::LocationDesignation => "Location designation",
            Block::DocumentType => "Document type",
            Block::UserDefined => "User-defined structure",
            Block::Device => "Device",
            Block::ObjectIdentifier => "Object identifier",
        }
    }

    /// The preceding signs a project may choose for the block, the default first. The
    /// user-defined block's sign is free; this is its default.
    pub fn sign_choices(self) -> &'static [&'static str] {
        match self {
            Block::FunctionalAssignment => &["==", "#", "≠"],
            Block::FunctionDesignation => &["="],
            Block::InstallationSite => &["++"],
            Block::LocationDesignation => &["+"],
            Block::DocumentType => &["&"],
            Block::UserDefined => &["#"],
            Block::Device => &["-"],
            Block::ObjectIdentifier => &[""],
        }
    }

    /// Number of sub-identifier levels below the main identifier; `None`: unlimited.
    pub fn max_sub_levels(self) -> Option<usize> {
        match self {
            Block::FunctionalAssignment => Some(2),
            Block::FunctionDesignation => Some(3),
            Block::InstallationSite => Some(2),
            Block::LocationDesignation => Some(5),
            Block::DocumentType => Some(3),
            Block::UserDefined => None,
            Block::Device => Some(1),
            Block::ObjectIdentifier => None,
        }
    }

    /// Document types may contain spaces ("&EFS 1"), and free-text object identifiers;
    /// other identifiers may not.
    fn allows_space(self) -> bool {
        matches!(self, Block::DocumentType | Block::ObjectIdentifier)
    }
}

/// The role of a block in a structure scheme (PRJ-027).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockState {
    /// Part of the unique name, shown in navigator trees.
    Identifying,
    /// Stored and shown, but not part of the unique name.
    Describing,
    /// Not used.
    NotAvailable,
}

impl BlockState {
    pub const ALL: [BlockState; 3] = [
        BlockState::Identifying,
        BlockState::Describing,
        BlockState::NotAvailable,
    ];

    pub fn key(self) -> &'static str {
        match self {
            BlockState::Identifying => "identifying",
            BlockState::Describing => "describing",
            BlockState::NotAvailable => "not_available",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// English name for people (translated by the caller).
    pub fn label(self) -> &'static str {
        match self {
            BlockState::Identifying => "Identifying",
            BlockState::Describing => "Describing",
            BlockState::NotAvailable => "Not available",
        }
    }
}

/// Characters that may never be a sign or separator (PRJ-030): the page-name separator, the
/// directory separator, the offline-numbering placeholder and the connection-point separator.
const RESERVED: [char; 4] = ['/', '\\', '?', ':'];

/// Signs and separators of a project's identifier blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Syntax {
    signs: [String; Block::ALL.len()],
    separators: [String; Block::ALL.len()],
    /// A digit followed by a letter starts a new sub-identifier level (PRJ-031): `A1B2` is
    /// main `A1`, level 1 `B2`, and `A1.B2` is written `A1B2`.
    auto_split: bool,
    /// The product aspect structures (PRJ-032, ADR-0024): the device block has any number
    /// of levels, split at a digit followed by a letter when `device_auto_split` is on
    /// (`-K01Q04S01` is `K01`, `Q04`, `S01`), its own setting (PRJ-031).
    product_aspect: bool,
    device_auto_split: bool,
    /// New identifiers are converted to upper case (DEV-059).
    uppercase: bool,
}

impl Default for Syntax {
    /// Default signs, `.` as every block's sub-identifier separator, no automatic separation.
    fn default() -> Self {
        Self {
            signs: Block::ALL.map(|b| b.sign_choices()[0].to_string()),
            separators: Block::ALL.map(|_| ".".to_string()),
            auto_split: false,
            product_aspect: false,
            device_auto_split: false,
            uppercase: false,
        }
    }
}

/// Why an identifier or full name was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentifierError {
    /// A character that is a preceding sign, a page separator, a control character or (outside
    /// document types) a space.
    InvalidChar { block: Block, ch: char },
    /// More sub-identifier levels than the block has.
    TooManyLevels { block: Block, max: usize },
    /// The last sub-identifier level is empty (`=A.`).
    EmptyLevel(Block),
    /// The same block twice in one full name.
    Repeated(Block),
    /// Text that does not start with the sign of any block in use.
    NoSign(String),
    /// A sign that is empty or used by two blocks.
    BadSign(Block),
}

impl fmt::Display for IdentifierError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IdentifierError::InvalidChar { block, ch } => {
                write!(f, "'{ch}' is not allowed in a {}", block.label())
            }
            IdentifierError::TooManyLevels { block, max } => write!(
                f,
                "a {} has at most {max} sub-identifier levels",
                block.label()
            ),
            IdentifierError::EmptyLevel(block) => {
                write!(f, "the last level of the {} is empty", block.label())
            }
            IdentifierError::Repeated(block) => write!(f, "{} appears twice", block.label()),
            IdentifierError::NoSign(text) => {
                write!(f, "'{text}' does not start with a preceding sign")
            }
            IdentifierError::BadSign(block) => {
                write!(
                    f,
                    "the preceding sign of {} is empty or not unique",
                    block.label()
                )
            }
        }
    }
}

impl std::error::Error for IdentifierError {}

/// A parsed full page name or device tag: block values in the order of the block list given
/// to the parser, and the page name after `/` for pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullName {
    pub blocks: Vec<(Block, String)>,
    pub page: Option<String>,
}

impl Syntax {
    pub fn sign(&self, block: Block) -> &str {
        &self.signs[block as usize]
    }

    pub fn separator(&self, block: Block) -> &str {
        &self.separators[block as usize]
    }

    /// Changes a block's sign. Refused if it is empty, not one of the block's choices (except
    /// for the user-defined block) or already used by another block.
    pub fn set_sign(&mut self, block: Block, sign: &str) -> Result<(), IdentifierError> {
        let allowed = block == Block::UserDefined || block.sign_choices().contains(&sign);
        let taken = Block::ALL
            .into_iter()
            .any(|b| b != block && self.sign(b) == sign);
        let bad_char = |c: char| c.is_whitespace() || c.is_control() || RESERVED.contains(&c);
        if sign.is_empty() || sign.chars().any(bad_char) || !allowed || taken {
            return Err(IdentifierError::BadSign(block));
        }
        self.signs[block as usize] = sign.to_string();
        Ok(())
    }

    /// Changes a block's sub-identifier separator (refused if empty or a sign character).
    pub fn set_separator(&mut self, block: Block, sep: &str) -> Result<(), IdentifierError> {
        let bad_char = |c: char| {
            self.is_reserved(c) || c.is_whitespace() || c.is_control() || RESERVED.contains(&c)
        };
        if sep.is_empty() || sep.chars().any(bad_char) {
            return Err(IdentifierError::BadSign(block));
        }
        self.separators[block as usize] = sep.to_string();
        Ok(())
    }

    pub fn auto_split(&self) -> bool {
        self.auto_split
    }

    pub fn set_auto_split(&mut self, on: bool) {
        self.auto_split = on;
    }

    pub fn set_uppercase(&mut self, on: bool) {
        self.uppercase = on;
    }

    /// The product aspect structures, its levels split automatically when `auto_split`
    /// (PRJ-031, PRJ-032).
    pub fn set_product_aspect(&mut self, on: bool, auto_split: bool) {
        self.product_aspect = on;
        self.device_auto_split = on && auto_split;
    }

    /// Whether `block`'s levels split at a digit followed by a letter.
    fn splits(&self, block: Block) -> bool {
        if block == Block::Device {
            self.device_auto_split
        } else {
            self.auto_split
        }
    }

    /// A value as it is stored: trimmed, in upper case if the project converts identifiers,
    /// and with automatic separation on, without the separators between a digit and a
    /// letter (`A1.B2` becomes `A1B2`, PRJ-031).
    pub fn normalize(&self, block: Block, value: &str) -> String {
        let upper;
        let mut v = value.trim();
        if self.uppercase {
            upper = v.to_uppercase();
            v = &upper;
        }
        if !self.splits(block) {
            return v.to_string();
        }
        let sep = self.separator(block);
        let mut out = String::with_capacity(v.len());
        let mut rest = v;
        while let Some(c) = rest.chars().next() {
            if let Some(after) = rest.strip_prefix(sep)
                && out.chars().last().is_some_and(|l| l.is_ascii_digit())
                && after.chars().next().is_some_and(char::is_alphabetic)
            {
                rest = after;
                continue;
            }
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
        out
    }

    /// Characters that may not appear inside an identifier: the first character of every
    /// sign (they start the next block) and the page separator.
    fn is_reserved(&self, c: char) -> bool {
        c == '/' || self.signs.iter().any(|s| s.starts_with(c))
    }

    /// Checks a block value and returns its levels: the main identifier first, then the
    /// sub-identifiers. An empty value is valid and has no levels (PDAT-001).
    pub fn levels<'a>(
        &self,
        block: Block,
        value: &'a str,
    ) -> Result<Vec<&'a str>, IdentifierError> {
        if value.is_empty() {
            return Ok(Vec::new());
        }
        if block == Block::ObjectIdentifier {
            return self.object_identifier_levels(value);
        }
        if let Some(ch) = value.chars().find(|&c| {
            c.is_control() || self.is_reserved(c) || (c.is_whitespace() && !block.allows_space())
        }) {
            return Err(IdentifierError::InvalidChar { block, ch });
        }
        let mut levels: Vec<&str> = value.split(self.separator(block)).collect();
        if self.splits(block) {
            levels = levels.into_iter().flat_map(split_digit_letter).collect();
        }
        if levels.last().is_some_and(|l| l.is_empty()) {
            return Err(IdentifierError::EmptyLevel(block));
        }
        let max = match block {
            Block::Device if self.product_aspect => None,
            _ => block.max_sub_levels(),
        };
        if let Some(max) = max
            && levels.len() > max + 1
        {
            return Err(IdentifierError::TooManyLevels { block, max });
        }
        Ok(levels)
    }

    /// The levels of an object identifier (ADR-0026): with exactly one leading sign of the
    /// function, location or product aspect, that block's identifier and its levels; else
    /// free text, one level, which may hold no page separator.
    fn object_identifier_levels<'a>(
        &self,
        value: &'a str,
    ) -> Result<Vec<&'a str>, IdentifierError> {
        let blocks = [
            Block::FunctionDesignation,
            Block::LocationDesignation,
            Block::Device,
        ];
        let signs_in = |s: &str| {
            Block::ALL
                .iter()
                .filter(|b| **b != Block::ObjectIdentifier)
                .filter(|b| s.contains(self.sign(**b)))
                .count()
        };
        if let Some(b) = blocks
            .into_iter()
            .find(|b| value.starts_with(self.sign(*b)))
        {
            let rest = &value[self.sign(b).len()..];
            if signs_in(rest) == 0 {
                return self.levels(b, rest);
            }
        }
        match value.chars().find(|c| *c == '/' || c.is_control()) {
            Some(ch) => Err(IdentifierError::InvalidChar {
                block: Block::ObjectIdentifier,
                ch,
            }),
            None => Ok(vec![value]),
        }
    }

    /// Writes block values with their signs; empty values are left out.
    pub fn format_blocks<'a>(&self, blocks: impl IntoIterator<Item = (Block, &'a str)>) -> String {
        blocks
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(b, v)| format!("{}{v}", self.sign(b)))
            .collect()
    }

    /// Parses a full page name such as `=AP+ST1&EFS/6` with the blocks in `allowed`.
    pub fn parse_page(&self, text: &str, allowed: &[Block]) -> Result<FullName, IdentifierError> {
        let (structure, page) = match text.split_once('/') {
            Some((s, p)) => (s, Some(p.to_string())),
            None => (text, None),
        };
        Ok(FullName {
            blocks: self.parse_blocks(structure, allowed)?,
            page,
        })
    }

    /// Parses a device tag such as `=A.B.C+X1.Y2-F1` with the blocks in `allowed`.
    pub fn parse_tag(&self, text: &str, allowed: &[Block]) -> Result<FullName, IdentifierError> {
        Ok(FullName {
            blocks: self.parse_blocks(text, allowed)?,
            page: None,
        })
    }

    fn parse_blocks(
        &self,
        text: &str,
        allowed: &[Block],
    ) -> Result<Vec<(Block, String)>, IdentifierError> {
        // The longest matching sign wins, so `==` is not read as two `=`. The object
        // identifier has no sign of its own (ADR-0026).
        let sign_at = |s: &str| {
            allowed
                .iter()
                .filter(|b| **b != Block::ObjectIdentifier && s.starts_with(self.sign(**b)))
                .max_by_key(|b| self.sign(**b).len())
                .copied()
        };
        let mut found: Vec<(Block, String)> = Vec::new();
        let mut rest = text.trim();
        // ADR-0026: an object identifier runs up to the next allowed block's sign.
        if allowed.contains(&Block::ObjectIdentifier) && !rest.is_empty() && sign_at(rest).is_none()
        {
            let end = rest
                .char_indices()
                .find(|(i, _)| *i > 0 && sign_at(&rest[*i..]).is_some())
                .map_or(rest.len(), |(i, _)| i);
            let value = &rest[..end];
            self.levels(Block::ObjectIdentifier, value)?;
            found.push((Block::ObjectIdentifier, value.to_string()));
            rest = &rest[end..];
        }
        while !rest.is_empty() {
            let block = sign_at(rest).ok_or_else(|| IdentifierError::NoSign(rest.to_string()))?;
            rest = &rest[self.sign(block).len()..];
            // The device identifier comes last and runs to the end: a nested one holds the
            // device boxes' identifiers before its own, `-A1-X1` (EDT-022).
            let end = if block == Block::Device {
                rest.len()
            } else {
                rest.char_indices()
                    .find(|(i, _)| sign_at(&rest[*i..]).is_some())
                    .map_or(rest.len(), |(i, _)| i)
            };
            let value = &rest[..end];
            if block == Block::Device {
                // Each nested part is an identifier of its own.
                for part in value.split(self.sign(Block::Device)) {
                    self.levels(block, part)?;
                }
            } else {
                self.levels(block, value)?;
            }
            if found.iter().any(|(b, _)| *b == block) {
                return Err(IdentifierError::Repeated(block));
            }
            found.push((block, value.to_string()));
            rest = &rest[end..];
        }
        found.sort_by_key(|(b, _)| allowed.iter().position(|a| a == b));
        Ok(found)
    }
}

/// Splits before every letter that follows a digit: `K01Q04S01` gives `K01`, `Q04`, `S01`.
fn split_digit_letter(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut prev_digit = false;
    for (i, c) in text.char_indices() {
        if prev_digit && c.is_alphabetic() {
            parts.push(&text[start..i]);
            start = i;
        }
        prev_digit = c.is_ascii_digit();
    }
    parts.push(&text[start..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s() -> Syntax {
        Syntax::default()
    }

    #[test]
    fn spec_example_parses_into_blocks_and_levels() {
        // PRJ-028 acceptance: "=A.B.C+X1.Y2-F1".
        let tag = s().parse_tag("=A.B.C+X1.Y2-F1", &DEVICE_BLOCKS).unwrap();
        assert_eq!(
            tag.blocks,
            [
                (Block::FunctionDesignation, "A.B.C".into()),
                (Block::LocationDesignation, "X1.Y2".into()),
                (Block::Device, "F1".into()),
            ]
        );
        assert_eq!(
            s().levels(Block::FunctionDesignation, "A.B.C").unwrap(),
            ["A", "B", "C"]
        );
        assert_eq!(
            s().levels(Block::LocationDesignation, "X1.Y2").unwrap(),
            ["X1", "Y2"]
        );
    }

    #[test]
    fn page_names_split_at_the_slash_and_long_signs_win() {
        let p = s()
            .parse_page("==M1=AP++H1+ST1&EFS 1#U/6.a", &PAGE_BLOCKS)
            .unwrap();
        assert_eq!(
            p.blocks,
            [
                (Block::FunctionalAssignment, "M1".into()),
                (Block::FunctionDesignation, "AP".into()),
                (Block::InstallationSite, "H1".into()),
                (Block::LocationDesignation, "ST1".into()),
                (Block::DocumentType, "EFS 1".into()),
                (Block::UserDefined, "U".into()),
            ]
        );
        assert_eq!(p.page.as_deref(), Some("6.a"));
        // Out of order on input, in block order on output; formatting round-trips.
        let q = s().parse_page("+ST1=AP/6", &PAGE_BLOCKS).unwrap();
        let text = s().format_blocks(q.blocks.iter().map(|(b, v)| (*b, v.as_str())));
        assert_eq!(text, "=AP+ST1");
        assert_eq!(s().parse_page("/6", &PAGE_BLOCKS).unwrap().blocks, []);
    }

    #[test]
    fn levels_allow_omitted_leading_and_middle_sections() {
        // PRJ-028: (==)MI1.SI1, (==)MI1.SI2.SSI, (==)MI2, and a missing middle level.
        let b = Block::FunctionalAssignment;
        assert_eq!(s().levels(b, "MI1.SI2.SSI").unwrap(), ["MI1", "SI2", "SSI"]);
        assert_eq!(s().levels(b, "MI1..SSI").unwrap(), ["MI1", "", "SSI"]);
        assert_eq!(s().levels(b, ".SI1").unwrap(), ["", "SI1"]);
        assert_eq!(s().levels(b, "").unwrap(), Vec::<&str>::new());
        assert_eq!(s().levels(b, "MI1."), Err(IdentifierError::EmptyLevel(b)));
        assert_eq!(
            s().levels(b, "A.B.C.D"),
            Err(IdentifierError::TooManyLevels { block: b, max: 2 })
        );
        assert_eq!(
            s().levels(Block::LocationDesignation, "A.B.C.D.E.F")
                .unwrap()
                .len(),
            6
        );
        assert_eq!(
            s().levels(Block::UserDefined, "A.B.C.D.E.F.G.H")
                .unwrap()
                .len(),
            8,
            "unlimited"
        );
    }

    #[test]
    fn signs_slashes_and_spaces_are_refused_inside_values() {
        let fd = Block::FunctionDesignation;
        for (value, ch) in [("A+B", '+'), ("A-B", '-'), ("A/B", '/'), ("A B", ' ')] {
            assert_eq!(
                s().levels(fd, value),
                Err(IdentifierError::InvalidChar { block: fd, ch }),
                "{value}"
            );
        }
        assert!(s().levels(Block::DocumentType, "EFS 1").is_ok());
        assert_eq!(
            s().parse_page("=A=B/1", &PAGE_BLOCKS),
            Err(IdentifierError::Repeated(fd))
        );
        assert_eq!(
            s().parse_page("X=A/1", &PAGE_BLOCKS[1..]),
            Err(IdentifierError::NoSign("X=A".into()))
        );
        assert!(
            s().parse_page("-F1/1", &PAGE_BLOCKS[1..]).is_err(),
            "the device block is not part of page names"
        );
    }

    #[test]
    fn automatic_separation_splits_after_digits() {
        // PRJ-031 acceptance: "K01Q04S01" splits into K01, Q04, S01; "A1.A2.A3" is written
        // "A1A2A3".
        let mut syn = s();
        let b = Block::LocationDesignation;
        assert_eq!(syn.levels(b, "K01Q04S01").unwrap(), ["K01Q04S01"]);
        syn.set_auto_split(true);
        assert_eq!(syn.levels(b, "K01Q04S01").unwrap(), ["K01", "Q04", "S01"]);
        assert_eq!(syn.normalize(b, " A1.A2.A3 "), "A1A2A3");
        assert_eq!(syn.normalize(b, "A.B1.2"), "A.B1.2", "only digit-to-letter");
        assert_eq!(syn.levels(b, "A.B1C").unwrap(), ["A", "B1", "C"]);
    }

    #[test]
    fn reserved_characters_are_refused_as_signs() {
        // PRJ-030 acceptance: a user block with "~" as sign is accepted, ":" is rejected.
        let mut syn = s();
        for bad in [":", "/", "\\", "?", " ", "+", ""] {
            assert!(syn.set_sign(Block::UserDefined, bad).is_err(), "{bad:?}");
        }
        syn.set_sign(Block::UserDefined, "~").unwrap();
        assert_eq!(syn.sign(Block::UserDefined), "~");
        assert!(syn.set_separator(Block::UserDefined, ":").is_err());
    }

    #[test]
    fn signs_and_separators_can_be_changed() {
        let mut syn = s();
        assert_eq!(
            syn.set_sign(Block::FunctionalAssignment, "#"),
            Err(IdentifierError::BadSign(Block::FunctionalAssignment)),
            "taken by the user-defined block"
        );
        syn.set_sign(Block::UserDefined, "§").unwrap();
        syn.set_sign(Block::FunctionalAssignment, "#").unwrap();
        assert!(
            syn.set_sign(Block::FunctionDesignation, "~").is_err(),
            "fixed sign"
        );
        let p = syn.parse_page("#M§U/1", &PAGE_BLOCKS).unwrap();
        assert_eq!(
            p.blocks,
            [
                (Block::FunctionalAssignment, "M".into()),
                (Block::UserDefined, "U".into()),
            ]
        );
        syn.set_separator(Block::UserDefined, "_").unwrap();
        assert_eq!(syn.levels(Block::UserDefined, "A_B").unwrap(), ["A", "B"]);
        assert!(syn.set_separator(Block::UserDefined, "+").is_err());
    }

    #[test]
    fn the_product_aspect_has_its_own_automatic_separation() {
        // PRJ-031 acceptance: with automatic separation for the product aspect, -K01Q04S01
        // splits into K01, Q04, S01; off, its levels need their separator. Without the
        // product aspect structuring, the device block keeps two levels.
        let mut syn = Syntax::default();
        assert!(matches!(
            syn.levels(Block::Device, "K01.Q04.S01"),
            Err(IdentifierError::TooManyLevels { .. })
        ));
        syn.set_product_aspect(true, false);
        assert_eq!(
            syn.levels(Block::Device, "K01.Q04.S01").unwrap(),
            ["K01", "Q04", "S01"]
        );
        assert_eq!(
            syn.levels(Block::Device, "K01Q04S01").unwrap(),
            ["K01Q04S01"]
        );
        syn.set_product_aspect(true, true);
        assert_eq!(
            syn.levels(Block::Device, "K01Q04S01").unwrap(),
            ["K01", "Q04", "S01"]
        );
        assert_eq!(
            syn.levels(Block::FunctionDesignation, "A1B2").unwrap(),
            ["A1B2"],
            "the other blocks keep their own setting"
        );
    }

    #[test]
    fn object_identifiers_lead_page_names() {
        // PRJ-029, ADR-0026: -K01.Q01&EFS/1 is the product aspect -K01.Q01 as object
        // identifier, document type EFS, page 1; free text is taken as it is; an identifier
        // after its sign is checked as that block's.
        let allowed = [Block::ObjectIdentifier, Block::DocumentType];
        let p = s().parse_page("-K01.Q01&EFS/1", &allowed).unwrap();
        assert_eq!(
            p.blocks,
            [
                (Block::ObjectIdentifier, "-K01.Q01".to_string()),
                (Block::DocumentType, "EFS".to_string())
            ]
        );
        assert_eq!(p.page.as_deref(), Some("1"));
        let free = s().parse_page("Type 4711&EFS/2", &allowed).unwrap();
        assert_eq!(
            free.blocks[0],
            (Block::ObjectIdentifier, "Type 4711".to_string())
        );
        assert!(
            s().levels(Block::ObjectIdentifier, "=A.B.C.D.E").is_err(),
            "four sub-levels of ="
        );
        assert_eq!(
            s().levels(Block::ObjectIdentifier, "+ST1.X").unwrap(),
            ["ST1", "X"]
        );
        assert_eq!(
            s().format_blocks([
                (Block::ObjectIdentifier, "-K01"),
                (Block::DocumentType, "EFS")
            ]),
            "-K01&EFS"
        );
    }
}
