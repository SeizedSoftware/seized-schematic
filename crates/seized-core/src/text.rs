//! Free texts (T2.15; spec GED-009, GED-055; ADR-0007): page elements of class `text`
//! whose geometry is the insertion point. The content is multilingual; size, alignment,
//! angle, row spacing and text box fall back to the text's layer (ADR-0008).

use seized_geom::{Point, Rect, Shape, pt};

use crate::command::Change;
use crate::format::{Choice, number};
use crate::layers::{self, Layer, TextBox};
use crate::object::{Object, ObjectId};
use crate::props::class;
use crate::settings::Settings;
use crate::value::{Lang, MlText, Value};

/// Catalog keys of the text class (PRPB-037, PRPB-038).
pub const CONTENT_KEY: &str = "text_contents";
pub const FONT_KEY: &str = "font";
pub const BOLD_KEY: &str = "font_bold";
pub const ITALIC_KEY: &str = "font_italic";
pub const UNDERLINE_KEY: &str = "font_underline";
/// Shared with layers.
pub const SIZE_KEY: &str = layers::FONT_SIZE_KEY;
pub const ALIGNMENT_KEY: &str = layers::ALIGNMENT_KEY;
pub const ANGLE_KEY: &str = layers::TEXT_ANGLE_KEY;
pub const ROW_SPACING_KEY: &str = layers::ROW_SPACING_KEY;
pub const TEXT_BOX_KEY: &str = layers::TEXT_BOX_KEY;
/// Alignment box (GED-010, GED-055).
pub const BOX_ACTIVE_KEY: &str = "alignment_box";
pub const BOX_WIDTH_KEY: &str = "alignment_box_width";
pub const BOX_HEIGHT_KEY: &str = "alignment_box_height";
pub const WIDTH_FIXED_KEY: &str = "text_width_fixed";
pub const HEIGHT_FIXED_KEY: &str = "text_height_fixed";
pub const FITTING_KEY: &str = "text_fitting";
/// Excluded from automatic translation (GED-042).
pub const NO_TRANSLATE_KEY: &str = "do_not_translate";
/// The text shows one language, the project's variable one, instead of every display
/// language (TRN-018).
pub const ONE_LANGUAGE_KEY: &str = "one_language";
/// Docking (GED-031): the main text a text is docked to, and where it sits from the main
/// text's block (mm, in the main text's direction), below its lower or above its upper edge.
pub const DOCKED_TO_KEY: &str = "docked_to";
pub const DOCK_X_KEY: &str = "dock_offset_x";
pub const DOCK_Y_KEY: &str = "dock_offset_y";
pub const DOCK_ABOVE_KEY: &str = "dock_above";
/// A hyperlink (GED-045, GED-046): the document it opens (a file, a web address or a mail
/// address) and a description; the text shows its content like any text.
pub const HYPERLINK_KEY: &str = "hyperlink_document";
pub const HYPERLINK_DESCRIPTION_KEY: &str = "hyperlink_description";

/// Where a hyperlink leads (GED-045).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// A web address, opened at its source.
    Web(String),
    /// A mail address: a new message in the mail program.
    Mail(String),
    /// A file: a bare name in the project's documents folder, else a path.
    File(String),
}

impl Link {
    /// What `document` is: `http(s)://` and other schemes are web addresses, `mailto:` or
    /// anything with an `@` and no path separator a mail address, the rest a file.
    pub fn of(document: &str) -> Link {
        let d = document.trim();
        if let Some(addr) = d.strip_prefix("mailto:") {
            return Link::Mail(addr.to_string());
        }
        if d.contains("://") {
            return Link::Web(d.to_string());
        }
        if d.contains('@') && !d.contains('/') && !d.contains('\\') {
            return Link::Mail(d.to_string());
        }
        Link::File(d.to_string())
    }
}

/// The document a placed property value links to (GED-045: a value that is a hyperlink
/// becomes one): a web or other `scheme://` address, a `mailto:` address, or a `www.` name
/// (taken as a web address). None for anything else, files included: a value naming a file
/// is not taken for a link.
pub fn link_in_value(value: &str) -> Option<String> {
    let v = value.trim();
    if v.contains(char::is_whitespace) || v.is_empty() {
        return None;
    }
    if v.starts_with("mailto:")
        || v.split_once("://").is_some_and(|(s, rest)| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
                && !rest.is_empty()
        })
    {
        return Some(v.to_string());
    }
    v.strip_prefix("www.")
        .filter(|rest| rest.contains('.'))
        .map(|_| format!("https://{v}"))
}

/// The document text `o` links to, if it is a hyperlink.
pub fn hyperlink_of(o: &Object) -> Option<&str> {
    o.get(HYPERLINK_KEY)
        .and_then(Value::as_text)
        .filter(|d| !d.trim().is_empty())
}

/// What a special text shows (GED-009): `page:<key>` or `project:<key>`; a functional
/// placement's property text (GED-087, ADR-0116) `function:<key>` or `function:<key>#<slot>`,
/// of the function [`SPECIAL_OWNER_KEY`] names.
pub const SPECIAL_KEY: &str = "special_text";
/// The function a `function:` special text shows a property of (ADR-0116).
pub const SPECIAL_OWNER_KEY: &str = "special_owner";
/// The key a `function:` special text shows the displayed device tag under.
pub const DEVICE_TAG: &str = "device_tag";

/// The property a special text shows: of its page, of the project (GED-009) or of the
/// function it was placed for (GED-087). Its content is the property's value as it is now,
/// so the text follows every change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Special {
    Page(String),
    Project(String),
    /// A property of the function, at a slot (0 for an unindexed property).
    Function(String, u16),
}

impl Special {
    /// What text `o` shows; `None` for a free text.
    pub fn of(o: &Object) -> Option<Special> {
        let source = o.get(SPECIAL_KEY)?.as_text()?;
        match source.split_once(':')? {
            ("page", key) => Some(Special::Page(key.to_string())),
            ("project", key) => Some(Special::Project(key.to_string())),
            ("function", key) => Some(match key.split_once('#') {
                Some((k, slot)) => Special::Function(k.to_string(), slot.parse().ok()?),
                None => Special::Function(key.to_string(), 0),
            }),
            _ => None,
        }
    }

