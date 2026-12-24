//! Form UIs (T11.7, ADR-0177; spec ECC-024, ECU-005, ECU-025, ECU-039, ECU-040, ECU-045): the
//! element tree of a class's form UI document, its pages inherited down the classes, and
//! what the attributes evaluate to on the component a page is shown for. The XML is read by
//! `seized_io::config_form_ui`.

use crate::command::Change;
use crate::config_component::{self as cc, Datum};
use crate::config_formula as cf;
use crate::object::{Document, ObjectId};
use crate::value::Value;

/// A class's form UI document, the XML text.
pub const FORM_UI_KEY: &str = "config_class.form_ui";

/// A form UI document: its pages in document order, and the pop-ups other pages open.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Uis {
    pub forms: Vec<Form>,
    pub popups: Vec<Popup>,
}

/// A pop-up a page opens by id (ECU-008 to ECU-010).
#[derive(Debug, Clone, PartialEq)]
pub enum Popup {
    /// ECU-008: an icon, a text, and the buttons shown with what each runs.
    Message {
        id: String,
        title: String,
        icon: Option<MessageIcon>,
        /// Literal, or a formula with `=`.
        text: String,
        buttons: Vec<(Button, Option<Event>)>,
        line: u32,
    },
    /// ECU-009: where the chooser starts, its masks, what OK runs (the chosen file's absolute
    /// path appended to its arguments) and what Cancel runs.
    FileSelection {
        id: String,
        title: String,
        folder: Option<String>,
        masks: Vec<String>,
        ok: Option<Event>,
        cancel: Option<Event>,
        line: u32,
    },
    /// ECU-010: a page in a pop-up window.
    Content(Form),
}

impl Popup {
    pub fn id(&self) -> &str {
        match self {
            Popup::Message { id, .. } | Popup::FileSelection { id, .. } => id,
            Popup::Content(f) => &f.id,
        }
    }
}

/// A message form's icon (ECU-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageIcon {
    Question,
    Information,
    Warning,
    Error,
}

/// A pop-up's button (ECU-008, ECU-009), in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Button {
    Yes,
    No,
    Ok,
    Cancel,
}

/// A `performEvent` (ECU-026): an action or command and its argument list.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub name: String,
    pub arguments: String,
}

/// One page (ECU-006).
#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub id: String,
    /// Text, or a formula with a leading `=`.
    pub title: String,
    pub readonly: Option<String>,
    pub visible: String,
    pub children: Vec<Element>,
    /// Its line in its document (ECU-004).
    pub line: u32,
    /// The class whose document defines it, once the pages are gathered (ECU-040).
    pub class: Option<ObjectId>,
    /// ECU-006: the page list's image, the background colour (`r,g,b`), and whether its
    /// formulas keep their values until the page is refreshed.
    pub img: Option<String>,
    pub bcolor: Option<String>,
    pub lazy: bool,
}

/// A tab of a tabbed pane (ECU-007).
#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    /// Text, or a formula with `=`; evaluated once, when the pane is first built.
    pub title: String,
    pub readonly: Option<String>,
    pub children: Vec<Element>,
    /// What entering it runs, in order (ECU-007, ECU-026).
    pub on_enter: Vec<Event>,
    pub line: u32,
}

/// The tabs of a pane: written out, or one per item of a loop's list (ECU-007, ECU-027).
#[derive(Debug, Clone, PartialEq)]
pub enum Tabs {
    Static(Tab),
    Loop {
        receiver: String,
        /// The name the item is bound to in the tabs' formulas.
        variable: Option<String>,
        tabs: Vec<Tab>,
    },
}

/// What an input edits (ECU-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    Text,
    Check,
    Combo,
    Radio,
    Password,
    Toggle,
}

/// What a progress bar shows (ECU-017).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressKind {
    /// The bar and the percentage.
    Both,
    /// The bar alone.
    Graphic,
    /// The percentage alone (the default).
    Text,
}

/// A length of the size attributes: characters (the text height for a height) or pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    Chars(f32),
    Px(f32),
}

impl Length {
    /// In pixels, a character being `unit` pixels.
    pub fn px(self, unit: f32) -> f32 {
        match self {
            Length::Chars(n) => n * unit,
            Length::Px(n) => n,
        }
    }
}

/// One direction of the size attributes (`hSize`, `hSizeMin`, `hSizeMax` and their `Px`
/// forms, which win over the forms in characters).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Extent {
    pub size: Option<Length>,
    pub min: Option<Length>,
    pub max: Option<Length>,
}

impl Extent {
    /// The length of an element that would take `natural` pixels by itself, a character being
    /// `unit` pixels: its fixed size when given, kept within the limits; a minimum wins over
    /// a smaller maximum.
    pub fn of(&self, natural: f32, unit: f32) -> f32 {
        let mut v = self.size.map_or(natural, |l| l.px(unit));
        if let Some(max) = self.max {
            v = v.min(max.px(unit));
        }
        if let Some(min) = self.min {
            v = v.max(min.px(unit));
        }
        v.max(0.0)
    }

    pub fn is_set(&self) -> bool {
        *self != Extent::default()
    }
}

/// An element's size attributes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: Extent,
    pub height: Extent,
}

/// The appearance attributes an element keeps (ECU-018): font (`name-style-size`), text and
/// background colours (`r,g,b`), as written, and its size.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Look {
    pub font: Option<String>,
    pub fcolor: Option<String>,
    pub bcolor: Option<String>,
    pub size: Size,
}

/// A font attribute read (ECU-018): `name-style-size`, or a style alone.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Font {
    pub name: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub size: Option<f32>,
}

/// Font attribute `text` (ECU-018): `name-style-size` with style regular, bold or italic, or
/// the style alone (the system font and size).
pub fn font(text: &str) -> Result<Font, String> {
    let style = |s: &str| match s.trim().to_ascii_lowercase().as_str() {
        "regular" => Some((false, false)),
        "bold" => Some((true, false)),
        "italic" => Some((false, true)),
        "bolditalic" | "bold italic" => Some((true, true)),
        _ => None,
    };
    let bad = || format!("{text} is no font: name-style-size, style regular, bold or italic");
    if let Some((bold, italic)) = style(text) {
        return Ok(Font {
            bold,
            italic,
            ..Font::default()
        });
    }
    let parts: Vec<&str> = text.rsplitn(3, '-').collect();
    let [size, s, name] = parts.as_slice() else {
        return Err(bad());
    };
    let (bold, italic) = style(s).ok_or_else(bad)?;
    Ok(Font {
        name: Some(name.trim().to_string()).filter(|n| !n.is_empty()),
        bold,
        italic,
        size: Some(size.trim().parse().map_err(|_| bad())?),
    })
}

