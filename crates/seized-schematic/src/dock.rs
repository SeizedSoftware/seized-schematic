//! Docking layout and workspaces (T0.9; spec UI-015, UI-017, UI-033).
//!
//! Wraps `egui_stack` so it can be swapped (ADR-0006).

use egui_stack::{DockState, NodeIndex, NodePath, SurfaceIndex, TabPath};
use seized_core::object::ObjectId;
use serde::{Deserialize, Serialize};

/// Stands for the object of a tab where only the kind of tab counts.
const NO_OBJECT: ObjectId = ObjectId(uuid::Uuid::nil());

/// A dockable panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tab {
    Pages,
    Properties,
    /// Empty graphical editor, shown while no page is open.
    Editor,
    /// A page open in the graphical editor (PAGE-015).
    Page(ObjectId),
    /// Thumbnails of the selected pages (PAGE-016).
    Preview,
    /// Layer management (PDAT-016).
    Layers,
    /// Additional navigator `n` of the project groups (UI-046), from 0.
    Navigator(u8),
    /// The device navigator (FUN-013).
    Devices,
    /// The insert center (DEV-001).
    InsertCenter,
    /// The connections navigator (CON-039).
    Connections,
    /// The interruption points navigator (CON-020).
    InterruptionPoints,
    /// The potentials navigator (CON-051).
    Potentials,
    /// The terminal strips navigator (TRM-028).
    TerminalStrips,
    /// The plugs navigator (TRM-043).
    Plugs,
    /// The cable navigator (CAB-029).
    Cables,
    /// The PLC navigator (PLC-014).
    Plc,
    /// The bill of materials navigator (PDAT-023).
    Bom,
    /// Message management (RPT-007).
    Messages,
    /// The macro navigator (MAC-011).
    Macros,
    /// The placeholder objects navigator (MAC-023).
    Placeholders,
    /// The 2D panel layout navigator (GED-073).
    PanelLayout,
    /// The pre-planning navigator (PRE-001).
    Preplanning,
    /// The topology navigator (CAB-058).
    Topology,
    /// The tasks list of the open harness document (HWS-037).
    HarnessTasks,
    /// The wire harness navigator (CAB-075).
    Harnesses,
    SegmentTemplates,
    Pipings,
    /// The project options navigator (MAC-030).
    ProjectOptions,
    Comments,
    /// The 3D view (ADR-0118, P3D-008).
    View3d,
    /// A layout space in a 3D window of its own (P3D-004).
    LayoutSpace(ObjectId),
    /// The layout space navigator (P3D-001).
    LayoutSpaces,
    /// The open layout space's saved views (P3D-010).
    LayoutViews,
    /// The 3D mounting layout navigator: devices to place (P3D-006).
    MountingLayout3d,
    /// The wiring manager (RTE-006).
    WiringManager,
    /// The configurator's library catalog, project catalog and properties views (ECC-026).
    ConfigLibraries,
    ConfigProjects,
    ConfigProperties,
    /// The configurator's message log (ECM-022), searches and maintenance (ECM-019,
    /// ECM-020) and analysis with the formula inspector (ECM-021).
    ConfigLog,
    ConfigSearch,
    ConfigAnalysis,
    /// Model exchange and team work (ECM-030, ECM-031).
    ConfigExchange,
    /// The job server's workers, jobs and logs (ECC-030, ECC-042).
    ConfigJobServer,
    /// A configurator component editor (ECC-027).
    ConfigEditor(ObjectId),
    /// A configurator project in a window of its own (ECM-005).
    ConfigProject(ObjectId),
    /// A form UI page shown for a project component (ECU-002): the component and the page's
    /// key (`config_form::page_key` of its id).
    ConfigForm(ObjectId, u64),
    /// A class's form UI document in the XML editor (ECC-029).
    ConfigFormSource(ObjectId),
}

impl Tab {
    #[cfg(test)]
    pub const ALL: [Tab; 3] = [Tab::Pages, Tab::Editor, Tab::Properties];

    /// One tab of every title: the windows rights are given on (PART-043).
    pub const PANELS: [Tab; 43] = [
        Tab::Pages,
        Tab::Properties,
        Tab::Editor,
        Tab::Preview,
        Tab::Layers,
        Tab::Devices,
        Tab::InsertCenter,
        Tab::Connections,
        Tab::InterruptionPoints,
        Tab::Potentials,
        Tab::TerminalStrips,
        Tab::Plugs,
        Tab::Cables,
        Tab::Bom,
        Tab::Messages,
        Tab::Plc,
        Tab::Macros,
        Tab::Placeholders,
        Tab::PanelLayout,
        Tab::Preplanning,
        Tab::Topology,
        Tab::Harnesses,
        Tab::SegmentTemplates,
        Tab::Pipings,
        Tab::ProjectOptions,
        Tab::Comments,
        Tab::View3d,
        Tab::LayoutSpaces,
        Tab::LayoutViews,
        Tab::HarnessTasks,
        Tab::MountingLayout3d,
        Tab::WiringManager,
        Tab::ConfigLibraries,
        Tab::ConfigProjects,
        Tab::ConfigProperties,
        Tab::ConfigLog,
        Tab::ConfigSearch,
        Tab::ConfigAnalysis,
        Tab::ConfigExchange,
        Tab::ConfigJobServer,
        Tab::ConfigEditor(NO_OBJECT),
        Tab::ConfigProject(NO_OBJECT),
        Tab::ConfigForm(NO_OBJECT, 0),
        Tab::ConfigFormSource(NO_OBJECT),
    ];

