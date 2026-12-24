//! The user manual and context help (UI-004, UI-005; ADR-0229).
//!
//! The manual's chapters are Markdown files under `docs/manual/<language>/`, embedded by the
//! build script. A chapter holds topics in three parts (Basics, Proceed as follows,
//! Reference); a topic names the dialogs and panels it documents, so F1 finds it. The tables
//! of commands, shortcuts, properties, settings and check messages are made from the
//! program's own definitions when the manual opens and so cannot drift from them.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use eframe::egui::{self, RichText};
use seized_core::ribbon::{Command, Ribbon};

use crate::i18n::I18n;
use crate::shortcut::Keymap;
use crate::state::AppState;

mod render;
mod search;
#[cfg(test)]
mod tests;

pub use search::Category;
use search::Index;

include!(concat!(env!("OUT_DIR"), "/manual.rs"));

/// The action that opens the topic of the active dialog or panel.
pub const CONTEXT_ACTION: &str = "help.context";
/// The action that opens the manual where it was left.
pub const OPEN_ACTION: &str = "help.manual";
/// The scheme of a topic's address, as the Copy address button gives it.
const SCHEME: &str = "seized-help:/";
/// The start page, whose chapter list is the order of the manual.
const START: &str = "README";
const GLOSSARY: &str = "glossary";
const WINDOW: &str = "manual_window";
const GLOSSARY_WINDOW: &str = "manual_glossary";

/// The part of a chapter a topic belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// The text under the chapter's title.
    Overview,
    Basics,
    Procedures,
    Reference,
}

impl Part {
    /// The parts with a heading of their own.
    const HEADED: [Part; 3] = [Part::Basics, Part::Procedures, Part::Reference];

    fn label(self) -> &'static str {
        match self {
            Part::Overview => "Overview",
            Part::Basics => "Basics",
            Part::Procedures => "Proceed as follows",
            Part::Reference => "Reference",
        }
    }
}

/// A run of text within a paragraph, list item or table cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    Text(String),
    /// A text of the user interface.
    Bold(String),
    Code(String),
    Link {
        text: String,
        /// `chapter#topic`, or a web address.
        target: String,
    },
}

impl Span {
    fn text(&self) -> &str {
        match self {
            Span::Text(t) | Span::Bold(t) | Span::Code(t) | Span::Link { text: t, .. } => t,
        }
    }
}

type Spans = Vec<Span>;

/// A generated topic: its key within the chapter (the same in every language), its title and
/// its table.
type Generated = (String, String, Block);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(Spans),
    Note(Spans),
    Code(String),
    Item {
        /// The number of an ordered list's item; none for a bullet.
        number: Option<u32>,
        level: usize,
        spans: Spans,
    },
    Table {
        head: Vec<Spans>,
        rows: Vec<Vec<Spans>>,
    },
}

impl Block {
    fn spans(&self) -> Vec<&Spans> {
        match self {
            Block::Paragraph(s) | Block::Note(s) | Block::Item { spans: s, .. } => vec![s],
            Block::Code(_) => Vec::new(),
            Block::Table { head, rows } => head.iter().chain(rows.iter().flatten()).collect(),
        }
    }
}

/// One page of the manual.
#[derive(Debug, Clone)]
pub struct Topic {
    /// `chapter#topic`, or `chapter` for the chapter's overview; the same in every language.
    pub address: String,
    pub title: String,
    pub part: Part,
    /// What it documents: a dialog's English title, `#<window id>`, `panel:<English title>`
    /// or `backstage:<English label>`.
    pub contexts: Vec<String>,
    pub blocks: Vec<Block>,
}

/// A chapter: its topics, the overview first.
#[derive(Debug, Clone)]
pub struct Chapter {
    pub key: String,
    pub topics: Vec<Topic>,
}

impl Chapter {
    fn title(&self) -> &str {
        &self.topics[0].title
    }
}

/// The manual in one language.
pub struct Manual {
    pub chapters: Vec<Chapter>,
    index: Index,
    /// The manual's language, for the names of the parts.
    i18n: I18n,
}

/// What a `{cmd:…}` in the text is resolved with: where the commands are and their keys.
pub struct Commands<'a> {
    pub actions: &'a seized_core::action::ActionRegistry<AppState>,
    pub ribbon: &'a Ribbon,
    pub keys: &'a Keymap,
    pub i18n: &'a I18n,
}

