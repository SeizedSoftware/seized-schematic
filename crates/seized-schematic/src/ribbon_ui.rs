//! Command bar: the ribbon or the classic menu bar (both generated from one layout), the
//! quick access toolbar and the find-command field (T0.10; spec UI-008, UI-009, UI-010,
//! UI-011).

use std::collections::HashMap;

use eframe::egui::{self, RichText};
use seized_core::action::ActionContext;
use seized_core::ribbon::{
    Command, Customization, Entry, Group, Item, Location, QuickAccess, QuickAccessItem, Ribbon, Tab,
};
use seized_core::value::Value;

use crate::actions::{category, default_quick_access, default_ribbon, found_only};
use crate::app::SeizedSchematicApp;
use crate::cloud_services::SERVICES_TAB;
use crate::plugin_contributions::EXTENSIONS_TAB;
use crate::state::AppState;

/// Drop-down arrow of split buttons, drop-downs and collapsed groups.
pub const ARROW: &str = "⏷";

/// Commands per column in a ribbon group.
const ROWS: usize = 3;

/// The height of the controls of a group.
fn body_height(ui: &egui::Ui) -> f32 {
    ui.spacing().interact_size.y * ROWS as f32 + ui.spacing().item_spacing.y * (ROWS - 1) as f32
}
/// Most results the find-command field lists (the list scrolls).
const MAX_FOUND: usize = 40;

/// Ribbon and quick access state of the main window.
pub struct RibbonUi {
    pub defaults: Ribbon,
    pub default_quick_access: QuickAccess,
    /// The delivered layout with the user's customization applied.
    layout: Ribbon,
    /// Where each command is in `layout`: every button names it in its tooltip on every frame.
    locations: HashMap<Command, Vec<Location>>,
    pub quick_access: QuickAccess,
    /// Selected tab id.
    pub active: String,
    /// While minimized: the active tab's commands are shown until a command runs or the
    /// user clicks elsewhere (UI-010).
    pub popup: bool,
    /// Text of the find-command field (UI-009).
    pub find: String,
    /// Horizontal scroll offset when even collapsed groups do not fit (UI-010).
    pub scroll: f32,
    /// Selected tab of undocked editors' ribbons (UI-008).
    pub undocked_active: String,
    /// Height undocked editors keep for their ribbon, as last drawn.
    pub undocked_height: f32,
    /// Open Customize dialog (UI-028).
    pub customize: Option<crate::customize_ui::CustomizeUi>,
    /// The stored customization text last applied (to apply it only when it changes).
    loaded: Option<String>,
}

impl Default for RibbonUi {
    fn default() -> Self {
        let defaults = default_ribbon();
        let default_quick_access = default_quick_access();
        Self {
            locations: defaults.locations(),
            layout: defaults.clone(),
            quick_access: default_quick_access.clone(),
            defaults,
            default_quick_access,
            active: "home".into(),
            popup: false,
            find: String::new(),
            scroll: 0.0,
            undocked_active: String::new(),
            undocked_height: 96.0,
            customize: None,
            loaded: None,
        }
    }
}

impl RibbonUi {
    pub fn layout(&self) -> &Ribbon {
        &self.layout
    }

    fn set_layout(&mut self, layout: Ribbon) {
        self.locations = layout.locations();
        self.layout = layout;
    }

    pub fn open_customize(&mut self) {
        self.customize = Some(crate::customize_ui::CustomizeUi::new(self));
    }
}

/// The stored form of a layout and toolbar relative to the delivered ones.
pub fn customization_of(r: &RibbonUi, layout: &Ribbon, qat: &QuickAccess) -> Customization {
    Customization {
        quick_access: (*qat != r.default_quick_access).then(|| qat.clone()),
        tabs: Customization::tabs_of(&r.defaults, layout),
        ..Default::default()
    }
}

impl AppState {
    /// Whether an action id is registered (for dropping stale ids from stored layouts).
    pub fn knows_action(&self, id: &str) -> bool {
        self.actions.get(id).is_some()
    }

    /// Whether a stored layout or toolbar may hold action `id`: the services are generated
    /// only (UI-026).
    pub(crate) fn may_be_placed(&self, id: &str) -> bool {
        self.knows_action(id) && id != crate::cloud_services::OPEN
    }

    /// Applies the stored customization when it changed since it was last applied (called
    /// from `apply_settings`, so imports, workspaces and resets take effect too).
    pub fn load_ribbon(&mut self) {
        let text = self.settings.text("user.ribbon.customization");
        if self.ribbon.loaded.as_deref() == Some(text.as_str()) {
            return;
        }
        let custom = match Customization::from_toml(&text) {
            Ok(c) => c,
            Err(e) => {
                self.status = format!("Ribbon customization ignored: {e}");
                Customization::default()
            }
        };
        let (layout, warnings) = custom.apply(&self.ribbon.defaults, |id| self.may_be_placed(id));
        if !warnings.is_empty() {
            self.status = format!("Ribbon customization: {}", warnings.join("; "));
        }
        let mut qat = custom
            .quick_access
            .unwrap_or_else(|| self.ribbon.default_quick_access.clone());
        qat.items.retain(|q| self.may_be_placed(&q.id));
        self.ribbon.set_layout(layout);
        self.ribbon.quick_access = qat;
        self.ribbon.loaded = Some(text);
    }

    /// Applies the stored customization again: the actions it may name have changed.
    pub fn reload_ribbon(&mut self) {
        self.ribbon.loaded = None;
        self.load_ribbon();
    }