/// An element of a page. Attributes that may be calculated are kept as written and
/// evaluated when the page is built.
#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    /// ECU-011.
    Group {
        title: String,
        twistie: bool,
        expanded: bool,
        readonly: Option<String>,
        visible: String,
        look: Look,
        children: Vec<Element>,
        line: u32,
    },
    /// ECU-012.
    Line {
        readonly: Option<String>,
        visible: String,
        children: Vec<Element>,
        line: u32,
    },
    /// ECU-007.
    TabbedPane {
        readonly: Option<String>,
        tabs: Vec<Tabs>,
        line: u32,
    },
    /// ECU-012: a space in pixels.
    Gap { px: f32, line: u32 },
    /// ECU-013: `text` is a formula without `=`; the content is literal.
    Label {
        text: Text,
        visible: String,
        /// Alignment, wrapping and scrolling (`left`, `multi center`, `wrap vertical`, …).
        style: Option<String>,
        /// A formula to what Alt+click goes to.
        link: Option<String>,
        /// ECU-033: the page a click opens (a `link` child).
        nav: Option<Nav>,
        tooltip: Option<Tooltip>,
        look: Look,
        line: u32,
    },
    /// ECU-014, ECU-015.
    Input {
        id: String,
        kind: InputKind,
        receiver: String,
        /// Choices of a combo or radio group: formulas separated by commas, each a
        /// `Pair{displayed, stored}` or a plain value (stored as shown).
        values: Option<String>,
        /// The receiver object's field read, and the one written (`key` when not given).
        key: Option<String>,
        write: Option<String>,
        /// A combo that takes typed values besides its list; one that picks its only value.
        editable: bool,
        autoselect: bool,
        /// Text: multi-line and alignment; radio: horizontal or vertical.
        style: Option<String>,
        /// A toggle's caption and image (an image formula).
        text: Option<String>,
        img: Option<String>,
        /// The rows a combo's list shows before it scrolls.
        visible_items: Option<u32>,
        link: Option<String>,
        readonly: Option<String>,
        visible: String,
        /// ECU-041: the checks of what is typed.
        validators: Box<Validators>,
        tooltip: Option<Tooltip>,
        look: Look,
        line: u32,
    },
    /// ECU-019: a grid of cells with column and row settings.
    Table(Box<Table>),
    /// ECU-020: one row per item of a list.
    PureTable(Box<PureTable>),
    /// ECU-017.
    ProgressBar {
        kind: ProgressKind,
        visible: String,
        look: Look,
        line: u32,
    },
    /// ECU-025.
    Action {
        id: String,
        name: String,
        arguments: String,
        button: bool,
        text: Text,
        /// The image before the caption: an image formula, or the action image when none is
        /// given; not shown at all with `showIcon="false"`.
        img: Option<String>,
        show_icon: bool,
        /// Whether its caption follows the model, or keeps its text until the page is
        /// refreshed.
        refresh: bool,
        readonly: Option<String>,
        visible: String,
        tooltip: Option<Tooltip>,
        look: Look,
        line: u32,
    },
    /// ECU-032: opening a form page or a web page.
    Open(Box<Open>),
    /// ECU-036: a web page.
    Browser {
        url: String,
        readonly: Option<String>,
        visible: String,
        look: Look,
        line: u32,
    },
    /// ECU-037: a new mail in the user's mail client.
    Mailto(Box<Mailto>),
    /// ECU-023: an image file or image object, with its transformations.
    Img {
        /// A formula: a quoted path, an image value or an image object.
        src: String,
        tooltip: Option<Tooltip>,
        visible: String,
        line: u32,
    },
    /// ECU-024: part of the project as an expandable tree.
    Tree(Box<Tree>),
    /// ECU-027: its children once per item of a list.
    Loop {
        receiver: String,
        variable: Option<String>,
        children: Vec<Element>,
        line: u32,
    },
    /// ECU-028: the label or input of the first case matching its receiver, else the default.
    Switch(Box<Switch>),
    /// ECU-029: instantiating library components on a placeholder.
    Instantiation(Box<Instantiation>),
    /// ECU-030: another page embedded for a component, with management buttons.
    Include {
        reference: String,
        receiver: String,
        /// The buttons shown (`DELETE`, `MOVE`).
        buttons: Vec<IncludeButton>,
        readonly: Option<String>,
        visible: String,
        line: u32,
    },
}

/// A project tree (ECU-024).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tree {
    /// The root component.
    pub root: String,
    /// A node's children (a list of components), with the node bound as `node`; none:
    /// its subordinate components.
    pub children: Option<String>,
    /// A node's label; none: its name.
    pub name: Option<String>,
    /// A node's icon (an image formula).
    pub icon: Option<String>,
    /// Run when a node is clicked, with the node bound as `node`.
    pub on_click: Vec<Event>,
    pub look: Look,
    pub visible: String,
    pub line: u32,
}

/// A switch (ECU-028).
#[derive(Debug, Clone, PartialEq)]
pub struct Switch {
    pub receiver: String,
    /// Each case's `on` and its element (none: an empty cell).
    pub cases: Vec<(String, Option<Element>)>,
    pub default: Option<Element>,
    pub line: u32,
}

/// How an instantiation is offered (ECU-029).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstantiationKind {
    Link,
    Button,
    /// Instantiates when an entry is chosen.
    Combo,
    /// Chosen in the list, instantiated by the link.
    ComboLink,
    /// Chosen in the list, instantiated by the button.
    ComboButton,
}

impl InstantiationKind {
    /// The kind `type` names.
    pub fn of(text: &str) -> Option<Self> {
        match text.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["link"] => Some(Self::Link),
            ["button"] => Some(Self::Button),
            ["combo"] => Some(Self::Combo),
            ["combo", "link"] => Some(Self::ComboLink),
            ["combo", "button"] => Some(Self::ComboButton),
            _ => None,
        }
    }

    /// Whether it shows a list of the candidates.
    pub fn has_list(self) -> bool {
        matches!(self, Self::Combo | Self::ComboLink | Self::ComboButton)
    }
}

/// An instantiation (ECU-029).
#[derive(Debug, Clone, PartialEq)]
pub struct Instantiation {
    /// The placeholder: its name on the page's component, or a list of a component and a
    /// placeholder name.
    pub receiver: String,
    pub kind: InstantiationKind,
    /// The new instance's name, evaluated on the component the placeholder belongs to.
    pub name: Option<String>,
    pub text: Option<String>,
    pub readonly: Option<String>,
    pub visible: String,
    /// Always ask with the selection dialog (link and button).
    pub always_show_dialog: bool,
    /// Whether the lists are filled when the page opens, their first entry chosen, instead
    /// of when they are opened.
    pub prefetch: bool,
    /// The image before the caption (an image formula).
    pub img: Option<String>,
    /// The rows the list shows before it scrolls.
    pub visible_items: Option<u32>,
    pub look: Look,
    pub tooltip: Option<Tooltip>,
    pub line: u32,
}

/// A tooltip (ECU-038): text, or a form page shown in a window of its own.
#[derive(Debug, Clone, PartialEq)]
pub enum Tooltip {
    /// Text, or a formula with a leading `=`.
    Text(String),
    /// Page `page` of the component with absolute name `component` (none: the page's own).
    Page {
        component: Option<String>,
        page: String,
        window: TipFrame,
    },
}

/// The window of a page tooltip (ECU-038): whether the user may move and resize it, whether
/// its menu with Move and Resize is shown, and its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TipFrame {
    pub movable: bool,
    pub resizable: bool,
    pub menu: bool,
    pub size: Size,
}