    /// The value stored under [`SPECIAL_KEY`].
    pub fn encode(&self) -> String {
        match self {
            Special::Page(k) => format!("page:{k}"),
            Special::Project(k) => format!("project:{k}"),
            Special::Function(k, 0) => format!("function:{k}"),
            Special::Function(k, slot) => format!("function:{k}#{slot}"),
        }
    }

    /// The property shown.
    pub fn key(&self) -> &str {
        match self {
            Special::Page(k) | Special::Project(k) | Special::Function(k, _) => k,
        }
    }

    /// The object whose property is shown, for text `o` in a project whose object is
    /// `project`.
    fn owner<'d>(
        &self,
        doc: &'d crate::object::Document,
        o: &Object,
        project: ObjectId,
    ) -> Option<&'d Object> {
        match self {
            Special::Page(_) => doc.get(o.parent?),
            Special::Project(_) => doc.get(project),
            Special::Function(..) => {
                let id = o.get(SPECIAL_OWNER_KEY)?.as_text()?;
                doc.get(ObjectId::parse(id)?)
            }
        }
    }

    /// What the text shows now: the property's value as displayed; empty when it has none.
    /// A function's device tag shows as on its page, completed by `c`.
    pub fn content(
        &self,
        doc: &crate::object::Document,
        o: &Object,
        project: ObjectId,
        f: &crate::value::DisplayFormat,
        c: &crate::device_tag::Completion,
    ) -> String {
        let Some(owner) = self.owner(doc, o, project) else {
            return String::new();
        };
        match self {
            Special::Function(k, _) if k == DEVICE_TAG => crate::device_tag::shown(doc, owner, c),
            Special::Function(k, slot) => owner
                .props
                .get(k, *slot)
                .map(|v| v.display(f))
                .unwrap_or_default(),
            // HDOC-002: a nailboard's page shows its document's General info.
            Special::Page(k) => crate::harness_board::page_value(doc, owner, k)
                .map(|v| v.display(f))
                .unwrap_or_default(),
            Special::Project(k) => owner.get(k).map(|v| v.display(f)).unwrap_or_default(),
        }
    }
}

/// The number of font slots of a project or company (GED-053).
pub const FONT_SLOTS: i64 = 10;
/// The slots' settings, slot 1 first.
pub const COMPANY_FONTS: [&str; 10] = [
    "company.graphics.font_1",
    "company.graphics.font_2",
    "company.graphics.font_3",
    "company.graphics.font_4",
    "company.graphics.font_5",
    "company.graphics.font_6",
    "company.graphics.font_7",
    "company.graphics.font_8",
    "company.graphics.font_9",
    "company.graphics.font_10",
];
pub const PROJECT_FONTS: [&str; 10] = [
    "project.graphics.font_1",
    "project.graphics.font_2",
    "project.graphics.font_3",
    "project.graphics.font_4",
    "project.graphics.font_5",
    "project.graphics.font_6",
    "project.graphics.font_7",
    "project.graphics.font_8",
    "project.graphics.font_9",
    "project.graphics.font_10",
];
pub const FONT_LABELS: [&str; 10] = [
    "Font 1", "Font 2", "Font 3", "Font 4", "Font 5", "Font 6", "Font 7", "Font 8", "Font 9",
    "Font 10",
];

/// The font family of `slot` (1 to 10): the project's entry if it is set and `installed`,
/// else the company's (GED-053). `None`: the built-in font.
pub fn slot_family(
    settings: &Settings,
    slot: i64,
    installed: &mut dyn FnMut(&str) -> bool,
) -> Option<String> {
    let k = usize::try_from(slot.clamp(1, FONT_SLOTS) - 1).expect("slot within 1..=10");
    let project = settings.text(PROJECT_FONTS[k]);
    if !project.is_empty() && installed(&project) {
        return Some(project);
    }
    Some(settings.text(COMPANY_FONTS[k])).filter(|f| !f.is_empty())
}

/// A line of text is this many times the font size apart at single spacing: 1.9 times the
/// height of a capital M, and the font size is that height (GED-055).
pub const LINE_PITCH: f64 = 1.9;
/// Average glyph width as a share of the font size, for the extent of a text where no
/// font metrics are at hand (hit tests, bounds, wrapping).
pub const GLYPH_WIDTH: f64 = 0.6;
/// Width of a full-width glyph (CJK) as a share of the font size: an em square, the font
/// size being the height of capitals (about 0.7 em).
pub const WIDE_GLYPH_WIDTH: f64 = 1.4;

/// Whether `c` is a full-width East Asian character: square, and upright in vertical text
/// (GED-009).
pub fn is_wide(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x115F       // Hangul Jamo
        | 0x2E80..=0x303E     // CJK radicals, Kangxi, ideographic description, CJK symbols
        | 0x3041..=0x33FF     // Hiragana, Katakana, Bopomofo, Hangul compatibility, CJK compat
        | 0x3400..=0x4DBF     // CJK extension A
        | 0x4E00..=0x9FFF     // CJK unified ideographs
        | 0xA960..=0xA97F     // Hangul Jamo extended A
        | 0xAC00..=0xD7A3     // Hangul syllables
        | 0xF900..=0xFAFF     // CJK compatibility ideographs
        | 0xFE30..=0xFE4F     // CJK compatibility forms
        | 0xFF01..=0xFF60     // full-width forms
        | 0xFFE0..=0xFFE6
        | 0x20000..=0x3FFFD   // CJK extensions B and later
    )
}

/// Estimated width of `c` as a share of the font size.
pub fn glyph_width(c: char) -> f64 {
    if is_wide(c) {
        WIDE_GLYPH_WIDTH
    } else {
        GLYPH_WIDTH
    }
}