impl Commands<'_> {
    /// Where a command is, ending in its label; none for an unknown command and for one that
    /// only scripts and the command line can call.
    fn path(&self, id: &str) -> Option<String> {
        let def = self.actions.get(id)?;
        let i = self.i18n;
        let command = Command::new(id);
        let placed = self
            .ribbon
            .entries()
            .find(|(_, _, e)| e.command == command)
            .map(|(t, g, e)| {
                let label = e.label.as_deref().unwrap_or(def.label);
                [t.title.as_str(), g.title.as_str(), label].map(|x| i.tr(x))
            });
        Some(match placed {
            Some(p) => p.join(" > "),
            None if crate::backstage::backstage_actions().any(|a| a == id) => {
                [i.tr("File"), i.tr(def.label)].join(" > ")
            }
            None if def.channels.ribbon || crate::actions::found_only(def) => {
                [i.tr("Find command"), i.tr(def.label)].join(" > ")
            }
            None => return None,
        })
    }

    /// A command as the tables name it: where it is, or its label when that is nowhere.
    fn name(&self, def: &seized_core::action::ActionDef) -> String {
        self.path(def.id)
            .unwrap_or_else(|| self.i18n.tr(def.label).to_string())
    }

    fn keys(&self, id: &str) -> String {
        self.keys.keys(id).join(", ")
    }
}

/// The files of the manual in `lang`, without their extension.
fn sources(lang: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    MANUAL
        .iter()
        .filter(move |(l, _, _)| *l == lang)
        .map(|(_, name, text)| (*name, *text))
}

impl Manual {
    /// The manual in `commands`' language, with the generated chapters.
    pub fn load(commands: &Commands) -> Result<Manual, String> {
        let lang = commands.i18n.lang();
        // An interface language without a manual reads the English one.
        let lang = match sources(lang).next() {
            Some(_) => lang,
            None => "en",
        };
        let files: BTreeMap<&str, &str> = sources(lang).collect();
        let start = files
            .get(START)
            .ok_or_else(|| format!("{lang}: no {START}.md"))?;
        let mut chapters = vec![parse(START, start, commands)?];
        let listed: Vec<String> = chapters[0].topics[0]
            .blocks
            .iter()
            .flat_map(Block::spans)
            .flatten()
            .filter_map(|s| match s {
                Span::Link { target, .. }
                    if !target.contains(['#', ':']) && generated_title(target).is_none() =>
                {
                    Some(target.clone())
                }
                _ => None,
            })
            .collect();
        for key in listed {
            if chapters.iter().any(|c| c.key == key) {
                continue;
            }
            let text = files
                .get(key.as_str())
                .ok_or_else(|| format!("{lang}/{START}.md: no chapter {key}"))?;
            chapters.push(parse(&key, text, commands)?);
        }
        chapters.extend(GENERATED.iter().map(|(k, t)| generated(k, t, commands)));
        let index = Index::new(&chapters, files.get("synonyms").copied().unwrap_or(""));
        Ok(Manual {
            chapters,
            index,
            i18n: commands.i18n.clone(),
        })
    }

    fn part(&self, part: Part) -> &str {
        self.i18n.tr(part.label())
    }

    pub fn topics(&self) -> impl Iterator<Item = &Topic> {
        self.chapters.iter().flat_map(|c| &c.topics)
    }

    pub fn topic(&self, address: &str) -> Option<&Topic> {
        self.topics().find(|t| t.address == address)
    }
}

