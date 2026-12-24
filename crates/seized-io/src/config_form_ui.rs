//! Reading form UI documents (T11.7, ADR-0177; spec ECU-001, ECU-005, ECU-006): the XML of a
//! class's form UI, checked against the catalogue's nesting rules
//! (`crate::config_form_schema`), into the element tree of `seized_core::config_form`, every
//! catalogue element the core does not build kept as unsupported.

use roxmltree::{Document, Node};
use seized_core::config_form::{
    Button, Cells, ColGroup, ColSpec, ColumnFilter, Command, CommandEvent, DataColumn, Dialog,
    Element, Event, Extent, Form, IncludeButton, InputKind, Instantiation, InstantiationKind,
    Length, Look, Mailto, MessageIcon, Nav, Open, OpenKind, Popup, ProgressKind, PureTable,
    RangeCheck, RowSpec, Size, Span, Switch, Tab, Table, Tabs, Td, Text, TipFrame, Tooltip, Tree,
    Uis, Validators,
};

fn tag(n: &Node) -> String {
    n.tag_name().name().to_ascii_lowercase()
}

/// `message` at the line of node `n`.
fn at(doc: &Document, n: &Node, message: impl std::fmt::Display) -> String {
    let p = doc.text_pos_at(n.range().start);
    format!("line {}: {message}", p.row)
}

fn attr(n: &Node, name: &str) -> Option<String> {
    n.attribute(name).map(str::to_string)
}

fn visible(n: &Node) -> String {
    attr(n, "visible").unwrap_or_else(|| "true".into())
}

fn yes(n: &Node, name: &str, default: bool) -> bool {
    match n.attribute(name) {
        Some("false") => false,
        Some("true") => true,
        _ => default,
    }
}