/// The width to keep free for `text` drawn `size` high, mm: its longest line, in a font as
/// wide as the usual sans serifs. Generous, where [`GLYPH_WIDTH`] is an average: a box, cell
/// or gap made for a text must hold it.
pub fn room(text: &str, size: f64) -> f64 {
    let wide = |l: &str| -> f64 {
        l.chars()
            .map(|c| if is_wide(c) { WIDE_GLYPH_WIDTH } else { 0.8 })
            .sum()
    };
    text.lines().map(wide).fold(0.0, f64::max) * size
}

/// Estimated width of `s` as a share of the font size.
fn width_of(s: impl IntoIterator<Item = char>) -> f64 {
    s.into_iter().map(glyph_width).sum()
}

crate::format::choice_enum!(
    /// Where the insertion point sits on the text (GED-055: 12 anchors).
    Alignment {
        LowerLeft = 0 => "Lower left",
        BasisLeft = 1 => "Basis left",
        MiddleLeft = 2 => "Middle left",
        UpperLeft = 3 => "Upper left",
        LowerCentre = 4 => "Lower centre",
        BasisCentre = 5 => "Basis centre",
        MiddleCentre = 6 => "Middle centre",
        UpperCentre = 7 => "Upper centre",
        LowerRight = 8 => "Lower right",
        BasisRight = 9 => "Basis right",
        MiddleRight = 10 => "Middle right",
        UpperRight = 11 => "Upper right",
    }
);

impl Alignment {
    /// Horizontal anchor: 0 left, 0.5 centre, 1 right.
    pub fn horizontal(self) -> f64 {
        f64::from((self.code() / 4) as u8) * 0.5
    }

    /// The anchor of an upright text whose place moves by `t`, a turn by quarters or a
    /// mirroring: the text stays on the same side of what it belongs to. A basis anchor
    /// stays one while the text stays beside or above.
    pub fn moved(self, t: &seized_geom::Transform) -> Alignment {
        // Where the text lies seen from its insertion point.
        let x = 1.0 - 2.0 * self.horizontal();
        let y = match self.code() % 4 {
            0 | 1 => 1.0,
            2 => 0.0,
            _ => -1.0,
        };
        let to = t.apply_vector(seized_geom::pt(x, y));
        let row = match to.y.round() as i64 {
            1 => self.code() % 4 % 2,
            0 => 2,
            _ => 3,
        };
        let column = 1 - to.x.round() as i64;
        Alignment::from_code(column * 4 + row)
    }

    /// Vertical anchor as the share of the text block's height above the insertion point:
    /// lower 0, basis (the baseline of the last line) a little above, middle 0.5, upper 1.
    fn vertical(self, block_height: f64, size: f64) -> f64 {
        match self.code() % 4 {
            0 => 0.0,
            1 => (size * (LINE_PITCH - 1.0) / 2.0 / block_height).min(1.0),
            2 => 0.5,
            _ => 1.0,
        }
    }
}

/// A text as it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLook {
    /// The lines in the language shown.
    pub lines: Vec<String>,
    /// The insertion point (mm).
    pub at: Point,
    /// Height of capitals (mm).
    pub size: f64,
    /// Font slot 1 to 10.
    pub font: i64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub alignment: Alignment,
    /// Degrees, counter-clockwise.
    pub angle: f64,
    /// 1 single, 2 double.
    pub row_spacing: f64,
    pub text_box: TextBox,
    /// The alignment box's width and height (mm) when active; a zero side is none
    /// (GED-010). The box, not the text, is placed by the alignment and turned by the angle.
    pub align_box: Option<(f64, f64)>,
}

/// The alignment box of a text and how it shapes the text (GED-010, GED-055; for placed
/// properties DEV-054).
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BoxRules {
    pub width: f64,
    pub height: f64,
    /// Lines wrap at word boundaries to the width; a longer word is split.
    pub width_fixed: bool,
    /// The text keeps to one line per paragraph sideways: user line breaks become blanks.
    pub height_fixed: bool,
    /// The fit command may shrink the font size.
    pub fitting: bool,
    /// User line breaks become blanks, by the fixed height's rule (DEV-054).
    pub remove_breaks: bool,
    /// A word longer than the width overflows instead of being split (DEV-054).
    pub never_hyphenate: bool,
}

impl BoxRules {
    /// The rules of text `o`; `None` without an active alignment box.
    pub fn of(o: &Object) -> Option<BoxRules> {
        let flag = |k| matches!(o.get(k), Some(Value::Bool(true)));
        flag(BOX_ACTIVE_KEY).then(|| BoxRules {
            width: number(o, BOX_WIDTH_KEY).unwrap_or(0.0).max(0.0),
            height: number(o, BOX_HEIGHT_KEY).unwrap_or(0.0).max(0.0),
            width_fixed: flag(WIDTH_FIXED_KEY),
            height_fixed: flag(HEIGHT_FIXED_KEY),
            fitting: flag(FITTING_KEY),
            remove_breaks: false,
            never_hyphenate: false,
        })
    }

    /// Whether the text may be shrunk to the box: all four settings on and a box with both
    /// sides (GED-010).
    pub fn can_fit(&self) -> bool {
        self.width_fixed
            && self.height_fixed
            && self.fitting
            && self.width > 0.0
            && self.height > 0.0
    }

    /// `content` broken into lines at `size` (mm).
    pub fn layout(&self, content: &str, size: f64) -> Vec<String> {
        // GED-055: with the height fixed user breaks become blanks; blanks before a break
        // are removed, those after it kept.
        let joined;
        let content = if self.height_fixed || self.remove_breaks {
            joined = content
                .split('\n')
                .map(str::trim_end)
                .collect::<Vec<_>>()
                .join(" ");
            joined.as_str()
        } else {
            content
        };
        if !self.width_fixed || self.width <= 0.0 {
            return lines(content);
        }
        let max = self.width / size;
        content
            .split('\n')
            .flat_map(|l| wrap(l, max, !self.never_hyphenate))
            .collect()
    }
}