/// A chapter from its Markdown. The format is the part of Markdown the manual uses; anything
/// else is an error, so a chapter reads the same here and on a code hosting page.
fn parse(key: &str, text: &str, commands: &Commands) -> Result<Chapter, String> {
    let mut topics: Vec<Topic> = Vec::new();
    let mut part = Part::Overview;
    let mut anchor: Option<String> = None;
    let mut contexts: Vec<String> = Vec::new();
    let mut lines = text.lines().enumerate().peekable();
    while let Some((n, line)) = lines.next() {
        let fail = |what: &str| format!("{key}.md:{}: {what}: {line}", n + 1);
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(title) = trimmed.strip_prefix("# ") {
            if !topics.is_empty() {
                return Err(fail("a second title"));
            }
            topics.push(Topic {
                address: key.to_string(),
                title: title.to_string(),
                part,
                contexts: std::mem::take(&mut contexts),
                blocks: Vec::new(),
            });
            continue;
        }
        if let Some(title) = trimmed.strip_prefix("## ") {
            part = Part::HEADED
                .into_iter()
                .find(|p| commands.i18n.tr(p.label()) == title)
                .ok_or_else(|| fail("not a part of a chapter"))?;
            continue;
        }
        if let Some(title) = trimmed.strip_prefix("### ") {
            let id = anchor
                .take()
                .ok_or_else(|| fail("a topic without an anchor"))?;
            if part == Part::Overview {
                return Err(fail("a topic outside the parts"));
            }
            topics.push(Topic {
                address: format!("{key}#{id}"),
                title: title.to_string(),
                part,
                contexts: std::mem::take(&mut contexts),
                blocks: Vec::new(),
            });
            continue;
        }
        if let Some(id) = trimmed
            .strip_prefix("<a id=\"")
            .and_then(|r| r.strip_suffix("\"></a>"))
        {
            anchor = Some(id.to_string());
            continue;
        }
        if let Some(list) = trimmed
            .strip_prefix("<!-- help: ")
            .and_then(|r| r.strip_suffix(" -->"))
        {
            contexts.extend(list.split(';').map(|c| c.trim().to_string()));
            continue;
        }
        let topic = topics
            .last_mut()
            .ok_or_else(|| fail("text before the title"))?;
        if anchor.is_some() || trimmed.starts_with('#') || trimmed.starts_with('<') {
            return Err(fail("not understood"));
        }
        if trimmed.starts_with("```") {
            let mut code = Vec::new();
            loop {
                match lines.next() {
                    Some((_, l)) if l.trim_end() == "```" => break,
                    Some((_, l)) => code.push(l),
                    None => return Err(fail("an unclosed code block")),
                }
            }
            topic.blocks.push(Block::Code(code.join("\n")));
            continue;
        }
        if trimmed.starts_with('|') {
            let cells = |l: &str| -> Result<Vec<Spans>, String> {
                l.trim()
                    .trim_matches('|')
                    .split('|')
                    .map(|c| inline(c.trim(), key, commands).map_err(|e| fail(&e)))
                    .collect()
            };
            let head = cells(trimmed)?;
            let rule = lines.next().map_or("", |(_, l)| l.trim());
            if rule.is_empty() || !rule.chars().all(|c| "|-: ".contains(c)) {
                return Err(fail("a table without a rule under its head"));
            }
            let mut rows = Vec::new();
            while let Some((_, l)) = lines.next_if(|(_, l)| l.starts_with('|')) {
                let row = cells(l)?;
                if row.len() != head.len() {
                    return Err(fail(&format!("a table row of another length ({l})")));
                }
                rows.push(row);
            }
            topic.blocks.push(Block::Table { head, rows });
            continue;
        }
        // A paragraph, note or list item runs on over the lines that start nothing else.
        let indent = trimmed.len() - trimmed.trim_start().len();
        let body = trimmed.trim_start();
        let (kind, first) = if let Some(r) = body.strip_prefix("> ") {
            (Some(None), r)
        } else if let Some((number, r)) = item(body) {
            (Some(Some(number)), r)
        } else {
            (None, body)
        };
        let mut text = first.to_string();
        while let Some((_, l)) = lines.next_if(|(_, l)| {
            let l = l.trim();
            !l.is_empty()
                && !l.starts_with(['|', '#', '<', '`'])
                && item(l).is_none()
                && (kind == Some(None) || !l.starts_with("> "))
        }) {
            text.push(' ');
            text.push_str(l.trim().trim_start_matches("> "));
        }
        let spans = inline(&text, key, commands).map_err(|e| fail(&e))?;
        topic.blocks.push(match kind {
            None => Block::Paragraph(spans),
            Some(None) => Block::Note(spans),
            Some(Some(number)) => Block::Item {
                number,
                level: usize::from(indent > 1),
                spans,
            },
        });
    }
    if topics.is_empty() {
        return Err(format!("{key}.md: no title"));
    }
    Ok(Chapter {
        key: key.to_string(),
        topics,
    })
}

/// The number (none for a bullet) and the text of a list item.
fn item(line: &str) -> Option<(Option<u32>, &str)> {
    if let Some(r) = line.strip_prefix("* ") {
        return Some((None, r));
    }
    let (n, r) = line.split_once(". ")?;
    Some((Some(n.parse().ok()?), r))
}

