//! A form UI document as the design view shows and edits it (T14.26, ADR-0177 amendment; spec
//! ECC-029): elements, attributes, comments, processing instructions, text and CDATA, each with
//! its place in the source. An edit changes the source at that place only, so that the author's
//! layout stays.

use std::ops::Range;

/// What a node of the outline is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Element,
    Text,
    Cdata,
    Comment,
    Instruction,
}

/// An attribute with its places in the source.
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub name: String,
    pub value: String,
    /// The name, the equals sign and the quoted value.
    pub range: Range<usize>,
    /// Between the quotes.
    pub value_range: Range<usize>,
}

/// A node of the outline, in document order.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: NodeKind,
    /// The element's or the instruction's name.
    pub name: String,
    /// The text of the others, of an instruction what follows its name.
    pub value: String,
    pub depth: usize,
    /// The node its element is in, as an index into the outline.
    pub parent: Option<usize>,
    /// All of it, an element with its content and closing tag.
    pub range: Range<usize>,
    /// The value in the source: for an element, its content.
    pub inner: Range<usize>,
    /// An element written `<name/>`, which has no content to insert into.
    pub empty_tag: bool,
    /// Where an element's next attribute goes.
    pub attributes_end: usize,
    pub attributes: Vec<Attribute>,
}

/// The outline of `xml`; blank text is left out. An error where it is not well-formed.
pub fn outline(xml: &str) -> Result<Vec<Node>, String> {
    // The parser finds what is not well-formed; what follows relies on that.
    roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let mut out: Vec<Node> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut at = 0;
    let find = |from: usize, what: &str| xml[from..].find(what).map_or(xml.len(), |k| from + k);
    while at < xml.len() {
        let rest = &xml[at..];
        let leaf = |kind, name: &str, inner: Range<usize>, end: usize| Node {
            kind,
            name: name.to_string(),
            value: xml[inner.clone()].to_string(),
            depth: open.len(),
            parent: open.last().copied(),
            range: at..end,
            inner,
            empty_tag: false,
            attributes_end: at,
            attributes: Vec::new(),
        };
        let end = if rest.starts_with("<!--") {
            let e = find(at, "-->");
            out.push(leaf(NodeKind::Comment, "", at + 4..e, e + 3));
            e + 3
        } else if rest.starts_with("<![CDATA[") {
            let e = find(at, "]]>");
            out.push(leaf(NodeKind::Cdata, "", at + 9..e, e + 3));
            e + 3
        } else if rest.starts_with("<?") {
            let e = find(at, "?>");
            let body = &xml[at + 2..e];
            let name = body.split(char::is_whitespace).next().unwrap_or_default();
            let gap = body[name.len()..].len() - body[name.len()..].trim_start().len();
            let from = at + 2 + name.len() + gap;
            // The declaration is the file's, not a node of the document.
            if name != "xml" {
                out.push(leaf(NodeKind::Instruction, name, from..e, e + 2));
            }
            e + 2
        } else if rest.starts_with("<!") {
            find(at, ">") + 1
        } else if rest.starts_with("</") {
            let e = find(at, ">") + 1;
            if let Some(k) = open.pop() {
                out[k].inner.end = at;
                out[k].range.end = e;
            }
            e
        } else if rest.starts_with('<') {
            let (node, end) = tag(xml, at, open.len(), open.last().copied());
            if !node.empty_tag {
                open.push(out.len());
            }
            out.push(node);
            end
        } else {
            let e = find(at, "<");
            if !xml[at..e].trim().is_empty() {
                let mut n = leaf(NodeKind::Text, "", at..e, e);
                n.value = unescape(n.value.trim());
                out.push(n);
            }
            e
        };
        at = end;
    }
    Ok(out)
}

