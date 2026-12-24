//! Instructions, comments and tags of production orders (T12.16, ADR-0213; spec BLD-032,
//! BLD-033, BLD-034): instructions imported from the template at order, enclosure, work step
//! or item level with read confirmation; comments with attachments on orders and items, as
//! mails; and the administrator's tags (at most five) assigned to items.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::mail::MailFile;
use crate::prod_order::{Order, WorkStep};
use crate::prod_work::ItemRef;

/// Where an instruction is shown (BLD-032).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Order,
    Enclosure,
    Step,
    Item,
}

/// An administrator's instruction (BLD-032), with who read and who confirmed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instruction {
    pub level: Level,
    #[serde(default)]
    pub enclosure: String,
    #[serde(default)]
    pub step: Option<WorkStep>,
    /// The line item: a device tag, a connection's "source - target", a cable tag or a
    /// terminal strip.
    #[serde(default)]
    pub item: String,
    pub text: String,
    /// Reading it needs a confirmation.
    #[serde(default)]
    pub confirmation: bool,
    #[serde(default)]
    pub read: BTreeSet<String>,
    #[serde(default)]
    pub confirmed: BTreeSet<String>,
}

/// The instruction template's header (BLD-032), in this order.
pub const INSTRUCTION_HEADER: [&str; 6] = [
    "Level",
    "Enclosure",
    "Work step",
    "Line item",
    "Instruction",
    "Confirmation",
];

/// The instructions of template rows `rows` (BLD-032): the header first; level order,
/// enclosure, work step or line item; work steps by their English names; confirmation y or n
/// (empty: none). The first wrong row refuses the file.
pub fn instructions_from_rows(rows: &[Vec<String>]) -> Result<Vec<Instruction>, String> {
    let header = rows.first().ok_or("The file is empty")?;
    let cell = |r: &[String], k: usize| r.get(k).map(|c| c.trim().to_string()).unwrap_or_default();
    for (k, want) in INSTRUCTION_HEADER.iter().enumerate() {
        if !cell(header, k).eq_ignore_ascii_case(want) {
            return Err(format!(
                "The file does not follow the template: column {} is {:?}, not {want}",
                k + 1,
                cell(header, k)
            ));
        }
    }
    let mut out = Vec::new();
    for (n, r) in rows.iter().enumerate().skip(1) {
        if r.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let row = n + 1;
        let level = match cell(r, 0).to_lowercase().as_str() {
            "order" => Level::Order,
            "enclosure" => Level::Enclosure,
            "work step" | "step" => Level::Step,
            "line item" | "item" => Level::Item,
            other => return Err(format!("Row {row}: {other:?} is no level")),
        };
        let step = match cell(r, 2).to_lowercase().as_str() {
            "" => None,
            "rails and ducts" | "rails+ducts" | "rails_and_ducts" => Some(WorkStep::RailsAndDucts),
            "components" => Some(WorkStep::Components),
            "connections" => Some(WorkStep::Connections),
            other => return Err(format!("Row {row}: {other:?} is no work step")),
        };
        if matches!(level, Level::Step | Level::Item) && step.is_none() {
            return Err(format!("Row {row}: name the work step"));
        }
        if level == Level::Enclosure && cell(r, 1).is_empty() {
            return Err(format!("Row {row}: name the enclosure"));
        }
        if level == Level::Item && cell(r, 3).is_empty() {
            return Err(format!("Row {row}: name the line item"));
        }
        let confirmation = match cell(r, 5).to_lowercase().as_str() {
            "y" | "yes" => true,
            "" | "n" | "no" => false,
            other => return Err(format!("Row {row}: confirmation is y or n, not {other:?}")),
        };
        let text = cell(r, 4);
        if text.is_empty() {
            return Err(format!("Row {row}: the instruction is empty"));
        }
        out.push(Instruction {
            level,
            enclosure: cell(r, 1),
            step,
            item: cell(r, 3),
            text,
            confirmation,
            read: BTreeSet::new(),
            confirmed: BTreeSet::new(),
        });
    }
    Ok(out)
}

/// Marks instruction `index` read by `account` (BLD-032 AC): one that needs a confirmation is
/// only read once confirmed.
pub fn mark_read(o: &mut Order, account: &str, index: usize, confirm: bool) -> Result<(), String> {
    let i = o
        .instructions
        .get_mut(index)
        .ok_or_else(|| format!("The order has no instruction {index}"))?;
    if i.confirmation && !confirm {
        return Err("Confirm the instruction to mark it read".into());
    }
    i.read.insert(account.to_string());
    if confirm {
        i.confirmed.insert(account.to_string());
    }
    Ok(())
}