/// The runs of `text`: `**bold**`, `` `code` ``, `[text](chapter.md#topic)` and
/// `{cmd:<action id>}`, which becomes the command's place and shortcut, and `{table:<key>}`, a
/// link to a generated chapter.
fn inline(text: &str, chapter: &str, commands: &Commands) -> Result<Spans, String> {
    let mut out: Spans = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let special = if let Some(r) = rest.strip_prefix("**") {
            let (bold, r) = r.split_once("**").ok_or("unclosed **")?;
            Some((vec![Span::Bold(bold.to_string())], r))
        } else if let Some(r) = rest.strip_prefix('`') {
            let (code, r) = r.split_once('`').ok_or("unclosed `")?;
            Some((vec![Span::Code(code.to_string())], r))
        } else if let Some(r) = rest.strip_prefix("{cmd:") {
            let (id, r) = r.split_once('}').ok_or("unclosed {cmd:")?;
            let path = commands
                .path(id)
                .ok_or_else(|| format!("no command {id} in the window"))?;
            let mut spans = vec![Span::Bold(path)];
            let keys = commands.keys(id);
            if !keys.is_empty() {
                spans.push(Span::Text(format!(" ({keys})")));
            }
            Some((spans, r))
        } else if let Some(r) = rest.strip_prefix("{table:") {
            let (key, r) = r.split_once('}').ok_or("unclosed {table:")?;
            let title = generated_title(key).ok_or_else(|| format!("no table {key}"))?;
            let link = Span::Link {
                text: commands.i18n.tr(title).to_string(),
                target: key.to_string(),
            };
            Some((vec![link], r))
        } else if let Some((label, r)) = rest.strip_prefix('[').and_then(|r| r.split_once("](")) {
            let (target, r) = r.split_once(')').ok_or("unclosed link")?;
            let link = Span::Link {
                text: label.to_string(),
                target: link_target(target, chapter),
            };
            Some((vec![link], r))
        } else {
            None
        };
        match special {
            Some((spans, r)) => {
                if !plain.is_empty() {
                    out.push(Span::Text(std::mem::take(&mut plain)));
                }
                out.extend(spans);
                rest = r;
            }
            None => {
                plain.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    if !plain.is_empty() {
        out.push(Span::Text(plain));
    }
    Ok(out)
}

/// A Markdown link's target as an address: `cables.md#numbering` is `cables#numbering`.
fn link_target(target: &str, chapter: &str) -> String {
    if target.contains("://") {
        return target.to_string();
    }
    match target.split_once('#') {
        Some(("", id)) => format!("{chapter}#{id}"),
        Some((file, id)) => format!("{}#{id}", file.trim_end_matches(".md")),
        None => target.trim_end_matches(".md").to_string(),
    }
}

fn plain(text: &str) -> Spans {
    vec![Span::Text(text.to_string())]
}

/// The chapters made from the program's definitions, with their titles; they follow the
/// written ones.
const GENERATED: [(&str, &str); 5] = [
    ("commands", "Commands"),
    ("shortcuts", "Keyboard shortcuts"),
    ("settings", "Settings"),
    ("messages", "Check messages"),
    ("properties", "Properties"),
];

fn generated_title(key: &str) -> Option<&'static str> {
    GENERATED.iter().find(|(k, _)| *k == key).map(|(_, t)| *t)
}

fn generated(key: &str, title: &str, c: &Commands) -> Chapter {
    let i = c.i18n;
    let (intro, topics) = match key {
        "commands" => (COMMANDS_INTRO, command_tables(c)),
        "shortcuts" => (SHORTCUTS_INTRO, shortcut_tables(c)),
        "settings" => (SETTINGS_INTRO, setting_tables(i)),
        "messages" => (MESSAGES_INTRO, message_tables(i)),
        _ => (PROPERTIES_INTRO, property_tables(i)),
    };
    let mut out = vec![Topic {
        address: key.to_string(),
        title: i.tr(title).to_string(),
        part: Part::Overview,
        contexts: Vec::new(),
        blocks: vec![Block::Paragraph(plain(i.tr(intro)))],
    }];
    out.extend(topics.into_iter().map(|(id, title, table)| Topic {
        address: format!("{key}#{id}"),
        title,
        part: Part::Reference,
        contexts: Vec::new(),
        blocks: vec![table],
    }));
    Chapter {
        key: key.to_string(),
        topics: out,
    }
}

const COMMANDS_INTRO: &str = "Every command of the program with its place in the ribbon, its shortcut and the name that scripts and the command line call it by. This list is made from the program itself.";
const SHORTCUTS_INTRO: &str = "The commands that have a keyboard shortcut, with your own changes. This list is made from the program itself.";
const SETTINGS_INTRO: &str = "Every setting with its page in the Settings dialog, its name for scripts and its default. This list is made from the program itself.";
const MESSAGES_INTRO: &str = "Every message a check run can write, with its number and what to do about it. This list is made from the program itself.";
const PROPERTIES_INTRO: &str = "Every property of parts, functions, connections, pages and projects with its name for scripts and forms. This list is made from the program itself.";

/// A table with translated column titles.
fn table(i: &I18n, head: &[&str], rows: Vec<Vec<Spans>>) -> Block {
    Block::Table {
        head: head.iter().map(|h| plain(i.tr(h))).collect(),
        rows,
    }
}

/// A generated topic's key from its English title.
fn slug(english: &str) -> String {
    let words: Vec<String> = english
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    words.join("-")
}

fn code(text: &str) -> Spans {
    vec![Span::Code(text.to_string())]
}

fn command_tables(c: &Commands) -> Vec<Generated> {
    let i = c.i18n;
    let mut groups: BTreeMap<&str, Vec<Vec<Spans>>> = BTreeMap::new();
    for d in c.actions.defs() {
        groups
            .entry(crate::actions::category(d.id))
            .or_default()
            .push(vec![
                vec![Span::Bold(c.name(d))],
                plain(i.tr(d.description)),
                plain(&c.keys(d.id)),
                code(d.id),
            ]);
    }
    let head = ["Command", "Description", "Shortcut", "Name"];
    groups
        .into_iter()
        .map(|(g, rows)| (slug(g), i.tr(g).to_string(), table(i, &head, rows)))
        .collect()
}

fn shortcut_tables(c: &Commands) -> Vec<Generated> {
    use seized_core::action::KeyScope;
    let i = c.i18n;
    [
        (KeyScope::Global, "Everywhere"),
        (KeyScope::View3d, "Over the 3D view"),
        (
            KeyScope::Harness3d,
            "Over the 3D view of a harness document",
        ),
        (KeyScope::Harness, "In every harness window"),
        (KeyScope::HarnessDrawing, "In a nailboard or cable drawing"),
        (KeyScope::HarnessLibrary, "In the harness library window"),
        (
            KeyScope::HarnessPlacing,
            "While something is placed in a harness window",
        ),
        (
            KeyScope::HarnessStructure,
            "In the harness project structure",
        ),
    ]
    .into_iter()
    .map(|(scope, title)| {
        let mut rows: Vec<(String, Vec<Spans>)> = c
            .actions
            .defs()
            .filter(|d| d.scope == scope)
            .filter_map(|d| {
                let keys = c.keys(d.id);
                let row = vec![
                    code(&keys),
                    vec![Span::Bold(c.name(d))],
                    plain(i.tr(d.description)),
                ];
                (!keys.is_empty()).then_some((keys, row))
            })
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        let rows = rows.into_iter().map(|(_, r)| r).collect();
        (
            slug(title),
            i.tr(title).to_string(),
            table(i, &["Shortcut", "Command", "Description"], rows),
        )
    })
    .collect()
}

fn setting_tables(i: &I18n) -> Vec<Generated> {
    let reg = seized_core::settings::SettingsRegistry::standard();
    let mut pages: BTreeMap<String, Vec<Vec<Spans>>> = BTreeMap::new();
    for d in reg.iter().filter(|d| !d.is_hidden()) {
        pages.entry(d.page_path()).or_default().push(vec![
            vec![Span::Bold(i.tr(d.label).to_string())],
            plain(i.tr(d.description)),
            plain(&seized_core::settings::value_text(&d.default)),
            code(d.path),
        ]);
    }
    let head = ["Setting", "Description", "Default", "Name"];
    pages
        .into_iter()
        .map(|(p, rows)| {
            let title: Vec<&str> = p.split('/').map(|x| i.tr(x)).collect();
            (slug(&p), title.join(" > "), table(i, &head, rows))
        })
        .collect()
}

fn message_tables(i: &I18n) -> Vec<Generated> {
    let mut groups: BTreeMap<u32, Vec<Vec<Spans>>> = BTreeMap::new();
    for r in seized_core::check::rules() {
        groups.entry(r.number() / 1000).or_default().push(vec![
            code(&format!("{:06}", r.number())),
            plain(i.tr(r.text())),
            plain(i.tr(r.help())),
        ]);
    }
    let head = ["Message number", "Message", "What to do"];
    groups
        .into_iter()
        .map(|(g, rows)| {
            let title = format!("{} {g:03}000 – {g:03}999", i.tr("Messages"));
            (format!("{g:03}"), title, table(i, &head, rows))
        })
        .collect()
}

fn property_tables(i: &I18n) -> Vec<Generated> {
    let reg = seized_core::props::PropertyRegistry::shared();
    let mut groups: BTreeMap<(String, String), Vec<Vec<Spans>>> = BTreeMap::new();
    for class in reg.classes() {
        for d in reg.listed(class) {
            groups
                .entry((class.to_string(), d.category.clone()))
                .or_default()
                .push(vec![
                    vec![Span::Bold(i.tr(&d.name).to_string())],
                    plain(i.tr(&d.description)),
                    code(&d.key),
                ]);
        }
    }
    groups
        .into_iter()
        .map(|((class, category), rows)| {
            (
                slug(&format!("{class} {category}")),
                format!("{class}: {}", i.tr(&category)),
                table(i, &["Property", "Description", "Name"], rows),
            )
        })
        .collect()
}

/// The manual window.
#[derive(Default)]
pub struct HelpUi {
    open: bool,
    /// The context action ran: the next frame looks which dialog is on top.
    context_asked: bool,
    /// The manuals read so far, by language; read again when the window opens, so changed
    /// shortcuts and ribbon show.
    manuals: HashMap<String, Rc<Manual>>,
    /// The manual's language when it is not the interface's.
    lang: Option<String>,
    address: String,
    back: Vec<String>,
    forward: Vec<String>,
    query: String,
    category: Category,
    /// The glossary entry shown in its own window.
    term: Option<String>,
    /// The page changed: scroll it to its start.
    scroll_top: bool,
}

impl HelpUi {
    fn go(&mut self, address: &str) {
        if !self.address.is_empty() && self.address != address {
            self.back.push(std::mem::take(&mut self.address));
            self.forward.clear();
        }
        self.address = address.to_string();
        self.scroll_top = true;
    }
}

/// Names the window or modal `id` for the context help, where its id is not a fixed text
/// (`Id::unique("name")`) or its title: `key` is what the topic's `help:` line says.
pub fn name_dialog(ctx: &egui::Context, id: egui::Id, key: &'static str) {
    ctx.data_mut(|d| d.insert_temp(id.with("help_context"), key));
}

/// The address in what the user pasted: `seized-help:/de/cables#numbering` with its
/// language.
fn parse_address(text: &str) -> Option<(&str, &str)> {
    text.trim().strip_prefix(SCHEME)?.split_once('/')
}

impl AppState {
    /// Asks for the topic of what the user is working with (F1).
    pub fn ask_context_help(&mut self) {
        self.help.context_asked = true;
    }

    /// Opens the manual at `address`, or where it was left.
    pub fn open_manual(&mut self, address: Option<&str>) {
        if !self.help.open {
            self.help.open = true;
            self.help.manuals.clear();
        }
        match address {
            Some(a) => self.help.go(a),
            None if self.help.address.is_empty() => self.help.go(START),
            None => {}
        }
    }

    /// The address of the topic shown.
    #[cfg(test)]
    pub fn manual_address(&self) -> &str {
        &self.help.address
    }

    fn manual_lang(&self) -> String {
        self.help
            .lang
            .clone()
            .unwrap_or_else(|| self.i18n.lang().to_string())
    }

    /// The manual in `lang`, read when first needed.
    fn manual(&mut self, lang: &str) -> Rc<Manual> {
        if let Some(m) = self.help.manuals.get(lang) {
            return m.clone();
        }
        let i18n = I18n::new(lang);
        let manual = Manual::load(&Commands {
            actions: &self.actions,
            ribbon: self.ribbon.layout(),
            keys: &self.keymap,
            i18n: &i18n,
        })
        // The tests read every manual this program contains.
        .expect("the embedded manual is valid");
        let manual = Rc::new(manual);
        self.help.manuals.insert(lang.to_string(), manual.clone());
        manual
    }

    /// The panel or view the user is in, as the topics name them, the nearest first.
    fn help_places(&self) -> Vec<String> {
        if let Some(b) = &self.backstage {
            return vec![format!("backstage:{}", b.page.label())];
        }
        if self.production_client.is_some() {
            return vec!["panel:Production".into()];
        }
        self.focused_tab
            .map(|t| format!("panel:{}", t.title()))
            .into_iter()
            .collect()
    }

    /// The address of the topic for the topmost dialog, else for the panel in focus, else
    /// the start page.
    fn context_topic(&mut self, ctx: &egui::Context) -> String {
        let manual = self.manual("en");
        let i = self.i18n.clone();
        let own = [WINDOW, GLOSSARY_WINDOW].map(egui::Id::unique);
        let mut by_id: HashMap<egui::Id, &str> = HashMap::new();
        for t in manual.topics() {
            for c in &t.contexts {
                if c.starts_with("panel:") || c.starts_with("backstage:") {
                    continue;
                }
                let id = match c.strip_prefix('#') {
                    Some(id) => egui::Id::unique(id),
                    None => title_id(i.tr(c)),
                };
                by_id.insert(id, &t.address);
            }
        }
        // Layers from back to front: the last one the manual knows is the active dialog.
        let layers: Vec<egui::LayerId> = ctx.memory(|m| {
            m.layer_ids()
                .filter(|l| m.areas().is_visible(l) && !own.contains(&l.id))
                .collect()
        });
        let named = |key: &str| {
            manual
                .topics()
                .find(|t| t.contexts.iter().any(|c| c == key))
                .map(|t| t.address.clone())
        };
        let dialog = layers.iter().rev().find_map(|l| {
            let name: Option<&'static str> = ctx.data(|d| d.get_temp(l.id.with("help_context")));
            name.and_then(|n| named(&format!("#{n}")))
                .or_else(|| by_id.get(&l.id).map(|a| a.to_string()))
        });
        dialog
            .or_else(|| self.help_places().iter().find_map(|p| named(p)))
            .unwrap_or_else(|| START.to_string())
    }
}

/// The id egui gives a window that has only a title.
fn title_id(title: &str) -> egui::Id {
    use egui::IntoAtoms as _;
    egui::Id::unique(title.into_atoms().text())
}

/// F1 and the manual's windows. Runs before everything else in the frame, so the key works
/// over an open dialog and from a text field.
pub fn show(state: &mut AppState, ctx: &egui::Context) {
    if !state.keys_ui.recording && !messages_take_key(state) {
        for key in state.keymap.keys(CONTEXT_ACTION).to_vec() {
            if let Some(sc) = crate::shortcut::parse(&key)
                && ctx.input_mut(|i| i.consume_shortcut(&sc))
            {
                state.ask_context_help();
            }
        }
    }
    if std::mem::take(&mut state.help.context_asked) {
        let address = state.context_topic(ctx);
        state.help.query.clear();
        state.open_manual(Some(&address));
        ctx.move_to_top(egui::LayerId::new(order(ctx), egui::Id::unique(WINDOW)));
    }
    if state.help.open {
        window(state, ctx);
    }
    glossary_window(state, ctx);
}

/// In the message list the key shows the selected message's own help (RPT-001).
fn messages_take_key(state: &AppState) -> bool {
    state.dialog.is_none()
        && state.focused_tab == Some(crate::dock::Tab::Messages)
        && state.messages_panel.selected.is_some()
}

/// A modal dialog blocks the windows below it; the manual then goes above.
fn order(ctx: &egui::Context) -> egui::Order {
    if ctx.memory(|m| m.top_modal_layer().is_some()) {
        egui::Order::Foreground
    } else {
        egui::Order::Middle
    }
}

fn window(state: &mut AppState, ctx: &egui::Context) {
    let lang = state.manual_lang();
    let manual = state.manual(&lang);
    let i = state.i18n.clone();
    let mut h = std::mem::take(&mut state.help);
    let mut open = true;
    let mut target: Option<String> = None;
    egui::Window::new(i.tr("User manual"))
        .id(egui::Id::unique(WINDOW))
        .order(order(ctx))
        .open(&mut open)
        .default_size([1080.0, 660.0])
        .min_width(560.0)
        .show(ctx, |ui| {
            toolbar(ui, &i, &mut h, &manual, &lang, &mut target);
            ui.separator();
            egui::Panel::left("manual_contents")
                .default_size(270.0)
                .show(ui, |ui| {
                    egui::ScrollArea::both()
                        .id_salt("manual_contents_scroll")
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            if h.query.trim().is_empty() {
                                contents(ui, &h.address, h.scroll_top, &manual, &mut target);
                            } else {
                                results(ui, &i, &mut h, &manual, &mut target);
                            }
                        });
                });
            egui::CentralPanel::default().show(ui, |ui| {
                let mut area = egui::ScrollArea::vertical()
                    .id_salt("manual_page_scroll")
                    .auto_shrink(false);
                if std::mem::take(&mut h.scroll_top) {
                    area = area.vertical_scroll_offset(0.0);
                }
                area.show(ui, |ui| page(ui, &i, &h.address, &manual, &mut target));
            });
        });
    if let Some(t) = target {
        if t.contains("://") {
            ctx.open_url(egui::OpenUrl::new_tab(t));
        } else if t.starts_with(&format!("{GLOSSARY}#")) && h.address != GLOSSARY {
            h.term = Some(t);
        } else {
            h.go(&t);
        }
    }
    h.open = open;
    state.help = h;
}

