//! The navigation tree of a library part's 3D and 2D windows (T14.25, ADR-0160; spec
//! HLIB-040, HLIB-057): Ctrl and Shift select several, + and - open and close what is
//! selected, * and / open and close everything. The windows say what its rows are.

use std::collections::BTreeSet;

use eframe::egui;

/// What of a tree is kept between frames; `K` names a row.
#[derive(Debug, Clone)]
pub struct Tree<K> {
    closed: BTreeSet<K>,
    /// Where a Shift range starts.
    from: Option<K>,
}

impl<K> Default for Tree<K> {
    fn default() -> Tree<K> {
        Tree {
            closed: BTreeSet::new(),
            from: None,
        }
    }
}

/// A row: what it stands for, how deep it lies, its label, and whether it holds others.
#[derive(Debug, Clone, PartialEq)]
pub struct Row<K> {
    pub id: K,
    pub depth: usize,
    pub label: String,
    pub parent: bool,
}

impl<K: Copy + Ord + std::fmt::Debug + std::hash::Hash> Tree<K> {
    /// The rows shown of `all`, each row before those it holds: none below a closed one.
    fn open<'a>(&self, all: &'a [Row<K>]) -> Vec<&'a Row<K>> {
        let mut closed_at = None;
        all.iter()
            .filter(|r| {
                if closed_at.is_some_and(|d| r.depth > d) {
                    return false;
                }
                closed_at = self.closed.contains(&r.id).then_some(r.depth);
                true
            })
            .collect()
    }

    /// What a click on row `at` makes of `selection`: with Ctrl the row joins or leaves it,
    /// with Shift it is everything from the row clicked before.
    fn click(
        &mut self,
        rows: &[&Row<K>],
        selection: &mut Vec<K>,
        at: usize,
        held: egui::Modifiers,
    ) {
        let id = rows[at].id;
        let from = self.from.and_then(|f| rows.iter().position(|r| r.id == f));
        if let (true, Some(from)) = (held.shift, from) {
            *selection = rows[from.min(at)..=from.max(at)]
                .iter()
                .map(|r| r.id)
                .collect();
            return;
        }
        self.from = Some(id);
        if !held.command {
            *selection = vec![id];
        } else if let Some(k) = selection.iter().position(|x| *x == id) {
            selection.remove(k);
        } else {
            selection.push(id);
        }
    }

    /// `key` typed over the tree.
    fn fold(&mut self, all: &[Row<K>], selection: &[K], key: &str) {
        match key {
            "+" => {
                for id in selection {
                    self.closed.remove(id);
                }
            }
            "-" => self.closed.extend(selection),
            "*" => self.closed.clear(),
            "/" => self
                .closed
                .extend(all.iter().filter(|r| r.parent).map(|r| r.id)),
            _ => {}
        }
    }

    /// The tree of `all` its rows; the row under the mouse, and one double-clicked.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        all: &[Row<K>],
        selection: &mut Vec<K>,
    ) -> (Option<K>, Option<K>) {
        let shown = self.open(all);
        let (mut hovered, mut opened) = (None, None);
        let mut chosen = None;
        let height = ui.text_style_height(&egui::TextStyle::Body).max(18.0);
        let out = egui::ScrollArea::vertical()
            .id_salt("harness_tree")
            .auto_shrink([false, true])
            .show_rows(ui, height, shown.len(), |ui, range| {
                for k in range {
                    let r = shown[k];
                    ui.horizontal(|ui| {
                        ui.add_space(14.0 * r.depth as f32);
                        if r.parent {
                            let closed = self.closed.contains(&r.id);
                            let sign = if closed { "+" } else { "−" };
                            let b = ui.add(egui::Button::new(sign).small().frame(false));
                            if b.clicked() && !self.closed.remove(&r.id) {
                                self.closed.insert(r.id);
                            }
                        }
                        let row = ui.selectable_label(selection.contains(&r.id), &r.label);
                        if row.hovered() {
                            hovered = Some(r.id);
                        }
                        if row.clicked() {
                            chosen = Some(k);
                        }
                        if row.double_clicked() {
                            opened = Some(r.id);
                        }
                    });
                }
            });
        if let Some(k) = chosen {
            let held = ui.input(|i| i.modifiers);
            self.click(&shown, selection, k, held);
        }
        let over = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| out.inner_rect.contains(p));
        if over && !ui.ctx().egui_wants_keyboard_input() {
            let typed: Vec<String> = ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Text(t) => Some(t.clone()),
                        _ => None,
                    })
                    .collect()
            });
            for t in typed {
                self.fold(all, selection, &t);
            }
        }
        (hovered, opened)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_folds_with_the_keys_and_selects_ranges() {
        let row = |id: char, depth: usize, parent: bool| Row {
            id,
            depth,
            label: id.to_string(),
            parent,
        };
        let all = [
            row('c', 0, false),
            row('g', 0, true),
            row('a', 1, false),
            row('b', 1, false),
        ];
        let mut t = Tree::default();
        let names = |t: &Tree<char>| -> String { t.open(&all).iter().map(|r| r.id).collect() };
        assert_eq!(names(&t), "cgab");
        for (key, left) in [("-", "cg"), ("*", "cgab"), ("/", "cg"), ("+", "cgab")] {
            t.fold(&all, &['g'], key);
            assert_eq!(names(&t), left, "{key}");
        }
        // HLIB-040: Ctrl adds and takes away, Shift takes the range.
        let mut sel = Vec::new();
        let shown: Vec<_> = all.iter().collect();
        let mut click = |at: usize, command: bool, shift: bool| {
            let held = egui::Modifiers {
                command,
                shift,
                ..Default::default()
            };
            t.click(&shown, &mut sel, at, held);
            sel.iter().collect::<String>()
        };
        assert_eq!(click(0, false, false), "c");
        assert_eq!(click(2, true, false), "ca");
        assert_eq!(click(0, true, false), "a");
        assert_eq!(click(2, false, true), "cga");
    }
}