    /// Stores a new layout and toolbar (user settings; part of workspaces, UI-028).
    pub fn set_ribbon(&mut self, layout: Ribbon, qat: QuickAccess) -> Result<(), String> {
        let text = customization_of(&self.ribbon, &layout, &qat).to_toml();
        let text = if Customization::from_toml(&text).is_ok_and(|c| c.is_empty()) {
            String::new()
        } else {
            text
        };
        self.ribbon.set_layout(layout);
        self.ribbon.quick_access = qat;
        self.ribbon.loaded = Some(text.clone());
        self.set_setting("user.ribbon.customization", Value::Text(text))
    }

    pub fn toggle_ribbon_minimized(&mut self) -> Result<(), String> {
        let v = !self.settings.bool("user.ribbon.minimized");
        self.ribbon.popup = false;
        self.set_setting("user.ribbon.minimized", Value::Bool(v))
    }

    /// Adds a command to the quick access toolbar (right-click > Add, UI-011).
    pub fn add_to_quick_access(&mut self, command: Command) -> Result<(), String> {
        let mut qat = self.ribbon.quick_access.clone();
        if let Some(item) = qat.items.iter_mut().find(|q| q.command() == command) {
            item.visible = true;
        } else {
            qat.items.push(QuickAccessItem::new(command));
        }
        let layout = self.ribbon.layout.clone();
        self.set_ribbon(layout, qat)
    }

    pub fn remove_from_quick_access(&mut self, command: &Command) -> Result<(), String> {
        let mut qat = self.ribbon.quick_access.clone();
        qat.items.retain(|q| q.command() != *command);
        let layout = self.ribbon.layout.clone();
        self.set_ribbon(layout, qat)
    }

    /// Whether an editor is open: Insert, Edit and View exist only then (UI-008).
    pub fn editor_open(&self) -> bool {
        !self.open_pages().is_empty()
    }

    /// Whether the editor that command `id` of a context tab works in is open (UI-008): the
    /// 3D view for its commands, a page for all others.
    fn in_context(&self, id: &str) -> bool {
        if id.starts_with("view3d.") {
            self.view3d.layout_space.is_some()
        } else {
            self.editor_open()
        }
    }
}

/// Which groups to collapse so the strip fits `avail` (UI-010): from the right, one at a time,
/// until it fits. `widths` are (expanded, collapsed) per group. Also says whether even the
/// collapsed strip is too wide (then the strip scrolls).
fn collapse_plan(widths: &[(f32, f32)], gap: f32, avail: f32) -> (Vec<bool>, bool) {
    let mut collapsed = vec![false; widths.len()];
    let total = |c: &[bool]| -> f32 {
        widths
            .iter()
            .zip(c)
            .map(|((full, small), c)| if *c { *small } else { *full })
            .sum::<f32>()
            + gap * widths.len().saturating_sub(1) as f32
    };
    for k in (0..widths.len()).rev() {
        if total(&collapsed) <= avail {
            break;
        }
        collapsed[k] = true;
    }
    let overflow = total(&collapsed) > avail;
    (collapsed, overflow)
}

impl SeizedSchematicApp {
    /// Label of a placed command: its own label (variant or user rename) or the action's.
    pub(crate) fn entry_label(&self, e: &Entry) -> String {
        let i = &self.state.i18n;
        match (&e.label, self.state.actions.get(&e.command.id)) {
            (Some(l), _) => i.tr(l).to_string(),
            (None, Some(d)) => i.tr(d.label).to_string(),
            (None, None) => e.command.id.clone(),
        }
    }

    /// Every command the find field and the Customize dialog offer: each action, plus the
    /// fixed-argument variants placed in the delivered ribbon (e.g. one per page type),
    /// alphabetically by displayed label.
    pub(crate) fn command_catalog(&self) -> Vec<(Command, String)> {
        let i = self.state.i18n.clone();
        let mut out: Vec<(Command, String)> = Vec::new();
        // ADR-0092: the commands that can be put on the ribbon.
        for d in self.state.actions.defs().filter(|d| d.channels.ribbon) {
            out.push((Command::new(d.id), i.tr(d.label).to_string()));
            let base = i.tr(d.label).trim_end_matches('…').to_string();
            for (_, _, e) in self.state.ribbon.defaults.entries() {
                if e.command.id == d.id
                    && !e.command.args.is_empty()
                    && !out.iter().any(|(c, _)| *c == e.command)
                {
                    out.push((
                        e.command.clone(),
                        format!("{base}: {}", self.entry_label(e)),
                    ));
                }
            }
        }
        // Without the ellipsis, "New page" sorts right before its "New page: …" variants.
        out.sort_by_cached_key(|(_, label)| label.trim_end_matches('…').to_lowercase());
        out
    }

    /// Where a command can be found, one line each (UI-009 tooltip paths).
    pub(crate) fn command_paths(&self, c: &Command) -> Vec<String> {
        let i = &self.state.i18n;
        let mut out = Vec::new();
        if c.args.is_empty() && crate::backstage::backstage_actions().any(|id| id == c.id) {
            out.push(format!("[{}]", i.tr("File")));
        }
        for loc in self.state.ribbon.locations.get(c).into_iter().flatten() {
            let path = format!("[{} | {}]", i.tr(&loc.tab), i.tr(&loc.group));
            out.push(if loc.user {
                format!("{}: {path}", i.tr("User-defined"))
            } else {
                path
            });
        }
        if self.state.actions.get(&c.id).is_some_and(found_only) {
            out.push(i.tr("Find command").to_string());
        }
        if out.is_empty() {
            out.push(format!(
                "{} / {} ({})",
                i.tr("Customize ribbon"),
                i.tr("Further commands"),
                i.tr(category(&c.id))
            ));
        }
        out
    }