/// The text content of `n` as written in `xml` (ECU-018): runs of whitespace typed in the
/// document collapse to one blank and the ends are trimmed, while characters written as
/// references (`&#32;`, `&#10;`, `&amp;`) are kept as they are, so three `&#32;` show three
/// blanks and `&#10;` breaks the line.
fn content(xml: &str, n: &Node) -> String {
    let mut out = String::new();
    for t in n.children().filter(Node::is_text) {
        let raw = &xml[t.range()];
        let mut rest = raw;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('&') {
                let end = after.find(';').map_or(after.len(), |e| e + 1);
                let entity = &after[..end.saturating_sub(1)];
                let c = match entity {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    e => e
                        .strip_prefix("#x")
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .or_else(|| e.strip_prefix('#').and_then(|d| d.parse().ok()))
                        .and_then(char::from_u32),
                };
                // A reference stands for itself: never collapsed. Unknown ones are text.
                match c {
                    Some(c) => out.push(if c == ' ' { '\u{a0}' } else { c }),
                    None => out.push_str(&rest[..end + 1]),
                }
                rest = &after[end..];
            } else {
                let c = rest.chars().next().expect("not empty");
                if c.is_whitespace() {
                    if !out.ends_with(' ') {
                        out.push(' ');
                    }
                } else {
                    out.push(c);
                }
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    // A blank written as a reference was held apart from typed ones; it is a blank again.
    out.trim_matches(' ').replace('\u{a0}', " ")
}

/// The appearance attributes of `n` (ECU-018).
fn look(n: &Node) -> Look {
    Look {
        font: attr(n, "font"),
        fcolor: attr(n, "fColor"),
        bcolor: attr(n, "bColor"),
        size: size(n),
    }
}

/// Number attribute `name` of `n`; the schema check has refused anything else.
fn number<T: std::str::FromStr>(n: &Node, name: &str) -> Option<T> {
    n.attribute(name).and_then(|v| v.trim().parse().ok())
}

/// The size attributes of `n`: a value in pixels wins over the one in characters.
fn size(n: &Node) -> Size {
    let extent = |d: &str| {
        let length = |which: &str| {
            number(n, &format!("{d}{which}Px"))
                .map(Length::Px)
                .or_else(|| number(n, &format!("{d}{which}")).map(Length::Chars))
        };
        Extent {
            size: length(""),
            min: length("Min"),
            max: length("Max"),
        }
    };
    Size {
        width: extent("hSize"),
        height: extent("vSize"),
    }
}

/// The width or height of a data table (ECU-020): pixels, or `fill`, which takes the room
/// the page has within the limits `min` and `max`.
fn span(
    doc: &Document,
    n: &Node,
    name: &str,
    fill: &str,
    limits: [&str; 2],
) -> Result<Span, String> {
    let [min, max] = limits.map(|l| number(n, l));
    match n.attribute(name).map(str::trim) {
        None if min.is_some() || max.is_some() => Err(at(
            doc,
            n,
            format!("{} and {} go with {name}=\"{fill}\"", limits[0], limits[1]),
        )),
        None => Ok(Span::Natural),
        Some(v) if v.eq_ignore_ascii_case(fill) => Ok(Span::Fill { min, max }),
        Some(v) => v.parse().map(Span::Px).map_err(|_| {
            at(
                doc,
                n,
                format!("{name} is a number of pixels or {fill}, not {v}"),
            )
        }),
    }
}

/// Reads form UI document `xml` (ECU-001): `uis` with its `form` pages and its pop-ups.
pub fn parse(xml: &str) -> Result<Uis, String> {
    if let Some(p) = crate::config_form_schema::check(xml).first() {
        return Err(format!("line {}: {}", p.line, p.message));
    }
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if tag(&root) != "uis" {
        return Err(at(&doc, &root, "the root element is uis"));
    }
    let mut forms: Vec<Form> = Vec::new();
    let mut popups: Vec<Popup> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for f in root.children().filter(Node::is_element) {
        let t = tag(&f);
        let name = f.tag_name().name();
        let id = attr(&f, "id").ok_or_else(|| at(&doc, &f, format!("a {name} needs an id")))?;
        let title =
            attr(&f, "title").ok_or_else(|| at(&doc, &f, format!("a {name} needs a title")))?;
        if ids.contains(&id) {
            return Err(at(&doc, &f, format!("a second form with id {id}")));
        }
        ids.push(id.clone());
        match t.as_str() {
            "form" => forms.push(page(&doc, &f, id, title)?),
            // ECU-010: a page in a pop-up.
            "formcontentarea" => popups.push(Popup::Content(page(&doc, &f, id, title)?)),
            "messageform" => popups.push(message(&doc, &f, id, title)?),
            "fileselectionform" => popups.push(file_selection(&doc, &f, id, title)?),
            other => return Err(at(&doc, &f, format!("{other} cannot be in uis"))),
        }
    }
    Ok(Uis { forms, popups })
}

/// A `form` or `formContentArea` (ECU-006, ECU-010).
fn page(doc: &Document, f: &Node, id: String, title: String) -> Result<Form, String> {
    Ok(Form {
        id,
        title,
        readonly: attr(f, "readonly"),
        visible: visible(f),
        children: children(doc, f)?,
        line: row(doc, f),
        class: None,
        img: attr(f, "img"),
        bcolor: attr(f, "bColor"),
        lazy: yes(f, "lazy", false),
    })
}

/// The first child of `n` named `name` (any case).
fn child<'a, 'i>(n: &Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children()
        .filter(Node::is_element)
        .find(|c| c.tag_name().name().eq_ignore_ascii_case(name))
}

/// The `performEvent` in `n`, if any (ECU-026).
fn event(doc: &Document, n: &Node) -> Result<Option<Event>, String> {
    child(n, "performEvent")
        .map(|e| perform(doc, &e))
        .transpose()
}

fn perform(doc: &Document, e: &Node) -> Result<Event, String> {
    Ok(Event {
        name: attr(e, "name").ok_or_else(|| at(doc, e, "a performEvent needs a name"))?,
        arguments: attr(e, "arguments").unwrap_or_default(),
    })
}

/// A `messageForm` (ECU-008).
fn message(doc: &Document, f: &Node, id: String, title: String) -> Result<Popup, String> {
    let icon = match child(f, "messageIcon") {
        None => None,
        Some(i) => Some(
            match i
                .attribute("type")
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str()
            {
                "question" => MessageIcon::Question,
                "information" => MessageIcon::Information,
                "warning" => MessageIcon::Warning,
                "error" => MessageIcon::Error,
                _ => {
                    return Err(at(
                        doc,
                        &i,
                        "a messageIcon's type is Question, Information, Warning or Error",
                    ));
                }
            },
        ),
    };
    let text = match child(f, "messageText") {
        Some(m) => attr(&m, "text").ok_or_else(|| at(doc, &m, "a messageText needs a text"))?,
        None => String::new(),
    };
    let mut buttons = Vec::new();
    if let Some(area) = child(f, "formButtonArea") {
        for (name, b) in [
            ("yesButton", Button::Yes),
            ("noButton", Button::No),
            ("okButton", Button::Ok),
            ("cancelButton", Button::Cancel),
        ] {
            if let Some(n) = child(&area, name) {
                buttons.push((b, event(doc, &n)?));
            }
        }
    }
    Ok(Popup::Message {
        id,
        title,
        icon,
        text,
        buttons,
        line: row(doc, f),
    })
}

/// A `fileSelectionForm` (ECU-009).
fn file_selection(doc: &Document, f: &Node, id: String, title: String) -> Result<Popup, String> {
    let folder = match child(f, "pathLocation") {
        Some(p) => {
            Some(attr(&p, "text").ok_or_else(|| at(doc, &p, "a pathLocation needs a text"))?)
        }
        None => None,
    };
    let masks = child(f, "fileFilters")
        .map(|ff| {
            ff.children()
                .filter(|c| c.tag_name().name().eq_ignore_ascii_case("ext"))
                .filter_map(|c| attr(&c, "name"))
                .collect()
        })
        .unwrap_or_default();
    let area = child(f, "fileButtonArea");
    let button = |name: &str| -> Result<Option<Event>, String> {
        match area.as_ref().and_then(|a| child(a, name)) {
            Some(b) => event(doc, &b),
            None => Ok(None),
        }
    };
    Ok(Popup::FileSelection {
        id,
        title,
        folder,
        masks,
        ok: button("okButton")?,
        cancel: button("cancelButton")?,
        line: row(doc, f),
    })
}

/// The settings of a `colGroup` or `col` (ECU-019).
fn col_spec(n: &Node) -> ColSpec {
    ColSpec {
        span: n
            .attribute("span")
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(1)
            .max(1),
        width: attr(n, "width"),
        align: attr(n, "align"),
        valign: attr(n, "valign"),
        bcolor: attr(n, "bColor"),
        readonly: attr(n, "readonly"),
    }
}

fn row_spec(n: &Node, outer: &RowSpec) -> RowSpec {
    RowSpec {
        height: n
            .attribute("height")
            .and_then(|h| h.trim().parse().ok())
            .or(outer.height),
        readonly: attr(n, "readonly").or_else(|| outer.readonly.clone()),
    }
}

/// The cells of a `table` or of a `loop` in one (ECU-019, ECU-027).
fn cells(doc: &Document, n: &Node) -> Result<Vec<Cells>, String> {
    let mut out = Vec::new();
    for c in n.children().filter(Node::is_element) {
        match tag(&c).as_str() {
            "td" => out.push(Cells::Td(td(doc, &c)?)),
            "loop" => out.push(Cells::Loop {
                receiver: attr(&c, "receiver")
                    .ok_or_else(|| at(doc, &c, "a loop needs a receiver"))?,
                variable: attr(&c, "variable"),
                cells: cells(doc, &c)?,
            }),
            "include" => out.push(Cells::Include {
                reference: attr(&c, "ref").ok_or_else(|| at(doc, &c, "an include needs a ref"))?,
                receiver: attr(&c, "receiver")
                    .ok_or_else(|| at(doc, &c, "an include needs a receiver"))?,
                readonly: attr(&c, "readonly"),
                visible: visible(&c),
            }),
            _ => {}
        }
    }
    Ok(out)
}

/// One cell of a static table (ECU-019).
fn td(doc: &Document, n: &Node) -> Result<Td, String> {
    Ok(Td {
        align: attr(n, "align"),
        valign: attr(n, "valign"),
        bcolor: attr(n, "bColor"),
        colspan: attr(n, "colSpan"),
        rowspan: attr(n, "rowSpan"),
        readonly: attr(n, "readonly"),
        visible: visible(n),
        children: children(doc, n)?,
        line: row(doc, n),
    })
}

/// A static `table` (ECU-019).
fn table(doc: &Document, n: &Node, line: u32) -> Result<Table, String> {
    let mut colgroups = Vec::new();
    let mut rows = Vec::new();
    for c in n.children().filter(Node::is_element) {
        match tag(&c).as_str() {
            "colgroup" => colgroups.push(ColGroup {
                spec: col_spec(&c),
                cols: c
                    .children()
                    .filter(|k| tag(k) == "col")
                    .map(|k| col_spec(&k))
                    .collect(),
            }),
            "rowgroup" => {
                let group = row_spec(&c, &RowSpec::default());
                let inner: Vec<RowSpec> = c
                    .children()
                    .filter(|k| tag(k) == "row")
                    .map(|k| row_spec(&k, &group))
                    .collect();
                if inner.is_empty() {
                    rows.push(group);
                } else {
                    rows.extend(inner);
                }
            }
            _ => {}
        }
    }
    Ok(Table {
        columns: attr(n, "columns").unwrap_or_else(|| "1".into()),
        width: attr(n, "width"),
        align: attr(n, "align"),
        border: attr(n, "border"),
        bocolor: attr(n, "boColor"),
        cell_padding: attr(n, "cellPadding"),
        cell_spacing: attr(n, "cellSpacing"),
        readonly: attr(n, "readonly"),
        visible: visible(n),
        colgroups,
        rows,
        cells: cells(doc, n)?,
        line,
    })
}

/// A `pureTable` with its columns and filters (ECU-020 to ECU-022).
fn pure_table(doc: &Document, n: &Node, line: u32) -> Result<PureTable, String> {
    let mut columns = Vec::new();
    let mut filters = Vec::new();
    for c in n.children().filter(Node::is_element) {
        match tag(&c).as_str() {
            "column" => {
                let double_click = c
                    .children()
                    .filter(|k| tag(k) == "command")
                    .find(|k| {
                        k.attribute("event")
                            .is_some_and(|e| e.eq_ignore_ascii_case("doubleclick"))
                    })
                    .map(|k| perform(doc, &k))
                    .transpose()?;
                columns.push(DataColumn {
                    heading: attr(&c, "heading")
                        .ok_or_else(|| at(doc, &c, "a column needs a heading"))?,
                    visible: visible(&c),
                    readonly: attr(&c, "readonly"),
                    width: size(&c).width,
                    tooltip: c.attribute("tooltip").map(Tooltip::of_attribute),
                    selection_receiver: attr(&c, "selectionReceiver"),
                    selection_value: attr(&c, "selectionValue"),
                    children: c
                        .children()
                        .filter(Node::is_element)
                        .filter(|k| tag(k) != "command")
                        .map(|k| element(doc, &k, &tag(&k)))
                        .collect::<Result<Vec<_>, _>>()?
                        .into_iter()
                        .flatten()
                        .collect(),
                    double_click,
                });
            }
            "filters" => {
                for f in c.children().filter(|k| tag(k) == "columnfilter") {
                    filters.push(ColumnFilter {
                        combo: f.attribute("type") == Some("combo"),
                        filter: attr(&f, "filter").unwrap_or_default(),
                        case_sensitive: yes(&f, "caseSensitive", true),
                        multi: f.attribute("style") == Some("multi"),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(PureTable {
        id: attr(n, "id").unwrap_or_default(),
        receiver: attr(n, "receiver").ok_or_else(|| at(doc, n, "a pureTable needs a receiver"))?,
        variable: attr(n, "variable"),
        columns,
        filters,
        cell_selection: n.attribute("selectionMode") == Some("cell"),
        rows: number(n, "rows"),
        rows_min: number(n, "rowsMin"),
        rows_max: number(n, "rowsMax"),
        width: span(doc, n, "width", "fitToForm", ["minWidth", "maxWidth"])?,
        height: span(doc, n, "height", "fillForm", ["minHeight", "maxHeight"])?,
        freeze_left: number(n, "freezeLeft").unwrap_or(0),
        freeze_right: number(n, "freezeRight").unwrap_or(0),
        columns_max: number(n, "columnsMax").filter(|c: &usize| *c > 0),
        readonly: attr(n, "readonly"),
        visible: visible(n),
        line,
    })
}

/// A `tab` (ECU-007) with its `onEnter` events.
fn tab(doc: &Document, n: &Node) -> Result<Tab, String> {
    let on_enter = match child(n, "tabNotifications").and_then(|t| child(&t, "onEnter")) {
        Some(e) => e
            .children()
            .filter(|c| c.tag_name().name().eq_ignore_ascii_case("performEvent"))
            .map(|c| perform(doc, &c))
            .collect::<Result<_, _>>()?,
        None => Vec::new(),
    };
    Ok(Tab {
        title: attr(n, "title").ok_or_else(|| at(doc, n, "a tab needs a title"))?,
        readonly: attr(n, "readonly"),
        children: children(doc, n)?,
        on_enter,
        line: row(doc, n),
    })
}

/// The elements below `n`; the nesting is checked already.
fn children(doc: &Document, n: &Node) -> Result<Vec<Element>, String> {
    let mut out = Vec::new();
    // Cells outside a table are there for the tables of other pages (ECU-019); the page itself
    // shows them below each other.
    let mut loose = false;
    for c in n.children().filter(Node::is_element) {
        let t = tag(&c);
        if t == "td" {
            let cell = Cells::Td(td(doc, &c)?);
            match out.last_mut() {
                Some(Element::Table(table)) if loose => table.cells.push(cell),
                _ => out.push(Element::Table(Box::new(Table {
                    columns: "1".into(),
                    visible: "true".into(),
                    cells: vec![cell],
                    line: row(doc, &c),
                    ..Default::default()
                }))),
            }
            loose = true;
            continue;
        }
        loose = false;
        if let Some(e) = element(doc, &c, &t)? {
            out.push(e);
        }
    }
    Ok(out)
}

/// An element's tooltip (ECU-038): its `tooltip` attribute (text, or a page as
/// `Path#Page:id`) or child (a `page`, else its text).
fn tooltip(doc: &Document, n: &Node) -> Option<Tooltip> {
    if let Some(t) = n.attribute("tooltip") {
        return Some(Tooltip::of_attribute(t));
    }
    let t = child(n, "tooltip")?;
    Some(match t.attribute("page") {
        Some(page) => Tooltip::Page {
            component: None,
            page: page.to_string(),
            window: TipFrame {
                movable: yes(&t, "movable", true),
                resizable: yes(&t, "resizable", true),
                menu: yes(&t, "showMenu", true),
                size: size(&t),
            },
        },
        None => Tooltip::Text(content(doc.input_text(), &t)),
    })
}

/// An input's `inputValidators` (ECU-041 to ECU-044): at most one of each kind.
fn validators(doc: &Document, n: &Node) -> Result<Validators, String> {
    let mut v = Validators::default();
    let Some(list) = child(n, "inputValidators") else {
        return Ok(v);
    };
    let required = |k: &Node, a: &str| {
        attr(k, a).ok_or_else(|| at(doc, k, format!("a {} needs {a}", k.tag_name().name())))
    };
    for k in list.children().filter(Node::is_element) {
        let twice = |set: bool| {
            if set {
                Err(at(doc, &k, format!("a second {}", k.tag_name().name())))
            } else {
                Ok(())
            }
        };
        match tag(&k).as_str() {
            "keyvalidator" => {
                twice(v.key.is_some())?;
                v.key = Some(required(&k, "javaRegEx")?);
            }
            "contentvalidator" => {
                twice(v.content.is_some())?;
                v.content = Some((
                    required(&k, "javaRegEx")?,
                    attr(&k, "message").unwrap_or_default(),
                ));
            }
            "numberrangevalidator" => {
                twice(v.range.is_some())?;
                v.range = Some(RangeCheck {
                    start: required(&k, "start")?,
                    end: required(&k, "end")?,
                    message: required(&k, "message")?,
                });
            }
            _ => {}
        }
    }
    Ok(v)
}

/// The `command`s under `n` (ECU-034).
fn commands(doc: &Document, n: &Node) -> Result<Vec<Command>, String> {
    n.children()
        .filter(|k| tag(k) == "command")
        .map(|k| {
            let ev = k
                .attribute("event")
                .ok_or_else(|| at(doc, &k, "a command needs an event"))?;
            Ok(Command {
                event: CommandEvent::of(ev)
                    .ok_or_else(|| at(doc, &k, format!("{ev} is no command event")))?,
                action: perform(doc, &k)?,
            })
        })
        .collect()
}

/// An `open` with its dialog and commands (ECU-032, ECU-034).
fn open(doc: &Document, n: &Node, line: u32) -> Result<Open, String> {
    let kind = match n
        .attribute("type")
        .unwrap_or("link")
        .to_ascii_lowercase()
        .as_str()
    {
        "link" => OpenKind::Link,
        "button" => OpenKind::Button,
        "doubleclick" => OpenKind::DoubleClick,
        other => {
            return Err(at(
                doc,
                n,
                format!("an open's type is link, button or doubleclick, not {other}"),
            ));
        }
    };
    let dialog = match child(n, "dialog") {
        Some(d) => {
            let buttons = d
                .attribute("buttons")
                .unwrap_or("ok|cancel")
                .split('|')
                .map(str::trim)
                .filter(|b| !b.is_empty())
                .map(|b| match b.to_ascii_lowercase().as_str() {
                    "ok" => Ok(Button::Ok),
                    "cancel" => Ok(Button::Cancel),
                    "yes" => Ok(Button::Yes),
                    "no" => Ok(Button::No),
                    _ => Err(at(doc, &d, format!("{b} is no dialog button"))),
                })
                .collect::<Result<Vec<_>, _>>()?;
            let commands = commands(doc, &d)?;
            if buttons.contains(&Button::Ok)
                && !commands.iter().any(|c| c.event == CommandEvent::Ok)
            {
                return Err(at(doc, &d, "a dialog with OK needs an ok command"));
            }
            Some(Dialog {
                title: attr(&d, "title"),
                buttons,
                commands,
                size: size(&d),
                visible: visible(&d),
            })
        }
        None => None,
    };
    Ok(Open {
        reference: attr(n, "ref").ok_or_else(|| at(doc, n, "an open needs a ref"))?,
        receiver: attr(n, "receiver").ok_or_else(|| at(doc, n, "an open needs a receiver"))?,
        kind,
        text: attr(n, "text"),
        content: content(doc.input_text(), n)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
        img: attr(n, "img"),
        look: look(n),
        readonly: attr(n, "readonly"),
        visible: visible(n),
        tooltip: tooltip(doc, n),
        dialog,
        commands: commands(doc, n)?,
        line,
    })
}

/// A `switch` (ECU-028): at least one case, unique `on` values, exactly one default, each
/// holding at most one label or input.
fn switch(doc: &Document, n: &Node, line: u32) -> Result<Switch, String> {
    let only = |k: &Node| -> Result<Option<Element>, String> {
        let mut found = Vec::new();
        for c in k.children().filter(Node::is_element) {
            let t = tag(&c);
            if t != "label" && t != "input" {
                return Err(at(doc, &c, "a case or default holds a label or an input"));
            }
            found.extend(element(doc, &c, &t)?);
        }
        if found.len() > 1 {
            return Err(at(doc, k, "a case or default holds one label or input"));
        }
        Ok(found.pop())
    };
    let mut cases: Vec<(String, Option<Element>)> = Vec::new();
    let mut default = Vec::new();
    for c in n.children().filter(Node::is_element) {
        match tag(&c).as_str() {
            "case" => {
                let on = attr(&c, "on").ok_or_else(|| at(doc, &c, "a case needs on"))?;
                if cases.iter().any(|(o, _)| o.trim() == on.trim()) {
                    return Err(at(doc, &c, format!("a second case on {on}")));
                }
                cases.push((on, only(&c)?));
            }
            "default" => default.push(only(&c)?),
            _ => {}
        }
    }
    if cases.is_empty() {
        return Err(at(doc, n, "a switch needs a case"));
    }
    if default.len() != 1 {
        return Err(at(doc, n, "a switch needs exactly one default"));
    }
    Ok(Switch {
        receiver: attr(n, "receiver").ok_or_else(|| at(doc, n, "a switch needs a receiver"))?,
        cases,
        default: default.pop().flatten(),
        line,
    })
}

/// Node `n`'s 1-based line.
fn row(doc: &Document, n: &Node) -> u32 {
    doc.text_pos_at(n.range().start).row
}

fn element(doc: &Document, n: &Node, t: &str) -> Result<Option<Element>, String> {
    let line = row(doc, n);
    Ok(Some(match t {
        "group" => Element::Group {
            title: attr(n, "title").ok_or_else(|| at(doc, n, "a group needs a title"))?,
            twistie: yes(n, "twistie", true),
            expanded: yes(n, "expanded", true),
            readonly: attr(n, "readonly"),
            visible: visible(n),
            look: look(n),
            children: children(doc, n)?,
            line,
        },
        "line" => Element::Line {
            readonly: attr(n, "readonly"),
            visible: visible(n),
            children: children(doc, n)?,
            line,
        },
        "gap" => Element::Gap {
            px: number(n, "hSizePx").unwrap_or(8.0),
            line,
        },
        "label" => {
            children(doc, n)?;
            Element::Label {
                text: match attr(n, "text") {
                    Some(f) => Text::Formula(f),
                    None => Text::Literal(content(doc.input_text(), n)),
                },
                visible: visible(n),
                style: attr(n, "style"),
                link: attr(n, "link"),
                nav: child(n, "link")
                    .map(|k| -> Result<Nav, String> {
                        Ok(Nav {
                            receiver: attr(&k, "receiver")
                                .ok_or_else(|| at(doc, &k, "a link needs a receiver"))?,
                            reference: attr(&k, "ref")
                                .ok_or_else(|| at(doc, &k, "a link needs a ref"))?,
                        })
                    })
                    .transpose()?,
                tooltip: tooltip(doc, n),
                look: look(n),
                line,
            }
        }
        "input" => {
            children(doc, n)?;
            let kind = match n.attribute("type").unwrap_or("text") {
                "text" => InputKind::Text,
                "check" => InputKind::Check,
                "combo" => InputKind::Combo,
                "radio" => InputKind::Radio,
                "password" => InputKind::Password,
                "toggle" => InputKind::Toggle,
                other => {
                    return Err(at(
                        doc,
                        n,
                        format!(
                            "an input's type is text, combo, radio, check, password or toggle, \
                             not {other}"
                        ),
                    ));
                }
            };
            Element::Input {
                id: attr(n, "id").unwrap_or_default(),
                kind,
                receiver: attr(n, "receiver")
                    .ok_or_else(|| at(doc, n, "an input needs a receiver"))?,
                values: attr(n, "values"),
                key: attr(n, "key"),
                write: attr(n, "write"),
                editable: yes(n, "editable", false),
                autoselect: yes(n, "autoselect", false),
                style: attr(n, "style"),
                text: attr(n, "text"),
                img: attr(n, "img"),
                visible_items: number(n, "visibleItemCount"),
                link: attr(n, "link"),
                readonly: attr(n, "readonly"),
                visible: visible(n),
                validators: Box::new(validators(doc, n)?),
                tooltip: tooltip(doc, n),
                look: look(n),
                line,
            }
        }
        // ECU-017.
        "progressbar" => {
            let kind = match n
                .attribute("type")
                .unwrap_or("text")
                .to_ascii_lowercase()
                .as_str()
            {
                "both" => ProgressKind::Both,
                "graphic" => ProgressKind::Graphic,
                "text" => ProgressKind::Text,
                other => {
                    return Err(at(
                        doc,
                        n,
                        format!("a progressBar's type is both, graphic or text, not {other}"),
                    ));
                }
            };
            Element::ProgressBar {
                kind,
                visible: visible(n),
                look: look(n),
                line,
            }
        }
        "action" => {
            children(doc, n)?;
            Element::Action {
                id: attr(n, "id").unwrap_or_default(),
                name: attr(n, "name").ok_or_else(|| at(doc, n, "an action needs a name"))?,
                arguments: attr(n, "arguments").unwrap_or_default(),
                button: n.attribute("type") == Some("button"),
                text: match attr(n, "text") {
                    Some(t) => Text::Formula(t),
                    None => Text::Literal(content(doc.input_text(), n)),
                },
                img: attr(n, "img"),
                show_icon: yes(n, "showIcon", yes(n, "showImg", true)),
                refresh: yes(n, "refresh", true),
                readonly: attr(n, "readonly"),
                visible: visible(n),
                tooltip: tooltip(doc, n),
                look: look(n),
                line,
            }
        }
        // ECU-032, ECU-034.
        "open" => Element::Open(Box::new(open(doc, n, line)?)),
        // ECU-036.
        "browser" => Element::Browser {
            url: attr(n, "url").ok_or_else(|| at(doc, n, "a browser needs a url"))?,
            readonly: attr(n, "readonly"),
            visible: visible(n),
            look: look(n),
            line,
        },
        // ECU-037.
        "mailto" => {
            let body = attr(n, "body")
                .or_else(|| Some(content(doc.input_text(), n)).filter(|b| !b.trim().is_empty()));
            Element::Mailto(Box::new(Mailto {
                to: attr(n, "to"),
                cc: attr(n, "cc"),
                bcc: attr(n, "bcc"),
                subject: attr(n, "subject"),
                body,
                text: attr(n, "text"),
                button: n.attribute("type") == Some("button"),
                img: attr(n, "img"),
                look: look(n),
                readonly: attr(n, "readonly"),
                visible: visible(n),
                tooltip: tooltip(doc, n),
                line,
            }))
        }
        // ECU-019.
        "table" => Element::Table(Box::new(table(doc, n, line)?)),
        // ECU-020 to ECU-022.
        "puretable" => Element::PureTable(Box::new(pure_table(doc, n, line)?)),
        // ECU-007: static tabs and tabs a loop generates.
        "tabbedpane" => {
            let mut tabs = Vec::new();
            for c in n.children().filter(Node::is_element) {
                match tag(&c).as_str() {
                    "tab" => tabs.push(Tabs::Static(tab(doc, &c)?)),
                    "loop" => tabs.push(Tabs::Loop {
                        receiver: attr(&c, "receiver")
                            .ok_or_else(|| at(doc, &c, "a loop needs a receiver"))?,
                        variable: attr(&c, "variable"),
                        tabs: c
                            .children()
                            .filter(|k| tag(k) == "tab")
                            .map(|k| tab(doc, &k))
                            .collect::<Result<_, _>>()?,
                    }),
                    _ => {}
                }
            }
            Element::TabbedPane {
                readonly: attr(n, "readonly"),
                tabs,
                line,
            }
        }
        // ECU-023.
        "img" => Element::Img {
            src: attr(n, "src").ok_or_else(|| at(doc, n, "an img needs a src"))?,
            tooltip: tooltip(doc, n),
            visible: visible(n),
            line,
        },
        // ECU-024, ECU-026.
        "tree" => {
            let node = child(n, "treeNode");
            let on_click =
                match child(n, "treeNotifications").and_then(|t| child(&t, "onClickEvent")) {
                    Some(e) => e
                        .children()
                        .filter(|k| tag(k) == "performevent")
                        .map(|k| perform(doc, &k))
                        .collect::<Result<_, _>>()?,
                    None => Vec::new(),
                };
            Element::Tree(Box::new(Tree {
                root: attr(n, "root").ok_or_else(|| at(doc, n, "a tree needs a root"))?,
                children: node.as_ref().and_then(|k| attr(k, "children")),
                name: node.as_ref().and_then(|k| attr(k, "name")),
                icon: node.as_ref().and_then(|k| attr(k, "icon")),
                on_click,
                look: look(n),
                visible: visible(n),
                line,
            }))
        }
        // ECU-027.
        "loop" => Element::Loop {
            receiver: attr(n, "receiver").ok_or_else(|| at(doc, n, "a loop needs a receiver"))?,
            variable: attr(n, "variable"),
            children: children(doc, n)?,
            line,
        },
        // ECU-028.
        "switch" => Element::Switch(Box::new(switch(doc, n, line)?)),
        // ECU-029.
        "instantiation" => {
            let ty = n
                .attribute("type")
                .ok_or_else(|| at(doc, n, "an instantiation needs a type"))?;
            Element::Instantiation(Box::new(Instantiation {
                receiver: attr(n, "receiver")
                    .ok_or_else(|| at(doc, n, "an instantiation needs a receiver"))?,
                kind: InstantiationKind::of(ty).ok_or_else(|| {
                    at(
                        doc,
                        n,
                        format!(
                            "an instantiation's type is link, button, combo, combo link or \
                             combo button, not {ty}"
                        ),
                    )
                })?,
                name: attr(n, "name"),
                text: attr(n, "text"),
                readonly: attr(n, "readonly"),
                visible: visible(n),
                always_show_dialog: yes(n, "alwaysShowDialog", false),
                prefetch: yes(n, "prefetch", false),
                img: attr(n, "img"),
                visible_items: number(n, "visibleItemCount"),
                look: look(n),
                tooltip: tooltip(doc, n),
                line,
            }))
        }
        // ECU-030.
        "include" => Element::Include {
            reference: attr(n, "ref").ok_or_else(|| at(doc, n, "an include needs a ref"))?,
            receiver: attr(n, "receiver")
                .ok_or_else(|| at(doc, n, "an include needs a receiver"))?,
            buttons: IncludeButton::parse(n.attribute("showButtons").unwrap_or(""))
                .map_err(|e| at(doc, n, e))?,
            readonly: attr(n, "readonly"),
            visible: visible(n),
            line,
        },
        // Read with the element they belong to.
        "tooltip" | "inputvalidators" | "tabnotifications" | "treenode" | "treenotifications"
        | "link" => {
            return Ok(None);
        }
        // The schema check refuses an element out of place before this reads it.
        other => return Err(at(doc, n, format!("<{other}> is no form UI element here"))),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis>
  <!-- <form id="off" title="Commented out"/> -->
  <form id="main" title="Main" readonly="false">
    <group title="Place" expanded="false">
      <line>
        <label>Place</label>
        <gap hSizePx="100"/>
        <input id="place" receiver="parameter('Place')"/>
      </line>
      <label text="$Place"/>
    </group>
    <input type="check" receiver="parameter('On')"/>
    <input type="combo" receiver="parameter('Side')" values="Pair{'1','one'}, Pair{'2','two'}"/>
    <action name="config.save" type="button" readonly="true" arguments="this">Save</action>
    <browser url="'x'"/>
  </form>
  <form id="other" title="=$Place" visible="false"/>
  <messageForm id="m" title="M"/>
</uis>"#;

    #[test]
    fn a_form_ui_document_reads_into_its_tree() {
        // ECC-024 AC: the definition opens; every core element is read.
        let u = parse(DOC).unwrap();
        assert_eq!(u.forms.len(), 2);
        let f = &u.forms[0];
        assert_eq!((f.id.as_str(), f.title.as_str()), ("main", "Main"));
        assert_eq!(f.readonly.as_deref(), Some("false"));
        let Element::Group {
            title,
            expanded,
            twistie,
            children,
            ..
        } = &f.children[0]
        else {
            panic!("a group")
        };
        assert_eq!(
            (title.as_str(), *expanded, *twistie),
            ("Place", false, true)
        );
        let Element::Line { children: line, .. } = &children[0] else {
            panic!("a line")
        };
        assert_eq!(
            line[0],
            Element::Label {
                text: Text::Literal("Place".into()),
                visible: "true".into(),
                style: None,
                link: None,
                nav: None,
                tooltip: None,
                look: Look::default(),
                line: 7,
            }
        );
        assert_eq!(line[1], Element::Gap { px: 100.0, line: 8 });
        assert_eq!(f.line, 4);
        assert!(
            matches!(&line[2], Element::Input { kind: InputKind::Text, receiver, .. }
            if receiver == "parameter('Place')")
        );
        assert!(
            matches!(&children[1], Element::Label { text: Text::Formula(t), .. } if t == "$Place")
        );
        assert!(matches!(
            &f.children[1],
            Element::Input {
                kind: InputKind::Check,
                ..
            }
        ));
        assert!(matches!(
            &f.children[2],
            Element::Input {
                kind: InputKind::Combo,
                values: Some(_),
                ..
            }
        ));
        assert!(
            matches!(&f.children[3], Element::Action { button: true, readonly: Some(r), text: Text::Literal(t), .. }
            if r == "true" && t == "Save")
        );
        assert!(matches!(&f.children[4], Element::Browser { url, line: 16, .. } if url == "'x'"));
        // ECU-005 AC: a document with every element reads.
        assert!(parse(crate::config_form_schema::EVERY).is_ok());
        assert_eq!(u.forms[1].visible, "false");
    }

    #[test]
    fn switches_instantiations_and_includes_are_validated() {
        // ECU-028 AC: a switch without a default is refused; case values are unique.
        let wrap = |inner: &str| format!("<uis><form id='a' title='A'>{inner}</form></uis>");
        let no_default = parse(&wrap(
            "<switch receiver='$P'><case on='1'><label>one</label></case></switch>",
        ));
        assert!(no_default.unwrap_err().contains("exactly one default"));
        let twice = parse(&wrap(
            "<switch receiver='$P'><case on='1'/><case on='1'/><default/></switch>",
        ));
        assert!(twice.unwrap_err().contains("a second case on 1"));
        let two = parse(&wrap(
            "<switch receiver='$P'><case on='1'><label>a</label><label>b</label></case>\
             <default/></switch>",
        ));
        assert!(two.unwrap_err().contains("one label or input"));
        let ok = parse(&wrap(
            "<switch receiver='$P'><case on='1'><label>one</label></case>\
             <default on='x' variable='y'><input receiver=\"parameter('P')\"/></default></switch>",
        ))
        .unwrap();
        let Element::Switch(sw) = &ok.forms[0].children[0] else {
            panic!("a switch");
        };
        assert_eq!(sw.cases.len(), 1);
        assert!(matches!(sw.default, Some(Element::Input { .. })));
        // ECU-029: the five types; ECU-030: the known buttons.
        let kinds: Vec<InstantiationKind> =
            ["link", "button", "combo", "combo link", "combo button"]
                .iter()
                .map(|k| InstantiationKind::of(k).unwrap())
                .collect();
        assert_eq!(kinds.len(), 5);
        assert!(
            parse(&wrap("<instantiation receiver=\"'P'\" type='list'/>"))
                .unwrap_err()
                .contains("not list")
        );
        let inc = parse(&wrap(
            "<include ref='b' receiver='this' showButtons='DELETE|MOVE'/>",
        ))
        .unwrap();
        assert!(matches!(&inc.forms[0].children[0],
            Element::Include { buttons, .. } if *buttons == [IncludeButton::Delete, IncludeButton::Move]));
        // ECU-034: a dialog with OK needs an ok command; ECU-032: the three types.
        assert!(
            parse(&wrap(
                "<open ref='b' receiver='this'><dialog buttons='ok|cancel'/></open>"
            ))
            .unwrap_err()
            .contains("needs an ok command")
        );
        assert!(
            parse(&wrap("<open ref='b' receiver='this' type='menu'/>"))
                .unwrap_err()
                .contains("not menu")
        );
        let o = parse(&wrap(
            "<open ref='b' receiver='this' text='Go'>  to\n  the   page \
             <dialog buttons='yes|no'><command event='yes' name='config.save'/></dialog></open>",
        ))
        .unwrap();
        let Element::Open(o) = &o.forms[0].children[0] else {
            panic!("an open");
        };
        assert_eq!(o.content, "to the page");
        let d = o.dialog.as_ref().unwrap();
        assert_eq!(d.buttons, [Button::Yes, Button::No]);
        assert_eq!(d.commands[0].event, CommandEvent::Yes);
        assert!(
            parse(&wrap(
                "<include ref='b' receiver='this' showButtons='COPY'/>"
            ))
            .unwrap_err()
            .contains("COPY is no include button")
        );
    }

    #[test]
    fn content_keeps_references_and_collapses_typed_blanks() {
        // ECU-018 AC: three typed blanks show one, three blank references three; a line
        // feed reference breaks the line; entities are their characters.
        let u = parse(
            "<uis><form id='a' title='A'>\
             <label>a   b</label><label>c&#32;&#32;&#32;d</label>\
             <label> x&#10;y &amp; z </label>\
             <input type='radio' receiver=\"parameter('P')\" style='vertical'/>\
             <progressBar type='both'/></form></uis>",
        )
        .unwrap();
        let texts: Vec<String> = u.forms[0]
            .children
            .iter()
            .filter_map(|e| match e {
                Element::Label {
                    text: Text::Literal(t),
                    ..
                } => Some(t.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["a b", "c   d", "x\ny & z"]);
        assert!(matches!(
            &u.forms[0].children[3],
            Element::Input {
                kind: InputKind::Radio,
                style: Some(s),
                ..
            } if s == "vertical"
        ));
        assert!(matches!(
            &u.forms[0].children[4],
            Element::ProgressBar {
                kind: ProgressKind::Both,
                ..
            }
        ));
        assert!(
            parse("<uis><form id='a' title='A'><input type='slider' receiver='x'/></form></uis>")
                .is_err()
        );
    }

    #[test]
    fn structure_errors_name_their_line() {
        // ECU-001 AC: a nesting violation is reported.
        for (xml, what) in [
            (
                "<uis><form id='a' title='A'><line><group title='g'/></line></form></uis>",
                "line 1: group cannot be in line",
            ),
            ("<uis>\n<form title='A'/></uis>", "line 2: form needs id"),
            (
                "<uis><form id='a' title='A'/><form id='a' title='B'/></uis>",
                "a second form with id a",
            ),
            ("<form id='a' title='A'/>", "the root element is uis"),
            (
                "<uis><form id='a' title='A'><blink/></form></uis>",
                "there is no element blink",
            ),
            (
                "<uis><form id='a' title='A'><input/></form></uis>",
                "input needs receiver",
            ),
            ("<uis><form id='a' title='A'>", ""),
        ] {
            let e = parse(xml).unwrap_err();
            assert!(e.contains(what), "{xml}: {e}");
        }
    }
}