impl Default for TipFrame {
    fn default() -> Self {
        TipFrame {
            movable: true,
            resizable: true,
            menu: true,
            size: Size::default(),
        }
    }
}

impl Tooltip {
    /// The tooltip a `tooltip` attribute gives: `AbsoluteComponentPath#Page:pageId` (the
    /// path may be left out) for a page, else text.
    pub fn of_attribute(text: &str) -> Tooltip {
        match text.split_once("#Page:") {
            Some((component, page)) => Tooltip::Page {
                component: Some(component.trim())
                    .filter(|c| !c.is_empty())
                    .map(str::to_string),
                page: page.trim().to_string(),
                window: TipFrame::default(),
            },
            None => Tooltip::Text(text.to_string()),
        }
    }
}

/// A page to open (ECU-033: a `link` child).
#[derive(Debug, Clone, PartialEq)]
pub struct Nav {
    pub receiver: String,
    pub reference: String,
}

/// How an `open` is shown (ECU-032).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenKind {
    Link,
    Button,
    /// A label opening on a double click.
    DoubleClick,
}

/// When a dialog's command runs (ECU-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandEvent {
    Before,
    BeforeBuild,
    After,
    Closed,
    Ok,
    Cancel,
    Yes,
    No,
    DoubleClick,
}

impl CommandEvent {
    pub fn of(text: &str) -> Option<Self> {
        Some(match text.trim().to_ascii_lowercase().as_str() {
            "before" => Self::Before,
            "beforebuild" => Self::BeforeBuild,
            "after" => Self::After,
            "closed" => Self::Closed,
            "ok" => Self::Ok,
            "cancel" => Self::Cancel,
            "yes" => Self::Yes,
            "no" => Self::No,
            "doubleclick" => Self::DoubleClick,
            _ => return None,
        })
    }

    /// The event a dialog button runs.
    pub fn of_button(b: Button) -> Self {
        match b {
            Button::Ok => Self::Ok,
            Button::Cancel => Self::Cancel,
            Button::Yes => Self::Yes,
            Button::No => Self::No,
        }
    }
}

/// A command run at an event of an `open` or its dialog (ECU-034).
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub event: CommandEvent,
    pub action: Event,
}

/// The modal dialog an `open` shows its page in (ECU-034).
#[derive(Debug, Clone, PartialEq)]
pub struct Dialog {
    /// Text, or a formula with a leading `=`.
    pub title: Option<String>,
    pub buttons: Vec<Button>,
    pub commands: Vec<Command>,
    pub size: Size,
    /// When false, the page opens as it does without a dialog.
    pub visible: String,
}

/// An `open` (ECU-032).
#[derive(Debug, Clone, PartialEq)]
pub struct Open {
    /// A page id or a URL; text, or a formula with a leading `=`.
    pub reference: String,
    pub receiver: String,
    pub kind: OpenKind,
    /// The caption: the `text` attribute and the content, joined with a blank.
    pub text: Option<String>,
    pub content: String,
    /// The image before the caption (an image formula).
    pub img: Option<String>,
    pub look: Look,
    pub readonly: Option<String>,
    pub visible: String,
    pub tooltip: Option<Tooltip>,
    pub dialog: Option<Dialog>,
    /// Commands run before navigating, without a dialog.
    pub commands: Vec<Command>,
    pub line: u32,
}

/// A `mailto` (ECU-037): each field text or a formula with a leading `=`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mailto {
    pub to: Option<String>,
    pub cc: Option<String>,
    pub bcc: Option<String>,
    pub subject: Option<String>,
    pub body: Option<String>,
    pub text: Option<String>,
    pub button: bool,
    pub img: Option<String>,
    pub look: Look,
    pub readonly: Option<String>,
    pub visible: String,
    pub tooltip: Option<Tooltip>,
    pub line: u32,
}

/// The `mailto:` URL of a new mail (ECU-037), its fields percent-encoded.
pub fn mailto_url(to: &str, cc: &str, bcc: &str, subject: &str, body: &str) -> String {
    let enc = |s: &str| {
        let mut out = String::new();
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'@' => {
                    out.push(b as char)
                }
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    };
    let to = to
        .split([',', ';'])
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(enc)
        .collect::<Vec<_>>()
        .join(",");
    let query: Vec<String> = [
        ("cc", cc),
        ("bcc", bcc),
        ("subject", subject),
        ("body", body),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(k, v)| format!("{k}={}", enc(v)))
    .collect();
    if query.is_empty() {
        format!("mailto:{to}")
    } else {
        format!("mailto:{to}?{}", query.join("&"))
    }
}

/// Whether reference `r` of an `open` is a web page rather than a page id (ECU-032).
pub fn is_url(r: &str) -> bool {
    let r = r.trim().to_ascii_lowercase();
    r.starts_with("http://") || r.starts_with("https://") || r.starts_with("www.")
}

/// A caption with its Alt mnemonic (ECU-035): the text shown, without the `&` that marks the
/// character after it (`&&` is an ampersand), and that character's index in it.
pub fn mnemonic(caption: &str) -> (String, Option<usize>) {
    let mut out = String::new();
    let mut at = None;
    let mut chars = caption.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            match chars.peek() {
                Some('&') => {
                    chars.next();
                    out.push('&');
                }
                Some(_) if at.is_none() => at = Some(out.chars().count()),
                _ => {}
            }
        } else {
            out.push(c);
        }
    }
    (out, at)
}

/// A management button of an embedded page (ECU-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncludeButton {
    /// Removes the embedded component.
    Delete,
    /// Moves it to another placeholder of its owner.
    Move,
}

impl IncludeButton {
    /// The buttons `showButtons` names, separated by `|`.
    pub fn parse(text: &str) -> Result<Vec<IncludeButton>, String> {
        text.split('|')
            .map(str::trim)
            .filter(|b| !b.is_empty())
            .map(|b| match b.to_ascii_uppercase().as_str() {
                "DELETE" => Ok(IncludeButton::Delete),
                "MOVE" => Ok(IncludeButton::Move),
                _ => Err(format!("{b} is no include button (DELETE, MOVE)")),
            })
            .collect()
    }
}

impl Element {
    /// Its line in its document (ECU-004).
    pub fn line(&self) -> u32 {
        match self {
            Element::Table(t) => t.line,
            Element::PureTable(t) => t.line,
            Element::Tree(t) => t.line,
            Element::Switch(s) => s.line,
            Element::Instantiation(i) => i.line,
            Element::Open(o) => o.line,
            Element::Mailto(m) => m.line,
            Element::Group { line, .. }
            | Element::TabbedPane { line, .. }
            | Element::Line { line, .. }
            | Element::Gap { line, .. }
            | Element::Label { line, .. }
            | Element::Input { line, .. }
            | Element::ProgressBar { line, .. }
            | Element::Action { line, .. }
            | Element::Img { line, .. }
            | Element::Loop { line, .. }
            | Element::Include { line, .. }
            | Element::Browser { line, .. } => *line,
        }
    }
}

