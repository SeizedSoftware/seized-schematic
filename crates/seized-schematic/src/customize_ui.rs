//! Customize dialog: quick access toolbar and ribbon tabs, the Edit dialog for ribbon elements,
//! ribbon export and import (T0.10; spec UI-011, UI-028, UI-029).
//!
//! The dialog edits a working copy; OK stores it in the user settings, Cancel drops it.

use eframe::egui;
use seized_core::ribbon::{
    Command, Customization, Entry, Group, Item, QuickAccess, QuickAccessItem, Ribbon, Tab,
};

use crate::actions::category;
use crate::app::SeizedSchematicApp;
use crate::ribbon_ui::{RibbonUi, customization_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    QuickAccess,
    Ribbon,
}

/// A node of the ribbon tree: a tab, a group of it, or a command of the group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sel {
    pub tab: usize,
    pub group: Option<usize>,
    pub item: Option<usize>,
}

/// The Edit dialog (UI-029): the displayed name of a tab, a group, or a command in a
/// user-defined group, which also has its command line, image and tooltip.
pub struct EditUi {
    pub target: Sel,
    pub name: String,
    /// A command's further fields; none for a tab or a group.
    pub command: Option<CommandEdit>,
    /// An action being assigned from the Actions category (UI-025): OK adds it.
    pub new: bool,
    pub error: Option<String>,
}

/// The fields of a command in the Edit dialog (UI-029).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommandEdit {
    /// The action and its parameters, `?` for the values to fill in (ADR-0092).
    pub line: String,
    /// An SVG file shown instead of the action's icon; empty for the action's.
    pub image: String,
    pub tooltip: String,
    pub description: String,
    /// Over the height of the group (NEWS-028).
    pub large: bool,
}

/// The command category of parameterized actions (UI-025).
pub const ACTIONS_CATEGORY: &str = "Actions";

/// The command line an action is assigned with (UI-025): every parameter, `?` for its value.
pub fn action_template(def: &seized_core::action::ActionDef) -> String {
    def.params
        .iter()
        .fold(seized_core::action::ActionContext::new(), |c, p| {
            c.with(p.name, "?")
        })
        .command_line(def.id)
}

/// A ribbon file being imported: its tree, from which tabs, groups or commands are assigned.
pub struct ImportUi {
    pub ribbon: Ribbon,
    pub quick_access: Option<QuickAccess>,
    pub sel: Option<Sel>,
}

pub struct CustomizeUi {
    pub page: Page,
    pub layout: Ribbon,
    pub qat: QuickAccess,
    /// Quick access page: source tab id (`None` = all commands), picked command, selected row.
    pub qat_source: Option<String>,
    pub qat_pick: Option<Command>,
    pub qat_sel: Option<usize>,
    /// Ribbon page: category filter (`None` = all commands), picked command, tree selection.
    pub category: Option<&'static str>,
    pub pick: Option<Command>,
    pub sel: Sel,
    pub edit: Option<EditUi>,
    /// A reset waiting for confirmation (UI-011, UI-028).
    pub confirm_reset: Option<Page>,
    pub import: Option<ImportUi>,
    pub message: Option<String>,
}

impl CustomizeUi {
    pub fn new(r: &RibbonUi) -> Self {
        Self {
            page: Page::Ribbon,
            layout: r.layout().clone(),
            qat: r.quick_access.clone(),
            qat_source: None,
            qat_pick: None,
            qat_sel: None,
            category: None,
            pick: None,
            sel: Sel::default(),
            edit: None,
            confirm_reset: None,
            import: None,
            message: None,
        }
    }

    fn selected_group(&self) -> Option<&Group> {
        self.layout
            .tabs
            .get(self.sel.tab)?
            .groups
            .get(self.sel.group?)
    }

    /// Commands go only into user-defined groups (UI-028).
    pub fn can_assign(&self) -> bool {
        self.selected_group().is_some_and(Group::is_user)
    }

    /// Places a command in the selected user-defined group, after the selected command.
    /// `label` names fixed-argument variants ("New page: Overview…"); plain commands keep
    /// their action's label.
    pub fn assign(&mut self, c: Command, label: Option<String>) -> Result<(), String> {
        if !self.can_assign() {
            return Err("Commands can only be assigned to a user-defined command group.".into());
        }
        let (t, g) = (self.sel.tab, self.sel.group.unwrap_or(0));
        let items = &mut self.layout.tabs[t].groups[g].items;
        let at = self
            .sel
            .item
            .map_or(items.len(), |k| (k + 1).min(items.len()));
        items.insert(
            at,
            Item::Button(Entry {
                command: c,
                label,
                look: Default::default(),
            }),
        );
        self.sel.item = Some(at);
        Ok(())
    }