/// `content`'s lines as written, separator suggestions (TRN-009) taken out.
fn lines(content: &str) -> Vec<String> {
    content
        .split('\n')
        .map(|l| l.replace(crate::dictionary::BREAK, ""))
        .collect()
}

/// `line` wrapped to lines at most `max` wide (a share of the font size, see
/// [`glyph_width`]), at blanks where it can be; a word longer than a line is split, at
/// least one character a line, when `split`, else it overflows on a line of its own.
fn wrap(line: &str, max: f64, split: bool) -> Vec<String> {
    let max = max + 1e-9;
    let mut lines = Vec::new();
    let mut current = String::new();
    // TRN-009: a separator suggestion (a zero-width space) is a break opportunity inside a
    // word, joined without a blank and never drawn.
    let pieces = line.split(' ').flat_map(|w| {
        w.split(crate::dictionary::BREAK)
            .enumerate()
            .map(|(k, p)| (k == 0, p))
    });
    for (first, word) in pieces {
        let mut word: Vec<char> = word.chars().collect();
        let used = width_of(current.chars());
        let gap = if first { GLYPH_WIDTH } else { 0.0 };
        if !current.is_empty() && used + gap + width_of(word.iter().copied()) <= max {
            if first {
                current.push(' ');
            }
            current.extend(&word);
            continue;
        }
        if !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        while split && width_of(word.iter().copied()) > max && word.len() > 1 {
            // The longest head that fits, at least one character.
            let mut n = 1;
            while n < word.len() && width_of(word[..=n].iter().copied()) <= max {
                n += 1;
            }
            lines.push(word.drain(..n).collect());
        }
        current = word.into_iter().collect();
    }
    lines.push(current);
    lines
}

impl TextLook {
    /// The look of text `o` on `layer`, in language `lang` (else its source language, else
    /// any it has). `None` when `o` has no insertion point.
    pub fn of(o: &Object, layer: &Layer, lang: &Lang) -> Option<TextLook> {
        Self::with_content(o, layer, &content_of(o, lang))
    }

    /// The look of text `o` on `layer` in the display languages (TRN-018).
    pub fn shown(
        o: &Object,
        layer: &Layer,
        display: &crate::translation::Display,
    ) -> Option<TextLook> {
        let content = match o.get(CONTENT_KEY) {
            Some(Value::MlText(ml)) => display.text(
                ml,
                matches!(o.get(ONE_LANGUAGE_KEY), Some(Value::Bool(true))),
            ),
            Some(Value::Text(t)) => t.clone(),
            _ => String::new(),
        };
        Self::with_content(o, layer, &content)
    }

    /// The look of text `o` on `layer` showing `content` (a special text's value).
    pub fn with_content(o: &Object, layer: &Layer, content: &str) -> Option<TextLook> {
        let Some(Shape::Point { at }) = crate::graphics::shape_of(o) else {
            return None;
        };
        let int = |k| o.get(k).and_then(Value::as_int);
        let flag = |k| matches!(o.get(k), Some(Value::Bool(true)));
        let spacing = number(o, ROW_SPACING_KEY).unwrap_or(layer.row_spacing);
        let size = number(o, SIZE_KEY)
            .filter(|v| *v > 0.0)
            .unwrap_or(layer.font_size);
        let rules = BoxRules::of(o);
        Some(TextLook {
            lines: match &rules {
                Some(r) => r.layout(content, size),
                None => lines(content),
            },
            at: *at,
            size,
            font: int(FONT_KEY).unwrap_or(1).clamp(1, FONT_SLOTS),
            bold: flag(BOLD_KEY),
            italic: flag(ITALIC_KEY),
            underline: flag(UNDERLINE_KEY),
            alignment: Alignment::from_code(int(ALIGNMENT_KEY).unwrap_or(layer.alignment)),
            angle: number(o, ANGLE_KEY).unwrap_or(layer.text_angle),
            row_spacing: if spacing > 0.0 { spacing } else { 1.0 },
            text_box: int(TEXT_BOX_KEY).map_or(layer.text_box, TextBox::from_code),
            align_box: rules.map(|r| (r.width, r.height)),
        })
    }

    /// Distance between baselines (mm).
    pub fn pitch(&self) -> f64 {
        self.size * LINE_PITCH * self.row_spacing
    }

    /// Width and height of the text block (mm), from average glyph widths.
    pub fn extent(&self) -> (f64, f64) {
        let longest = self
            .lines
            .iter()
            .map(|l| width_of(l.chars()))
            .fold(0.0, f64::max);
        let w = longest * self.size;
        let h = self.pitch() * (self.lines.len().max(1) as f64 - 1.0) + self.size * LINE_PITCH;
        (w, h)
    }

    /// Width and height of what the alignment places: the alignment box, a side of it
    /// that is zero taken from the text block.
    pub fn frame(&self) -> (f64, f64) {
        let (w, h) = self.extent();
        match self.align_box {
            Some((bw, bh)) => (if bw > 0.0 { bw } else { w }, if bh > 0.0 { bh } else { h }),
            None => (w, h),
        }
    }

    /// The frame's corners on the page: lower left, lower right, upper right, upper left,
    /// turned about the insertion point by the angle.
    pub fn corners(&self) -> [Point; 4] {
        let (w, h) = self.frame();
        let x0 = -self.alignment.horizontal() * w;
        let y0 = -self.alignment.vertical(h, self.size) * h;
        let turn = seized_geom::Transform::rotate(self.angle, self.at);
        [
            pt(x0, y0),
            pt(x0 + w, y0),
            pt(x0 + w, y0 + h),
            pt(x0, y0 + h),
        ]
        .map(|c| turn.apply(self.at + c))
    }