fn toolbar(
    ui: &mut egui::Ui,
    i: &I18n,
    h: &mut HelpUi,
    manual: &Manual,
    lang: &str,
    target: &mut Option<String>,
) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(!h.back.is_empty(), egui::Button::new(i.tr("Back")))
            .clicked()
            && let Some(a) = h.back.pop()
        {
            h.forward.push(std::mem::replace(&mut h.address, a));
            h.scroll_top = true;
        }
        if ui
            .add_enabled(!h.forward.is_empty(), egui::Button::new(i.tr("Forward")))
            .clicked()
            && let Some(a) = h.forward.pop()
        {
            h.back.push(std::mem::replace(&mut h.address, a));
            h.scroll_top = true;
        }
        if ui.button(i.tr("Start page")).clicked() {
            h.query.clear();
            *target = Some(START.to_string());
        }
        ui.separator();
        let l = ui.label(i.tr("Search"));
        let field = ui
            .add(egui::TextEdit::singleline(&mut h.query).desired_width(200.0))
            .labelled_by(l.id)
            .on_hover_text(i.tr(
                "Words that must all appear; \"quotes\" keep words together, -word leaves topics out. A copied address opens its topic.",
            ));
        if field.changed()
            && let Some((l, address)) = parse_address(&h.query)
            && I18n::is_available(l)
            && manual.topic(address).is_some()
        {
            h.lang = Some(l.to_string());
            *target = Some(address.to_string());
            h.query.clear();
        }
        if field.lost_focus()
            && ui.input(|inp| inp.key_pressed(egui::Key::Enter))
            && let Some(hit) = manual.index.search(&h.query, &h.category).first()
        {
            *target = Some(hit.clone());
        }
        let l = ui.label(i.tr("Search in"));
        egui::ComboBox::from_id_salt("manual_category")
            .selected_text(h.category.label(i, manual))
            .show_ui(ui, |ui| {
                for c in Category::all(manual) {
                    let label = c.label(i, manual);
                    ui.selectable_value(&mut h.category, c, label);
                }
            })
            .response
            .labelled_by(l.id);
        ui.separator();
        let l = ui.label(i.tr("Language"));
        egui::ComboBox::from_id_salt("manual_language")
            .selected_text(language_name(lang))
            .show_ui(ui, |ui| {
                for code in I18n::languages() {
                    if ui
                        .selectable_label(code == lang, language_name(code))
                        .clicked()
                    {
                        h.lang = Some(code.to_string());
                    }
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .button(i.tr("Copy address"))
            .on_hover_text(i.tr(
                "Copy this topic's address, for a support request; pasted into Search it opens the topic",
            ))
            .clicked()
        {
            ui.ctx().copy_text(format!("{SCHEME}{lang}/{}", h.address));
        }
    });
    let ideas = manual.index.suggestions(&h.query, &h.category);
    if !ideas.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.weak(i.tr("Suggestions:"));
            for s in ideas {
                if ui.small_button(&s).clicked() {
                    h.query = search::complete(&h.query, &s);
                }
            }
        });
    }
}