/// Settings of one or more columns of a static table (ECU-019): a `colGroup`'s or a `col`'s,
/// the latter overriding the former.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ColSpec {
    /// How many columns the settings apply to.
    pub span: u32,
    /// Pixels (`120`), a percentage of the table (`25%`) or a share (`3*`).
    pub width: Option<String>,
    pub align: Option<String>,
    pub valign: Option<String>,
    pub bcolor: Option<String>,
    pub readonly: Option<String>,
}

/// A `colGroup` with its `col`s (ECU-019).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ColGroup {
    pub spec: ColSpec,
    pub cols: Vec<ColSpec>,
}

/// A row's settings (ECU-019), a `row` overriding its `rowGroup`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RowSpec {
    pub height: Option<f32>,
    pub readonly: Option<String>,
}

/// A static table's cell (ECU-019).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Td {
    pub align: Option<String>,
    pub valign: Option<String>,
    pub bcolor: Option<String>,
    /// Constants or formulas.
    pub colspan: Option<String>,
    pub rowspan: Option<String>,
    pub readonly: Option<String>,
    pub visible: String,
    pub children: Vec<Element>,
    pub line: u32,
}

/// What fills a static table's cells, in order (ECU-019, ECU-027).
#[derive(Debug, Clone, PartialEq)]
pub enum Cells {
    Td(Td),
    /// Each item of the list emits the cells again, the item bound to `variable`.
    Loop {
        receiver: String,
        variable: Option<String>,
        cells: Vec<Cells>,
    },
    /// The cells of page `reference` of the component `receiver` gives.
    Include {
        reference: String,
        receiver: String,
        readonly: Option<String>,
        visible: String,
    },
}

/// The cells a page gives a table that includes it (ECU-019): those of its tables, in order.
pub fn page_cells(children: &[Element]) -> Vec<Cells> {
    children
        .iter()
        .flat_map(|e| match e {
            Element::Table(t) => t.cells.clone(),
            Element::Loop {
                receiver,
                variable,
                children,
                ..
            } => vec![Cells::Loop {
                receiver: receiver.clone(),
                variable: variable.clone(),
                cells: page_cells(children),
            }],
            _ => Vec::new(),
        })
        .collect()
}

/// A static table (ECU-019).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    /// A constant or a formula.
    pub columns: String,
    /// Pixels or a percentage of the available width.
    pub width: Option<String>,
    pub align: Option<String>,
    pub border: Option<String>,
    pub bocolor: Option<String>,
    pub cell_padding: Option<String>,
    pub cell_spacing: Option<String>,
    pub readonly: Option<String>,
    pub visible: String,
    pub colgroups: Vec<ColGroup>,
    /// The rows' settings in order, each `row` with its group's settings under its own.
    pub rows: Vec<RowSpec>,
    pub cells: Vec<Cells>,
    pub line: u32,
}

/// A data table's column (ECU-021).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DataColumn {
    pub heading: String,
    pub visible: String,
    pub readonly: Option<String>,
    /// The width the column starts with and the limits the user's own stays in.
    pub width: Extent,
    /// Shown over the column's cells: text, or a page as `Path#Page:id`.
    pub tooltip: Option<Tooltip>,
    /// Where the column's selection is stored, and what is stored per selected row.
    pub selection_receiver: Option<String>,
    pub selection_value: Option<String>,
    /// The cell content: a label, input, image, action or switch.
    pub children: Vec<Element>,
    /// What a double-click on a row runs (`command event="doubleclick"`).
    pub double_click: Option<Event>,
}

/// A data table's predefined filter of one column (ECU-022).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ColumnFilter {
    /// A drop-down of the column's distinct values instead of free text.
    pub combo: bool,
    /// The predefined filter: `*` and `?` wildcards, `<` ending the match.
    pub filter: String,
    pub case_sensitive: bool,
    /// The drop-down's values as check boxes.
    pub multi: bool,
}

/// The width or height of a data table (ECU-020).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Span {
    /// As its content or its surroundings ask.
    #[default]
    Natural,
    Px(f32),
    /// The room the page has (`fitToForm`, `fillForm`), within limits in pixels.
    Fill {
        min: Option<f32>,
        max: Option<f32>,
    },
}

impl Span {
    /// The pixels taken, with `natural` by itself and `room` on the page.
    pub fn of(self, natural: f32, room: f32) -> f32 {
        match self {
            Span::Natural => natural,
            Span::Px(p) => p,
            Span::Fill { min, max } => {
                let v = max.map_or(room, |m| room.min(m));
                min.map_or(v, |m| v.max(m))
            }
        }
    }
}

/// The number of rows a data table shows at once (ECU-020) of the `rows` it has: as many as
/// `rows` asks for, kept within `rowsMin` (never below 3) and `rowsMax`; none when no
/// attribute says.
pub fn shown_rows(t: &PureTable, rows: usize) -> Option<u32> {
    if t.rows.is_none() && t.rows_min.is_none() && t.rows_max.is_none() {
        return None;
    }
    let n = t.rows.unwrap_or(rows as u32);
    let n = t.rows_max.map_or(n, |m| n.min(m));
    Some(n.max(t.rows_min.unwrap_or(3)).max(3))
}

/// A data table (ECU-020).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PureTable {
    pub id: String,
    /// A formula giving the list, one row per item.
    pub receiver: String,
    /// The name each row's item is bound to in the columns' formulas.
    pub variable: Option<String>,
    pub columns: Vec<DataColumn>,
    /// One per column, in column order; none: no restriction.
    pub filters: Vec<ColumnFilter>,
    /// Cells are selected one by one instead of whole rows.
    pub cell_selection: bool,
    /// Rows shown before scrolling, at least (never below 3) and at most.
    pub rows: Option<u32>,
    pub rows_min: Option<u32>,
    pub rows_max: Option<u32>,
    pub width: Span,
    pub height: Span,
    /// How many columns stay in place at either edge while the others scroll, and how many
    /// of the others are shown at once.
    pub freeze_left: usize,
    pub freeze_right: usize,
    pub columns_max: Option<usize>,
    pub readonly: Option<String>,
    pub visible: String,
    pub line: u32,
}

/// Whether `text` matches column filter `pattern` (ECU-022): `*` any run of characters, `?`
/// one; the text may go on after the pattern unless the pattern ends with `<`. An empty
/// pattern matches everything.
pub fn filter_matches(pattern: &str, text: &str, case_sensitive: bool) -> bool {
    let (p, t) = if case_sensitive {
        (pattern.to_string(), text.to_string())
    } else {
        (pattern.to_lowercase(), text.to_lowercase())
    };
    let (p, anchored) = match p.strip_suffix('<') {
        Some(p) => (p.to_string(), true),
        None => (p, false),
    };
    let p: Vec<char> = p.chars().collect();
    let t: Vec<char> = t.chars().collect();
    // Glob matching by dynamic programming: m[i][j] = p[..i] matches t[..j].
    let mut m = vec![vec![false; t.len() + 1]; p.len() + 1];
    m[0][0] = true;
    for i in 1..=p.len() {
        if p[i - 1] == '*' {
            m[i][0] = m[i - 1][0];
        }
        for j in 1..=t.len() {
            m[i][j] = match p[i - 1] {
                '*' => m[i - 1][j] || m[i][j - 1],
                '?' => m[i - 1][j - 1],
                c => m[i - 1][j - 1] && c == t[j - 1],
            };
        }
    }
    if anchored {
        m[p.len()][t.len()]
    } else {
        (0..=t.len()).any(|j| m[p.len()][j])
    }
}