    /// Whether the panel is a navigator: it shows only the user's working section (PRJ-076).
    pub fn is_navigator(self) -> bool {
        use Tab::*;
        matches!(
            self,
            Pages
                | Navigator(_)
                | Devices
                | Connections
                | InterruptionPoints
                | Potentials
                | TerminalStrips
                | Plugs
                | Cables
                | Bom
                | Plc
                | Macros
                | Placeholders
                | PanelLayout
                | Preplanning
                | Topology
                | Pipings
                | LayoutSpaces
                | Comments
        )
    }

    /// The panel's sign on its tab (HDOC-061); an editor has none, its tab names what it
    /// shows. Characters of the program's fonts: a tab's title is a text.
    pub fn glyph(self) -> Option<&'static str> {
        Some(match self {
            Tab::Pages | Tab::Navigator(_) => "🗐",
            Tab::Properties => "🔧",
            Tab::Preview => "🖼",
            Tab::Layers => "📑",
            Tab::Devices => "🖥",
            Tab::InsertCenter => "📥",
            Tab::Connections => "🔗",
            Tab::InterruptionPoints => "⮩",
            Tab::Potentials => "⚡",
            Tab::TerminalStrips => "☰",
            Tab::Plugs => "🔌",
            Tab::Cables => "➰",
            Tab::Bom => "📋",
            Tab::Messages => "⚠",
            Tab::Plc => "🔢",
            Tab::Macros => "📎",
            Tab::Placeholders => "❓",
            Tab::PanelLayout => "🚪",
            Tab::Preplanning => "✏",
            Tab::Topology => "🗺",
            Tab::Harnesses => "🌲",
            Tab::SegmentTemplates => "🗋",
            Tab::Pipings => "💧",
            Tab::ProjectOptions => "☑",
            Tab::Comments => "💬",
            Tab::View3d => "🎥",
            Tab::LayoutSpaces => "🏠",
            Tab::LayoutViews => "📷",
            Tab::HarnessTasks => "📌",
            Tab::MountingLayout3d => "📦",
            Tab::WiringManager => "🔨",
            Tab::ConfigLibraries => "📚",
            Tab::ConfigProjects => "📁",
            Tab::ConfigProperties => "⚙",
            Tab::ConfigLog => "📃",
            Tab::ConfigSearch => "🔍",
            Tab::ConfigAnalysis => "📈",
            Tab::ConfigExchange => "👥",
            Tab::ConfigJobServer => "⏳",
            Tab::Editor
            | Tab::LayoutSpace(_)
            | Tab::Page(_)
            | Tab::ConfigEditor(_)
            | Tab::ConfigProject(_)
            | Tab::ConfigForm(..)
            | Tab::ConfigFormSource(_) => return None,
        })
    }

    pub fn title(self) -> &'static str {
        match self {
            Tab::Pages | Tab::Navigator(_) => "Pages",
            Tab::Properties => "Properties",
            Tab::Editor | Tab::Page(_) => "Graphical editor",
            Tab::Preview => "Graphical preview",
            Tab::Layers => "Layer management",
            Tab::Devices => "Devices",
            Tab::InsertCenter => "Insert center",
            Tab::Connections => "Connections",
            Tab::InterruptionPoints => "Interruption points",
            Tab::Potentials => "Potentials",
            Tab::TerminalStrips => "Terminal strips",
            Tab::Plugs => "Plugs",
            Tab::Cables => "Cables",
            Tab::Bom => "Bill of materials",
            Tab::Messages => "Messages",
            Tab::Plc => "PLC",
            Tab::Macros => "Macros",
            Tab::Placeholders => "Placeholder objects",
            Tab::PanelLayout => "2D panel layout",
            Tab::Preplanning => "Pre-planning",
            Tab::Topology => "Topology",
            Tab::Harnesses => "Wire harnesses",
            Tab::SegmentTemplates => "Segment templates",
            Tab::Pipings => "Pipings",
            Tab::ProjectOptions => "Project options",
            Tab::Comments => "Comments",
            Tab::View3d | Tab::LayoutSpace(_) => "3D view",
            Tab::LayoutSpaces => "Layout spaces",
            Tab::LayoutViews => "Layout space views",
            Tab::HarnessTasks => "Tasks",
            Tab::MountingLayout3d => "3D mounting layout",
            Tab::WiringManager => "Wiring manager",
            Tab::ConfigLibraries => "Library catalog",
            Tab::ConfigProjects => "Project catalog",
            Tab::ConfigProperties => "Configurator properties",
            Tab::ConfigLog => "Message log",
            Tab::ConfigSearch => "Configurator search",
            Tab::ConfigAnalysis => "Analysis",
            Tab::ConfigExchange => "Team work",
            Tab::ConfigJobServer => "Job server",
            Tab::ConfigEditor(_) => "Component",
            Tab::ConfigProject(_) => "Configurator project",
            Tab::ConfigForm(..) => "Form",
            Tab::ConfigFormSource(_) => "Form UI source",
        }
    }
}