/// A language's own name.
pub(crate) fn language_name(code: &str) -> &str {
    match code {
        "en" => "English",
        "de" => "Deutsch",
        other => other,
    }
}

/// The table of contents. When the page has just `turned`, it opens at the page's entry.
fn contents(
    ui: &mut egui::Ui,
    address: &str,
    turned: bool,
    manual: &Manual,
    target: &mut Option<String>,
) {
    let current = address.split('#').next().unwrap_or("");
    for c in &manual.chapters {
        if c.topics.len() == 1 {
            entry(ui, &c.topics[0], address, target);
            continue;
        }
        let here = c.key == current;
        egui::CollapsingHeader::new(c.title())
            .id_salt(("manual_chapter", &c.key))
            .open((here && turned).then_some(true))
            .show(ui, |ui| {
                if ui
                    .selectable_label(address == c.key, manual.part(Part::Overview))
                    .clicked()
                {
                    *target = Some(c.key.clone());
                }
                for p in Part::HEADED {
                    let mut topics = c.topics.iter().filter(|t| t.part == p).peekable();
                    if topics.peek().is_some() {
                        ui.weak(manual.part(p));
                        for t in topics {
                            let r = entry(ui, t, address, target);
                            if turned && t.address == address {
                                r.scroll_to_me(None);
                            }
                        }
                    }
                }
            });
    }
}

