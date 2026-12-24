//! The icon library (ADR-0041): one SVG per command in `icons/`, named by the action id:
//! Tabler Icons (MIT), reduced with a badge where a command needs one, and own drawings in
//! Tabler's style (24 grid, stroke 2) for what Tabler lacks; `icons/SOURCES.toml` records
//! each one's origin. An icon is rasterised once per pixel size into a white coverage
//! texture and tinted with the colour of the widget that shows it, so it follows the theme
//! and the enabled state like text does.

use std::collections::HashMap;
use std::sync::Arc;

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// The Tabler Icons licence, shown in the About box as the licence requires.
pub const TABLER_LICENSE: &str = include_str!("../icons/LICENSE-tabler.txt");

/// Where every icon comes from (ADR-0041).
#[cfg(test)]
const SOURCES: &str = include_str!("../icons/SOURCES.toml");

/// The icon of action `id`: its id as stored and its SVG source.
fn entry(id: &str) -> Option<(&'static str, &'static [u8])> {
    ICONS
        .binary_search_by(|(k, _)| k.cmp(&id))
        .ok()
        .map(|i| ICONS[i])
}

/// The icons outside the commands (`icons/ui/`, ADR-0041): navigators (UI-020) and markers.
/// Each is used somewhere, or the build warns of dead code.
pub mod ui {
    pub const PAGE_MULTI_LINE: &str = "ui/page-multi-line";
    pub const PAGE_SINGLE_LINE: &str = "ui/page-single-line";
    pub const PAGE_OVERVIEW: &str = "ui/page-overview";
    pub const PAGE_GRAPHICS: &str = "ui/page-graphics";
    pub const PAGE_PANEL_LAYOUT: &str = "ui/page-panel-layout";
    pub const PAGE_FLUID: &str = "ui/page-fluid";
    pub const PAGE_PID: &str = "ui/page-pid";
    pub const PAGE_REPORT: &str = "ui/page-report";
    pub const PAGE_TITLE: &str = "ui/page-title";
    pub const PAGE_EXTERNAL: &str = "ui/page-external";
    pub const BLOCK_FUNCTIONAL_ASSIGNMENT: &str = "ui/block-functional-assignment";
    pub const BLOCK_FUNCTION_DESIGNATION: &str = "ui/block-function-designation";
    pub const BLOCK_INSTALLATION_SITE: &str = "ui/block-installation-site";
    pub const BLOCK_LOCATION: &str = "ui/block-location";
    pub const BLOCK_DOCUMENT_TYPE: &str = "ui/block-document-type";
    pub const BLOCK_USER_DEFINED: &str = "ui/block-user-defined";
    pub const PROJECT: &str = "ui/project";
    pub const DEVICE: &str = "ui/device";
    pub const FUNCTION_MULTI_LINE: &str = "ui/function-multi-line";
    pub const FUNCTION_SINGLE_LINE: &str = "ui/function-single-line";
    pub const FUNCTION_OVERVIEW: &str = "ui/function-overview";
    pub const FUNCTION_PAIR_CROSS_REFERENCE: &str = "ui/function-pair-cross-reference";
    pub const FUNCTION_GRAPHICAL: &str = "ui/function-graphical";
    pub const FUNCTION_EXTERNAL: &str = "ui/function-external";
    pub const FUNCTION_PID: &str = "ui/function-pid";
    pub const FUNCTION_FLUID: &str = "ui/function-fluid";
    pub const FUNCTION_TOPOLOGY: &str = "ui/function-topology";
    pub const FUNCTION_FUNCTIONAL: &str = "ui/function-functional";
    pub const FUNCTION_PANEL_LAYOUT: &str = "ui/function-panel-layout";
    pub const FUNCTION_DETAILED_PANEL_LAYOUT: &str = "ui/function-detailed-panel-layout";
    pub const MAIN_FUNCTION: &str = "ui/main-function";
    pub const UNPLACED: &str = "ui/unplaced";
    /// A device in a layout space, and one that is only there (P3D-006).
    pub const IN_LAYOUT_SPACE: &str = "ui/in-layout-space";
    pub const ONLY_IN_LAYOUT_SPACE: &str = "ui/only-in-layout-space";
    /// The layout space navigator's entries (P3D-003).
    pub const LAYOUT_SPACE: &str = "ui/layout-space";
    pub const ASSEMBLY: &str = "ui/assembly";
    pub const PLACEHOLDER: &str = "ui/placeholder";
    pub const ENCLOSURE: &str = "ui/enclosure";
    pub const FRAME_PROFILE: &str = "ui/frame-profile";
    pub const WALL_PANEL: &str = "ui/wall-panel";
    pub const ENCLOSURE_DOOR: &str = "ui/enclosure-door";
    pub const MOUNTING_PANEL: &str = "ui/mounting-panel";
    pub const RAIL: &str = "ui/rail";
    pub const WIRE_DUCT: &str = "ui/wire-duct";
    pub const LOCKED_AREA: &str = "ui/locked-area";
    pub const LOCKED_AREA_CUTOUTS: &str = "ui/locked-area-cutouts";
    pub const CUTOUT: &str = "ui/cutout";
    pub const PLACEMENT_AREA: &str = "ui/placement-area";
    pub const HANDLE_3D: &str = "ui/handle-3d";
    pub const MOUNTING_SURFACE: &str = "ui/mounting-surface";
    pub const MOUNTING_SURFACE_ACTIVE: &str = "ui/mounting-surface-active";
    pub const MOUNTING_POINT: &str = "ui/mounting-point";
    pub const MOUNTING_LINE: &str = "ui/mounting-line";
    pub const MOUNTING_GRID: &str = "ui/mounting-grid";
    pub const BASE_POINT: &str = "ui/base-point";
    pub const SAFETY: &str = "ui/safety";
    pub const DEVICE_PROTECTION: &str = "ui/device-protection";
    pub const CHANGE_PROTECTION: &str = "ui/change-protection";
    pub const FAULT: &str = "ui/fault";
    // The pre-planning navigator (PRE-011).
    pub const SEGMENT_STRUCTURE: &str = "ui/segment-structure";
    pub const SEGMENT_PLANNING_OBJECT: &str = "ui/segment-planning-object";
    pub const SEGMENT_PCT_LOOP: &str = "ui/segment-pct-loop";
    pub const SEGMENT_PCT_FUNCTION: &str = "ui/segment-pct-function";
    pub const SEGMENT_CONTAINER: &str = "ui/segment-container";
    pub const SEGMENT_PIPING: &str = "ui/segment-piping";
    pub const SEGMENT_CABLE: &str = "ui/segment-cable";
    pub const SEGMENT_PIPE_CLASS: &str = "ui/segment-pipe-class";
    pub const SEGMENT_SUBSTANCE: &str = "ui/segment-substance";
    pub const SEGMENT_LINK: &str = "ui/segment-link";
    pub const SEGMENT_PLACED_SEVERAL: &str = "ui/segment-placed-several";
    pub const SEGMENT_MACRO: &str = "ui/segment-macro";
    pub const TEMPLATE_MAIN: &str = "ui/template-main";
    pub const TEMPLATE_AUXILIARY: &str = "ui/template-auxiliary";
    pub const SEGMENT_PLC_ADDRESS: &str = "ui/segment-plc-address";
    pub const SEGMENT_UNASSIGNED: &str = "ui/segment-unassigned";
    pub const PIPING_DEFINITION: &str = "ui/piping-definition";
    /// A revision marker (PDAT-047: changed objects in the navigators).
    pub const REVISION: &str = "ui/revision";
    /// A project filed off for external editing, and an archived one (PRJ-048).
    pub const FILED_OFF: &str = "ui/filed-off";
    pub const ARCHIVED: &str = "ui/archived";
    pub const FILE_PDF: &str = "ui/file-pdf";
    pub const FILE_TEXT: &str = "ui/file-text";
    pub const FILE_SHEET: &str = "ui/file-sheet";
    pub const FILE_SLIDES: &str = "ui/file-slides";
    pub const FILE_IMAGE: &str = "ui/file-image";
    pub const FILE_CAD: &str = "ui/file-cad";
    pub const FILE_ARCHIVE: &str = "ui/file-archive";
    pub const FILE_WEB: &str = "ui/file-web";
    pub const FILE_VIDEO: &str = "ui/file-video";
    pub const FILE: &str = "ui/file";
    pub const FOLDER: &str = "ui/folder";
    pub const FAVORITE: &str = "ui/favorite";
    pub const FAVORITE_OFF: &str = "ui/favorite-off";
    pub const WARNING: &str = "ui/warning";
    pub const ERROR: &str = "ui/error";
    pub const DIRECT_EDITING: &str = "ui/direct-editing";
    pub const REMOVE: &str = "ui/remove";