/// The start tag at `at` and where it ends.
fn tag(xml: &str, at: usize, depth: usize, parent: Option<usize>) -> (Node, usize) {
    let bytes = xml.as_bytes();
    let space = |mut k: usize| {
        while bytes.get(k).is_some_and(u8::is_ascii_whitespace) {
            k += 1;
        }
        k
    };
    let word = |k: usize| {
        k + xml[k..]
            .find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/'))
            .unwrap_or(xml.len() - k)
    };
    let name_end = word(at + 1);
    let mut attributes = Vec::new();
    let mut attributes_end = name_end;
    let mut k = space(name_end);
    while k < xml.len() && !matches!(bytes[k], b'>' | b'/') {
        let e = word(k);
        let q = space(space(e) + 1);
        let from = q + 1;
        let quote = bytes[q] as char;
        let to = xml[from..].find(quote).map_or(xml.len(), |n| from + n);
        attributes.push(Attribute {
            name: xml[k..e].to_string(),
            value: unescape(&xml[from..to]),
            range: k..to + 1,
            value_range: from..to,
        });
        attributes_end = to + 1;
        k = space(to + 1);
    }
    let empty_tag = bytes.get(k) == Some(&b'/');
    let end = if empty_tag { k + 2 } else { k + 1 };
    (
        Node {
            kind: NodeKind::Element,
            name: xml[at + 1..name_end].to_string(),
            value: String::new(),
            depth,
            parent,
            range: at..end,
            inner: end..end,
            empty_tag,
            attributes_end,
            attributes,
        },
        end,
    )
}

/// `text` with the five entities XML defines and character references resolved.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(k) = rest.find('&') {
        out.push_str(&rest[..k]);
        rest = &rest[k..];
        let Some(e) = rest.find(';') else { break };
        let c = match &rest[1..e] {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            r => r
                .strip_prefix("#x")
                .map(|h| u32::from_str_radix(h, 16))
                .or_else(|| r.strip_prefix('#').map(str::parse))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => out.push(c),
            None => out.push_str(&rest[..=e]),
        }
        rest = &rest[e + 1..];
    }
    out + rest
}

fn escape(text: &str, quote: Option<char>) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if quote == Some('"') => out.push_str("&quot;"),
            '\'' if quote == Some('\'') => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// A change to a document made in the design view. Nodes are indexes into its outline.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// The text of a text, CDATA, comment or instruction node.
    SetValue(usize, String),
    /// An attribute's value; a new attribute where the element has none of the name.
    SetAttribute(usize, String, String),
    RemoveAttribute(usize, String),
    /// A node of the kind (an element's or instruction's name, the others' text) as the last
    /// in an element.
    Add(usize, NodeKind, String),
    Remove(usize),
    /// Changes places with the node before or after it in the same element.
    Move {
        node: usize,
        down: bool,
    },
}

/// The nodes in the same element as `node`, itself among them.
fn siblings(nodes: &[Node], node: usize) -> Vec<usize> {
    (0..nodes.len())
        .filter(|k| nodes[*k].parent == nodes[node].parent)
        .collect()
}

/// The node `node` would change places with.
pub fn neighbour(nodes: &[Node], node: usize, down: bool) -> Option<usize> {
    let s = siblings(nodes, node);
    let at = s.iter().position(|k| *k == node)?;
    let to = if down { at + 1 } else { at.checked_sub(1)? };
    s.get(to).copied()
}