    /// A user-defined tab below the selected one, with a user-defined group (UI-028).
    pub fn new_tab(&mut self) {
        let tab_id = self.layout.new_user_id();
        let at = (self.sel.tab + 1).min(self.layout.tabs.len());
        self.layout.tabs.insert(
            at,
            Tab {
                id: tab_id,
                title: "New tab".into(),
                context: false,
                hidden: false,
                groups: Vec::new(),
            },
        );
        let group_id = self.layout.new_user_id();
        self.layout.tabs[at].groups.push(new_group(group_id));
        self.sel = Sel {
            tab: at,
            group: None,
            item: None,
        };
    }

    /// A user-defined group in the selected tab, after the selected group.
    pub fn new_group(&mut self) {
        if self.layout.tabs.is_empty() {
            return;
        }
        let id = self.layout.new_user_id();
        let tab = &mut self.layout.tabs[self.sel.tab];
        let at = self.sel.group.map_or(tab.groups.len(), |g| g + 1);
        tab.groups.insert(at, new_group(id));
        self.sel.group = Some(at);
        self.sel.item = None;
    }

    /// Whether the selected node can be deleted: user-defined tabs and groups, and commands
    /// in user-defined groups.
    pub fn can_delete(&self) -> bool {
        let Some(tab) = self.layout.tabs.get(self.sel.tab) else {
            return false;
        };
        match (self.sel.group, self.sel.item) {
            (None, _) => tab.is_user(),
            (Some(g), _) => tab.groups.get(g).is_some_and(Group::is_user),
        }
    }

    pub fn delete(&mut self) {
        if !self.can_delete() {
            return;
        }
        let tab = &mut self.layout.tabs[self.sel.tab];
        match (self.sel.group, self.sel.item) {
            (None, _) => {
                self.layout.tabs.remove(self.sel.tab);
                self.sel = Sel {
                    tab: self.sel.tab.saturating_sub(1),
                    ..Sel::default()
                };
            }
            (Some(g), None) => {
                tab.groups.remove(g);
                self.sel.group = None;
            }
            (Some(g), Some(k)) => {
                let items = &mut tab.groups[g].items;
                if k < items.len() {
                    items.remove(k);
                }
                self.sel.item = None;
            }
        }
    }

    /// Moves the selected node up (`-1`) or down (`1`) among its siblings. Commands move only
    /// inside user-defined groups.
    pub fn shift(&mut self, dir: isize) {
        fn swap<T>(v: &mut [T], k: usize, dir: isize) -> Option<usize> {
            let to = k.checked_add_signed(dir).filter(|t| *t < v.len())?;
            v.swap(k, to);
            Some(to)
        }
        match (self.sel.group, self.sel.item) {
            (None, _) => {
                if let Some(to) = swap(&mut self.layout.tabs, self.sel.tab, dir) {
                    self.sel.tab = to;
                }
            }
            (Some(g), None) => {
                let groups = &mut self.layout.tabs[self.sel.tab].groups;
                if let Some(to) = swap(groups, g, dir) {
                    self.sel.group = Some(to);
                }
            }
            (Some(g), Some(k)) => {
                let group = &mut self.layout.tabs[self.sel.tab].groups[g];
                if group.is_user()
                    && let Some(to) = swap(&mut group.items, k, dir)
                {
                    self.sel.item = Some(to);
                }
            }
        }
    }

    /// Whether the selected node can be renamed: tabs, groups, and commands of user-defined
    /// groups (commands in standard groups cannot, UI-028).
    pub fn can_edit(&self) -> bool {
        match (self.sel.group, self.sel.item) {
            (_, None) => self.layout.tabs.get(self.sel.tab).is_some(),
            (Some(_), Some(_)) => self.selected_group().is_some_and(Group::is_user),
            (None, Some(_)) => false,
        }
    }