    use seized_core::PageType;
    use seized_core::function::Representation;
    use seized_core::identifier::Block;

    /// The icon of an entry of the layout space navigator (P3D-003).
    pub fn layout_entry(e: seized_core::devices3d::Entry) -> &'static str {
        use seized_core::devices3d::Entry;
        use seized_core::logic3d::Kind;
        match e {
            Entry::Enclosure => ENCLOSURE,
            Entry::FrameProfile => FRAME_PROFILE,
            Entry::WallPanel => WALL_PANEL,
            Entry::Door => ENCLOSURE_DOOR,
            Entry::MountingPanel => MOUNTING_PANEL,
            Entry::Rail => RAIL,
            Entry::WireDuct => WIRE_DUCT,
            Entry::PartPlacement => DEVICE,
            Entry::LockedArea => LOCKED_AREA,
            Entry::LockedForCutouts => LOCKED_AREA_CUTOUTS,
            Entry::Cutout | Entry::WiringCutout => CUTOUT,
            Entry::Assembly => ASSEMBLY,
            Entry::Placeholder => PLACEHOLDER,
            Entry::Logic(Kind::PlacementArea) => PLACEMENT_AREA,
            Entry::Logic(Kind::Handle) => HANDLE_3D,
            Entry::Logic(Kind::MountingSurface) => MOUNTING_SURFACE,
            Entry::Logic(Kind::MountingPoint) => MOUNTING_POINT,
            Entry::Logic(Kind::MountingLine) => MOUNTING_LINE,
            Entry::Logic(Kind::MountingGrid) => MOUNTING_GRID,
            Entry::Logic(Kind::BasePoint) => BASE_POINT,
        }
    }

    /// The icon of a page type (page navigator).
    pub fn page_type(t: PageType) -> &'static str {
        match t {
            PageType::SchematicMultiLine => PAGE_MULTI_LINE,
            PageType::SchematicSingleLine => PAGE_SINGLE_LINE,
            PageType::Overview => PAGE_OVERVIEW,
            PageType::Graphics => PAGE_GRAPHICS,
            PageType::PanelLayout => PAGE_PANEL_LAYOUT,
            PageType::FluidSchematic | PageType::FluidFunctionOverview => PAGE_FLUID,
            PageType::ProcessInstrumentation => PAGE_PID,
            PageType::TitlePage => PAGE_TITLE,
            PageType::Report => PAGE_REPORT,
            PageType::External => PAGE_EXTERNAL,
            // CAB-040: the topology function icon stands for its pages too.
            PageType::Topology => FUNCTION_TOPOLOGY,
            // PRE-022: structure boxes on pre-planning pages, as on overviews.
            PageType::PrePlanning => PAGE_OVERVIEW,
        }
    }

    /// The icon of a basic segment definition (PRE-005).
    pub fn segment(b: seized_core::segments::Basic) -> &'static str {
        use seized_core::segments::Basic as B;
        match b {
            B::StructureSegment => SEGMENT_STRUCTURE,
            B::PlanningObject => SEGMENT_PLANNING_OBJECT,
            B::PctLoop => SEGMENT_PCT_LOOP,
            B::PctLoopFunction => SEGMENT_PCT_FUNCTION,
            B::Container => SEGMENT_CONTAINER,
            B::PipingPlanningObject => SEGMENT_PIPING,
            B::CablePlanningObject => SEGMENT_CABLE,
            B::PipeClass => SEGMENT_PIPE_CLASS,
            B::Substance => SEGMENT_SUBSTANCE,
        }
    }

    /// The icon of a structure level by its block (UI-020); devices take [`DEVICE`].
    pub fn block(b: Block) -> &'static str {
        match b {
            Block::FunctionalAssignment => BLOCK_FUNCTIONAL_ASSIGNMENT,
            Block::FunctionDesignation => BLOCK_FUNCTION_DESIGNATION,
            Block::InstallationSite => BLOCK_INSTALLATION_SITE,
            Block::LocationDesignation => BLOCK_LOCATION,
            Block::DocumentType => BLOCK_DOCUMENT_TYPE,
            Block::UserDefined | Block::ObjectIdentifier => BLOCK_USER_DEFINED,
            Block::Device => DEVICE,
        }
    }

    /// The icon of a function by its representation type (UI-020).
    pub fn representation(r: Representation) -> &'static str {
        match r {
            Representation::MultiLine => FUNCTION_MULTI_LINE,
            Representation::SingleLine => FUNCTION_SINGLE_LINE,
            Representation::Overview => FUNCTION_OVERVIEW,
            Representation::PairCrossReference => FUNCTION_PAIR_CROSS_REFERENCE,
            Representation::Graphical | Representation::PrePlanning => FUNCTION_GRAPHICAL,
            Representation::External => FUNCTION_EXTERNAL,
            Representation::PAndI | Representation::AdditionalPAndI => FUNCTION_PID,
            Representation::FluidPower
            | Representation::FluidFunctionOverview
            | Representation::AdditionalFluidPower => FUNCTION_FLUID,
            // EDT-006: placed again, cross-referenced like a pair.
            Representation::AdditionalMultiLine => FUNCTION_PAIR_CROSS_REFERENCE,
            Representation::Topology => FUNCTION_TOPOLOGY,
            Representation::Functional => FUNCTION_FUNCTIONAL,
            // ADR-0119: placed in a layout space, a mounting layout as the 2D one.
            Representation::PanelLayout | Representation::MountingLayout3d => FUNCTION_PANEL_LAYOUT,
            Representation::DetailedPanelLayout => FUNCTION_DETAILED_PANEL_LAYOUT,
        }
    }

    /// The icon of the kind of file `reference` names, by its extension (PAGE-011: the
    /// navigator shows the file type; a generic document for unknown types).
    pub fn file_kind(reference: &str) -> &'static str {
        let ext = std::path::Path::new(reference)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "pdf" => FILE_PDF,
            "doc" | "docx" | "odt" | "rtf" | "txt" | "md" => FILE_TEXT,
            "xls" | "xlsx" | "ods" | "csv" => FILE_SHEET,
            "ppt" | "pptx" | "odp" => FILE_SLIDES,
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "tif" | "tiff" | "svg" | "webp" => FILE_IMAGE,
            "dxf" | "dwg" | "step" | "stp" | "igs" | "iges" => FILE_CAD,
            "zip" | "7z" | "rar" | "gz" | "tar" => FILE_ARCHIVE,
            "htm" | "html" | "url" => FILE_WEB,
            "mp4" | "avi" | "mov" | "mkv" => FILE_VIDEO,
            _ => FILE,
        }
    }
}