/// What an instructions icon shows (BLD-032).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Indicator {
    #[default]
    None,
    /// Instructions, none needing a confirmation.
    Plain,
    /// Some need the account's confirmation.
    NeedsConfirmation,
    /// Every one needing a confirmation has the account's.
    AllConfirmed,
}

/// The indicator of instructions `of` for `account`.
pub fn indicator<'a>(of: impl IntoIterator<Item = &'a Instruction>, account: &str) -> Indicator {
    let all: Vec<&Instruction> = of.into_iter().collect();
    if all.is_empty() {
        return Indicator::None;
    }
    let needing: Vec<&&Instruction> = all.iter().filter(|i| i.confirmation).collect();
    if needing.is_empty() {
        Indicator::Plain
    } else if needing.iter().all(|i| i.confirmed.contains(account)) {
        Indicator::AllConfirmed
    } else {
        Indicator::NeedsConfirmation
    }
}

/// The instructions shown where `level` applies (BLD-032): the order's, a step's, an
/// enclosure's or an item's.
pub fn instructions_at<'a>(
    o: &'a Order,
    level: Level,
    step: Option<WorkStep>,
    key: &str,
) -> Vec<&'a Instruction> {
    o.instructions
        .iter()
        .filter(|i| i.level == level)
        .filter(|i| match level {
            Level::Order => true,
            Level::Enclosure => i.enclosure == key,
            Level::Step => i.step == step,
            Level::Item => i.step == step && i.item == key,
        })
        .collect()
}

/// The most a comment's attachments may hold (bytes).
pub const MAX_ATTACHMENTS: usize = 8 * 1024 * 1024;

/// A comment on an order or one of its items (BLD-033), with its files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    /// The item; none for the order.
    pub target: Option<ItemRef>,
    pub author: String,
    pub at: i64,
    pub text: String,
    #[serde(default)]
    pub files: Vec<MailFile>,
}

/// Adds a comment (BLD-033): text or a file; the files within [`MAX_ATTACHMENTS`].
pub fn add_comment(o: &mut Order, c: Comment) -> Result<(), String> {
    if c.text.trim().is_empty() && c.files.is_empty() {
        return Err("Write the comment or attach a file".into());
    }
    if c.files.iter().map(|f| f.data.len()).sum::<usize>() > MAX_ATTACHMENTS {
        return Err(format!(
            "A comment's files hold at most {} MB",
            MAX_ATTACHMENTS / 1024 / 1024
        ));
    }
    if let Some(r) = c.target
        && crate::prod_work::state(o, r).is_none()
    {
        return Err(format!("The order has no item {}", r.key()));
    }
    o.comments.push(c);
    Ok(())
}

/// The item a comment or instruction concerns, as people read it.
pub fn item_label(o: &Order, r: ItemRef) -> String {
    let d = &o.data;
    match r.step {
        WorkStep::RailsAndDucts => d.rails.get(r.index).map(|x| x.designation.clone()),
        WorkStep::Components => d.components.get(r.index).map(|x| x.device_tag.clone()),
        WorkStep::Connections => d
            .connections
            .get(r.index)
            .map(|w| format!("{} - {}", w.from, w.to)),
        WorkStep::Modifications => None,
    }
    .unwrap_or_default()
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br>")
}

/// The mail of comments `indexes` of order `o` (BLD-033): their texts, authors and items,
/// their files attached.
pub fn comment_mail(
    o: &Order,
    indexes: &[usize],
    from: &str,
    to: &[String],
) -> Result<crate::mail::Mail, String> {
    if indexes.is_empty() {
        return Err("Choose the comments to send".into());
    }
    let mut body = format!("<p>{}</p>", html(&o.name));
    let mut files = Vec::new();
    for k in indexes {
        let c = o
            .comments
            .get(*k)
            .ok_or_else(|| format!("The order has no comment {k}"))?;
        let item = c.target.map(|r| item_label(o, r)).unwrap_or_default();
        body.push_str(&format!(
            "<p><b>{}</b> {}<br>{}</p>",
            html(&c.author),
            html(&item),
            html(&c.text)
        ));
        files.extend(c.files.iter().cloned());
    }
    let mail = crate::mail::Mail {
        from: from.to_string(),
        to: to.to_vec(),
        subject: format!("Comments on {}", o.name),
        html: body,
        files,
        ..Default::default()
    };
    Ok(mail)
}