    fn tooltip(&self, c: &Command) -> String {
        let i = &self.state.i18n;
        let mut lines = Vec::new();
        if let Some(d) = self.state.actions.get(&c.id) {
            lines.push(i.tr(d.description).to_string());
            if let Some(k) = self.state.keymap.keys(&c.id).first() {
                lines.push(format!("{}: {k}", i.tr("Shortcut")));
            }
        }
        lines.extend(self.command_paths(c));
        lines.extend(self.identifier_line(c));
        lines.join("\n")
    }

    /// The command's identifier for its tooltip, with "Display identifying numbers" on
    /// (NEWS-028).
    pub(crate) fn identifier_line(&self, c: &Command) -> Option<String> {
        let shown = self.state.settings.bool("user.gui.show_ids");
        shown.then(|| format!("{}: {}", self.state.i18n.tr("Command identifier"), c.id))
    }

    pub(crate) fn run_command(&mut self, c: &Command) {
        let mut args: ActionContext = c.args.clone().into_iter().collect();
        // ADR-0092: a customized command runs only what ribbon customization offers. That does
        // not include the services, which only the generated tab names (UI-026).
        let channel =
            (c.id != crate::cloud_services::OPEN).then_some(seized_core::action::Channel::Ribbon);
        self.run_via(channel, &c.id, &mut args);
    }

    /// Runs a command chosen in the find-command field, which offers more than ribbon
    /// customization does ([`found_only`]). Customized commands never come this way.
    fn run_found(&mut self, c: &Command) {
        if self.state.actions.get(&c.id).is_some_and(found_only) {
            self.run_via(None, &c.id, &mut ActionContext::default());
        } else {
            self.run_command(c);
        }
    }

    /// The menu bar or the ribbon, as the user chose (`user.gui.command_bar`).
    pub(crate) fn command_bar(&mut self, ui: &mut egui::Ui) {
        if self.state.settings.text("user.gui.command_bar") == "menu" {
            self.menu_bar(ui);
        } else {
            self.ribbon(ui);
        }
        if let Some(c) = self.pending_command.take() {
            self.state.ribbon.popup = false;
            self.run_command(&c);
        }
        if let Some(c) = self.pending_found.take() {
            self.state.ribbon.popup = false;
            self.run_found(&c);
        }
    }

    /// Id and title of the tabs shown now: not switched off, context tabs only while an
    /// editor is open that has commands in them, and the Extensions tab when something loaded
    /// fills it.
    fn visible_tabs(&self, context_rule: bool) -> Vec<(String, String)> {
        let editor = self.state.editor_open();
        let filled = |t: &Tab| !self.offered_now(t, true).groups.is_empty();
        self.state
            .ribbon
            .layout
            .tabs
            .iter()
            .filter(|t| !t.hidden && (!context_rule || !t.context || editor || filled(t)))
            .chain(&self.state.services_tab())
            .chain(&self.state.extension_tab())
            .map(|t| (t.id.clone(), t.title.clone()))
            .collect()
    }

    /// Tab `t` with the commands offered now; with `context_rule`, a context tab has only
    /// those of the editors that are open.
    fn offered_now(&self, t: &Tab, context_rule: bool) -> Tab {
        let rule = context_rule && t.context;
        commands_where(t, |id| {
            self.state.offers(id) && (!rule || self.state.in_context(id))
        })
    }