/// Rasterised icons by key and pixel size, kept in each egui context's data: textures belong
/// to their context, and every widget reaches its icons through `ui` alone.
#[derive(Default)]
struct Cache(std::sync::Mutex<HashMap<(&'static str, u32), Option<egui::TextureHandle>>>);

/// The icon `id`, `size` points square, for `ctx`'s pixel density; none for a key without
/// an icon (the label stands alone then).
pub fn texture(ctx: &egui::Context, id: &str, size: f32) -> Option<egui::TextureHandle> {
    let (key, svg) = entry(id)?;
    let px = (size * ctx.pixels_per_point()).round().max(1.0) as u32;
    let cache = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<Cache>>(egui::Id::NULL)
            .clone()
    });
    let mut textures = cache
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    textures
        .entry((key, px))
        .or_insert_with(|| {
            let image = rasterise(svg, px)?;
            Some(ctx.load_texture(
                format!("icon:{key}:{px}"),
                image,
                egui::TextureOptions::LINEAR,
            ))
        })
        .clone()
}

/// The icon `id` as an image of `size` points tinted `color`.
pub fn image(
    ctx: &egui::Context,
    id: &str,
    size: f32,
    color: egui::Color32,
) -> Option<egui::Image<'static>> {
    let t = texture(ctx, id, size)?;
    Some(
        egui::Image::from_texture(egui::load::SizedTexture::new(
            t.id(),
            egui::Vec2::splat(size),
        ))
        .tint(color),
    )
}