/// Clipboard text as a spreadsheet writes it (ECU-020): rows by line break, cells by tab, a
/// cell optionally in double quotes with a quote inside written twice.
pub fn clipboard_cells(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut at_start = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if at_start => {
                quoted = true;
                at_start = false;
            }
            '"' if quoted => {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                }
            }
            '\t' if !quoted => {
                row.push(std::mem::take(&mut cell));
                at_start = true;
            }
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                at_start = true;
            }
            c => {
                cell.push(c);
                at_start = false;
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// What pasting `values` into `selected` cells writes (ECU-020): one value goes to every
/// cell; otherwise the values fill the cells in order, as far as they go.
pub fn paste_plan(values: &[String], selected: usize) -> Vec<(usize, String)> {
    match values {
        [] => Vec::new(),
        [one] => (0..selected).map(|k| (k, one.clone())).collect(),
        many => many.iter().take(selected).cloned().enumerate().collect(),
    }
}

/// Column widths of a static table `total` pixels wide (ECU-019): pixels as given, a
/// percentage of the total, shares (`3*`) of what is left, and the columns without a width
/// equal parts of what is left after that.
pub fn column_widths(total: f32, widths: &[Option<String>]) -> Vec<f32> {
    let mut out = vec![0.0f32; widths.len()];
    let mut used = 0.0;
    let mut shares = 0.0;
    let mut free = 0usize;
    for (k, w) in widths.iter().enumerate() {
        match w.as_deref().map(str::trim) {
            Some(w) if w.ends_with('%') => {
                out[k] = total * w.trim_end_matches('%').parse::<f32>().unwrap_or(0.0) / 100.0;
                used += out[k];
            }
            Some(w) if w.ends_with('*') => {
                shares += w
                    .trim_end_matches('*')
                    .parse::<f32>()
                    .unwrap_or(1.0)
                    .max(0.0);
            }
            Some(w) => match w.parse::<f32>() {
                Ok(px) => {
                    out[k] = px;
                    used += px;
                }
                Err(_) => free += 1,
            },
            None => free += 1,
        }
    }
    let rest = (total - used).max(0.0);
    for (k, w) in widths.iter().enumerate() {
        match w.as_deref().map(str::trim) {
            Some(w) if w.ends_with('*') => {
                let s = w
                    .trim_end_matches('*')
                    .parse::<f32>()
                    .unwrap_or(1.0)
                    .max(0.0);
                out[k] = if shares > 0.0 { rest * s / shares } else { 0.0 };
            }
            Some(w) if !w.ends_with('%') && w.parse::<f32>().is_ok() => {}
            Some(w) if w.ends_with('%') => {}
            _ if shares == 0.0 => out[k] = rest / free.max(1) as f32,
            _ => {}
        }
    }
    out
}

/// Where cells with spans `(colspan, rowspan)` go in a grid of `columns` columns (ECU-019):
/// left to right, top to bottom, past places a span above already takes. Their (row, column).
pub fn grid(columns: usize, spans: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let columns = columns.max(1);
    let mut taken: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    let (mut r, mut c) = (0usize, 0usize);
    let mut out = Vec::new();
    for &(cs, rs) in spans {
        let cs = cs.clamp(1, columns);
        // The next free place where the cell fits in its row.
        loop {
            if c + cs > columns {
                r += 1;
                c = 0;
                continue;
            }
            if (c..c + cs).any(|k| taken.contains(&(r, k))) {
                c += 1;
                continue;
            }
            break;
        }
        for dr in 0..rs.max(1) {
            for dc in 0..cs {
                taken.insert((r + dr, c + dc));
            }
        }
        out.push((r, c));
        c += cs;
    }
    out
}

/// Text that is literal (element content) or a formula (a `text` attribute).
#[derive(Debug, Clone, PartialEq)]
pub enum Text {
    Literal(String),
    Formula(String),
}

/// Class `class`'s own form UI document.
pub fn form_ui(doc: &Document, class: ObjectId) -> &str {
    doc.get(class).map_or("", |c| c.text(FORM_UI_KEY))
}

/// Sets class `class`'s form UI document (its XML text).
pub fn set_form_ui(class: ObjectId, xml: &str) -> Change {
    Change::set(class, FORM_UI_KEY, Value::Text(xml.into()))
}

/// The pages shown for project component `instance` (ECU-040): those of its class and its
/// superclasses, the farthest first; a page whose id a nearer class redefines is replaced in
/// place, and a class's new pages follow the inherited ones. `parse` reads a document.
pub fn pages(
    doc: &Document,
    instance: ObjectId,
    parse: impl Fn(&str) -> Result<Uis, String>,
) -> Result<Vec<Form>, String> {
    let i = doc
        .get(instance)
        .filter(|o| o.class == cc::INSTANCE_CLASS)
        .ok_or("Form pages are shown for components of a project")?;
    let class = cc::class_named(doc, i.text(cc::OF_KEY))
        .ok_or_else(|| format!("There is no class {}", i.text(cc::OF_KEY)))?;
    let mut out: Vec<Form> = Vec::new();
    for c in cc::ancestors(doc, class).into_iter().rev() {
        let xml = c.text(FORM_UI_KEY);
        if xml.trim().is_empty() {
            continue;
        }
        let name = crate::config_model::absolute_name(doc, c.id);
        for mut f in parse(xml)
            .map_err(|e| format!("Form UI of {name}: {e}"))?
            .forms
        {
            f.class = Some(c.id);
            match out.iter_mut().find(|o| o.id == f.id) {
                Some(o) => *o = f,
                None => out.push(f),
            }
        }
    }
    Ok(out)
}

/// Pop-up `id` of project component `instance` (ECU-008 to ECU-010): from its class or the
/// nearest superclass that defines it, with that class.
pub fn popup(
    doc: &Document,
    instance: ObjectId,
    id: &str,
    parse: impl Fn(&str) -> Result<Uis, String>,
) -> Result<(Popup, ObjectId), String> {
    let i = doc
        .get(instance)
        .filter(|o| o.class == cc::INSTANCE_CLASS)
        .ok_or("Pop-ups are shown for components of a project")?;
    let class = cc::class_named(doc, i.text(cc::OF_KEY))
        .ok_or_else(|| format!("There is no class {}", i.text(cc::OF_KEY)))?;
    for c in cc::ancestors(doc, class) {
        let xml = c.text(FORM_UI_KEY);
        if xml.trim().is_empty() {
            continue;
        }
        if let Some(p) = parse(xml)?.popups.into_iter().find(|p| p.id() == id) {
            let p = match p {
                Popup::Content(mut f) => {
                    f.class = Some(c.id);
                    Popup::Content(f)
                }
                other => other,
            };
            return Ok((p, c.id));
        }
    }
    Err(format!("There is no pop-up {id}"))
}

/// The key a page is opened under: stable for its id across runs (FNV-1a).
pub fn page_key(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// What a page's formulas see (ECU-027): the component the page is shown for and the loop
/// variables bound around the element.
#[derive(Clone, Copy)]
pub struct Scope<'a> {
    pub doc: &'a Document,
    pub this: ObjectId,
    pub vars: &'a std::collections::BTreeMap<String, Datum>,
}

impl Scope<'_> {
    /// Formula `text` evaluated here.
    pub fn eval(&self, text: &str) -> Result<Datum, String> {
        cf::Context::new(self.doc)
            .with_vars(self.vars.clone())
            .eval(&cf::parse(text)?, self.this)
    }

    /// The items of list formula `text` (ECU-027): a list, set or bag, else the one value.
    pub fn list(&self, text: &str) -> Result<Vec<Datum>, String> {
        Ok(match self.eval(text)? {
            Datum::List(l) | Datum::Set(l) | Datum::Bag(l) => l,
            Datum::Null => Vec::new(),
            one => vec![one],
        })
    }
}