pub type Layout = DockState<Tab>;

/// A configurator perspective's built-in arrangement (ECC-030): the library and project
/// catalogs left, the editor area and the properties view. Synchronization puts the exchange
/// view in the middle with the message log below it, Job Server the job server's view.
pub fn configurator_layout(name: &str) -> Layout {
    use crate::config_workbench_ui::{JOB_SERVER, SYNCHRONIZATION};
    let (view, log) = match name {
        SYNCHRONIZATION => (Tab::ConfigExchange, true),
        JOB_SERVER => (Tab::ConfigJobServer, true),
        _ => (Tab::Editor, false),
    };
    let mut s = DockState::new(vec![view]);
    let tree = s.main_surface_mut();
    let mut middle = NodeIndex::root();
    if name != JOB_SERVER {
        // Jobs name their models themselves: there is nothing to pick from a catalog.
        let left;
        [middle, left] = tree.split_left(middle, 0.25, vec![Tab::ConfigLibraries]);
        tree.split_below(left, 0.5, vec![Tab::ConfigProjects]);
    }
    if log {
        tree.split_below(middle, 0.7, vec![Tab::ConfigLog]);
    } else {
        tree.split_right(middle, 0.75, vec![Tab::ConfigProperties]);
    }
    s
}

/// Navigator left, editor centre, properties right.
pub fn default_layout() -> Layout {
    let mut s = DockState::new(vec![Tab::Editor]);
    let tree = s.main_surface_mut();
    let [editor, _pages] = tree.split_left(NodeIndex::root(), 0.22, vec![Tab::Pages]);
    tree.split_right(editor, 0.75, vec![Tab::Properties]);
    s
}

pub fn contains(layout: &Layout, tab: Tab) -> bool {
    layout.find_tab(&tab).is_some()
}

/// Shows a panel if hidden, hides it if shown. The editor cannot be closed.
pub fn toggle(layout: &mut Layout, tab: Tab) {
    if tab == Tab::Editor {
        return;
    }
    match layout.find_tab(&tab) {
        Some(path) => {
            layout.remove_tab(path);
        }
        None => {
            let side = match tab {
                Tab::Pages
                | Tab::Navigator(_)
                | Tab::Devices
                | Tab::Connections
                | Tab::InterruptionPoints
                | Tab::Potentials
                | Tab::TerminalStrips
                | Tab::Plugs
                | Tab::Cables
                | Tab::Bom
                | Tab::Macros
                | Tab::Placeholders
                | Tab::PanelLayout
                | Tab::Preplanning
                | Tab::Topology
                | Tab::Harnesses
                | Tab::SegmentTemplates
                | Tab::Pipings
                | Tab::ProjectOptions
                | Tab::Comments
                | Tab::LayoutSpaces
                | Tab::MountingLayout3d
                | Tab::ConfigLibraries
                | Tab::ConfigProjects
                | Tab::Plc => 0.22,
                Tab::Preview => 0.7,
                Tab::View3d | Tab::LayoutSpace(_) => 0.5,
                _ => 0.78,
            };
            let root = NodeIndex::root();
            let tree = layout.main_surface_mut();
            match tab {
                Tab::Pages
                | Tab::Navigator(_)
                | Tab::Devices
                | Tab::Connections
                | Tab::InterruptionPoints
                | Tab::Potentials
                | Tab::TerminalStrips
                | Tab::Plugs
                | Tab::Cables
                | Tab::Bom
                | Tab::Macros
                | Tab::Placeholders
                | Tab::PanelLayout
                | Tab::Preplanning
                | Tab::Topology
                | Tab::Harnesses
                | Tab::SegmentTemplates
                | Tab::Pipings
                | Tab::ProjectOptions
                | Tab::Comments
                | Tab::LayoutSpaces
                | Tab::MountingLayout3d
                | Tab::ConfigLibraries
                | Tab::ConfigProjects
                | Tab::Plc => {
                    tree.split_left(root, side, vec![tab]);
                }
                // A wide table: across the bottom.
                Tab::Layers
                | Tab::Messages
                | Tab::WiringManager
                | Tab::ConfigLog
                | Tab::ConfigSearch => {
                    tree.split_below(root, 0.62, vec![tab]);
                }
                _ => {
                    tree.split_right(root, side, vec![tab]);
                }
            }
        }
    }
}