/// The keys whose icons `ctx` rasterised so far.
#[cfg(test)]
pub fn drawn(ctx: &egui::Context) -> Vec<&'static str> {
    let cache = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<Cache>>(egui::Id::NULL)
            .clone()
    });
    let mut v: Vec<&str> = cache.0.lock().unwrap().keys().map(|(k, _)| *k).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The icon `key` as a small picture in a row of text, as high as the row's text, with
/// `tip` as its tooltip and accessible name (UI-020: one tooltip per icon).
pub fn badge(ui: &mut egui::Ui, key: &str, tip: &str) -> egui::Response {
    let colour = ui.visuals().text_color();
    marker(ui, key, tip, colour)
}

/// [`badge`] in `colour` (an error or a warning).
pub fn marker(ui: &mut egui::Ui, key: &str, tip: &str, colour: egui::Color32) -> egui::Response {
    let size = (ui.text_style_height(&egui::TextStyle::Body) * 1.25).round();
    match image(ui.ctx(), key, size, colour) {
        Some(img) => ui.add(img.alt_text(tip)).on_hover_text(tip),
        None => ui.label(tip),
    }
}

/// A small button showing icon `key` alone, `tip` as tooltip and accessible name.
pub fn icon_button(ui: &mut egui::Ui, key: &str, tip: &str) -> egui::Response {
    let size = ui.text_style_height(&egui::TextStyle::Button).round();
    let colour = ui.visuals().strong_text_color();
    match image(ui.ctx(), key, size, colour) {
        Some(img) => ui
            .add(egui::Button::image(img.alt_text(tip)).small())
            .on_hover_text(tip),
        None => ui.small_button(tip),
    }
}