    /// Tab `id` with the commands offered now.
    fn shown_tab(&self, id: &str, context_rule: bool) -> Option<Tab> {
        let generated = match id {
            EXTENSIONS_TAB => self.state.extension_tab(),
            SERVICES_TAB => self.state.services_tab(),
            _ => None,
        };
        self.state
            .ribbon
            .layout
            .tab(id)
            .or(generated.as_ref())
            .map(|t| self.offered_now(t, context_rule))
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let i = self.state.i18n.clone();
        let below = self.state.ribbon.quick_access.below;
        egui::MenuBar::new().ui(ui, |ui| {
            if !below {
                self.quick_access(ui);
                ui.separator();
            }
            self.file_button(ui, false);
            // The menu bar shows every tab: menus have no editor context to follow.
            for (id, _) in self.visible_tabs(false) {
                let Some(tab) = self.shown_tab(&id, false) else {
                    continue;
                };
                ui.menu_button(i.tr(&tab.title), |ui| {
                    for (k, g) in tab.groups.iter().enumerate() {
                        if k > 0 {
                            ui.separator();
                        }
                        self.menu_items(ui, &g.items);
                    }
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.dashboard_button(ui);
                self.find_field(ui);
            });
        });
        if below {
            ui.horizontal(|ui| self.quick_access(ui));
        }
    }

    /// "File": opens the backstage view (UI-014).
    fn file_button(&mut self, ui: &mut egui::Ui, strong: bool) {
        let i = self.state.i18n.clone();
        let text = if strong {
            RichText::new(i.tr("File")).strong()
        } else {
            RichText::new(i.tr("File"))
        };
        let tip = self
            .state
            .keymap
            .keys("app.backstage")
            .first()
            .map(|k| format!("{} ({k})", i.tr("Project and program commands")))
            .unwrap_or_else(|| i.tr("Project and program commands").to_string());
        if ui.button(text).on_hover_text(tip).clicked() {
            // A click shows no access letters; those come with the keyboard shortcut.
            self.state.open_backstage(None, false);
        }
    }

    /// Ribbon controls as menu entries (menu bar, collapsed groups, minimized pop-ups).
    fn menu_items(&mut self, ui: &mut egui::Ui, items: &[Item]) {
        for item in items {
            match item {
                Item::Button(e) => self.command_button(ui, e, true),
                Item::Split { main, more } => {
                    let label = self.entry_label(main);
                    ui.menu_button(label, |ui| {
                        self.command_button(ui, main, true);
                        ui.separator();
                        for e in more {
                            self.command_button(ui, e, true);
                        }
                    });
                }
                Item::Dropdown { label, items } => {
                    let label = self.state.i18n.tr(label).to_string();
                    ui.menu_button(label, |ui| {
                        for e in items {
                            self.command_button(ui, e, true);
                        }
                    });
                }
            }
        }
    }

    /// One command as a button. In the ribbon it offers "Add to quick access toolbar" on
    /// right-click (UI-011).
    fn command_button(&mut self, ui: &mut egui::Ui, e: &Entry, in_menu: bool) {
        let i = self.state.i18n.clone();
        let label = self.entry_label(e);
        // ADR-0041: the icon before the label, a third larger than the text and in the
        // strong text colour so it reads at a glance; the label stays the accessible name.
        let size = (ui.text_style_height(&egui::TextStyle::Button) * 1.35).round();
        let colour = ui.visuals().strong_text_color();
        // UI-029: a user command's own image replaces the action's icon.
        let own = e
            .look
            .image
            .as_ref()
            .and_then(|f| self.state.images.texture(ui.ctx(), std::path::Path::new(f)))
            .map(|t| egui::Image::from_texture((t, egui::vec2(size, size))));
        let icon = own.or_else(|| crate::icons::image(ui.ctx(), &e.command.id, size, colour));
        let large = e.look.large && !in_menu;
        let mut button = match icon {
            Some(img) if !large => egui::Button::image_and_text(img, label.as_str()),
            _ => egui::Button::new(label.as_str()),
        };
        if in_menu && let Some(k) = self.state.keymap.keys(&e.command.id).first() {
            button = button.shortcut_text(k.as_str());
        }
        let enabled = self.state.action_enabled(&e.command.id);
        // UI-029: a user command's own tooltip header and second line.
        let tip = match (&e.look.tooltip, &e.look.description) {
            (None, None) => self.tooltip(&e.command),
            (t, d) => [t.as_deref(), d.as_deref()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("\n"),
        };
        let resp = if large {
            self.large_button(ui, e, &label, enabled)
        } else {
            ui.add_enabled(enabled, button)
        };
        let resp = resp.on_hover_text(&tip).on_disabled_hover_text(format!(
            "{}\n{tip}",
            i.tr(
                if self.state.actions.is_allowed(&self.state, &e.command.id) {
                    "Not available"
                } else {
                    "Blocked by the rights settings"
                }
            )
        ));
        if resp.clicked() {
            self.pending_command = Some(e.command.clone());
        }
        if !in_menu && e.command.id != crate::cloud_services::OPEN {
            resp.context_menu(|ui| {
                let present = self.state.ribbon.quick_access.contains(&e.command);
                if ui
                    .add_enabled(
                        !present,
                        egui::Button::new(i.tr("Add to quick access toolbar")),
                    )
                    .clicked()
                {
                    let r = self.state.add_to_quick_access(e.command.clone());
                    self.report(r);
                    ui.close();
                }
                self.bar_menu(ui);
            });
        }
    }

    /// A button over the height of the group, its label below its icon (NEWS-028).
    fn large_button(
        &mut self,
        ui: &mut egui::Ui,
        e: &Entry,
        label: &str,
        enabled: bool,
    ) -> egui::Response {
        let size = egui::vec2(self.entry_width(ui, e), body_height(ui));
        let sense = if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(size, sense);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        let visuals = *ui.style().interact(&resp);
        ui.painter()
            .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        let colour = if enabled {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        let font = egui::TextStyle::Button.resolve(ui.style());
        let text_height = ui.text_style_height(&egui::TextStyle::Button);
        let side = (size.y - text_height) * 0.7;
        let at = egui::pos2(rect.center().x, rect.top() + (size.y - text_height) / 2.0);
        let icon = egui::Rect::from_center_size(at, egui::Vec2::splat(side));
        let own = e.look.image.as_ref().and_then(|f| {
            let images = &mut self.state.images;
            images.texture(ui.ctx(), std::path::Path::new(f))
        });
        let own = own.map(|t| egui::Image::from_texture((t, icon.size())));
        let image = own.or_else(|| crate::icons::image(ui.ctx(), &e.command.id, side, colour));
        // Without an icon the label stands alone in the middle.
        let text_at = match image {
            Some(img) => {
                img.paint_at(ui, icon);
                egui::pos2(rect.center().x, rect.bottom() - text_height / 2.0 - 2.0)
            }
            None => rect.center(),
        };
        ui.painter()
            .text(text_at, egui::Align2::CENTER_CENTER, label, font, colour);
        resp
    }

    /// The width of the button of `e`.
    fn entry_width(&self, ui: &egui::Ui, e: &Entry) -> f32 {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let label = self.entry_label(e);
        let text = ui
            .painter()
            .layout_no_wrap(label, font, egui::Color32::WHITE);
        let width = text.size().x + ui.spacing().button_padding.x * 2.0;
        // A large button is never narrower than its icon.
        if e.look.large {
            width.max(body_height(ui) * 0.8)
        } else {
            width
        }
    }

    /// Entries of the ribbon's pop-up menu (tab row and commands).
    fn bar_menu(&mut self, ui: &mut egui::Ui) {
        let i = self.state.i18n.clone();
        let minimized = self.state.settings.bool("user.ribbon.minimized");
        if ui
            .checkbox(&mut minimized.clone(), i.tr("Minimize the ribbon"))
            .clicked()
        {
            self.pending_command = Some(Command::new("view.minimize_ribbon"));
            ui.close();
        }
        if ui.button(i.tr("Customize ribbon…")).clicked() {
            self.state.ribbon.open_customize();
            ui.close();
        }
    }

    pub(crate) fn report(&mut self, r: Result<(), String>) {
        if let Err(e) = r {
            self.state.report_error(e);
        }
    }

    fn ribbon(&mut self, ui: &mut egui::Ui) {
        let i = self.state.i18n.clone();
        let minimized = self.state.settings.bool("user.ribbon.minimized");
        let below = self.state.ribbon.quick_access.below;
        let tabs = self.visible_tabs(true);
        if !tabs.iter().any(|(id, _)| *id == self.state.ribbon.active)
            && let Some((first, _)) = tabs.first()
        {
            self.state.ribbon.active = first.clone();
        }
        let header = ui.horizontal(|ui| {
            if !below {
                self.quick_access(ui);
                ui.separator();
            }
            self.file_button(ui, true);
            for (id, title) in tabs {
                let selected =
                    self.state.ribbon.active == id && (!minimized || self.state.ribbon.popup);
                let resp = ui.selectable_label(selected, i.tr(&title));
                if resp.clicked() {
                    if minimized {
                        let same = self.state.ribbon.active == id;
                        self.state.ribbon.popup = !(same && self.state.ribbon.popup);
                    }
                    self.state.ribbon.active = id;
                }
                resp.context_menu(|ui| self.bar_menu(ui));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let arrow = if minimized { "⏷" } else { "⏶" };
                let tip = if minimized {
                    i.tr("Expand the ribbon (Ctrl+F1)")
                } else {
                    i.tr("Minimize the ribbon (Ctrl+F1)")
                };
                if ui.small_button(arrow).on_hover_text(tip).clicked() {
                    self.pending_command = Some(Command::new("view.minimize_ribbon"));
                }
                self.dashboard_button(ui);
                self.find_field(ui);
            });
        });
        let Some(tab) = self.shown_tab(&self.state.ribbon.active, true) else {
            return;
        };
        if !minimized {
            ui.separator();
            self.group_strip(ui, &tab.groups);
        } else if self.state.ribbon.popup {
            let at = header.response.rect.left_bottom();
            let area = egui::Area::new(egui::Id::unique("ribbon_popup"))
                .order(egui::Order::Foreground)
                .fixed_pos(at)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_max_width(header.response.rect.width());
                        self.group_strip(ui, &tab.groups);
                    });
                });
            if area.response.clicked_elsewhere() && !header.response.contains_pointer() {
                self.state.ribbon.popup = false;
            }
        }
        if below {
            ui.separator();
            ui.horizontal(|ui| self.quick_access(ui));
        }
    }

    /// The ribbon of an undocked editor (UI-008): only the context tabs (Insert, Edit, View)
    /// of the delivered ribbon, and in them only editor commands; user tabs, commands of
    /// other categories and actions stay in the main window's ribbon.
    pub(crate) fn context_ribbon(&mut self, ui: &mut egui::Ui) {
        let i = self.state.i18n.clone();
        let tabs: Vec<seized_core::ribbon::Tab> = self
            .state
            .ribbon
            .layout
            .tabs
            .iter()
            .filter(|t| t.context && !t.hidden && !t.is_user())
            .map(|t| commands_where(&editor_commands(t), |id| self.state.offers(id)))
            .collect();
        let Some(first) = tabs.first() else {
            return;
        };
        if !tabs
            .iter()
            .any(|t| t.id == self.state.ribbon.undocked_active)
        {
            self.state.ribbon.undocked_active = first.id.clone();
        }
        let r = ui.vertical(|ui| {
            ui.horizontal(|ui| {
                for t in &tabs {
                    let on = self.state.ribbon.undocked_active == t.id;
                    if ui.selectable_label(on, i.tr(&t.title)).clicked() {
                        self.state.ribbon.undocked_active = t.id.clone();
                    }
                }
            });
            ui.separator();
            if let Some(t) = tabs
                .iter()
                .find(|t| t.id == self.state.ribbon.undocked_active)
            {
                self.group_strip(ui, &t.groups);
            }
        });
        self.state.ribbon.undocked_height = r.response.rect.height().max(24.0);
    }

    /// Width of a control in the ribbon (for the adaptive layout, UI-010).
    fn item_width(&self, ui: &egui::Ui, item: &Item) -> f32 {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let pad = ui.spacing().button_padding.x * 2.0;
        let text = |s: &str| {
            ui.painter()
                .layout_no_wrap(s.to_string(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
        };
        let arrow = text(ARROW) + pad;
        match item {
            Item::Button(e) => self.entry_width(ui, e),
            Item::Split { main, .. } => self.entry_width(ui, main) + arrow,
            Item::Dropdown { label, .. } => {
                text(&format!("{} {ARROW}", self.state.i18n.tr(label))) + pad
            }
        }
    }

    /// Full and collapsed width of a group.
    fn group_widths(&self, ui: &egui::Ui, g: &Group) -> (f32, f32) {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let space = ui.spacing().item_spacing.x;
        let pad = ui.spacing().button_padding.x * 2.0;
        let title = ui
            .painter()
            .layout_no_wrap(
                format!("{} {ARROW}", self.state.i18n.tr(&g.title)),
                font,
                egui::Color32::WHITE,
            )
            .size()
            .x
            + pad;
        let columns = g.columns(ROWS);
        let gaps = space * columns.len().saturating_sub(1) as f32;
        let columns: f32 = columns
            .iter()
            .map(|col| {
                col.iter()
                    .map(|it| self.item_width(ui, it))
                    .fold(0.0, f32::max)
            })
            .sum::<f32>()
            + gaps;
        (columns.max(title), title)
    }

    /// The command groups of a tab. When they do not fit, groups collapse into drop-down
    /// buttons from the right; if even that is too wide, arrows scroll the strip (UI-010).
    pub(crate) fn group_strip(&mut self, ui: &mut egui::Ui, groups: &[Group]) {
        let gap = ui.spacing().item_spacing.x * 2.0 + 1.0; // separator between groups
        let widths: Vec<(f32, f32)> = groups.iter().map(|g| self.group_widths(ui, g)).collect();
        // What is visible, not what the panel grew to: a wide tab row can stretch the panel
        // beyond the window.
        let visible = ui.clip_rect().right() - ui.cursor().left();
        let avail = ui.available_width().min(visible);
        let (collapsed, overflow) = collapse_plan(&widths, gap, avail);
        let body_h = body_height(ui);
        let draw = |app: &mut Self, ui: &mut egui::Ui| {
            // Labels never wrap: widths were measured on one line.
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.horizontal_top(|ui| {
                for (k, g) in groups.iter().enumerate() {
                    if k > 0 {
                        ui.separator();
                    }
                    ui.vertical(|ui| {
                        let title = app.state.i18n.tr(&g.title).to_string();
                        let (full, small) = widths[k];
                        let width = if collapsed[k] { small } else { full };
                        ui.allocate_ui_with_layout(
                            egui::vec2(width, body_h),
                            egui::Layout::left_to_right(egui::Align::Min),
                            |ui| {
                                // Same body height in every group, so group names line up.
                                ui.set_min_size(egui::vec2(width, body_h));
                                if collapsed[k] {
                                    ui.menu_button(format!("{title} {ARROW}"), |ui| {
                                        app.menu_items(ui, &g.items)
                                    });
                                } else {
                                    for col in g.columns(ROWS) {
                                        ui.vertical(|ui| {
                                            for item in col {
                                                app.ribbon_item(ui, item);
                                            }
                                        });
                                    }
                                }
                            },
                        );
                        ui.label(RichText::new(title).small().weak());
                    });
                }
            });
        };
        if !overflow {
            self.state.ribbon.scroll = 0.0;
            draw(self, ui);
            return;
        }
        ui.horizontal_top(|ui| {
            let step = 120.0;
            if ui
                .small_button("◀")
                .on_hover_text(self.state.i18n.tr("Scroll left"))
                .clicked()
            {
                self.state.ribbon.scroll = (self.state.ribbon.scroll - step).max(0.0);
            }
            let width = ui.available_width() - ui.spacing().interact_size.x;
            let out = egui::ScrollArea::horizontal()
                .id_salt("ribbon_strip")
                .max_width(width)
                .horizontal_scroll_offset(self.state.ribbon.scroll)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| draw(self, ui));
            let max = (out.content_size.x - out.inner_rect.width()).max(0.0);
            self.state.ribbon.scroll = out.state.clamped_offset().x.min(max);
            if ui
                .small_button("▶")
                .on_hover_text(self.state.i18n.tr("Scroll right"))
                .clicked()
            {
                self.state.ribbon.scroll = (self.state.ribbon.scroll + step).min(max);
            }
        });
    }

    /// A control in an expanded group (UI-010 button kinds).
    fn ribbon_item(&mut self, ui: &mut egui::Ui, item: &Item) {
        match item {
            Item::Button(e) => self.command_button(ui, e, false),
            Item::Split { main, more } => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    self.command_button(ui, main, false);
                    let label = self.entry_label(main);
                    let name = format!("{label}: {}", self.state.i18n.tr("more commands"));
                    let resp = ui
                        .menu_button(ARROW, |ui| {
                            for e in more {
                                self.command_button(ui, e, true);
                            }
                        })
                        .response;
                    // Named for screen readers (and tests): the arrow alone says nothing.
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    resp.on_hover_text(name);
                });
            }
            Item::Dropdown { label, items } => {
                ui.menu_button(format!("{} {ARROW}", self.state.i18n.tr(label)), |ui| {
                    for e in items {
                        self.command_button(ui, e, true);
                    }
                });
            }
        }
    }

    /// The quick access toolbar: one small button per visible command, then a drop-down
    /// that switches default buttons on and off (UI-011).
    fn quick_access(&mut self, ui: &mut egui::Ui) {
        let i = self.state.i18n.clone();
        let items = self.state.ribbon.quick_access.items.clone();
        ui.spacing_mut().item_spacing.x = 2.0;
        for q in items.iter().filter(|q| q.visible) {
            let c = q.command();
            let label = self.command_label(&c);
            // ADR-0041: room for an icon that reads at a glance.
            let size = egui::Vec2::splat(ui.spacing().interact_size.y + 4.0);
            let enabled = self.state.action_enabled(&c.id);
            let (rect, resp) = ui.allocate_exact_size(
                size,
                if enabled {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            );
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label));
            let visuals = ui.style().interact(&resp);
            if resp.hovered() && enabled {
                ui.painter()
                    .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
            }
            let colour = if enabled {
                ui.visuals().strong_text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            // ADR-0041: the command's icon; a command without one shows its initial.
            let icon = rect.shrink(rect.height() * 0.1);
            match crate::icons::image(ui.ctx(), &c.id, icon.height(), colour) {
                Some(img) => img.paint_at(ui, icon),
                None => {
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        label.chars().next().unwrap_or('?'),
                        egui::TextStyle::Button.resolve(ui.style()),
                        colour,
                    );
                }
            }
            let tip = format!("{label}\n{}", self.tooltip(&c));
            let resp = resp.on_hover_text(tip);
            if resp.clicked() {
                self.pending_command = Some(c.clone());
            }
            resp.context_menu(|ui| {
                if ui
                    .button(i.tr("Remove from quick access toolbar"))
                    .clicked()
                {
                    let r = self.state.remove_from_quick_access(&c);
                    self.report(r);
                    ui.close();
                }
            });
        }
        ui.menu_button(ARROW, |ui| {
            // Default buttons are switched on and off; added ones are removed instead.
            let defaults = self.state.ribbon.default_quick_access.items.clone();
            for d in defaults {
                let c = d.command();
                let shown = self
                    .state
                    .ribbon
                    .quick_access
                    .items
                    .iter()
                    .any(|q| q.command() == c && q.visible);
                let mut on = shown;
                if ui.checkbox(&mut on, self.command_label(&c)).changed() {
                    let mut qat = self.state.ribbon.quick_access.clone();
                    match qat.items.iter_mut().find(|q| q.command() == c) {
                        Some(q) => q.visible = on,
                        None => qat.items.push(QuickAccessItem::new(c)),
                    }
                    let layout = self.state.ribbon.layout.clone();
                    let r = self.state.set_ribbon(layout, qat);
                    self.report(r);
                }
            }
            ui.separator();
            let mut below = self.state.ribbon.quick_access.below;
            if ui
                .checkbox(&mut below, i.tr("Show below the ribbon"))
                .changed()
            {
                let mut qat = self.state.ribbon.quick_access.clone();
                qat.below = below;
                let layout = self.state.ribbon.layout.clone();
                let r = self.state.set_ribbon(layout, qat);
                self.report(r);
                ui.close();
            }
            if ui.button(i.tr("Further commands…")).clicked() {
                self.state.ribbon.open_customize();
                ui.close();
            }
        })
        .response
        .widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                i.tr("Customize the quick access toolbar"),
            )
        });
    }

    /// Display label of a command (catalog label for fixed-argument variants).
    pub(crate) fn command_label(&self, c: &Command) -> String {
        if !c.args.is_empty()
            && let Some((_, l)) = self.command_catalog().into_iter().find(|(k, _)| k == c)
        {
            return l;
        }
        self.entry_label(&Entry {
            command: c.clone(),
            label: None,
            look: Default::default(),
        })
    }

    /// Commands matching the find-command text: label, id and description, case-insensitive.
    /// Best matches first: the label itself, a label starting with the text, a label holding
    /// it, then id and description matches; catalog order within each.
    pub(crate) fn find_commands(&self, query: &str) -> Vec<(Command, String)> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let i = &self.state.i18n;
        let unplaced = self.state.actions.defs().filter(|d| found_only(d));
        let unplaced = unplaced.map(|d| (Command::new(d.id), i.tr(d.label).to_string()));
        let mut found: Vec<_> = self
            .command_catalog()
            .into_iter()
            .chain(unplaced)
            .filter_map(|(c, label)| {
                let l = label.to_lowercase();
                let d = self.state.actions.get(&c.id);
                let rank = if l.trim_end_matches('…') == q {
                    0
                } else if l.starts_with(&q) {
                    1
                } else if l.contains(&q) || d.is_some_and(|d| d.label.to_lowercase().contains(&q)) {
                    2
                } else if c.id.to_lowercase().contains(&q) {
                    3
                } else if d.is_some_and(|d| i.tr(d.description).to_lowercase().contains(&q)) {
                    4
                } else {
                    return None;
                };
                Some((rank, c, label))
            })
            .collect();
        found.sort_by_key(|f| f.0);
        found
            .into_iter()
            .take(MAX_FOUND)
            .map(|(_, c, l)| (c, l))
            .collect()
    }

    /// "Find command" field: lists matching commands; selecting one runs it (UI-009).
    fn find_field(&mut self, ui: &mut egui::Ui) {
        let i = self.state.i18n.clone();
        let resp = ui.add(
            egui::TextEdit::singleline(&mut self.state.ribbon.find)
                .hint_text(i.tr("Find command"))
                .desired_width(170.0),
        );
        let resp = resp.on_hover_text(i.tr("Find command"));
        if ui.input(|inp| inp.key_pressed(egui::Key::Escape)) && resp.has_focus() {
            self.state.ribbon.find.clear();
        }
        let found = self.find_commands(&self.state.ribbon.find);
        let items = self.state.find_harness_items(&self.state.ribbon.find);
        if found.is_empty() && items.is_empty() {
            return;
        }
        // Enter runs the best match that can run now.
        if resp.lost_focus()
            && ui.input(|inp| inp.key_pressed(egui::Key::Enter))
            && let Some((c, _)) = found.iter().find(|(c, _)| self.state.action_enabled(&c.id))
        {
            // Consume Enter, or the dialog the command opens takes it as "OK" this frame.
            ui.input_mut(|inp| inp.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            self.pending_found = Some(c.clone());
            self.state.ribbon.find.clear();
            return;
        }
        let at = resp.rect.left_bottom();
        egui::Area::new(egui::Id::unique("find_command_results"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    ui.set_min_width(resp.rect.width());
                    egui::ScrollArea::vertical()
                        .max_height(420.0)
                        .show(ui, |ui| {
                            for (c, label) in &found {
                                let enabled = self.state.action_enabled(&c.id);
                                let r = ui
                                    .add_enabled(
                                        enabled,
                                        egui::Button::new(label.as_str()).frame(false),
                                    )
                                    .on_hover_text(self.tooltip(c))
                                    .on_disabled_hover_text(self.tooltip(c));
                                if r.clicked() {
                                    self.pending_found = Some(c.clone());
                                    self.state.ribbon.find.clear();
                                }
                            }
                            // HLIB-037: the parts and placed items holding the text.
                            if !items.is_empty() {
                                ui.separator();
                                ui.weak(i.tr("Harness parts and items"));
                            }
                            for (label, item) in &items {
                                if ui
                                    .add(egui::Button::new(label.as_str()).frame(false))
                                    .clicked()
                                {
                                    self.state.show_harness_item(item);
                                    self.state.ribbon.find.clear();
                                }
                            }
                        });
                });
            });
    }
}