/// Text attribute `text`: itself, or the value of a formula with `=`.
pub fn text_attr(s: &Scope, text: &str) -> Result<String, String> {
    if cf::is_formula(text) {
        Ok(crate::config_discipline::text_of(s.doc, &s.eval(text)?))
    } else {
        Ok(text.to_string())
    }
}

/// What `t` shows.
pub fn text(s: &Scope, t: &Text) -> Result<String, String> {
    match t {
        Text::Literal(l) => Ok(l.clone()),
        Text::Formula(f) => Ok(crate::config_discipline::text_of(s.doc, &s.eval(f)?)),
    }
}

/// Boolean attribute `text` (`true`, `false` or a formula); null is `default`.
pub fn flag(s: &Scope, text: &str, default: bool) -> Result<bool, String> {
    match text.trim() {
        "" => Ok(default),
        "true" => Ok(true),
        "false" => Ok(false),
        t => match s.eval(t)? {
            Datum::Bool(b) => Ok(b),
            Datum::Null => Ok(default),
            other => Err(format!(
                "A Boolean expected, not a {}",
                cf::type_name(&other)
            )),
        },
    }
}

/// Read-only (ECU-006 and the shared family): an element's own attribute, else the
/// inherited state.
pub fn readonly(s: &Scope, own: Option<&str>, inherited: bool) -> Result<bool, String> {
    match own {
        Some(t) => flag(s, t, inherited),
        None => Ok(inherited),
    }
}

/// A colour attribute `r,g,b` (Concepts), each 0–255.
pub fn color(text: &str) -> Result<(u8, u8, u8), String> {
    let v: Vec<u8> = text
        .split(',')
        .map(|p| p.trim().parse::<u8>())
        .collect::<Result<_, _>>()
        .map_err(|_| format!("{text} is no colour: r,g,b from 0 to 255"))?;
    match v.as_slice() {
        [r, g, b] => Ok((*r, *g, *b)),
        _ => Err(format!("{text} is no colour: r,g,b from 0 to 255")),
    }
}

/// A combo's or radio group's choices (ECU-015): the displayed text and the stored value of
/// each formula in `values` (separated by commas): `Pair{d, s}` gives both, a reference to a
/// component included; anything else is both. A bare word that names no variable or
/// parameter is that text (`North, South`).
pub fn choices(s: &Scope, values: &str) -> Result<Vec<(String, Datum)>, String> {
    let mut out = Vec::new();
    for e in cf::parse_list(values)? {
        if let cf::Expr::Name(n) = &e
            && !s.vars.contains_key(n)
            && !cc::has_parameter(s.doc, s.this, n)
        {
            out.push((n.clone(), Datum::Str(n.clone())));
            continue;
        }
        let d = cf::Context::new(s.doc)
            .with_vars(s.vars.clone())
            .eval(&e, s.this)?;
        out.push(match d {
            Datum::Pair(shown, stored) => {
                (crate::config_discipline::text_of(s.doc, &shown), *stored)
            }
            other => (crate::config_discipline::text_of(s.doc, &other), other),
        });
    }
    Ok(out)
}

/// The validators of an input (ECU-041), applied key, content, then number range.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Validators {
    /// ECU-044: the expression each typed character must match.
    pub key: Option<String>,
    /// ECU-043: the expression the whole entry must match, and the message when it does not.
    pub content: Option<(String, String)>,
    /// ECU-042: the bounds (literals or formulas) and the message.
    pub range: Option<RangeCheck>,
}

/// A number range validator (ECU-042).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RangeCheck {
    pub start: String,
    pub end: String,
    /// Text, or a formula with a leading `=` that may read `start` and `end`.
    pub message: String,
}

impl Validators {
    pub fn is_empty(&self) -> bool {
        self.key.is_none() && self.content.is_none() && self.range.is_none()
    }
}

/// Expression `re` matching a whole text (Java's `matches`), in the fancy-regex dialect
/// (Perl-style, with look-around and back-references, as Java's).
fn whole(re: &str) -> Result<fancy_regex::Regex, String> {
    fancy_regex::Regex::new(&format!("^(?:{re})$"))
        .map_err(|e| format!("{re} is no regular expression: {e}"))
}

/// `text` with the characters the key validator does not take left out (ECU-044).
pub fn key_filter(v: &Validators, text: &str) -> Result<String, String> {
    let Some(re) = &v.key else {
        return Ok(text.to_string());
    };
    let re = whole(re)?;
    let mut out = String::new();
    for c in text.chars() {
        if re
            .is_match(c.encode_utf8(&mut [0; 4]))
            .map_err(|e| e.to_string())?
        {
            out.push(c);
        }
    }
    Ok(out)
}

/// The message of the first check entry `text` fails (ECU-041 to ECU-043), none when it
/// passes: the whole entry against the content expression, then its number against the
/// range. An empty entry passes the range check.
pub fn validate(s: &Scope, v: &Validators, text: &str) -> Result<Option<String>, String> {
    if let Some((re, message)) = &v.content
        && !whole(re)?.is_match(text).map_err(|e| e.to_string())?
    {
        return Ok(Some(text_attr(s, message)?));
    }
    let Some(r) = &v.range else {
        return Ok(None);
    };
    let bound = |b: &str| -> Result<f64, String> {
        let d = s.eval(b)?;
        match d {
            Datum::Int(i) => Ok(i as f64),
            Datum::Real(r) => Ok(r),
            other => crate::config_discipline::text_of(s.doc, &other)
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("{b} is no number bound")),
        }
    };
    let (start, end) = (bound(&r.start)?, bound(&r.end)?);
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let fails = t
        .replace(',', ".")
        .parse::<f64>()
        .map_or(true, |n| n < start || n > end);
    if !fails {
        return Ok(None);
    }
    let mut vars = s.vars.clone();
    vars.insert("start".into(), Datum::Real(start));
    vars.insert("end".into(), Datum::Real(end));
    let scope = Scope {
        doc: s.doc,
        this: s.this,
        vars: &vars,
    };
    Ok(Some(text_attr(&scope, &r.message)?))
}