fn entry(
    ui: &mut egui::Ui,
    t: &Topic,
    address: &str,
    target: &mut Option<String>,
) -> egui::Response {
    let r = ui.selectable_label(t.address == address, &t.title);
    if r.clicked() {
        *target = Some(t.address.clone());
    }
    r
}

/// The search's hits, best first, each under its chapter's title.
fn results(
    ui: &mut egui::Ui,
    i: &I18n,
    h: &mut HelpUi,
    manual: &Manual,
    target: &mut Option<String>,
) {
    let hits = manual.index.search(&h.query, &h.category);
    if ui.link(i.tr("Clear search")).clicked() {
        h.query.clear();
    }
    ui.weak(format!("{}: {}", i.tr("Topics found"), hits.len()));
    for a in hits {
        let Some(t) = manual.topic(&a) else { continue };
        entry(ui, t, &h.address, target);
        let key = a.split('#').next().unwrap_or("");
        if let Some(c) = manual.chapters.iter().find(|c| c.key == key) {
            let place = format!("{}, {}", c.title(), manual.part(t.part));
            ui.horizontal(|ui| {
                ui.add_space(ui.spacing().button_padding.x);
                ui.label(RichText::new(place).small());
            });
        }
    }
}

/// The open topic, with the way to its neighbours below.
fn page(ui: &mut egui::Ui, i: &I18n, address: &str, manual: &Manual, target: &mut Option<String>) {
    let topics: Vec<&Topic> = manual.topics().collect();
    let Some(n) = topics.iter().position(|t| t.address == address) else {
        ui.label(i.tr("The manual has no such topic."));
        return;
    };
    let t = topics[n];
    let key = address.split('#').next().unwrap_or("");
    if t.part != Part::Overview
        && let Some(c) = manual.chapters.iter().find(|c| c.key == key)
    {
        ui.horizontal(|ui| {
            if ui.link(c.title()).clicked() {
                *target = Some(c.key.clone());
            }
            ui.weak(manual.part(t.part));
        });
    }
    ui.heading(&t.title);
    ui.add_space(6.0);
    if let Some(a) = render::blocks(ui, address, &t.blocks) {
        *target = Some(a);
    }
    // A chapter's overview lists its topics.
    if t.part == Part::Overview
        && let Some(c) = manual.chapters.iter().find(|c| c.key == key)
    {
        for p in Part::HEADED {
            let mut topics = c.topics.iter().filter(|t| t.part == p).peekable();
            if topics.peek().is_some() {
                ui.add_space(6.0);
                ui.strong(manual.part(p));
                for t in topics {
                    if ui.link(&t.title).clicked() {
                        *target = Some(t.address.clone());
                    }
                }
            }
        }
    }
    ui.add_space(12.0);
    ui.separator();
    ui.horizontal(|ui| {
        if let Some(p) = n.checked_sub(1).map(|k| topics[k])
            && ui.link(format!("⏴ {}", p.title)).clicked()
        {
            *target = Some(p.address.clone());
        }
        if let Some(next) = topics.get(n + 1)
            && ui.link(format!("{} ⏵", next.title)).clicked()
        {
            *target = Some(next.address.clone());
        }
    });
}

/// A glossary term's definition beside the topic it was clicked in.
fn glossary_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(term) = state.help.term.clone() else {
        return;
    };
    let lang = state.manual_lang();
    let manual = state.manual(&lang);
    let i = state.i18n.clone();
    let mut open = state.help.open;
    let mut target = None;
    if let Some(t) = manual.topic(&term) {
        egui::Window::new(i.tr("Glossary"))
            .id(egui::Id::unique(GLOSSARY_WINDOW))
            .order(order(ctx))
            .open(&mut open)
            .default_width(340.0)
            .show(ctx, |ui| {
                ui.strong(&t.title);
                target = render::blocks(ui, &term, &t.blocks);
            });
    }
    if let Some(t) = target {
        if t.starts_with(&format!("{GLOSSARY}#")) {
            state.help.term = Some(t);
        } else {
            state.help.go(&t);
        }
    }
    if !open {
        state.help.term = None;
    }
}