    /// Applies the Edit dialog (UI-029). A tab or group needs a displayed name; a command may
    /// be nameless only with an image of its own. A command's line names an action that
    /// `check` accepts for the ribbon (ADR-0092). A new one is assigned to the selected
    /// user-defined group.
    pub fn apply_edit(
        &mut self,
        e: &EditUi,
        check: impl Fn(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        let name = e.name.trim();
        let image = e.command.as_ref().map_or("", |c| c.image.trim());
        if name.is_empty() && image.is_empty() {
            return Err(if e.command.is_some() {
                "Enter a displayed name or choose an image."
            } else {
                "Enter a displayed name."
            }
            .into());
        }
        let Some(c) = &e.command else {
            let tab = &mut self.layout.tabs[e.target.tab];
            match e.target.group {
                None => tab.title = name.to_string(),
                Some(g) => tab.groups[g].title = name.to_string(),
            }
            return Ok(());
        };
        let (id, ctx) = seized_core::action::parse_command_line(&c.line)?;
        check(&id)?;
        let command = Command {
            id,
            args: ctx
                .params()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        };
        let some = |t: &str| (!t.trim().is_empty()).then(|| t.trim().to_string());
        let look = seized_core::ribbon::Look {
            image: some(image),
            tooltip: some(&c.tooltip),
            description: some(&c.description),
            large: c.large,
        };
        if e.new {
            self.assign(command.clone(), Some(name.to_string()))?;
        }
        let target = if e.new { self.sel } else { e.target };
        let (Some(g), Some(k)) = (target.group, target.item) else {
            return Ok(());
        };
        if let Some(Item::Button(entry)) = self.layout.tabs[target.tab].groups[g].items.get_mut(k) {
            entry.label = Some(name.to_string());
            entry.look = look;
            if !e.new {
                entry.command = command;
            }
        }
        Ok(())
    }

    /// Assigns the selected node of an imported ribbon: a tab as a new user-defined tab, a
    /// group into the selected tab, a command into the selected user-defined group (UI-028).
    /// Imported elements become user-defined copies.
    pub fn assign_import(&mut self) -> Result<(), String> {
        let Some(imp) = &self.import else {
            return Ok(());
        };
        let Some(s) = imp.sel else {
            return Err("Select a tab, group or command of the imported ribbon.".into());
        };
        let src_tab = imp.ribbon.tabs[s.tab].clone();
        match (s.group, s.item) {
            (None, _) => {
                let id = self.layout.new_user_id();
                let at = (self.sel.tab + 1).min(self.layout.tabs.len());
                self.layout.tabs.insert(
                    at,
                    Tab {
                        id,
                        title: src_tab.title.clone(),
                        context: false,
                        hidden: false,
                        groups: Vec::new(),
                    },
                );
                for g in &src_tab.groups {
                    let id = self.layout.new_user_id();
                    self.layout.tabs[at].groups.push(user_copy(g, id));
                }
                self.sel = Sel {
                    tab: at,
                    ..Sel::default()
                };
            }
            (Some(g), None) => {
                if self.layout.tabs.is_empty() {
                    return Err("Select a tab to receive the group.".into());
                }
                let id = self.layout.new_user_id();
                let copy = user_copy(&src_tab.groups[g], id);
                let tab = &mut self.layout.tabs[self.sel.tab];
                let at = self.sel.group.map_or(tab.groups.len(), |g| g + 1);
                tab.groups.insert(at, copy);
                self.sel.group = Some(at);
                self.sel.item = None;
            }
            (Some(g), Some(k)) => {
                let entry = src_tab.groups[g]
                    .items
                    .iter()
                    .flat_map(Item::entries)
                    .nth(k)
                    .cloned()
                    .ok_or("The imported command no longer exists.")?;
                self.assign(entry.command, entry.label)?;
            }
        }
        Ok(())
    }

    /// Replaces all customization with the imported file (bulk import, UI-028).
    pub fn replace_with_import(&mut self, default_qat: &QuickAccess) {
        if let Some(imp) = self.import.take() {
            self.layout = imp.ribbon;
            self.qat = imp.quick_access.unwrap_or_else(|| default_qat.clone());
            self.sel = Sel::default();
        }
    }
}

fn new_group(id: String) -> Group {
    Group {
        id,
        title: "New command group".into(),
        items: Vec::new(),
    }
}

/// A user-defined copy of a group: every command it can run, as plain buttons.
fn user_copy(g: &Group, id: String) -> Group {
    Group {
        id,
        title: g.title.clone(),
        items: g
            .items
            .iter()
            .flat_map(Item::entries)
            .cloned()
            .map(Item::Button)
            .collect(),
    }
}

/// Every command of a group as a flat list (tree rows, import selection).
fn group_entries(g: &Group) -> Vec<&Entry> {
    g.items.iter().flat_map(Item::entries).collect()
}

impl SeizedSchematicApp {
    /// The Customize dialog window (opened from the ribbon's pop-up menu, the quick access
    /// drop-down, File > Customize ribbon, or find-command).
    pub(crate) fn customize_window(&mut self, ctx: &egui::Context) {
        let Some(mut c) = self.state.ribbon.customize.take() else {
            return;
        };
        let i = self.state.i18n.clone();
        let mut open = true;
        let mut close = false;
        egui::Window::new(i.tr("Customize"))
            .open(&mut open)
            .default_width(760.0)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut c.page, Page::QuickAccess, i.tr("Quick access"));
                    ui.selectable_value(&mut c.page, Page::Ribbon, i.tr("Ribbon"));
                });
                ui.separator();
                match c.page {
                    Page::QuickAccess => self.quick_access_page(ui, &mut c),
                    Page::Ribbon => self.ribbon_page(ui, &mut c),
                }
                if let Some(m) = &c.message {
                    ui.colored_label(ui.visuals().warn_fg_color, i.tr(m));
                }
                self.reset_confirmation(ui, &mut c);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(i.tr("OK")).clicked() {
                        let r = self.state.set_ribbon(c.layout.clone(), c.qat.clone());
                        self.report(r);
                        close = true;
                    }
                    if ui.button(i.tr("Cancel")).clicked() {
                        close = true;
                    }
                });
            });
        self.edit_window(ctx, &mut c);
        if open && !close {
            self.state.ribbon.customize = Some(c);
        }
    }

    fn reset_confirmation(&mut self, ui: &mut egui::Ui, c: &mut CustomizeUi) {
        let i = self.state.i18n.clone();
        let Some(page) = c.confirm_reset else {
            return;
        };
        let text = match page {
            Page::QuickAccess => "Restore the delivered quick access toolbar?",
            Page::Ribbon => "Remove all ribbon customizations?",
        };
        ui.horizontal(|ui| {
            ui.label(i.tr(text));
            if ui.button(i.tr("Reset")).clicked() {
                match page {
                    Page::QuickAccess => {
                        c.qat = self.state.ribbon.default_quick_access.clone();
                        c.qat_sel = None;
                    }
                    Page::Ribbon => {
                        c.layout = self.state.ribbon.defaults.clone();
                        c.sel = Sel::default();
                    }
                }
                c.confirm_reset = None;
            }
            if ui.button(i.tr("Keep")).clicked() {
                c.confirm_reset = None;
            }
        });
    }

    /// Commands of one ribbon tab, or all commands (`None`).
    fn commands_of(&self, layout: &Ribbon, tab: Option<&str>) -> Vec<(Command, String)> {
        match tab.and_then(|t| layout.tab(t)) {
            None => self.command_catalog(),
            Some(t) => {
                let mut out: Vec<(Command, String)> = Vec::new();
                for g in &t.groups {
                    for e in group_entries(g) {
                        if !out.iter().any(|(c, _)| *c == e.command) {
                            out.push((e.command.clone(), self.command_label(&e.command)));
                        }
                    }
                }
                out
            }
        }
    }

    /// A selectable command list with tooltips (category, description, paths).
    fn command_list(
        &self,
        ui: &mut egui::Ui,
        salt: &str,
        commands: &[(Command, String)],
        pick: &mut Option<Command>,
    ) -> bool {
        let mut activated = false;
        egui::ScrollArea::vertical()
            .id_salt(salt)
            .max_height(320.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (cmd, label) in commands {
                    let tip = format!(
                        "{}: {}\n{}",
                        self.state.i18n.tr("Category"),
                        self.state.i18n.tr(category(&cmd.id)),
                        self.command_paths(cmd)
                            .into_iter()
                            .chain(self.identifier_line(cmd))
                            .collect::<Vec<_>>()
                            .join("\n")
                    );
                    let r = ui
                        .selectable_label(pick.as_ref() == Some(cmd), label.as_str())
                        .on_hover_text(tip);
                    if r.clicked() {
                        *pick = Some(cmd.clone());
                    }
                    if r.double_clicked() {
                        activated = true;
                    }
                }
            });
        activated
    }

    /// Quick access page (UI-011): tab selector, commands, Add, the toolbar list with
    /// up/down/remove, "Show below the ribbon", Reset.
    fn quick_access_page(&mut self, ui: &mut egui::Ui, c: &mut CustomizeUi) {
        let i = self.state.i18n.clone();
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            let current = match &c.qat_source {
                None => i.tr("All commands").to_string(),
                Some(id) => c
                    .layout
                    .tab(id)
                    .map(|t| i.tr(&t.title).to_string())
                    .unwrap_or_default(),
            };
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Tabs"));
                egui::ComboBox::from_id_salt("qat_tabs")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut c.qat_source, None, i.tr("All commands"));
                        for t in &c.layout.tabs {
                            ui.selectable_value(
                                &mut c.qat_source,
                                Some(t.id.clone()),
                                i.tr(&t.title),
                            );
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            ui.label(i.tr("Commands"));
            let commands = self.commands_of(&c.layout, c.qat_source.as_deref());
            let activated = self.command_list(ui, "qat_commands", &commands, &mut c.qat_pick);
            let add = ui
                .add_enabled(c.qat_pick.is_some(), egui::Button::new(i.tr("Add")))
                .clicked();
            if (add || activated)
                && let Some(cmd) = c.qat_pick.clone()
            {
                match c.qat.items.iter_mut().position(|q| q.command() == cmd) {
                    Some(k) => {
                        c.qat.items[k].visible = true;
                        c.qat_sel = Some(k);
                    }
                    None => {
                        c.qat.items.push(QuickAccessItem::new(cmd));
                        c.qat_sel = Some(c.qat.items.len() - 1);
                    }
                }
            }

            let ui = &mut cols[1];
            ui.label(i.tr("Quick access toolbar"));
            egui::ScrollArea::vertical()
                .id_salt("qat_selected")
                .max_height(320.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (k, q) in c.qat.items.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut q.visible, "")
                                .on_hover_text(i.tr("Shown in the toolbar"));
                            let label = self.command_label(&q.command());
                            if ui.selectable_label(c.qat_sel == Some(k), label).clicked() {
                                c.qat_sel = Some(k);
                            }
                        });
                    }
                });
            ui.horizontal(|ui| {
                let sel = c.qat_sel.filter(|k| *k < c.qat.items.len());
                if ui
                    .add_enabled(sel.is_some_and(|k| k > 0), egui::Button::new(i.tr("Up")))
                    .clicked()
                    && let Some(k) = sel
                {
                    c.qat.items.swap(k, k - 1);
                    c.qat_sel = Some(k - 1);
                }
                if ui
                    .add_enabled(
                        sel.is_some_and(|k| k + 1 < c.qat.items.len()),
                        egui::Button::new(i.tr("Down")),
                    )
                    .clicked()
                    && let Some(k) = sel
                {
                    c.qat.items.swap(k, k + 1);
                    c.qat_sel = Some(k + 1);
                }
                if ui
                    .add_enabled(sel.is_some(), egui::Button::new(i.tr("Remove")))
                    .clicked()
                    && let Some(k) = sel
                {
                    c.qat.items.remove(k);
                    c.qat_sel = None;
                }
            });
            ui.checkbox(&mut c.qat.below, i.tr("Show below the ribbon"));
            if ui.button(i.tr("Reset…")).clicked() {
                c.confirm_reset = Some(Page::QuickAccess);
            }
        });
    }

    /// Ribbon page (UI-028).
    fn ribbon_page(&mut self, ui: &mut egui::Ui, c: &mut CustomizeUi) {
        let i = self.state.i18n.clone();
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            // While a file is being imported, its tree takes the place of the command list:
            // tabs, groups or single commands are picked from it and assigned (UI-028).
            if c.import.is_some() {
                self.import_column(ui, c);
            } else {
                self.commands_column(ui, c);
            }

            let ui = &mut cols[1];
            ui.label(i.tr("Main tabs"));
            let mut sel = Some(c.sel);
            let mut shown: Vec<bool> = c.layout.tabs.iter().map(|t| !t.hidden).collect();
            self.tree(ui, "ribbon_tree", &c.layout, &mut sel, Some(&mut shown));
            for (t, s) in c.layout.tabs.iter_mut().zip(shown) {
                t.hidden = !s;
            }
            if let Some(s) = sel {
                c.sel = s;
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(i.tr("New tab")).clicked() {
                    c.new_tab();
                }
                if ui.button(i.tr("New command group")).clicked() {
                    c.new_group();
                }
                if ui
                    .add_enabled(c.can_edit(), egui::Button::new(i.tr("Edit…")))
                    .clicked()
                {
                    let name = selected_name(c, |e| self.entry_label(e));
                    let command = selected_entry(c).map(|e| CommandEdit {
                        line: e
                            .command
                            .args
                            .iter()
                            .fold(seized_core::action::ActionContext::new(), |x, (k, v)| {
                                x.with(k, v.clone())
                            })
                            .command_line(&e.command.id),
                        image: e.look.image.clone().unwrap_or_default(),
                        tooltip: e.look.tooltip.clone().unwrap_or_default(),
                        description: e.look.description.clone().unwrap_or_default(),
                        large: e.look.large,
                    });
                    c.edit = Some(EditUi {
                        target: c.sel,
                        name,
                        command,
                        new: false,
                        error: None,
                    });
                }
                if ui
                    .add_enabled(c.can_delete(), egui::Button::new(i.tr("Delete")))
                    .clicked()
                {
                    c.delete();
                }
                if ui.button(i.tr("Up")).clicked() {
                    c.shift(-1);
                }
                if ui.button(i.tr("Down")).clicked() {
                    c.shift(1);
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button(i.tr("Reset…")).clicked() {
                    c.confirm_reset = Some(Page::Ribbon);
                }
                if ui.button(i.tr("Keyboard shortcuts…")).clicked() {
                    self.state.keys_ui.open = true;
                }
                if ui.button(i.tr("Export ribbon…")).clicked() {
                    c.message = self.export_ribbon(c).err();
                }
                if ui.button(i.tr("Import ribbon…")).clicked() {
                    c.message = self.import_ribbon(c).err();
                }
            });
        });
    }

    /// "Select commands": category, command list, Assign.
    fn commands_column(&mut self, ui: &mut egui::Ui, c: &mut CustomizeUi) {
        let i = self.state.i18n.clone();
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Select commands"));
            let shown = c.category.map_or(i.tr("All commands"), |k| i.tr(k));
            egui::ComboBox::from_id_salt("ribbon_category")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut c.category, None, i.tr("All commands"));
                    let mut cats: Vec<&'static str> = self
                        .command_catalog()
                        .iter()
                        .map(|(k, _)| category(&k.id))
                        .collect();
                    cats.sort_unstable();
                    cats.dedup();
                    for k in cats {
                        ui.selectable_value(&mut c.category, Some(k), i.tr(k));
                    }
                    ui.selectable_value(
                        &mut c.category,
                        Some(ACTIONS_CATEGORY),
                        i.tr(ACTIONS_CATEGORY),
                    );
                })
                .response
                .labelled_by(l.id);
        });
        // UI-025: the Actions category lists the actions taking parameters that ribbon
        // customization offers; they are assigned through the Edit dialog.
        let actions = c.category == Some(ACTIONS_CATEGORY);
        let commands: Vec<_> = if actions {
            self.state
                .actions
                .defs()
                .filter(|d| !d.params.is_empty() && d.channels.ribbon)
                .map(|d| (Command::new(d.id), i.tr(d.label).to_string()))
                .collect()
        } else {
            self.command_catalog()
                .into_iter()
                .filter(|(k, _)| c.category.is_none_or(|cat| category(&k.id) == cat))
                .collect()
        };
        let activated = self.command_list(ui, "ribbon_commands", &commands, &mut c.pick);
        let assign = ui
            .add_enabled(
                c.pick.is_some() && c.can_assign(),
                egui::Button::new(i.tr("Assign")),
            )
            .on_disabled_hover_text(i.tr(
                "Select a command and a user-defined command group (create one with New command group).",
            ))
            .clicked();
        if (assign || activated)
            && let Some(cmd) = c.pick.clone()
        {
            if actions && let Some(d) = self.state.actions.get(&cmd.id) {
                c.edit = Some(EditUi {
                    target: c.sel,
                    name: i.tr(d.label).to_string(),
                    command: Some(CommandEdit {
                        line: action_template(d),
                        ..Default::default()
                    }),
                    new: true,
                    error: None,
                });
            } else {
                let label = (!cmd.args.is_empty()).then(|| self.command_label(&cmd));
                c.message = c.assign(cmd, label).err();
            }
        }
    }

    /// The imported ribbon's tree, with Assign, bulk replace and Close.
    fn import_column(&mut self, ui: &mut egui::Ui, c: &mut CustomizeUi) {
        let i = self.state.i18n.clone();
        ui.label(i.tr("Imported ribbon"));
        if let Some(imp) = &mut c.import {
            let mut sel = imp.sel;
            self.tree(ui, "import_tree", &imp.ribbon, &mut sel, None);
            imp.sel = sel;
        }
        let mut assign = false;
        let mut replace = false;
        ui.horizontal_wrapped(|ui| {
            assign = ui.button(i.tr("Assign imported")).clicked();
            replace = ui
                .button(i.tr("Replace all customization"))
                .on_hover_text(i.tr("Use the imported ribbon instead of the current one"))
                .clicked();
            if ui.button(i.tr("Close import")).clicked() {
                c.import = None;
            }
        });
        if assign {
            c.message = c.assign_import().err();
        }
        if replace {
            c.replace_with_import(&self.state.ribbon.default_quick_access);
        }
    }

    /// Tabs > groups > commands; user-defined elements carry the suffix "(User-defined)".
    /// With `visibility`, each tab row has a checkbox that shows or hides the tab.
    fn tree(
        &self,
        ui: &mut egui::Ui,
        salt: &str,
        layout: &Ribbon,
        sel: &mut Option<Sel>,
        mut visibility: Option<&mut [bool]>,
    ) {
        let i = &self.state.i18n;
        let suffix = |user: bool, s: &str| {
            if user {
                format!("{} ({})", i.tr(s), i.tr("User-defined"))
            } else {
                i.tr(s).to_string()
            }
        };
        egui::ScrollArea::vertical()
            .id_salt(salt)
            .max_height(320.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (t, tab) in layout.tabs.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if let Some(v) = visibility.as_deref_mut() {
                            ui.checkbox(&mut v[t], "")
                                .on_hover_text(i.tr("Show this tab"));
                        }
                        let me = Sel {
                            tab: t,
                            group: None,
                            item: None,
                        };
                        let mut text = suffix(tab.is_user(), &tab.title);
                        if tab.context {
                            text.push_str(&format!(" ({})", i.tr("editor")));
                        }
                        if ui.selectable_label(*sel == Some(me), text).clicked() {
                            *sel = Some(me);
                        }
                    });
                    for (g, group) in tab.groups.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(24.0);
                            let me = Sel {
                                tab: t,
                                group: Some(g),
                                item: None,
                            };
                            if ui
                                .selectable_label(
                                    *sel == Some(me),
                                    suffix(group.is_user(), &group.title),
                                )
                                .clicked()
                            {
                                *sel = Some(me);
                            }
                        });
                        for (k, e) in group_entries(group).into_iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.add_space(48.0);
                                let me = Sel {
                                    tab: t,
                                    group: Some(g),
                                    item: Some(k),
                                };
                                let label = self.entry_label(e);
                                let kind = i.tr(category(&e.command.id));
                                let mut tip = format!("{}: {kind}", i.tr("Category"));
                                if let Some(id) = self.identifier_line(&e.command) {
                                    tip += &format!("\n{id}");
                                }
                                if ui
                                    .selectable_label(*sel == Some(me), label)
                                    .on_hover_text(tip)
                                    .clicked()
                                {
                                    *sel = Some(me);
                                }
                            });
                        }
                    }
                }
            });
    }

    fn edit_window(&mut self, ctx: &egui::Context, c: &mut CustomizeUi) {
        let i = self.state.i18n.clone();
        let Some(mut e) = c.edit.take() else {
            return;
        };
        let mut keep = true;
        egui::Window::new(i.tr("Edit"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Grid::new("ribbon_edit").num_columns(2).show(ui, |ui| {
                    let l = ui.label(i.tr("Displayed name"));
                    ui.text_edit_singleline(&mut e.name).labelled_by(l.id);
                    ui.end_row();
                    if let Some(cmd) = &mut e.command {
                        let l = ui.label(i.tr("Command line"));
                        ui.add(egui::TextEdit::singleline(&mut cmd.line).desired_width(320.0))
                            .labelled_by(l.id)
                            .on_hover_text(i.tr(
                                "The action and its parameters, e.g. page.new /type:external; ? marks a value to fill in",
                            ));
                        ui.end_row();
                        let l = ui.label(i.tr("Image"));
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut cmd.image).desired_width(260.0))
                                .labelled_by(l.id)
                                .on_hover_text(i.tr(
                                    "An SVG file of vector graphics, about 64 by 64; empty for the action's icon",
                                ));
                            if ui.button(i.tr("…")).clicked()
                                && let Some(f) = self.state.picker.open_file(
                                    &self.state.projects_dir,
                                    crate::picker::FileKind::Svg,
                                )
                            {
                                cmd.image = f.display().to_string();
                            }
                        });
                        ui.end_row();
                        let l = ui.label(i.tr("Tooltip"));
                        ui.text_edit_singleline(&mut cmd.tooltip).labelled_by(l.id);
                        ui.end_row();
                        let l = ui.label(i.tr("Description"));
                        ui.text_edit_singleline(&mut cmd.description).labelled_by(l.id);
                        ui.end_row();
                        ui.label("");
                        ui.checkbox(&mut cmd.large, i.tr("Large button"));
                        ui.end_row();
                    }
                });
                if let Some(err) = &e.error {
                    ui.colored_label(ui.visuals().error_fg_color, i.tr(err));
                }
                ui.horizontal(|ui| {
                    if ui.button(i.tr("OK")).clicked() {
                        let actions = &self.state.actions;
                        let check = |id: &str| match actions.get(id) {
                            None => Err(format!("unknown action '{id}'")),
                            Some(d) if !d.channels.ribbon => {
                                Err(format!("'{id}' cannot be put on the ribbon"))
                            }
                            Some(_) => Ok(()),
                        };
                        match c.apply_edit(&e, check) {
                            Ok(()) => keep = false,
                            Err(err) => e.error = Some(err),
                        }
                    }
                    if ui.button(i.tr("Cancel")).clicked() {
                        keep = false;
                    }
                });
            });
        if keep {
            c.edit = Some(e);
        }
    }

    /// Writes the working copy as a ribbon file (TOML, UI-028).
    fn export_ribbon(&mut self, c: &CustomizeUi) -> Result<(), String> {
        let Some(path) = self.state.picker.save_file(
            &self.state.projects_dir,
            "ribbon.toml",
            crate::picker::FileKind::Ribbon,
        ) else {
            return Ok(());
        };
        let text = customization_of(&self.state.ribbon, &c.layout, &c.qat).to_toml();
        std::fs::write(&path, text).map_err(|e| format!("Export failed: {e}"))?;
        self.state.status = format!("Ribbon exported to {}", path.display());
        Ok(())
    }

    /// Reads a ribbon file and shows its tree for assignment or bulk replacement (UI-028).
    fn import_ribbon(&mut self, c: &mut CustomizeUi) -> Result<(), String> {
        let Some(path) = self
            .state
            .picker
            .open_file(&self.state.projects_dir, crate::picker::FileKind::Ribbon)
        else {
            return Ok(());
        };
        let text = std::fs::read_to_string(&path).map_err(|e| format!("Import failed: {e}"))?;
        let custom = Customization::from_toml(&text).map_err(|e| e.to_string())?;
        let (ribbon, warnings) = custom.apply(&self.state.ribbon.defaults, |id| {
            self.state.knows_action(id)
        });
        c.import = Some(ImportUi {
            ribbon,
            quick_access: custom.quick_access,
            sel: None,
        });
        if !warnings.is_empty() {
            return Err(warnings.join("; "));
        }
        Ok(())
    }
}

/// Current name of the selected node (for the Edit dialog).
/// The command selected in the tree, in a user-defined group (the ones the Edit dialog
/// edits with their command line).
fn selected_entry(c: &CustomizeUi) -> Option<&Entry> {
    let (Some(g), Some(k)) = (c.sel.group, c.sel.item) else {
        return None;
    };
    let group = c.layout.tabs.get(c.sel.tab)?.groups.get(g)?;
    if !group.is_user() {
        return None;
    }
    group_entries(group).get(k).copied()
}

fn selected_name(c: &CustomizeUi, label: impl Fn(&Entry) -> String) -> String {
    let Some(tab) = c.layout.tabs.get(c.sel.tab) else {
        return String::new();
    };
    match (c.sel.group, c.sel.item) {
        (None, _) => tab.title.clone(),
        (Some(g), None) => tab.groups[g].title.clone(),
        (Some(g), Some(k)) => group_entries(&tab.groups[g])
            .get(k)
            .map(|e| label(e))
            .unwrap_or_default(),
    }
}