/// `xml` after `edit`. An error, and nothing changed, where the result would not be
/// well-formed.
pub fn apply(xml: &str, edit: &Edit) -> Result<String, String> {
    let nodes = outline(xml)?;
    let node = |k: usize| nodes.get(k).ok_or("The document changed meanwhile");
    let mut out = xml.to_string();
    match edit {
        Edit::SetValue(k, text) => {
            let n = node(*k)?;
            let text = match n.kind {
                NodeKind::Element => return Err("An element has no text of its own".into()),
                NodeKind::Text if text.trim().is_empty() => String::new(),
                NodeKind::Text => {
                    // The blanks around it are the document's layout.
                    let raw = &xml[n.inner.clone()];
                    let lead = &raw[..raw.len() - raw.trim_start().len()];
                    let tail = &raw[raw.trim_end().len()..];
                    format!("{lead}{}{tail}", escape(text, None))
                }
                NodeKind::Instruction if n.inner.start == n.range.start + 2 + n.name.len() => {
                    format!(" {text}")
                }
                _ => text.clone(),
            };
            out.replace_range(n.inner.clone(), &text);
        }
        Edit::SetAttribute(k, name, value) => {
            let n = node(*k)?;
            match n.attributes.iter().find(|a| a.name == *name) {
                Some(a) => {
                    let quote = xml[..a.value_range.start].chars().next_back();
                    out.replace_range(a.value_range.clone(), &escape(value, quote));
                }
                None => out.insert_str(
                    n.attributes_end,
                    &format!(" {name}=\"{}\"", escape(value, Some('"'))),
                ),
            }
        }
        Edit::RemoveAttribute(k, name) => {
            let n = node(*k)?;
            let a = n
                .attributes
                .iter()
                .find(|a| a.name == *name)
                .ok_or("The document changed meanwhile")?;
            // With the blanks before it.
            let start = xml[..a.range.start].trim_end().len();
            out.replace_range(start..a.range.end, "");
        }
        Edit::Add(k, kind, text) => {
            let n = node(*k)?;
            if n.kind != NodeKind::Element {
                return Err("Only an element holds others".into());
            }
            let new = match kind {
                NodeKind::Element => format!("<{text}/>"),
                NodeKind::Text => escape(text, None),
                NodeKind::Cdata => format!("<![CDATA[{text}]]>"),
                NodeKind::Comment => format!("<!--{text}-->"),
                NodeKind::Instruction => format!("<?{text}?>"),
            };
            // A line of its own where the element's content has lines of their own.
            let indent = |at: usize| {
                let line = xml[..at].rfind('\n').map_or(0, |l| l + 1);
                let blank = &xml[line..at];
                (line > 0 && blank.trim().is_empty()).then(|| blank.to_string())
            };
            let first = nodes.iter().find(|c| c.parent == Some(*k));
            let own = indent(n.range.start);
            let child = match (first, &own) {
                (Some(f), _) => indent(f.range.start),
                (None, Some(own)) if *kind != NodeKind::Text => Some(format!("{own}  ")),
                _ => None,
            };
            let (before, after) = match (&child, first) {
                (Some(c), Some(_)) => (format!("\n{c}"), String::new()),
                (Some(c), None) => (
                    format!("\n{c}"),
                    format!("\n{}", own.clone().unwrap_or_default()),
                ),
                (None, _) => (String::new(), String::new()),
            };
            if n.empty_tag {
                out.replace_range(
                    n.range.end - 2..n.range.end,
                    &format!(">{before}{new}{after}</{}>", n.name),
                );
                // `<a b="c" />` leaves its blank before the slash behind.
                let blank = xml[..n.range.end - 2].trim_end().len();
                out.replace_range(blank..n.range.end - 2, "");
            } else {
                let at = nodes
                    .iter()
                    .filter(|c| c.parent == Some(*k))
                    .map(|c| c.range.end)
                    .next_back()
                    .map_or(n.inner.start, |e| {
                        // Text ends with the blanks before the closing tag.
                        xml[..e].trim_end().len().max(n.inner.start)
                    });
                let after = if first.is_none() && xml[n.inner.clone()].contains('\n') {
                    String::new()
                } else {
                    after
                };
                out.insert_str(at, &format!("{before}{new}{after}"));
            }
        }
        Edit::Remove(k) => {
            let n = node(*k)?;
            if n.parent.is_none() && n.kind == NodeKind::Element {
                return Err("The document needs its root element".into());
            }
            // With its line where it is alone on it.
            let line = xml[..n.range.start].rfind('\n');
            let start = match line {
                Some(l) if xml[l..n.range.start].trim().is_empty() => l,
                _ => n.range.start,
            };
            let alone = xml[n.range.end..].starts_with(['\n', '\r']) || start == n.range.start;
            let start = if alone { start } else { n.range.start };
            out.replace_range(start..n.range.end, "");
        }
        Edit::Move { node: k, down } => {
            node(*k)?;
            let other = neighbour(&nodes, *k, *down).ok_or("There is nothing to pass")?;
            let (a, b) = if *down { (*k, other) } else { (other, *k) };
            // Texts keep the blanks around them where they are.
            let trimmed = |n: &Node| {
                let raw = &xml[n.range.clone()];
                let start = n.range.start + raw.len() - raw.trim_start().len();
                start..start + raw.trim().len()
            };
            let (ra, rb) = (trimmed(&nodes[a]), trimmed(&nodes[b]));
            let (ta, tb) = (xml[ra.clone()].to_string(), xml[rb.clone()].to_string());
            out.replace_range(rb, &ta);
            out.replace_range(ra, &tb);
        }
    }
    roxmltree::Document::parse(&out).map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<?xml version=\"1.0\"?>\n<uis>\n  <!-- first -->\n  <form id='a' title=\"A &amp; B\">\n    <label>x &lt; y</label>\n    <?hint now?>\n    <label text = 'b'/>\n  </form>\n  <form id='c' title='C'><label><![CDATA[a<b]]></label></form>\n</uis>\n";

    fn find(nodes: &[Node], kind: NodeKind, n: usize) -> usize {
        nodes
            .iter()
            .enumerate()
            .filter(|(_, x)| x.kind == kind)
            .nth(n)
            .unwrap()
            .0
    }

    #[test]
    fn every_kind_of_node_is_listed_with_its_place() {
        let n = outline(XML).unwrap();
        let seen: Vec<(NodeKind, &str, &str, usize)> = n
            .iter()
            .map(|n| (n.kind, n.name.as_str(), n.value.as_str(), n.depth))
            .collect();
        use NodeKind::*;
        assert_eq!(
            seen,
            [
                (Element, "uis", "", 0),
                (Comment, "", " first ", 1),
                (Element, "form", "", 1),
                (Element, "label", "", 2),
                (Text, "", "x < y", 3),
                (Instruction, "hint", "now", 2),
                (Element, "label", "", 2),
                (Element, "form", "", 1),
                (Element, "label", "", 2),
                (Cdata, "", "a<b", 3),
            ]
        );
        assert_eq!(n[2].attributes[1].value, "A & B");
        assert_eq!(&XML[n[6].attributes[0].range.clone()], "text = 'b'");
        assert!(XML[n[2].range.clone()].ends_with("</form>") && n[6].empty_tag);
        assert!(outline("<uis>").is_err());
        // Every element of the catalogue in one document.
        let every = crate::config_form_schema::EVERY;
        let elements = roxmltree::Document::parse(every)
            .unwrap()
            .descendants()
            .filter(|n| n.is_element())
            .count();
        let found = outline(every).unwrap();
        assert_eq!(found.iter().filter(|n| n.kind == Element).count(), elements);
    }

    #[test]
    fn edits_change_their_place_and_leave_the_layout() {
        let n = outline(XML).unwrap();
        let form = find(&n, NodeKind::Element, 1);
        let run = |e: Edit| apply(XML, &e).unwrap();
        let text = find(&n, NodeKind::Text, 0);
        assert!(run(Edit::SetValue(text, "p & q".into())).contains("<label>p &amp; q</label>"));
        assert!(
            run(Edit::SetValue(find(&n, NodeKind::Comment, 0), " c ".into()))
                .contains("<!-- c -->")
        );
        assert!(
            run(Edit::SetValue(
                find(&n, NodeKind::Instruction, 0),
                "x".into()
            ))
            .contains("<?hint x?>")
        );
        assert!(
            run(Edit::SetAttribute(form, "id".into(), "it's".into()))
                .contains("<form id='it&apos;s' title")
        );
        assert!(
            run(Edit::SetAttribute(form, "lazy".into(), "true".into()))
                .contains("B\" lazy=\"true\">")
        );
        assert!(run(Edit::RemoveAttribute(form, "id".into())).contains("<form title="));
        // A new element stands on a line of its own, indented as its siblings.
        let added = run(Edit::Add(form, NodeKind::Element, "line".into()));
        assert!(added.contains("'b'/>\n    <line/>\n  </form>"), "{added}");
        let leaf = find(&n, NodeKind::Element, 3);
        let added = run(Edit::Add(leaf, NodeKind::Text, "t".into()));
        assert!(added.contains("<label text = 'b'>t</label>"), "{added}");
        let added = run(Edit::Add(leaf, NodeKind::Element, "tooltip".into()));
        assert!(
            added.contains("'b'>\n      <tooltip/>\n    </label>"),
            "{added}"
        );
        let gone = run(Edit::Remove(leaf));
        assert!(gone.contains("<?hint now?>\n  </form>"), "{gone}");
        let first = find(&n, NodeKind::Element, 2);
        let moved = run(Edit::Move {
            node: first,
            down: true,
        });
        assert!(
            moved.contains("<?hint now?>\n    <label>x &lt; y</label>\n    <label text"),
            "{moved}"
        );
        assert_eq!(
            apply(
                &moved,
                &Edit::Move {
                    node: 4,
                    down: false
                }
            )
            .unwrap(),
            XML
        );
        // What would break the document is refused.
        assert!(apply(XML, &Edit::Remove(0)).is_err());
        assert!(apply(XML, &Edit::SetValue(1, "a -- b".into())).is_err());
        assert!(
            apply(
                XML,
                &Edit::Move {
                    node: 0,
                    down: true
                }
            )
            .is_err()
        );
    }
}