/// Pages open as editor tabs, in tab order.
/// The whole arrangement as text, to tell whether two layouts differ (`DockState` has no
/// equality of its own): surfaces, splits, tabs and the active tab of every node.
pub fn fingerprint(layout: &Layout) -> String {
    serde_json::to_string(layout).unwrap_or_default()
}

pub fn page_tabs(layout: &Layout) -> Vec<ObjectId> {
    layout
        .iter_all_tabs()
        .filter_map(|(_, t)| match t {
            Tab::Page(id) => Some(*id),
            _ => None,
        })
        .collect()
}

/// Whether `tab` belongs in the editor area: the placeholder, a page or a component editor.
fn is_editor(tab: &Tab) -> bool {
    matches!(
        tab,
        Tab::Editor
            | Tab::Page(_)
            | Tab::ConfigEditor(_)
            | Tab::ConfigProject(_)
            | Tab::ConfigForm(..)
            | Tab::ConfigFormSource(_)
    )
}

/// Opens (or activates) editor tab `tab`, a page (PAGE-015) or a configurator component
/// (ECC-027), next to the other editor tabs.
pub fn open_editor_tab(layout: &mut Layout, tab: Tab) {
    if let Some(path) = layout.find_tab(&tab) {
        let _ = layout.set_active_tab(path);
        layout.set_focused_node_and_surface(NodePath {
            surface: path.surface,
            node: path.node,
        });
        return;
    }
    let editor_leaf = layout
        .iter_all_tabs()
        .find(|(_, t)| is_editor(t))
        .map(|(p, _)| p);
    match editor_leaf {
        Some(path) => {
            layout.set_focused_node_and_surface(NodePath {
                surface: path.surface,
                node: path.node,
            });
            layout.push_to_focused_leaf(tab);
        }
        None => {
            layout
                .main_surface_mut()
                .split_right(NodeIndex::root(), 0.25, vec![tab]);
        }
    }
    // The empty placeholder is not needed once an editor is open.
    if let Some(p) = layout.find_tab(&Tab::Editor) {
        layout.remove_tab(p);
    }
}

/// Whether a view, editor or form of the configurator is in the layout.
pub fn has_config_tab(layout: &Layout) -> bool {
    layout.iter_all_tabs().any(|(_, t)| {
        matches!(
            t,
            Tab::ConfigLibraries
                | Tab::ConfigProjects
                | Tab::ConfigProperties
                | Tab::ConfigLog
                | Tab::ConfigSearch
                | Tab::ConfigAnalysis
                | Tab::ConfigExchange
                | Tab::ConfigJobServer
                | Tab::ConfigEditor(_)
                | Tab::ConfigProject(_)
                | Tab::ConfigForm(..)
                | Tab::ConfigFormSource(_)
        )
    })
}

/// The configurator component editors open, in tab order.
pub fn config_editor_tabs(layout: &Layout) -> Vec<ObjectId> {
    layout
        .iter_all_tabs()
        .filter_map(|(_, t)| match t {
            Tab::ConfigEditor(id) => Some(*id),
            _ => None,
        })
        .collect()
}

/// The form UI pages open, in tab order.
pub fn config_form_tabs(layout: &Layout) -> Vec<(ObjectId, u64)> {
    layout
        .iter_all_tabs()
        .filter_map(|(_, t)| match t {
            Tab::ConfigForm(id, page) => Some((*id, *page)),
            _ => None,
        })
        .collect()
}

/// Closes tabs of pages that no longer exist and keeps an editor area when none is open.
pub fn prune_pages(layout: &mut Layout, exists: impl Fn(ObjectId) -> bool) {
    let pages = page_tabs(layout);
    let gone: Vec<ObjectId> = pages.iter().copied().filter(|id| !exists(*id)).collect();
    // The placeholder takes the place of the last page tabs, so the editor area stays
    // where it was.
    let others = !config_editor_tabs(layout).is_empty() || !config_form_tabs(layout).is_empty();
    if !gone.is_empty() && gone.len() == pages.len() && !others && !contains(layout, Tab::Editor) {
        let path = layout
            .find_tab(&Tab::Page(gone[0]))
            .expect("listed tab exists");
        layout.set_focused_node_and_surface(NodePath {
            surface: path.surface,
            node: path.node,
        });
        layout.push_to_focused_leaf(Tab::Editor);
    }
    // One tab at a time, not `retain_tabs`: its rebalancing moves only the sibling node of
    // an emptied leaf and leaves that sibling's children behind, which corrupts the tree
    // (egui_stack 0.22). `remove_tab` removes an emptied leaf with its subtree intact.
    for id in gone {
        if let Some(path) = layout.find_tab(&Tab::Page(id)) {
            layout.remove_tab(path);
        }
    }
    if page_tabs(layout).is_empty() && !others && !contains(layout, Tab::Editor) {
        layout
            .main_surface_mut()
            .split_right(NodeIndex::root(), 0.25, vec![Tab::Editor]);
    }
}