    /// Where each line's upper left corner goes on the page, given each line's width (mm, as
    /// measured by whoever draws it): lines are a pitch apart, the block sits in the frame
    /// by the vertical anchor (lower and basis at the bottom, middle centred, upper at the
    /// top) and each line by the horizontal one, the whole turned about the insertion point.
    pub fn line_tops(&self, widths: &[f64]) -> Vec<Point> {
        let (fw, fh) = self.frame();
        let (_, th) = self.extent();
        let x0 = -self.alignment.horizontal() * fw;
        let y0 = -self.alignment.vertical(fh, self.size) * fh;
        let bottom = match self.alignment.code() % 4 {
            0 | 1 => y0,
            2 => y0 + (fh - th) / 2.0,
            _ => y0 + fh - th,
        };
        let top = bottom + th;
        let hz = self.alignment.horizontal();
        let turn = seized_geom::Transform::rotate(self.angle, self.at);
        widths
            .iter()
            .enumerate()
            .map(|(k, w)| {
                let local = pt(x0 + hz * (fw - w), top - k as f64 * self.pitch());
                turn.apply(self.at + local)
            })
            .collect()
    }

    /// Whether the text block fits its alignment box.
    fn fits(&self) -> bool {
        let (w, h) = self.extent();
        self.align_box
            .is_none_or(|(bw, bh)| (bw <= 0.0 || w <= bw + 1e-9) && (bh <= 0.0 || h <= bh + 1e-9))
    }

    /// The block as a closed shape: what hits, windows and bounds use.
    pub fn outline(&self) -> Shape {
        Shape::polyline(self.corners().to_vec(), true)
    }

    pub fn bounds(&self) -> Rect {
        Rect::around(self.corners()).expect("four corners")
    }
}

/// The font size (mm) that makes text `o` fit its alignment box in `lang`, when it is
/// eligible (GED-010: box active, width and height fixed, fitting permitted) and too large
/// at its present size. Fitting only ever shrinks: a text that fits keeps its size.
pub fn fitted_size(o: &Object, layer: &Layer, lang: &Lang) -> Option<f64> {
    let rules = BoxRules::of(o).filter(BoxRules::can_fit)?;
    let look = TextLook::of(o, layer, lang)?;
    fit_look(look, &rules, &content_of(o, lang))
}