/// `svg` rendered `px` pixels high as white coverage (its grey levels become alpha).
fn rasterise(svg: &[u8], px: u32) -> Option<egui::ColorImage> {
    let glyph = egui_extras::SvgGlyph::from_bytes(svg)
        .ok()?
        .with_color(false);
    Some(glyph.rasterize(px as f32)?.bitmap.image)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What every icon file must be (ADR-0041): Tabler's 24 grid and 2-unit stroke, one
    /// colour, vector strokes and fills only, and nothing pulled in from elsewhere.
    fn check(id: &str, svg: &str) -> Result<(), String> {
        if !svg.contains(r#"viewBox="0 0 24 24""#) || !svg.contains(r#"stroke-width="2""#) {
            return Err(format!(
                "{id}: viewBox 0 0 24 24 and stroke-width 2 required"
            ));
        }
        for banned in [
            "<image",
            "<text",
            "<font",
            "href",
            "<script",
            "<style",
            "<foreignObject",
        ] {
            if svg.contains(banned) {
                return Err(format!("{id}: {banned} is not allowed"));
            }
        }
        // One colour: currentColor, black or none, so the tint decides.
        for attr in ["stroke=\"", "fill=\""] {
            for part in svg.split(attr).skip(1) {
                let value = part.split('"').next().unwrap_or("");
                if !matches!(
                    value,
                    "currentColor" | "none" | "#000" | "#000000" | "black"
                ) {
                    return Err(format!("{id}: {attr}{value}\" is not single-colour"));
                }
            }
        }
        rasterise(svg.as_bytes(), 32).ok_or_else(|| format!("{id}: does not render"))?;
        Ok(())
    }

    #[test]
    fn every_icon_file_follows_the_rules() {
        let problems: Vec<String> = ICONS
            .iter()
            .filter_map(|(id, b)| check(id, std::str::from_utf8(b).unwrap()).err())
            .collect();
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn every_command_has_an_icon_and_every_icon_a_command() {
        // ADR-0041 contract: the icon set and the action registry stay in step.
        let reg = crate::actions::build_registry();
        // ADR-0092: a command needs an icon when it can be put on the ribbon.
        let ids: Vec<&str> = reg
            .defs()
            .filter(|d| d.channels.ribbon)
            .map(|d| d.id)
            .collect();
        let missing: Vec<&str> = ids
            .iter()
            .copied()
            .filter(|id| entry(id).is_none())
            .collect();
        assert!(missing.is_empty(), "commands without an icon: {missing:?}");
        let orphans: Vec<&str> = ICONS
            .iter()
            .map(|(k, _)| *k)
            .filter(|k| !k.starts_with("ui/") && !ids.contains(k))
            .collect();
        assert!(orphans.is_empty(), "icons without a command: {orphans:?}");
    }

    #[test]
    fn every_ui_icon_file_has_its_key() {
        // ADR-0041: each file under icons/ui/ is named by a constant in `ui` (and the
        // compiler's dead-code check makes sure every constant is used).
        let keys = [
            ui::PAGE_MULTI_LINE,
            ui::PAGE_SINGLE_LINE,
            ui::PAGE_OVERVIEW,
            ui::PAGE_GRAPHICS,
            ui::PAGE_PANEL_LAYOUT,
            ui::PAGE_FLUID,
            ui::PAGE_PID,
            ui::PAGE_REPORT,
            ui::PAGE_TITLE,
            ui::PAGE_EXTERNAL,
            ui::BLOCK_FUNCTIONAL_ASSIGNMENT,
            ui::BLOCK_FUNCTION_DESIGNATION,
            ui::BLOCK_INSTALLATION_SITE,
            ui::BLOCK_LOCATION,
            ui::BLOCK_DOCUMENT_TYPE,
            ui::BLOCK_USER_DEFINED,
            ui::SEGMENT_STRUCTURE,
            ui::SEGMENT_PLANNING_OBJECT,
            ui::SEGMENT_PCT_LOOP,
            ui::SEGMENT_PCT_FUNCTION,
            ui::SEGMENT_CONTAINER,
            ui::SEGMENT_PIPING,
            ui::SEGMENT_CABLE,
            ui::SEGMENT_PIPE_CLASS,
            ui::SEGMENT_SUBSTANCE,
            ui::SEGMENT_LINK,
            ui::SEGMENT_PLACED_SEVERAL,
            ui::SEGMENT_MACRO,
            ui::TEMPLATE_MAIN,
            ui::TEMPLATE_AUXILIARY,
            ui::SEGMENT_PLC_ADDRESS,
            ui::SEGMENT_UNASSIGNED,
            ui::PIPING_DEFINITION,
            ui::PROJECT,
            ui::DEVICE,
            ui::FUNCTION_MULTI_LINE,
            ui::FUNCTION_SINGLE_LINE,
            ui::FUNCTION_OVERVIEW,
            ui::FUNCTION_PAIR_CROSS_REFERENCE,
            ui::FUNCTION_GRAPHICAL,
            ui::FUNCTION_EXTERNAL,
            ui::FUNCTION_PID,
            ui::FUNCTION_FLUID,
            ui::FUNCTION_TOPOLOGY,
            ui::FUNCTION_FUNCTIONAL,
            ui::FUNCTION_PANEL_LAYOUT,
            ui::FUNCTION_DETAILED_PANEL_LAYOUT,
            ui::IN_LAYOUT_SPACE,
            ui::ONLY_IN_LAYOUT_SPACE,
            ui::LAYOUT_SPACE,
            ui::ASSEMBLY,
            ui::PLACEHOLDER,
            ui::ENCLOSURE,
            ui::FRAME_PROFILE,
            ui::WALL_PANEL,
            ui::ENCLOSURE_DOOR,
            ui::MOUNTING_PANEL,
            ui::RAIL,
            ui::WIRE_DUCT,
            ui::LOCKED_AREA,
            ui::LOCKED_AREA_CUTOUTS,
            ui::CUTOUT,
            ui::PLACEMENT_AREA,
            ui::HANDLE_3D,
            ui::MOUNTING_SURFACE,
            ui::MOUNTING_SURFACE_ACTIVE,
            ui::MOUNTING_POINT,
            ui::MOUNTING_LINE,
            ui::MOUNTING_GRID,
            ui::BASE_POINT,
            ui::MAIN_FUNCTION,
            ui::UNPLACED,
            ui::SAFETY,
            ui::DEVICE_PROTECTION,
            ui::CHANGE_PROTECTION,
            ui::FAULT,
            ui::REVISION,
            ui::FILE_PDF,
            ui::FILE_TEXT,
            ui::FILE_SHEET,
            ui::FILE_SLIDES,
            ui::FILE_IMAGE,
            ui::FILE_CAD,
            ui::FILE_ARCHIVE,
            ui::FILE_WEB,
            ui::FILE_VIDEO,
            ui::FILE,
            ui::FOLDER,
            ui::FAVORITE,
            ui::FAVORITE_OFF,
            ui::WARNING,
            ui::ERROR,
            ui::DIRECT_EDITING,
            ui::REMOVE,
            ui::FILED_OFF,
            ui::ARCHIVED,
        ];
        let mut keys: Vec<&str> = keys.to_vec();
        keys.sort_unstable();
        let files: Vec<&str> = ICONS
            .iter()
            .map(|(k, _)| *k)
            .filter(|k| k.starts_with("ui/"))
            .collect();
        assert_eq!(files, keys);
    }

    #[test]
    fn every_icon_has_a_recorded_origin() {
        // ADR-0041: the provenance record covers exactly the icon files, each Tabler icon
        // or Tabler-derived one names a Tabler icon, and the licence ships along.
        #[derive(serde::Deserialize)]
        struct Source {
            kind: String,
            from: String,
        }
        let sources: std::collections::BTreeMap<String, Source> =
            toml::from_str(SOURCES).expect("SOURCES.toml parses");
        let files: Vec<&str> = ICONS.iter().map(|(k, _)| *k).collect();
        let listed: Vec<&str> = sources.keys().map(String::as_str).collect();
        assert_eq!(listed, files, "SOURCES.toml lists exactly the icon files");
        for (id, s) in &sources {
            assert!(
                matches!(s.kind.as_str(), "tabler" | "tabler-derived" | "own"),
                "{id}: unknown kind {}",
                s.kind
            );
            assert!(!s.from.is_empty(), "{id}: no origin");
        }
        assert!(TABLER_LICENSE.contains("MIT License"));
        assert!(TABLER_LICENSE.contains("Paweł Kuna"));
    }

    #[test]
    fn icons_rasterise_as_white_coverage() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><rect x="0" y="0" width="24" height="24" fill="currentColor"/></svg>"#;
        let img = rasterise(svg, 20).unwrap();
        assert_eq!(img.size, [20, 20]);
        assert!(img.pixels.iter().all(|p| *p == egui::Color32::WHITE));
    }
}