/// Pages open in undocked editors (windows of their own), with the window each is in
/// (UI-016, UI-008: such editors show their own ribbon).
pub fn undocked_pages(layout: &Layout) -> Vec<(ObjectId, SurfaceIndex)> {
    layout
        .iter_all_tabs()
        .filter(|(p, _)| !p.surface.is_main())
        .filter_map(|(p, t)| match t {
            Tab::Page(id) => Some((*id, p.surface)),
            _ => None,
        })
        .collect()
}

/// Whether `surface` is an undocked window that still exists.
pub fn is_window(layout: &Layout, surface: SurfaceIndex) -> bool {
    !surface.is_main() && layout.iter_all_tabs().any(|(p, _)| p.surface == surface)
}

/// Opens page `id` in a window of its own (UI-016, "Open in new window"): in the main
/// working window `main` when one is designated, else in a new undocked editor. Returns the
/// window.
pub fn open_in_window(
    layout: &mut Layout,
    id: ObjectId,
    main: Option<SurfaceIndex>,
) -> SurfaceIndex {
    if let Some(path) = layout.find_tab(&Tab::Page(id)) {
        layout.remove_tab(path);
    }
    let target = main.filter(|s| is_window(layout, *s)).and_then(|surface| {
        layout
            .iter_all_tabs()
            .find(|(p, _)| p.surface == surface)
            .map(|(p, _)| p)
    });
    if let Some(path) = target {
        let surface = path.surface;
        layout.set_focused_node_and_surface(NodePath {
            surface,
            node: path.node,
        });
        layout.push_to_focused_leaf(Tab::Page(id));
        return surface;
    }
    let surface = add_window(layout, Tab::Page(id), LARGE);
    keep_editor_area(layout);
    surface
}

/// An undocked window of `size` with `tab`.
fn add_window(layout: &mut Layout, tab: Tab, size: egui::Vec2) -> SurfaceIndex {
    let surface = layout.add_window(vec![tab]);
    if let Some(w) = layout.get_window_state_mut(surface) {
        // Below the main window's ribbon, not over it.
        w.set_size(size).set_position(egui::pos2(120.0, 150.0));
    }
    surface
}

/// The size of a window for pages, or for a 3D view.
pub const LARGE: egui::Vec2 = egui::vec2(1000.0, 640.0);

/// Shows `tab` where it is, else in a new undocked window of `size`, and focuses it.
pub fn open_window(layout: &mut Layout, tab: Tab, size: egui::Vec2) {
    if layout.find_tab(&tab).is_none() {
        add_window(layout, tab, size);
    }
    focus(layout, tab);
}

/// The layout spaces open in 3D windows of their own.
pub fn layout_space_tabs(layout: &Layout) -> Vec<ObjectId> {
    layout
        .iter_all_tabs()
        .filter_map(|(_, t)| match t {
            Tab::LayoutSpace(id) => Some(*id),
            _ => None,
        })
        .collect()
}

/// Docks `tab` back into the main window (UI-017, pop-up "Dock"): a page beside the docked
/// editors, a panel in its usual place.
pub fn dock(layout: &mut Layout, tab: Tab) {
    if let Some(path) = layout.find_tab(&tab) {
        layout.remove_tab(path);
    }
    match tab {
        Tab::Page(id) => {
            let docked = layout
                .iter_all_tabs()
                .find(|(p, t)| p.surface.is_main() && matches!(t, Tab::Editor | Tab::Page(_)))
                .map(|(p, _)| p);
            match docked {
                Some(path) => {
                    layout.set_focused_node_and_surface(NodePath {
                        surface: path.surface,
                        node: path.node,
                    });
                    layout.push_to_focused_leaf(Tab::Page(id));
                    if let Some(p) = layout.find_tab(&Tab::Editor) {
                        layout.remove_tab(p);
                    }
                }
                None => {
                    layout
                        .main_surface_mut()
                        .split_right(NodeIndex::root(), 0.25, vec![tab]);
                }
            }
        }
        _ => toggle(layout, tab),
    }
}

/// The main window keeps an editor area: the placeholder when its last page left.
fn keep_editor_area(layout: &mut Layout) {
    let docked = layout
        .iter_all_tabs()
        .any(|(p, t)| p.surface.is_main() && matches!(t, Tab::Editor | Tab::Page(_)));
    if !docked {
        layout
            .main_surface_mut()
            .split_right(NodeIndex::root(), 0.25, vec![Tab::Editor]);
    }
}

/// The window margin a flyout is pinned to (UI-017).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Right,
    Top,
    Bottom,
}