/// Instructions imported into an order (BLD-032): the template's rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportInstructions {
    pub rows: Vec<Vec<String>>,
}

/// Tags assigned to items, or taken off (BLD-034).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagRequest {
    pub items: Vec<ItemRef>,
    pub tag: String,
    pub on: bool,
}

/// Comments to mail (BLD-033): which, and to whom (comma-separated).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailComments {
    pub indexes: Vec<usize>,
    pub to: String,
}

/// The most tags an organization defines (BLD-034).
pub const MAX_TAGS: usize = 5;

/// An administrator's tag (BLD-034): its name and graphic.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub name: String,
    /// A graphic of the collection by name, or a custom one's file name.
    #[serde(default)]
    pub graphic: String,
}

/// Adds tag `t` to `tags` (BLD-034 AC): unique names, at most [`MAX_TAGS`].
pub fn add_tag(tags: &mut Vec<Tag>, t: Tag) -> Result<(), String> {
    let name = t.name.trim();
    if name.is_empty() {
        return Err("Name the tag".into());
    }
    if tags.len() >= MAX_TAGS {
        return Err(format!("There are at most {MAX_TAGS} tags"));
    }
    if tags.iter().any(|x| x.name == name) {
        return Err(format!("There is a tag {name}"));
    }
    tags.push(Tag {
        name: name.to_string(),
        graphic: t.graphic,
    });
    Ok(())
}

/// Assigns tag `tag` to items `items`, or takes it off (BLD-034); not to whole orders, and
/// only tags that `defined` holds.
pub fn tag_items(
    o: &mut Order,
    defined: &[Tag],
    items: &[ItemRef],
    tag: &str,
    on: bool,
) -> Result<(), String> {
    if !defined.iter().any(|t| t.name == tag) {
        return Err(format!("There is no tag {tag}"));
    }
    for r in items {
        if crate::prod_work::state(o, *r).is_none() {
            return Err(format!("The order has no item {}", r.key()));
        }
    }
    for r in items {
        let set = o.tags.entry(r.key()).or_default();
        if on {
            set.insert(tag.to_string());
        } else {
            set.remove(tag);
        }
    }
    o.tags.retain(|_, s| !s.is_empty());
    Ok(())
}

/// The tags of an item.
pub fn tags_of(o: &Order, r: ItemRef) -> BTreeSet<String> {
    o.tags.get(&r.key()).cloned().unwrap_or_default()
}