/// What an `img` shows (ECU-023): a file (absolute, or relative to the model's folder) and
/// the transformations of its image value.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageSpec {
    pub file: String,
    /// The image object, whose file may be in the model (ECM-027).
    pub object: Option<ObjectId>,
    /// Clockwise, a multiple of 90 degrees.
    pub rotation: i32,
    pub scale: f64,
    pub flip_h: bool,
    pub flip_v: bool,
    /// Shown greyed.
    pub disabled: bool,
}

/// The image value `d` names (ECU-023): a path, an image value (ECF-039) or an image object.
pub fn image(doc: &Document, d: &Datum) -> Result<ImageSpec, String> {
    use crate::config_source as cs;
    let plain = |file: String| ImageSpec {
        file,
        object: None,
        rotation: 0,
        scale: 1.0,
        flip_h: false,
        flip_v: false,
        disabled: false,
    };
    match d {
        Datum::Str(path) => Ok(plain(path.clone())),
        Datum::Component(c) if doc.get(*c).is_some_and(|o| o.class == cs::IMAGE_CLASS) => image(
            doc,
            &cs::image_value(&crate::config_model::absolute_name(doc, *c)),
        ),
        Datum::Map(_, entries) if cs::is_image(d) => {
            let get = |k: &str| entries.iter().find(|(x, _)| *x == Datum::Str(k.into()));
            let name = match get(cs::IMAGE_VALUE) {
                Some((_, Datum::Str(n))) => n.clone(),
                _ => return Err("An image value without its image".into()),
            };
            let object = cf::library_object(doc, &name)
                .and_then(|id| doc.get(id))
                .filter(|o| o.class == cs::IMAGE_CLASS)
                .ok_or_else(|| format!("There is no image object {name}"))?;
            let flag = |k: &str| matches!(get(k), Some((_, Datum::Bool(true))));
            Ok(ImageSpec {
                file: object.text(cs::IMAGE_FILE_KEY).to_string(),
                object: Some(object.id),
                rotation: match get("rotation") {
                    Some((_, Datum::Int(r))) => r.rem_euclid(360),
                    _ => 0,
                },
                scale: match get("scale") {
                    Some((_, Datum::Real(s))) => *s,
                    Some((_, Datum::Int(s))) => *s as f64,
                    _ => 1.0,
                },
                flip_h: flag("flipH"),
                flip_v: flag("flipV"),
                disabled: flag("disabled"),
            })
        }
        other => Err(format!(
            "An image is a path, an image value or an image object, not a {}",
            cf::type_name(other)
        )),
    }
}

/// The element of switch `sw` for the row `s` describes (ECU-028): the first case whose `on`
/// equals the receiver (as a value or as text), else the default.
pub fn switch_case<'e>(s: &Scope, sw: &'e Switch) -> Result<Option<&'e Element>, String> {
    let value = s.eval(&sw.receiver)?;
    let text = crate::config_discipline::text_of(s.doc, &value);
    for (on, element) in &sw.cases {
        let on = s.eval(on)?;
        if on == value || crate::config_discipline::text_of(s.doc, &on) == text {
            return Ok(element.as_ref());
        }
    }
    Ok(sw.default.as_ref())
}

/// The placeholder an instantiation's receiver gives (ECU-029): a name on the page's
/// component, or a list of a component and a name; the owner and the name.
pub fn placeholder_of(s: &Scope, receiver: &str) -> Result<(ObjectId, String), String> {
    match s.eval(receiver)? {
        Datum::Str(name) => Ok((s.this, name)),
        Datum::List(v) => match v.as_slice() {
            [Datum::Component(c), Datum::Str(name)] => Ok((*c, name.clone())),
            _ => Err("A placeholder is a name, or a list of a component and a name".into()),
        },
        other => Err(format!(
            "A placeholder is a name, not a {}",
            cf::type_name(&other)
        )),
    }
}