impl Side {
    pub const ALL: [Side; 3] = [Side::Right, Side::Top, Side::Bottom];

    pub fn key(self) -> &'static str {
        match self {
            Side::Right => "right",
            Side::Top => "top",
            Side::Bottom => "bottom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Side::Right => "Right",
            Side::Top => "Top",
            Side::Bottom => "Bottom",
        }
    }
}

impl Tab {
    /// The key of a panel that can fly out (editors cannot).
    fn panel_key(self) -> Option<&'static str> {
        match self {
            Tab::Pages => Some("pages"),
            Tab::Properties => Some("properties"),
            Tab::Preview => Some("preview"),
            Tab::Layers => Some("layers"),
            Tab::Devices => Some("devices"),
            Tab::InsertCenter => Some("insert_center"),
            Tab::Connections => Some("connections"),
            Tab::InterruptionPoints => Some("interruption_points"),
            Tab::Potentials => Some("potentials"),
            Tab::TerminalStrips => Some("terminal_strips"),
            Tab::Plugs => Some("plugs"),
            Tab::Cables => Some("cables"),
            Tab::Bom => Some("bom"),
            Tab::Messages => Some("messages"),
            Tab::Plc => Some("plc"),
            Tab::Macros => Some("macros"),
            Tab::Placeholders => Some("placeholders"),
            Tab::PanelLayout => Some("panel_layout"),
            Tab::Preplanning => Some("preplanning"),
            Tab::Topology => Some("topology"),
            Tab::Harnesses => Some("harnesses"),
            Tab::SegmentTemplates => Some("segment_templates"),
            Tab::Pipings => Some("pipings"),
            Tab::ProjectOptions => Some("project_options"),
            Tab::Comments => Some("comments"),
            Tab::View3d => Some("view3d"),
            Tab::LayoutSpaces => Some("layout_spaces"),
            Tab::LayoutViews => Some("layout_views"),
            Tab::HarnessTasks => Some("harness_tasks"),
            Tab::MountingLayout3d => Some("mounting_layout_3d"),
            Tab::WiringManager => Some("wiring_manager"),
            Tab::ConfigLibraries => Some("config_libraries"),
            Tab::ConfigProjects => Some("config_projects"),
            Tab::ConfigProperties => Some("config_properties"),
            Tab::ConfigLog => Some("config_log"),
            Tab::ConfigSearch => Some("config_search"),
            Tab::ConfigAnalysis => Some("config_analysis"),
            Tab::ConfigExchange => Some("config_exchange"),
            Tab::ConfigJobServer => Some("config_job_server"),
            Tab::Editor
            | Tab::Page(_)
            | Tab::LayoutSpace(_)
            | Tab::Navigator(_)
            | Tab::ConfigEditor(_)
            | Tab::ConfigProject(_)
            | Tab::ConfigForm(..)
            | Tab::ConfigFormSource(_) => None,
        }
    }

    /// Whether the tab is a panel that can be pinned as a flyout.
    pub fn can_fly_out(self) -> bool {
        self.panel_key().is_some()
    }
}

/// Panels pinned to a margin (UI-017): hidden, shown while the pointer is over their tab or
/// them.
pub type Flyouts = Vec<(Tab, Side)>;

/// Flyouts as text for the settings and workspaces: `pages:right;properties:top`.
pub fn flyouts_to_text(f: &Flyouts) -> String {
    f.iter()
        .filter_map(|(t, s)| Some(format!("{}:{}", t.panel_key()?, s.key())))
        .collect::<Vec<_>>()
        .join(";")
}

/// Flyouts from their text; unknown entries are left out.
pub fn flyouts_from_text(text: &str) -> Flyouts {
    let panels = [
        Tab::Pages,
        Tab::Properties,
        Tab::Preview,
        Tab::Layers,
        Tab::Devices,
        Tab::InsertCenter,
        Tab::Connections,
        Tab::InterruptionPoints,
        Tab::Potentials,
        Tab::TerminalStrips,
        Tab::Plugs,
        Tab::Cables,
        Tab::Plc,
        Tab::Bom,
        Tab::Messages,
        Tab::Macros,
        Tab::Placeholders,
        Tab::PanelLayout,
        Tab::Preplanning,
        Tab::Topology,
        Tab::Harnesses,
        Tab::SegmentTemplates,
        Tab::Pipings,
        Tab::ProjectOptions,
        Tab::Comments,
        Tab::View3d,
        Tab::LayoutSpaces,
        Tab::LayoutViews,
        Tab::HarnessTasks,
        Tab::MountingLayout3d,
        Tab::WiringManager,
        Tab::ConfigLibraries,
        Tab::ConfigProjects,
        Tab::ConfigProperties,
        Tab::ConfigLog,
        Tab::ConfigSearch,
        Tab::ConfigAnalysis,
        Tab::ConfigExchange,
        Tab::ConfigJobServer,
    ];
    let mut out: Flyouts = Vec::new();
    for item in text.split(';') {
        let Some((t, s)) = item.split_once(':') else {
            continue;
        };
        let tab = panels.into_iter().find(|p| p.panel_key() == Some(t.trim()));
        let side = Side::ALL.into_iter().find(|x| x.key() == s.trim());
        if let (Some(tab), Some(side)) = (tab, side)
            && !out.iter().any(|(o, _)| *o == tab)
        {
            out.push((tab, side));
        }
    }
    out
}