/// The additional information of an item (BLD-033): what administration supplied with it (a
/// spreadsheet's further columns), read-only.
pub fn additional_info(o: &Order, r: ItemRef) -> BTreeMap<String, String> {
    let d = &o.data;
    match r.step {
        WorkStep::RailsAndDucts => d.rails.get(r.index).map(|x| x.extra.clone()),
        WorkStep::Components => d.components.get(r.index).map(|x| x.extra.clone()),
        WorkStep::Connections => d.connections.get(r.index).map(|x| x.extra.clone()),
        WorkStep::Modifications => None,
    }
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prod_order::{OrderData, template};

    fn order() -> Order {
        Order {
            id: "o".into(),
            name: "Cabinet 1".into(),
            workplaces: Vec::new(),
            created: 0,
            edited: 0,
            in_use_by: None,
            check_mode: false,
            data: crate::prod_order::from_rows(&template())
                .unwrap_or_else(|_| OrderData::default()),
            modification_mode: false,
            modifications: Vec::new(),
            steps: BTreeMap::new(),
            locks: BTreeMap::new(),
            groups: Default::default(),
            history: Vec::new(),
            instructions: Vec::new(),
            comments: Vec::new(),
            tags: BTreeMap::new(),
            activity: Vec::new(),
            people: BTreeMap::new(),
        }
    }

    fn rows(r: &[[&str; 6]]) -> Vec<Vec<String>> {
        std::iter::once(INSTRUCTION_HEADER.map(String::from).to_vec())
            .chain(r.iter().map(|r| r.map(String::from).to_vec()))
            .collect()
    }

    #[test]
    fn an_instruction_needing_confirmation_is_read_only_once_confirmed() {
        // BLD-032 AC.
        let mut o = order();
        o.instructions = instructions_from_rows(&rows(&[
            ["Order", "", "", "", "Wear gloves", "y"],
            ["Work step", "", "Connections", "", "Torque 0.5 Nm", ""],
            ["Line item", "", "Components", "-K1", "Coil 230 V", "n"],
            ["Enclosure", "+CAB", "", "", "Mind the door", ""],
        ]))
        .unwrap();
        assert_eq!(
            indicator(&o.instructions, "ann"),
            Indicator::NeedsConfirmation
        );
        assert!(
            mark_read(&mut o, "ann", 0, false)
                .unwrap_err()
                .contains("Confirm")
        );
        assert!(!o.instructions[0].read.contains("ann"));
        mark_read(&mut o, "ann", 0, true).unwrap();
        assert_eq!(indicator(&o.instructions, "ann"), Indicator::AllConfirmed);
        assert_eq!(
            indicator(&o.instructions, "bob"),
            Indicator::NeedsConfirmation
        );
        mark_read(&mut o, "ann", 1, false).unwrap();
        // Where they show.
        let step = instructions_at(&o, Level::Step, Some(WorkStep::Connections), "");
        assert_eq!(step[0].text, "Torque 0.5 Nm");
        assert_eq!(
            instructions_at(&o, Level::Item, Some(WorkStep::Components), "-K1").len(),
            1
        );
        assert_eq!(instructions_at(&o, Level::Enclosure, None, "+CAB").len(), 1);
        assert_eq!(
            indicator(
                instructions_at(&o, Level::Step, Some(WorkStep::Connections), ""),
                "x"
            ),
            Indicator::Plain
        );
        // Template errors.
        assert!(instructions_from_rows(&rows(&[["Shelf", "", "", "", "x", ""]])).is_err());
        assert!(instructions_from_rows(&rows(&[["Line item", "", "", "-K1", "x", ""]])).is_err());
        assert!(instructions_from_rows(&rows(&[["Order", "", "", "", "x", "maybe"]])).is_err());
        assert!(instructions_from_rows(&rows(&[["Order", "", "", "", "", ""]])).is_err());
    }

    #[test]
    fn a_sixth_tag_cannot_be_created() {
        // BLD-034 AC.
        let mut tags = Vec::new();
        for n in ["Red", "Blue", "Green", "Check", "Later"] {
            add_tag(
                &mut tags,
                Tag {
                    name: n.into(),
                    graphic: "flag".into(),
                },
            )
            .unwrap();
        }
        let err = add_tag(
            &mut tags,
            Tag {
                name: "Sixth".into(),
                graphic: String::new(),
            },
        )
        .unwrap_err();
        assert!(err.contains('5'), "{err}");
        let mut o = order();
        let k1 = ItemRef {
            step: WorkStep::Components,
            index: 0,
        };
        tag_items(&mut o, &tags, &[k1], "Red", true).unwrap();
        assert!(tags_of(&o, k1).contains("Red"));
        assert!(tag_items(&mut o, &tags, &[k1], "Purple", true).is_err());
        tag_items(&mut o, &tags, &[k1], "Red", false).unwrap();
        assert!(o.tags.is_empty());
    }

    #[test]
    fn a_comments_screenshot_goes_out_with_its_mail() {
        // BLD-033 AC.
        let mut o = order();
        let shot = MailFile {
            name: "screenshot.png".into(),
            data: vec![0x89, b'P', b'N', b'G'],
        };
        add_comment(
            &mut o,
            Comment {
                target: Some(ItemRef {
                    step: WorkStep::Components,
                    index: 0,
                }),
                author: "ann".into(),
                at: 1,
                text: "The coil is <loose>".into(),
                files: vec![shot.clone()],
            },
        )
        .unwrap();
        let mail =
            comment_mail(&o, &[0], "orders@example.com", &["lead@example.com".into()]).unwrap();
        assert_eq!(mail.files, [shot]);
        assert!(mail.html.contains("-K1") && mail.html.contains("&lt;loose&gt;"));
        let mime = mail.mime("Wed, 2 Dec 2026 12:00:00 +0000", "b").unwrap();
        assert!(mime.contains("filename=\"screenshot.png\""), "{mime}");
        assert!(
            add_comment(
                &mut o,
                Comment {
                    target: None,
                    author: "ann".into(),
                    at: 2,
                    text: " ".into(),
                    files: vec![]
                }
            )
            .is_err()
        );
        // Additional information is what administration supplied.
        assert!(
            additional_info(
                &o,
                ItemRef {
                    step: WorkStep::Components,
                    index: 0
                }
            )
            .is_empty()
        );
    }
}