/// Whether action `id` belongs to the editor's categories (Insert, Edit, View; UI-008).
fn editor_command(id: &str) -> bool {
    matches!(
        id.split('.').next(),
        Some("draw" | "insert" | "edit" | "view")
    )
}

/// `tab` with only its editor commands, groups left empty and user groups dropped.
fn editor_commands(tab: &seized_core::ribbon::Tab) -> seized_core::ribbon::Tab {
    let mut t = commands_where(tab, editor_command);
    t.groups.retain(|g| !g.is_user());
    t
}

/// `tab` with only the commands `keep` accepts, groups left empty dropped (ADR-0200: the
/// commands of feature modules switched off).
pub(crate) fn commands_where(
    tab: &seized_core::ribbon::Tab,
    keep: impl Fn(&str) -> bool,
) -> seized_core::ribbon::Tab {
    use seized_core::ribbon::Item;
    let mut t = tab.clone();
    for g in &mut t.groups {
        g.items = g
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Button(e) => keep(&e.command.id).then(|| item.clone()),
                Item::Split { main, more } => keep(&main.command.id).then(|| Item::Split {
                    main: main.clone(),
                    more: more
                        .iter()
                        .filter(|e| keep(&e.command.id))
                        .cloned()
                        .collect(),
                }),
                Item::Dropdown { label, items } => {
                    let items: Vec<_> = items
                        .iter()
                        .filter(|e| keep(&e.command.id))
                        .cloned()
                        .collect();
                    (!items.is_empty()).then(|| Item::Dropdown {
                        label: label.clone(),
                        items,
                    })
                }
            })
            .collect();
    }
    t.groups.retain(|g| !g.items.is_empty());
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every symbol the command bar draws besides the toolbar glyphs.
    const SYMBOLS: &[&str] = &[ARROW, "⏶", "◀", "▶"];

    #[test]
    fn groups_collapse_from_the_right_until_the_strip_fits() {
        let w = [(100.0, 40.0), (200.0, 40.0), (100.0, 40.0)];
        assert_eq!(collapse_plan(&w, 10.0, 500.0), (vec![false; 3], false));
        assert_eq!(
            collapse_plan(&w, 10.0, 400.0),
            (vec![false, false, true], false)
        );
        assert_eq!(
            collapse_plan(&w, 10.0, 300.0),
            (vec![false, true, true], false)
        );
        assert_eq!(
            collapse_plan(&w, 10.0, 100.0),
            (vec![true; 3], true),
            "then it scrolls"
        );
    }

    /// Symbols must come from the bundled fonts: system fonts differ between machines, and a
    /// missing glyph is drawn as a box (or panics in tests).
    #[test]
    fn command_bar_symbols_are_in_the_bundled_fonts() {
        let ctx = egui::Context::default();
        let mut missing = Vec::new();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let font = egui::TextStyle::Button.resolve(ui.style());
            for s in SYMBOLS.iter().copied() {
                if !ui.fonts_mut(|f| f.has_glyphs(&font, s)) {
                    missing.push(s);
                }
            }
        });
        out.textures_delta.clear();
        assert!(missing.is_empty(), "not in the bundled fonts: {missing:?}");
    }

    #[test]
    fn undocked_ribbons_keep_only_editor_commands() {
        // UI-008: a customized context tab shows only its Insert, Edit and View commands in
        // an undocked editor.
        use seized_core::ribbon::{Entry, Group, Item, Tab};
        let tab = Tab {
            id: "insert".into(),
            title: "Insert".into(),
            context: true,
            hidden: false,
            groups: vec![Group {
                id: "insert.mixed".into(),
                title: "Mixed".into(),
                items: vec![
                    Item::Button(Entry::new("draw.line")),
                    Item::Button(Entry::new("project.export_pdf")),
                    Item::Dropdown {
                        label: "More".into(),
                        items: vec![Entry::new("page.new"), Entry::new("view.zoom_in")],
                    },
                    Item::Dropdown {
                        label: "Other".into(),
                        items: vec![Entry::new("project.print")],
                    },
                ],
            }],
        };
        let kept = editor_commands(&tab);
        let ids: Vec<&str> = kept.groups[0]
            .items
            .iter()
            .flat_map(Item::entries)
            .map(|e| e.command.id.as_str())
            .collect();
        assert_eq!(ids, ["draw.line", "view.zoom_in"]);
    }

    /// Every character of the app's string literals and German texts must be in the bundled
    /// fonts (a missing one panics in the harness only when its dialog is opened by a test).
    #[test]
    fn all_ui_strings_are_in_the_bundled_fonts() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut texts: Vec<String> = crate::i18n::sources().map(str::to_string).collect();
        // Property names, categories and descriptions are shown verbatim and carry units
        // such as "m³/h" and "°C".
        let reg = seized_core::props::PropertyRegistry::shared();
        for class in reg.classes() {
            for d in reg.class(class) {
                texts.extend([d.name.clone(), d.category.clone(), d.description.clone()]);
            }
        }
        for entry in std::fs::read_dir(&src).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                let code = std::fs::read_to_string(&path).unwrap();
                // Only string literals matter: skip comment lines.
                texts.extend(
                    code.lines()
                        .filter(|l| !l.trim_start().starts_with("//"))
                        .flat_map(|l| l.split('"').skip(1).step_by(2))
                        .map(str::to_string),
                );
            }
        }
        let mut chars: Vec<char> = texts
            .iter()
            .flat_map(|t| t.chars())
            .filter(|c| !c.is_ascii())
            .collect();
        chars.sort_unstable();
        chars.dedup();
        let ctx = egui::Context::default();
        let mut missing = Vec::new();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            for c in &chars {
                if !ui.fonts_mut(|f| f.has_glyphs(&font, &c.to_string())) {
                    missing.push(*c);
                }
            }
        });
        out.textures_delta.clear();
        assert!(missing.is_empty(), "not in the bundled fonts: {missing:?}");
    }
}