/// Pins panel `tab` to `side` (UI-017, pop-up "Flyout"): it leaves the layout.
pub fn pin(layout: &mut Layout, flyouts: &mut Flyouts, tab: Tab, side: Side) {
    if !tab.can_fly_out() {
        return;
    }
    if let Some(path) = layout.find_tab(&tab) {
        layout.remove_tab(path);
    }
    flyouts.retain(|(t, _)| *t != tab);
    flyouts.push((tab, side));
}

/// A layout and flyouts read back: a panel that is a flyout is not docked as well.
pub fn settle(layout: &mut Layout, flyouts: &Flyouts) {
    for (tab, _) in flyouts {
        if let Some(path) = layout.find_tab(tab) {
            layout.remove_tab(path);
        }
    }
}

/// Docks a flyout again (UI-017: unpin), in its usual place.
pub fn unpin(layout: &mut Layout, flyouts: &mut Flyouts, tab: Tab) {
    if flyouts.iter().any(|(t, _)| *t == tab) {
        flyouts.retain(|(t, _)| *t != tab);
        if !contains(layout, tab) {
            toggle(layout, tab);
        }
    }
}

/// Shows a panel if hidden, hides it if shown, docked or as a flyout (the View commands).
pub fn toggle_panel(layout: &mut Layout, flyouts: &mut Flyouts, tab: Tab) {
    if flyouts.iter().any(|(t, _)| *t == tab) {
        flyouts.retain(|(t, _)| *t != tab);
    } else {
        toggle(layout, tab);
    }
}

/// Shows panel `tab`, open or not, and focuses it.
pub fn show_panel(layout: &mut Layout, flyouts: &mut Flyouts, tab: Tab) {
    flyouts.retain(|(t, _)| *t != tab);
    if layout.find_tab(&tab).is_none() {
        toggle(layout, tab);
    }
    focus(layout, tab);
}

/// Brings `tab` to the front and focuses it, where it is open.
fn focus(layout: &mut Layout, tab: Tab) {
    if let Some(path) = layout.find_tab(&tab) {
        let _ = layout.set_active_tab(path);
        layout.set_focused_node_and_surface(NodePath {
            surface: path.surface,
            node: path.node,
        });
    }
}

/// Activates and focuses the next panel in reading order (Ctrl+F12, UI-027).
pub fn focus_next(layout: &mut Layout, current: Option<Tab>) -> Option<Tab> {
    let tabs: Vec<(TabPath, Tab)> = layout.iter_all_tabs().map(|(p, t)| (p, *t)).collect();
    if tabs.is_empty() {
        return None;
    }
    let idx = current
        .and_then(|c| tabs.iter().position(|(_, t)| *t == c))
        .map(|i| (i + 1) % tabs.len())
        .unwrap_or(0);
    let (path, tab) = tabs[idx];
    let _ = layout.set_active_tab(path);
    layout.set_focused_node_and_surface(NodePath {
        surface: path.surface,
        node: path.node,
    });
    Some(tab)
}

/// Placement of every tab (surface, node, index), ignoring cached geometry.
pub fn shape(layout: &Layout) -> String {
    layout
        .iter_all_tabs()
        .map(|(p, t)| format!("{:?}/{:?}/{:?}={t:?}", p.surface, p.node, p.tab))
        .collect::<Vec<_>>()
        .join(";")
}

pub fn to_json(layout: &Layout) -> String {
    serde_json::to_string(layout).expect("layout serializes")
}