/// The font size making `look` (laid out by `rules`) fit its alignment box with `content`;
/// none when it fits already (GED-010, DEV-054: texts and placed properties alike).
pub fn fit_look(mut look: TextLook, rules: &BoxRules, content: &str) -> Option<f64> {
    if look.fits() {
        return None;
    }
    let at = |look: &mut TextLook, size: f64| {
        look.size = size;
        look.lines = rules.layout(content, size);
        look.fits()
    };
    // The largest size that fits, to a hundredth of a millimetre, rounded down.
    let (mut lo, mut hi) = (0.0, look.size);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if at(&mut look, mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(((lo * 100.0).floor() / 100.0).max(0.01))
}

/// What transform `t` (move, rotate, mirror, scale) does to text `o` besides moving its
/// insertion point (GED-029): the font size and the alignment box scale with it, the angle
/// turns with it, and a mirror keeps the text readable: its block is mirrored by swapping
/// the alignment's anchor, the letters are not. Only what changes is returned.
pub fn transform_props(
    o: &Object,
    layer: &Layer,
    t: &seized_geom::Transform,
) -> Vec<(&'static str, Value)> {
    if o.class != class::TEXT {
        return Vec::new();
    }
    let Some(look) = TextLook::of(o, layer, &Lang::new("")) else {
        return Vec::new();
    };
    let mut props = Vec::new();
    let k = t.scale_factor();
    if (k - 1.0).abs() > 1e-12 {
        props.push((SIZE_KEY, Value::Coord(look.size * k)));
        if let Some(r) = BoxRules::of(o) {
            props.push((BOX_WIDTH_KEY, Value::Coord(r.width * k)));
            props.push((BOX_HEIGHT_KEY, Value::Coord(r.height * k)));
        }
    }
    let dir = t.angle_of(look.angle);
    let (angle, alignment) = if t.mirrors() {
        // The mirrored block is left-handed: reverse either the reading direction (the
        // block then extends the other way along it) or the up direction, whichever leaves
        // the text reading left to right.
        let (h, v) = (look.alignment.code() / 4, look.alignment.code() % 4);
        if dir.to_radians().cos() > -1e-9 {
            let v = match v {
                0 | 1 => 3,
                3 => 0,
                v => v,
            };
            (dir, Alignment::from_code(h * 4 + v))
        } else {
            (dir + 180.0, Alignment::from_code((2 - h) * 4 + v))
        }
    } else {
        (dir, look.alignment)
    };
    let angle = normalized(angle);
    if (angle - normalized(look.angle)).abs() > 1e-9 {
        props.push((ANGLE_KEY, Value::Dec(angle)));
    }
    if alignment != look.alignment {
        props.push((ALIGNMENT_KEY, Value::Int(alignment.code())));
    }
    props
}

/// `a` degrees in (-180, 180].
fn normalized(a: f64) -> f64 {
    let a = a.rem_euclid(360.0);
    if a > 180.0 + 1e-9 { a - 360.0 } else { a }
}

/// The main text text `o` is docked to (GED-031).
pub fn docked_to(o: &Object) -> Option<ObjectId> {
    let id = o.get(DOCKED_TO_KEY)?.as_text()?;
    ObjectId::parse(id)
}

/// The properties that dock text `docked` (looking as `look`) to the text `main` (looking
/// as `main_look`), where it is now: its place is kept relative to the main text's block,
/// from the edge it lies beyond, so the main text growing by lines pushes it away rather
/// than over it.
pub fn dock(
    look: &TextLook,
    main: ObjectId,
    main_look: &TextLook,
) -> Vec<(&'static str, Option<Value>)> {
    let c = main_look.corners();
    let back = seized_geom::Transform::rotate(-main_look.angle, Point::ORIGIN);
    let above = back.apply(look.at - c[0].mid(c[2])).y > 0.0;
    let anchor = if above { c[3] } else { c[0] };
    let offset = back.apply(look.at - anchor);
    vec![
        (DOCKED_TO_KEY, Some(Value::Text(main.to_string()))),
        (DOCK_X_KEY, Some(Value::Coord(offset.x))),
        (DOCK_Y_KEY, Some(Value::Coord(offset.y))),
        (DOCK_ABOVE_KEY, Some(Value::Bool(above))),
    ]
}

/// The properties that undock a text: it returns to its own insertion point, where it was
/// before it was docked (GED-031).
pub fn undock() -> Vec<(&'static str, Option<Value>)> {
    [DOCKED_TO_KEY, DOCK_X_KEY, DOCK_Y_KEY, DOCK_ABOVE_KEY]
        .map(|k| (k, None))
        .to_vec()
}

/// Places the look of docked text `o` by its main text's look: at its offset from the main
/// block's edge, with the main text's angle and alignment.
pub fn place_docked(look: &mut TextLook, o: &Object, main: &TextLook) {
    let c = main.corners();
    let anchor = if matches!(o.get(DOCK_ABOVE_KEY), Some(Value::Bool(true))) {
        c[3]
    } else {
        c[0]
    };
    let offset = pt(
        number(o, DOCK_X_KEY).unwrap_or(0.0),
        number(o, DOCK_Y_KEY).unwrap_or(0.0),
    );
    look.at = anchor + seized_geom::Transform::rotate(main.angle, Point::ORIGIN).apply(offset);
    look.angle = main.angle;
    look.alignment = main.alignment;
}

/// The content of text `o` in `lang` (see [`in_language`]).
pub fn content_of(o: &Object, lang: &Lang) -> String {
    match o.get(CONTENT_KEY) {
        Some(Value::MlText(ml)) => in_language(ml, lang),
        Some(Value::Text(t)) => t.clone(),
        _ => String::new(),
    }
}

/// Content the same in every language.
pub fn neutral(text: impl Into<String>) -> Value {
    Value::MlText(MlText::single(Lang::new("en"), text))
}

/// `ml` in `lang`, else in any language it has (a language-neutral text has one entry).
pub fn in_language(ml: &MlText, lang: &Lang) -> String {
    ml.get_exact(lang)
        .or_else(|| ml.0.values().next().map(String::as_str))
        .unwrap_or("")
        .to_string()
}

/// A new free text on `page` at `at`: its id and the change that inserts it, with the
/// given properties (content and format, GED-041).
pub fn new_text(
    page: ObjectId,
    at: Point,
    props: impl IntoIterator<Item = (&'static str, Value)>,
) -> (ObjectId, Change) {
    let mut o = Object::new(class::TEXT);
    o.parent = Some(page);
    o.props.insert_raw(
        crate::graphics::GEOMETRY_KEY,
        0,
        Value::Shape(Shape::Point { at }),
    );
    for (k, v) in props {
        o.props.insert_raw(k, 0, v);
    }
    (o.id, Change::Insert(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer() -> Layer {
        layers::Layers::of(&crate::object::Document::new())
            .get(layers::TEXTS)
            .unwrap()
            .clone()
    }

    #[test]
    fn an_upright_text_stays_on_its_side_when_its_place_turns() {
        use Alignment::*;
        let o = seized_geom::pt(0.0, 0.0);
        let turned = |a: Alignment, angle| a.moved(&seized_geom::Transform::rotate(angle, o));
        // Left of a vertical symbol; the symbol turned counter-clockwise: below it.
        assert_eq!(turned(MiddleRight, 90.0), UpperCentre);
        assert_eq!(turned(MiddleRight, 180.0), MiddleLeft);
        assert_eq!(turned(MiddleRight, 270.0), LowerCentre);
        assert_eq!(turned(UpperRight, 90.0), UpperLeft);
        assert_eq!(turned(MiddleCentre, 90.0), MiddleCentre);
        assert_eq!(turned(BasisLeft, 0.0), BasisLeft);
        let mirror = seized_geom::Transform::mirror(o, seized_geom::pt(0.0, 1.0));
        assert_eq!(MiddleRight.moved(&mirror), MiddleLeft);
        assert_eq!(BasisLeft.moved(&mirror), BasisRight);
    }

    #[test]
    fn a_two_line_text_keeps_its_line_break() {
        // GED-041 acceptance (model): a two-line text has two lines.
        let en = Lang::new("en");
        let (_, Change::Insert(o)) = new_text(
            ObjectId::new(),
            pt(10.0, 20.0),
            [(
                CONTENT_KEY,
                Value::MlText(MlText::single(en.clone(), "Motor\nM1")),
            )],
        ) else {
            panic!()
        };
        let look = TextLook::of(&o, &layer(), &en).unwrap();
        assert_eq!(look.lines, ["Motor", "M1"]);
        assert_eq!(look.size, 3.5, "the layer's size");
        let (_, h) = look.extent();
        assert!((h - (3.5 * LINE_PITCH * 2.0)).abs() < 1e-9, "two pitches");
    }

    fn boxed(content: &str, rules: BoxRules) -> Object {
        let mut o = Object::new(class::TEXT);
        o.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(Shape::Point { at: pt(0.0, 0.0) }),
        );
        for (k, v) in [
            (CONTENT_KEY, Value::Text(content.into())),
            (SIZE_KEY, Value::Coord(2.0)),
            (BOX_ACTIVE_KEY, Value::Bool(true)),
            (BOX_WIDTH_KEY, Value::Coord(rules.width)),
            (BOX_HEIGHT_KEY, Value::Coord(rules.height)),
            (WIDTH_FIXED_KEY, Value::Bool(rules.width_fixed)),
            (HEIGHT_FIXED_KEY, Value::Bool(rules.height_fixed)),
            (FITTING_KEY, Value::Bool(rules.fitting)),
        ] {
            o.props.insert_raw(k, 0, v);
        }
        o
    }

    #[test]
    fn a_fixed_width_wraps_at_blanks_and_splits_long_words() {
        // GED-055: 2 mm text, 0.6 x 2 = 1.2 mm a character: 12 mm hold 10 characters.
        let r = BoxRules {
            width: 12.0,
            height: 0.0,
            width_fixed: true,
            ..Default::default()
        };
        assert_eq!(
            r.layout("Motor M1 drives the conveyor", 2.0),
            ["Motor M1", "drives the", "conveyor"]
        );
        assert_eq!(r.layout("Overtemperature", 2.0), ["Overtemper", "ature"]);
        // DEV-054 acceptance: with "never hyphenate" the long word overflows.
        let whole = BoxRules {
            never_hyphenate: true,
            ..r
        };
        assert_eq!(
            whole.layout("An Overtemperature alarm", 2.0),
            ["An", "Overtemperature", "alarm"]
        );
        let unbroken = BoxRules {
            remove_breaks: true,
            ..Default::default()
        };
        assert_eq!(unbroken.layout("Motor  \n M1", 2.0), ["Motor  M1"]);
        assert_eq!(r.layout("A\nB", 2.0), ["A", "B"], "user breaks stay");
        // TRN-009 AC: a translation wraps at its separator suggestion, which is not drawn.
        assert_eq!(
            r.layout("Tacho\u{200B}meterscale", 2.0),
            ["Tacho", "meterscale"]
        );
        assert_eq!(r.layout("Tachometerscale", 2.0), ["Tachometer", "scale"]);
        assert_eq!(r.layout("Tacho\u{200B}met", 2.0), ["Tachomet"]);
        assert_eq!(BoxRules::default().layout("Ta\u{200B}cho", 2.0), ["Tacho"]);
        let h = BoxRules {
            height_fixed: true,
            ..Default::default()
        };
        assert_eq!(
            h.layout("Motor  \n M1", 2.0),
            ["Motor  M1"],
            "a fixed height turns breaks into blanks, dropping those before them"
        );
    }

    #[test]
    fn the_alignment_box_is_placed_by_the_alignment_and_holds_the_text() {
        let en = Lang::new("en");
        let mut o = boxed(
            "AB",
            BoxRules {
                width: 40.0,
                height: 10.0,
                ..Default::default()
            },
        );
        o.props
            .insert_raw(ALIGNMENT_KEY, 0, Value::Int(Alignment::UpperRight.code()));
        let look = TextLook::of(&o, &layer(), &en).unwrap();
        let b = look.bounds();
        assert!((b.min.x + 40.0).abs() < 1e-9 && (b.min.y + 10.0).abs() < 1e-9);
        assert!(
            b.max.x.abs() < 1e-9 && b.max.y.abs() < 1e-9,
            "the point is the box's"
        );
        // Upper right: the line hangs from the box's top, flush right.
        let top = look.line_tops(&[2.4])[0];
        assert!((top.x + 2.4).abs() < 1e-9 && top.y.abs() < 1e-9, "{top:?}");
    }

    #[test]
    fn fitting_shrinks_an_eligible_text_into_its_box_and_never_grows_it() {
        // GED-010 acceptance: a text too large for its box gets the size that fits; one that
        // fits, or lacks a setting, keeps its size.
        let en = Lang::new("en");
        let all = BoxRules {
            width: 12.0,
            height: 4.0,
            width_fixed: true,
            height_fixed: true,
            fitting: true,
            ..Default::default()
        };
        let long = boxed("Motor M1 drives the conveyor", all);
        let size = fitted_size(&long, &layer(), &en).expect("too large");
        assert!(size < 2.0);
        let mut fitted = long.clone();
        fitted.props.insert_raw(SIZE_KEY, 0, Value::Coord(size));
        let look = TextLook::of(&fitted, &layer(), &en).unwrap();
        let (w, h) = look.extent();
        assert!(w <= 12.0 && h <= 4.0, "{w} x {h} in 12 x 4");
        assert_eq!(fitted_size(&fitted, &layer(), &en), None, "fits now");
        assert_eq!(
            fitted_size(&boxed("M1", all), &layer(), &en),
            None,
            "fits already: not enlarged"
        );
        let no_fitting = BoxRules {
            fitting: false,
            ..all
        };
        assert_eq!(
            fitted_size(
                &boxed("Motor M1 drives the conveyor", no_fitting),
                &layer(),
                &en
            ),
            None
        );
    }

    #[test]
    fn texts_scale_with_their_font_size_turn_and_stay_readable_when_mirrored() {
        // GED-029: scaling a text scales its font size; rotating turns it; mirroring
        // mirrors where the text lies, not its letters.
        use seized_geom::Transform;
        let mut o = boxed(
            "AB",
            BoxRules {
                width: 10.0,
                height: 5.0,
                ..Default::default()
            },
        );
        o.props.insert_raw(SIZE_KEY, 0, Value::Coord(3.5));
        let get = |props: &[(&str, Value)], k: &str| {
            props
                .iter()
                .find(|(key, _)| *key == k)
                .map(|(_, v)| v.clone())
        };
        let scaled = transform_props(&o, &layer(), &Transform::scale(2.0, pt(5.0, 5.0)));
        assert_eq!(get(&scaled, SIZE_KEY), Some(Value::Coord(7.0)));
        assert_eq!(get(&scaled, BOX_WIDTH_KEY), Some(Value::Coord(20.0)));
        assert_eq!(get(&scaled, ANGLE_KEY), None);
        let turned = transform_props(&o, &layer(), &Transform::rotate(90.0, pt(5.0, 5.0)));
        assert_eq!(get(&turned, ANGLE_KEY), Some(Value::Dec(90.0)));
        assert_eq!(get(&turned, SIZE_KEY), None);
        assert!(
            transform_props(&o, &layer(), &Transform::translate(pt(3.0, 4.0))).is_empty(),
            "a move changes only the insertion point"
        );
        // Mirrored about a vertical axis: still reading left to right, extending leftwards.
        let mirrored = transform_props(
            &o,
            &layer(),
            &Transform::mirror(pt(0.0, 0.0), pt(0.0, 10.0)),
        );
        assert_eq!(get(&mirrored, ANGLE_KEY), None, "angle stays 0");
        assert_eq!(
            get(&mirrored, ALIGNMENT_KEY),
            Some(Value::Int(Alignment::LowerRight.code()))
        );
        // About a horizontal axis: the block flips below the insertion point.
        let flipped = transform_props(
            &o,
            &layer(),
            &Transform::mirror(pt(0.0, 0.0), pt(10.0, 0.0)),
        );
        assert_eq!(get(&flipped, ANGLE_KEY), None);
        assert_eq!(
            get(&flipped, ALIGNMENT_KEY),
            Some(Value::Int(Alignment::UpperLeft.code()))
        );
    }

    #[test]
    fn a_special_text_shows_its_page_or_project_property_as_it_is_now() {
        // GED-009: special texts show a page or project property and follow it.
        let mut doc = crate::object::Document::new();
        let project = Object::new(class::PROJECT);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(project.id);
        page.props
            .insert_raw("page_description", 0, Value::Text("Motor M1".into()));
        let mut o = Object::new(class::TEXT);
        o.parent = Some(page.id);
        o.props.insert_raw(
            SPECIAL_KEY,
            0,
            Value::Text(Special::Page("page_description".into()).encode()),
        );
        let (project_id, page_id) = (project.id, page.id);
        doc.insert(project);
        doc.insert(page);
        let f = crate::value::DisplayFormat {
            lang: Lang::new("en"),
            source: Lang::new("en"),
            date_time: Default::default(),
            unit_blank: false,
            units: Default::default(),
        };
        let s = Special::of(&o).unwrap();
        assert_eq!(
            s.content(&doc, &o, project_id, &f, &Default::default()),
            "Motor M1"
        );
        doc.get_mut(page_id).unwrap().props.insert_raw(
            "page_description",
            0,
            Value::Text("Pump P2".into()),
        );
        assert_eq!(
            s.content(&doc, &o, project_id, &f, &Default::default()),
            "Pump P2",
            "follows"
        );
        let p = Special::Project("project_name".into());
        assert_eq!(
            p.content(&doc, &o, project_id, &f, &Default::default()),
            "",
            "no value: empty"
        );
        assert_eq!(
            Special::of(&o).map(|s| s.encode()).as_deref(),
            Some("page:page_description")
        );
        assert_eq!(
            layers::Layers::of(&doc).of_element(&o).id,
            layers::SPECIAL_PAGE,
            "its own layer"
        );
    }

    #[test]
    fn hyperlinks_tell_web_mail_and_file_apart() {
        assert_eq!(
            Link::of("https://example.org/a"),
            Link::Web("https://example.org/a".into())
        );
        assert_eq!(Link::of("mailto:a@b.c"), Link::Mail("a@b.c".into()));
        assert_eq!(
            Link::of("service@plant.example"),
            Link::Mail("service@plant.example".into())
        );
        assert_eq!(Link::of("manual.pdf"), Link::File("manual.pdf".into()));
        assert_eq!(
            Link::of("/docs/a@b.pdf"),
            Link::File("/docs/a@b.pdf".into())
        );
    }

    #[test]
    fn a_slot_takes_the_project_font_where_installed_else_the_company_font() {
        // GED-053: project fonts have priority; a missing one falls back to the company's.
        let mut s = Settings::new(crate::settings::SettingsRegistry::standard());
        let mut installed = |f: &str| f != "Missing Sans";
        assert_eq!(slot_family(&s, 3, &mut installed), None, "built-in");
        s.set(COMPANY_FONTS[2], Value::Text("Company Sans".into()))
            .unwrap();
        assert_eq!(
            slot_family(&s, 3, &mut installed).as_deref(),
            Some("Company Sans")
        );
        s.set(PROJECT_FONTS[2], Value::Text("Project Serif".into()))
            .unwrap();
        assert_eq!(
            slot_family(&s, 3, &mut installed).as_deref(),
            Some("Project Serif")
        );
        assert_eq!(
            slot_family(&s, 2, &mut installed),
            None,
            "other slots unchanged"
        );
        s.set(PROJECT_FONTS[2], Value::Text("Missing Sans".into()))
            .unwrap();
        assert_eq!(
            slot_family(&s, 3, &mut installed).as_deref(),
            Some("Company Sans"),
            "not installed here"
        );
    }

    #[test]
    fn alignment_places_the_block_around_the_insertion_point() {
        let en = Lang::new("en");
        let mut o = Object::new(class::TEXT);
        o.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(Shape::Point { at: pt(0.0, 0.0) }),
        );
        o.props
            .insert_raw(CONTENT_KEY, 0, Value::Text("ABCD".into()));
        o.props
            .insert_raw(ALIGNMENT_KEY, 0, Value::Int(Alignment::UpperRight.code()));
        let look = TextLook::of(&o, &layer(), &en).unwrap();
        let b = look.bounds();
        assert!(
            b.max.x.abs() < 1e-9 && b.max.y.abs() < 1e-9,
            "the point is upper right"
        );
        o.props.insert_raw(ANGLE_KEY, 0, Value::Dec(90.0));
        let turned = TextLook::of(&o, &layer(), &en).unwrap().bounds();
        assert!(turned.width() < turned.height(), "turned upright");
        assert_eq!(Alignment::MiddleCentre.horizontal(), 0.5);
    }
}

#[cfg(test)]
mod link_value_tests {
    use super::link_in_value;

    #[test]
    fn property_values_that_are_hyperlinks_are_recognised() {
        // GED-045: a property value that is a hyperlink becomes one when placed.
        assert_eq!(
            link_in_value("https://example.com/a.pdf").as_deref(),
            Some("https://example.com/a.pdf")
        );
        assert_eq!(
            link_in_value(" mailto:me@example.com ").as_deref(),
            Some("mailto:me@example.com")
        );
        assert_eq!(
            link_in_value("www.example.com").as_deref(),
            Some("https://www.example.com")
        );
        for no in [
            "",
            "K1",
            "24 V",
            "see https://x.y",
            "://x",
            "www.",
            "C:/data/a.pdf",
        ] {
            assert_eq!(link_in_value(no), None, "{no}");
        }
    }
}