/// `base`, or with a running number appended when `parent` has a child of that name
/// (ECU-029).
pub fn unique_name(doc: &Document, parent: ObjectId, base: &str) -> String {
    let taken = |n: &str| {
        doc.children(parent)
            .any(|o| crate::config_model::name(o) == n)
    };
    if !taken(base) {
        return base.to_string();
    }
    (1..)
        .map(|n| format!("{base}{n}"))
        .find(|n| !taken(n))
        .expect("a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mnemonics_mail_urls_and_tooltips() {
        // ECU-035: `&` marks the mnemonic, `&&` is an ampersand.
        assert_eq!(
            mnemonic("Go to &Station"),
            ("Go to Station".into(), Some(6))
        );
        assert_eq!(mnemonic("A && B"), ("A & B".into(), None));
        assert_eq!(mnemonic("Plain"), ("Plain".into(), None));
        // ECU-037: fields percent-encoded, several recipients.
        assert_eq!(
            mailto_url("a@b.c; d@e.f", "x@y.z", "", "Hi there", "1\n2"),
            "mailto:a@b.c,d@e.f?cc=x@y.z&subject=Hi%20there&body=1%0A2"
        );
        assert_eq!(mailto_url("a@b.c", "", "", "", ""), "mailto:a@b.c");
        // ECU-038: a page tooltip with and without the component's path.
        assert_eq!(
            Tooltip::of_attribute("P.M1#Page:info"),
            Tooltip::Page {
                component: Some("P.M1".into()),
                page: "info".into(),
                window: TipFrame::default(),
            }
        );
        assert_eq!(
            Tooltip::of_attribute("#Page:info"),
            Tooltip::Page {
                component: None,
                page: "info".into(),
                window: TipFrame::default(),
            }
        );
        assert_eq!(
            Tooltip::of_attribute("Just text"),
            Tooltip::Text("Just text".into())
        );
        assert!(is_url("https://x.org") && is_url("www.x.org") && !is_url("main"));
    }
    use crate::command::apply_raw;
    use crate::config_model::{self as cm, AssemblyKind};
    use crate::object::Document;

    fn page(id: &str, title: &str) -> Form {
        Form {
            id: id.into(),
            title: title.into(),
            readonly: None,
            visible: "true".into(),
            children: Vec::new(),
            line: 1,
            class: None,
            img: None,
            bcolor: None,
            lazy: false,
        }
    }

    /// A fake reader: each line `id=title` is a page.
    fn read(xml: &str) -> Result<Uis, String> {
        Ok(Uis {
            forms: xml
                .lines()
                .filter_map(|l| l.split_once('='))
                .map(|(i, t)| page(i, t))
                .collect(),
            popups: Vec::new(),
        })
    }

    #[test]
    fn pages_inherit_and_override_bindings_resolve() {
        // ECU-040 AC; ECU-039 AC (the receiver side).
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let mut ids = Vec::new();
        for (n, sup) in [("Motor", cc::MECHATRONIC), ("Ac", "L.Motor")] {
            let (id, c) = cc::add_class(&doc, lib, n, sup, &[]).unwrap();
            apply_raw(&mut doc, vec![c]);
            apply_raw(&mut doc, cc::set_levels(id, &[], true));
            ids.push(id);
        }
        let (_, c) = cc::add_parameter(&doc, ids[0], "Place", "String", "", "").unwrap();
        apply_raw(&mut doc, vec![c]);
        apply_raw(
            &mut doc,
            vec![
                set_form_ui(ids[0], "main=Main\ndata=Data"),
                set_form_ui(ids[1], "data=AC data\nextra=Extra"),
            ],
        );
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, p).unwrap();
        let (m1, cs) = cc::instantiate(&doc, root, "L.Ac", "M1", None).unwrap();
        apply_raw(&mut doc, cs);
        let titles: Vec<String> = pages(&doc, m1, read)
            .unwrap()
            .into_iter()
            .map(|f| f.title)
            .collect();
        assert_eq!(titles, ["Main", "AC data", "Extra"]);
        assert!(pages(&doc, ids[0], read).is_err(), "a class has no pages");

        let none = std::collections::BTreeMap::new();
        for ok in [
            "parameter('Place')",
            "=parameter('Place').value",
            "this.parameter('Place')",
        ] {
            assert_eq!(
                receiver(&doc, m1, &none, ok),
                Ok((m1, "Place".into())),
                "{ok}"
            );
        }
        let e = cf::receiver(&doc, m1, &none, "$Place").unwrap_err();
        assert!(e.contains("only reads"), "{e}");
        assert!(receiver(&doc, m1, &none, "parameter('Nope')").is_err());
        // ECU-020: a row variable names the component written.
        let row = std::collections::BTreeMap::from([("r".to_string(), Datum::Component(m1))]);
        assert_eq!(
            receiver(&doc, ids[0], &row, "r.parameter('Place')"),
            Ok((m1, "Place".into()))
        );
        let s = cc::set_value(&doc, m1, "Place", &Datum::Str("Hall".into())).unwrap();
        apply_raw(&mut doc, vec![s]);
        for f in [
            "=$Place",
            "=parameter('Place')",
            "=parameter('Place').value",
        ] {
            assert_eq!(
                cf::evaluate(&doc, m1, f),
                Ok(Datum::Str("Hall".into())),
                "{f}"
            );
        }
        assert_eq!(
            cf::evaluate(&doc, m1, "=parameter('Nope')"),
            Ok(Datum::Null)
        );
        let mut vars = std::collections::BTreeMap::new();
        let s = Scope {
            doc: &doc,
            this: m1,
            vars: &vars,
        };
        assert_eq!(text_attr(&s, "=$Place + '!'").unwrap(), "Hall!");
        assert_eq!(text(&s, &Text::Formula("$Place".into())).unwrap(), "Hall");
        assert!(flag(&s, "=$Place = 'Hall'", false).unwrap());
        assert!(!flag(&s, "", false).unwrap());
        assert!(readonly(&s, None, true).unwrap());
        assert!(!readonly(&s, Some("false"), true).unwrap());
        // ECU-027: a loop's variable reaches the formulas inside it.
        vars.insert("s".into(), Datum::Str("S1".into()));
        let s = Scope {
            doc: &doc,
            this: m1,
            vars: &vars,
        };
        assert_eq!(text_attr(&s, "='In ' + s").unwrap(), "In S1");
        assert_eq!(s.list("List{1, 2}").unwrap().len(), 2);
        assert_eq!(color("255, 100,0"), Ok((255, 100, 0)));
        assert!(color("1,2").is_err());
        assert_eq!(cf::parse_list("this, 'A', 1 + 2").unwrap().len(), 3);
        assert!(cf::parse_list(" ").unwrap().is_empty());
    }

    use crate::config_formula::receiver;

    #[test]
    fn table_helpers() {
        // ECU-022 AC: St21* filters; case-insensitive st21* matches too.
        assert!(filter_matches("St21*", "St21-04", true));
        assert!(!filter_matches("St21*", "st21-04", true));
        assert!(filter_matches("st21*", "St21-04", false));
        assert!(filter_matches("St?1", "St21", true));
        assert!(filter_matches("St2", "St21", true), "the text may go on");
        assert!(!filter_matches("St2<", "St21", true), "< ends the match");
        assert!(filter_matches("", "anything", true));
        // ECU-020: spreadsheet clipboard text.
        assert_eq!(
            clipboard_cells("a\t\"b\tc\"\n\"say \"\"hi\"\"\"\td\r\n"),
            [
                vec!["a".to_string(), "b\tc".into()],
                vec!["say \"hi\"".into(), "d".into()]
            ]
        );
        assert_eq!(clipboard_cells("x"), [vec!["x".to_string()]]);
        assert_eq!(paste_plan(&["v".into()], 3).len(), 3);
        assert_eq!(
            paste_plan(&["a".into(), "b".into()], 3),
            [(0, "a".to_string()), (1, "b".into())]
        );
        assert_eq!(
            paste_plan(&["a".into(), "b".into(), "c".into()], 2).len(),
            2
        );
        // ECU-019: 4*, 3*, 2* of 450 px are 200, 150, 100; pixels, percentages and the rest.
        assert_eq!(
            column_widths(
                450.0,
                &[Some("4*".into()), Some("3*".into()), Some("2*".into())]
            ),
            [200.0, 150.0, 100.0]
        );
        assert_eq!(
            column_widths(500.0, &[Some("100".into()), Some("20%".into()), None, None]),
            [100.0, 100.0, 150.0, 150.0]
        );
        // A colSpan=2 cell in a 5-column row; a rowSpan reserves the place below.
        assert_eq!(
            grid(5, &[(1, 1), (2, 1), (1, 1), (1, 1), (1, 2), (1, 1)]),
            [(0, 0), (0, 1), (0, 3), (0, 4), (1, 0), (1, 1)]
        );
        assert_eq!(grid(2, &[(1, 2), (1, 1), (1, 1)]), [(0, 0), (0, 1), (1, 1)]);
    }

    #[test]
    fn combo_choices_fonts_and_page_keys() {
        let doc = Document::new();
        let vars = std::collections::BTreeMap::new();
        let s = Scope {
            doc: &doc,
            this: ObjectId::new(),
            vars: &vars,
        };
        let str = |t: &str| Datum::Str(t.into());
        assert_eq!(
            choices(&s, "Pair{'1', 'one'}, Pair{'2','two'}").unwrap(),
            [("1".into(), str("one")), ("2".into(), str("two"))]
        );
        assert_eq!(
            choices(&s, "North, 'South', 3").unwrap(),
            [
                ("North".to_string(), str("North")),
                ("South".into(), str("South")),
                ("3".into(), Datum::Int(3)),
            ]
        );
        assert!(choices(&s, "").unwrap().is_empty());
        assert_eq!(
            font("Arial-bold-14"),
            Ok(Font {
                name: Some("Arial".into()),
                bold: true,
                italic: false,
                size: Some(14.0)
            })
        );
        assert_eq!(font("italic").map(|f| f.italic), Ok(true));
        assert!(font("Arial-heavy-14").is_err());
        assert_eq!(page_key("main"), page_key("main"));
        assert_ne!(page_key("main"), page_key("data"));
    }
}