/// Restores a layout; a damaged or incompatible layout falls back to the default.
pub fn from_json(text: &str) -> Layout {
    // The layout caches screen rectangles that are infinite until first drawn; JSON writes
    // those as `null`. They are recomputed every frame, so any finite value will do.
    let text = text
        .replace("\"x\":null", "\"x\":0.0")
        .replace("\"y\":null", "\"y\":0.0");
    serde_json::from_str::<Layout>(&text)
        .ok()
        .filter(|l| contains(l, Tab::Editor))
        .unwrap_or_else(default_layout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_panel_has_a_sign_of_its_own_the_fonts_can_draw() {
        // HDOC-061: tabs showing icons only must tell the panels apart.
        let signs: Vec<&str> = Tab::PANELS
            .iter()
            .filter(|t| !matches!(t, Tab::Navigator(_)))
            .filter_map(|t| t.glyph())
            .collect();
        let ctx = egui::Context::default();
        let mut bad = Vec::new();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let font = egui::TextStyle::Button.resolve(ui.style());
            for (k, s) in signs.iter().enumerate() {
                if signs[..k].contains(s) || !ui.fonts_mut(|f| f.has_glyphs(&font, s)) {
                    bad.push(*s);
                }
            }
        });
        out.textures_delta.clear();
        assert!(bad.is_empty(), "missing or twice: {bad:?}");
    }

    #[test]
    fn flyouts_round_trip_as_text_and_toggle_off() {
        let mut layout = default_layout();
        let mut f: Flyouts = Vec::new();
        pin(&mut layout, &mut f, Tab::Pages, Side::Right);
        pin(&mut layout, &mut f, Tab::Editor, Side::Top);
        assert!(!contains(&layout, Tab::Pages), "it leaves the layout");
        assert_eq!(f, [(Tab::Pages, Side::Right)], "editors do not fly out");
        assert_eq!(flyouts_to_text(&f), "pages:right");
        assert_eq!(
            flyouts_from_text("pages:right;x:y;properties:top"),
            [(Tab::Pages, Side::Right), (Tab::Properties, Side::Top)]
        );
        let mut restored = default_layout();
        settle(&mut restored, &f);
        assert!(
            !contains(&restored, Tab::Pages),
            "read back, it is not docked too"
        );
        toggle_panel(&mut layout, &mut f, Tab::Pages);
        assert!(f.is_empty() && !contains(&layout, Tab::Pages), "hidden");
        pin(&mut layout, &mut f, Tab::Properties, Side::Bottom);
        unpin(&mut layout, &mut f, Tab::Properties);
        assert!(
            f.is_empty() && contains(&layout, Tab::Properties),
            "docked again"
        );
    }

    #[test]
    fn closing_all_pages_again_and_again_keeps_the_layout() {
        // Regression: the second round of open pages / close project panicked in the dock
        // tree (an emptied leaf whose sibling was a split).
        let mut l = default_layout();
        let start = shape(&l);
        for _ in 0..4 {
            open_editor_tab(&mut l, Tab::Page(ObjectId::new()));
            open_editor_tab(&mut l, Tab::Page(ObjectId::new()));
            assert_eq!(page_tabs(&l).len(), 2);
            prune_pages(&mut l, |_| false);
            assert_eq!(
                shape(&l),
                start,
                "the editor placeholder is back in its place"
            );
        }
        let keep = ObjectId::new();
        open_editor_tab(&mut l, Tab::Page(keep));
        open_editor_tab(&mut l, Tab::Page(ObjectId::new()));
        prune_pages(&mut l, |id| id == keep);
        assert_eq!(page_tabs(&l), [keep]);
        assert!(!contains(&l, Tab::Editor));
    }

    #[test]
    fn toggle_hides_and_restores_panels_but_not_editor() {
        let mut l = default_layout();
        assert!(Tab::ALL.iter().all(|t| contains(&l, *t)));
        toggle(&mut l, Tab::Pages);
        assert!(!contains(&l, Tab::Pages));
        toggle(&mut l, Tab::Pages);
        assert!(contains(&l, Tab::Pages));
        toggle(&mut l, Tab::Editor);
        assert!(contains(&l, Tab::Editor));
    }

    #[test]
    fn page_tabs_open_once_and_replace_placeholder() {
        let mut l = default_layout();
        let (a, b) = (ObjectId::new(), ObjectId::new());
        open_editor_tab(&mut l, Tab::Page(a));
        open_editor_tab(&mut l, Tab::Page(b));
        open_editor_tab(&mut l, Tab::Page(a));
        assert_eq!(page_tabs(&l), [a, b]);
        assert!(!contains(&l, Tab::Editor));
        prune_pages(&mut l, |id| id == b);
        assert_eq!(page_tabs(&l), [b]);
        prune_pages(&mut l, |_| false);
        assert!(page_tabs(&l).is_empty());
        assert!(contains(&l, Tab::Editor), "editor placeholder restored");
        assert!(contains(&l, Tab::Pages) && contains(&l, Tab::Properties));
    }

    #[test]
    fn json_round_trip_and_fallback() {
        let mut l = default_layout();
        toggle(&mut l, Tab::Properties);
        let back = from_json(&to_json(&l));
        assert!(!contains(&back, Tab::Properties));
        assert!(contains(&from_json("garbage"), Tab::Properties));
    }

    #[test]
    fn focus_cycles_through_all_tabs() {
        let mut l = default_layout();
        let mut seen = Vec::new();
        let mut cur = None;
        for _ in 0..3 {
            cur = focus_next(&mut l, cur);
            seen.push(cur.unwrap());
        }
        seen.sort_by_key(|t| format!("{t:?}"));
        assert_eq!(seen, [Tab::Editor, Tab::Pages, Tab::Properties]);
    }
}
