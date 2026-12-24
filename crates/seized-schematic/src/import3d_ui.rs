//! 3D items in the application (T8.3, ADR-0120; spec P3D-048, P3D-026): importing STEP
//! files into macro projects, drawing the open layout space's items and uniting them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::collision3d as c3;
use seized_core::design_space::{Assignment, Defined, ImportScheme};
use seized_core::harness_prefs as prefs;
use seized_core::mechanics3d as m3;
use seized_core::object::ObjectId;
use seized_core::placement3d as p3;
use seized_core::value::Value;
use seized_core::view3d_settings as vs;
use seized_geom::drawn::{Drawn, Placed};
use seized_geom::model3d::{Model, Rigid};
use seized_geom::pick3d::{Body, Picker};
use seized_geom::view3d::{Vec3, v3};
use seized_io::step::{self, Progress};

use crate::export3d_scheme_ui::{Chosen, field};
use crate::function_definitions_ui::{Answer, DefinitionsDialog, dialog_ui};
use crate::i18n::I18n;
use crate::state::AppState;

/// The colour of 3D items, and of selected ones.
pub(crate) const ITEM_COLOR: [f32; 4] = [0.74, 0.76, 0.8, 1.0];
/// Wire ducts in the routing path view (RTE-020).
const PATH_ITEM_COLOR: [f32; 4] = [0.35, 0.6, 0.95, 1.0];
/// The mounting clearances around placements (P3D-038).
const CLEARANCE_COLOR: [f32; 4] = [0.9, 0.3, 0.2, 0.2];
/// How far a clearance is drawn inside its true size (mm): faces in one plane with the
/// mounting surface or with the item itself would flicker through each other.
const CLEARANCE_INSET: Vec3 = v3(0.5, 0.5, 0.5);
/// How opaque a wire duct is while its filling shows (RTE-026).
const FILLED_DUCT: f32 = 0.2;
/// Placements of the net being connected: none, one, all of their wires (RTE-030).
const OPEN_COLOR: [f32; 4] = [0.86, 0.22, 0.2, 1.0];
const HALF_JOINED_COLOR: [f32; 4] = [0.95, 0.82, 0.2, 1.0];
const JOINED_COLOR: [f32; 4] = [0.25, 0.72, 0.32, 1.0];
const SELECTED_COLOR: [f32; 4] = [0.95, 0.6, 0.2, 1.0];

/// What a STEP file becomes: items of a layout space in a macro project (P3D-048), or the
/// protected enclosure of a design space (MFG-039).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    LayoutSpace,
    DesignSpace,
}

impl Target {
    /// The reader's settings: a design space's objects are always separate, and normal
    /// correction cannot be combined with separate items (P3D-048).
    fn step(self, chosen: step::Settings) -> step::Settings {
        let separate = chosen.separate || self == Target::DesignSpace;
        step::Settings {
            separate,
            correct_normals: chosen.correct_normals && !separate,
            ..chosen
        }
    }
}

/// What the import dialog asks for.
#[derive(Debug, Clone, PartialEq)]
struct ImportOptions {
    definition: String,
    step: step::Settings,
}

/// The import dialog, and the import it runs (P3D-048).
#[derive(Debug)]
pub struct ImportDialog {
    file: PathBuf,
    target: Target,
    options: ImportOptions,
    /// The design space's scheme (MFG-039): its degree of detailing and what the CAD
    /// designations become.
    scheme: Chosen<ImportScheme>,
    job: Option<Job>,
    /// The read objects of a design space, being defined.
    defining: Option<Defining>,
    /// The function definitions dialog, and the row it chooses for.
    choosing: Option<(usize, DefinitionsDialog)>,
    error: Option<String>,
}

/// The define items step of a design space import (MFG-039).
struct Defining {
    /// The project the models are stored in.
    project: PathBuf,
    loaded: Loaded,
    /// What each object becomes.
    rows: Vec<Row>,
}

impl std::fmt::Debug for Defining {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Defining {} items", self.rows.len())
    }
}

/// What an imported object becomes, and its picture once it was in view.
#[derive(Default)]
struct Row {
    definition: String,
    item: String,
    base: bool,
    preview: Option<egui::TextureHandle>,
}

/// What `scheme` makes of the read `items`; `definition` where it says nothing.
fn rows(items: &[(p3::Imported, Arc<Model>)], scheme: &ImportScheme, definition: &str) -> Vec<Row> {
    items
        .iter()
        .map(|(i, _)| {
            let a = scheme.assignment(&i.name);
            Row {
                definition: a.map_or(definition, |a| &a.definition).to_string(),
                item: a
                    .map(|a| a.item.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| i.name.clone()),
                ..Row::default()
            }
        })
        .collect()
}

/// A file being read in the background (ADR-0241).
#[derive(Debug)]
struct Job {
    /// The project it was started for: the models are stored there.
    project: PathBuf,
    progress: Arc<Progress>,
    thread: std::thread::JoinHandle<Result<Loaded, String>>,
}

/// A read file, its models stored in the project.
#[derive(Debug)]
struct Loaded {
    items: Vec<(p3::Imported, Arc<Model>)>,
    missing: Vec<String>,
}

/// Reads STEP file `file` and stores its models in `project`.
fn load(
    file: &Path,
    project: &Path,
    settings: &step::Settings,
    progress: &Progress,
) -> Result<Loaded, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let imported = step::import_with(&String::from_utf8_lossy(&bytes), settings, progress)?;
    let mut items = Vec::new();
    for i in imported.items {
        let hash = seized_store::models::store(project, &i.model)?;
        items.push((
            p3::Imported {
                name: i.name,
                hash,
                placement: i.placement,
            },
            Arc::new(i.model),
        ));
    }
    Ok(Loaded {
        items,
        missing: imported.missing,
    })
}

impl AppState {
    pub(crate) fn project_file(&self) -> Result<PathBuf, String> {
        Ok(self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone())
    }

    /// The model stored under `hash`, loaded once.
    pub(crate) fn model3d(&mut self, hash: &str) -> Result<Arc<Model>, String> {
        if let Some(m) = self.models3d.get(hash) {
            return Ok(m.clone());
        }
        let m = Arc::new(seized_store::models::load(&self.project_file()?, hash)?);
        self.models3d.insert(hash.to_string(), m.clone());
        Ok(m)
    }

    /// The model stored under `hash` as a 3D view draws it, made once.
    fn drawn3d(&mut self, hash: &str) -> Result<Arc<Drawn>, String> {
        if let Some(d) = self.drawn3d.get(hash) {
            return Ok(d.clone());
        }
        let d = Arc::new(Drawn::new(&*self.model3d(hash)?));
        self.drawn3d.insert(hash.to_string(), d.clone());
        Ok(d)
    }

    /// The model with `hash` placed at `at` and not highlighted.
    pub(crate) fn placed3d(&mut self, hash: &str, at: Rigid) -> Result<Placed, String> {
        Ok(Placed {
            model: self.drawn3d(hash)?,
            at,
            color: ITEM_COLOR,
            own_colors: true,
        })
    }

    /// Brings the 3D view's scene up to date with the open layout space's items: rebuilt
    /// only when a model, transform or selection changed.
    pub fn sync_view3d(&mut self) {
        let Some(space) = self.view3d.layout_space else {
            return;
        };
        // HDOC-064: harness views show the axis up and the reference planes the user wants;
        // a cabinet always stands on its floor.
        let harness = self.open_window3d_part() == Some(space)
            || self.open_harness_document_id() == Some(space);
        self.view3d.camera.y_up = harness && self.settings.text(prefs::UP_AXIS_SETTING) == "y";
        self.view3d.planes = (harness && self.settings.bool(prefs::PLANES_SETTING))
            .then(|| self.settings.dec(prefs::PLANE_SIZE_SETTING))
            .filter(|e| *e > 0.0);
        // ADR-0160: a library part's 3D window has its own scene from the library.
        if self.open_window3d_part() == Some(space) {
            self.sync_window3d_view();
            return;
        }
        // ADR-0156: a harness 3D document has its own scene.
        if self.open_harness_document_id() == Some(space) {
            self.sync_harness_view(space);
            return;
        }
        let Some(s) = self.session() else {
            return;
        };
        use crate::viewport3d::Highlight;
        // RTE-026: how full the ducts and paths are, as last asked.
        let shown = self.view3d.fill.as_ref().filter(|(of, _)| *of == space);
        let full = shown.is_some();
        let fills = shown.map_or(Vec::new(), |(_, fills)| {
            crate::wiring_commands3d_ui::fill_meshes(&s.doc, space, fills)
        });
        // RTE-020: what is open to the connections chosen for the routing path view.
        let open = |o: &seized_core::object::Object| {
            seized_core::route3d::is_path(o)
                && seized_core::route3d::open_to(o, &self.view3d.path_filter)
        };
        let paths_shown = self.view3d.show_paths;
        // P3D-011: the simplified representation's blocks stand for their members.
        let mut blocks = seized_core::simplified3d::shown(
            &s.doc,
            space,
            self.settings.bool(vs::SIMPLIFIED_STRIPS_SETTING),
            self.settings.bool(vs::SIMPLIFIED_MACROS_SETTING),
            &self.completion(),
        );
        // P3D-012: with one mounting surface activated its item and what stands on it.
        let only: Option<std::collections::HashSet<ObjectId>> = self
            .view3d
            .active_surface
            .and_then(|id| s.doc.get(id))
            .map(|surface| {
                let mut on = seized_core::arrange3d::standing_on(&s.doc, surface);
                on.extend(surface.parent);
                on
            });
        // P3D-004: only the mounting panels or the doors.
        let kind = self
            .view3d
            .only
            .map(|k| seized_core::devices3d::with_definition(&s.doc, space, k.definition()));
        // RTE-030: while a net is connected its placements show, hidden ones too.
        let net = self.net_highlights();
        let in_net = |id: ObjectId| net.as_ref().is_some_and(|n| n.contains_key(&id));
        // PDAT-014: a layer that is not shown on screen hides its items here too.
        let layers = seized_core::layers::Layers::of(&s.doc);
        let items: Vec<(ObjectId, String, Rigid, Highlight)> = p3::items_in(&s.doc, space)
            .into_iter()
            // DEV-058: fully transparent items are not drawn.
            .filter(|o| {
                !o.text(p3::MODEL_KEY).is_empty()
                    && (in_net(o.id)
                        || (m3::visible(o)
                            && layers.of_element(o).visible
                            && !seized_core::devices3d::hidden(&s.doc, o)))
            })
            .filter(|o| {
                in_net(o.id)
                    || [&only, &kind]
                        .iter()
                        .all(|set| set.as_ref().is_none_or(|on| on.contains(&o.id)))
            })
            .map(|o| {
                (
                    o.id,
                    o.text(p3::MODEL_KEY).to_string(),
                    p3::world(&s.doc, o),
                    if let Some(of_net) = &net {
                        of_net.get(&o.id).copied().unwrap_or(Highlight::None)
                    } else if self.view3d.collisions.contains(&o.id) {
                        Highlight::Colliding
                    } else if self.selection3d.contains(&o.id) {
                        Highlight::Selected
                    } else if paths_shown && open(o) {
                        Highlight::Path
                    } else {
                        Highlight::None
                    },
                )
            })
            .collect();
        let mut key: Vec<crate::viewport3d::ItemKey> = items
            .iter()
            // By its id too: a picked item is never one the scene showed before.
            .map(|(id, h, t, sel)| crate::viewport3d::item_key(&format!("{id} {h}"), t, *sel))
            .collect();
        // A net is connected terminal by terminal: no block hides them then.
        blocks.retain(|b| {
            let mut shown = items.iter().filter(|(id, ..)| b.members.contains(id));
            net.is_none() && shown.next().is_some()
        });
        let collision = self.settings.text(vs::COLLISION_COLOR_SETTING).to_string();
        key.push((collision.clone(), [0; 7], Highlight::None));
        // DEV-058: items can be made partly transparent, but not while a net is connected.
        let opacity: std::collections::HashMap<ObjectId, f32> = items
            .iter()
            .filter(|_| net.is_none())
            .filter_map(|(id, ..)| Some((*id, m3::transparency(s.doc.get(*id)?))))
            .filter(|(_, t)| *t > 0)
            .map(|(id, t)| (id, 1.0 - f32::from(t) / 100.0))
            .collect();
        for (id, ..) in &items {
            if let Some(o) = opacity.get(id) {
                key.push((format!("opacity {id} {o}"), [0; 7], Highlight::None));
            }
        }
        // P3D-038: the free space parts need, as bodies around their placements.
        let clearances: Vec<(Rigid, Vec3, Vec3)> = items
            .iter()
            .filter(|_| self.view3d.clearances)
            .filter_map(|(id, _, t, _)| {
                let o = s.doc.get(*id)?;
                c3::clearances(&s.doc, o)?;
                let (lo, hi) = c3::with_clearance(&s.doc, o, self.item_bounds(&s.doc, o)?);
                Some((*t, lo, hi))
            })
            .collect();
        for (t, lo, hi) in &clearances {
            let size = format!("clearance {lo:?} {hi:?}");
            key.push(crate::viewport3d::item_key(&size, t, Highlight::None));
        }
        let collision = crate::viewport3d::parse_color(&collision);
        // The mounting aids (P3D-033), keyed by their own frames and sizes.
        let mut aids = if self.view3d.show_aids {
            crate::logic3d_ui::aid_meshes(&s.doc, space)
        } else {
            Vec::new()
        };
        // RTE-012, RTE-013: connection points and the network, keyed like the aids.
        let tolerance = self.routing_tolerance();
        let points: Vec<(ObjectId, seized_core::routing3d::Point)> =
            if self.view3d.show_points || self.view3d.show_directions {
                let c = self.completion();
                items
                    .iter()
                    .filter_map(|(id, ..)| s.doc.get(*id))
                    .flat_map(|o| {
                        let points = seized_core::routing3d::points(&s.doc, o, &c);
                        points.into_iter().map(|p| (o.id, p))
                    })
                    .collect()
            } else {
                Vec::new()
            };
        // RTE-012: with their designations their items are see-through.
        let mut clear: std::collections::HashSet<ObjectId> = points
            .iter()
            .filter(|_| self.view3d.show_points)
            .map(|(id, _)| *id)
            .collect();
        // RTE-020: in the routing path view all but the wire ducts wires may use are.
        if paths_shown {
            let shut = items.iter().filter(|(.., h)| *h != Highlight::Path);
            clear.extend(shut.map(|(id, ..)| *id));
            key.push(("paths".into(), [0; 7], Highlight::None));
        }
        // RTE-030: all but the placements of the net being connected.
        if net.is_some() {
            let others = items.iter().filter(|(.., h)| *h == Highlight::None);
            clear.extend(others.map(|(id, ..)| *id));
            key.push(("net".into(), [0; 7], Highlight::None));
        }
        let ducts: std::collections::HashSet<ObjectId> = items
            .iter()
            .filter(|(id, ..)| full && s.doc.get(*id).is_some_and(seized_core::route3d::is_path))
            .map(|(id, ..)| *id)
            .collect();
        aids.extend(crate::routing3d_ui::point_meshes(
            &points,
            self.view3d.show_points,
            self.view3d.show_directions,
        ));
        if self.view3d.show_network {
            aids.extend(crate::routing3d_ui::network_meshes(
                &s.doc, space, tolerance,
            ));
        }
        // RTE-001: routed connections; RTE-020: the tracked network.
        let colors = seized_core::connection_data::parse_color_table(
            &self
                .settings
                .text(seized_core::connection_data::COLOR_TABLE_SETTING),
        );
        aids.extend(crate::routing3d_ui::route_meshes(&s.doc, space, &colors));
        aids.extend(crate::wiring_commands3d_ui::aid_meshes(
            &s.doc,
            space,
            &|o| !paths_shown || open(o),
        ));
        aids.extend(fills);
        for b in &blocks {
            key.push((
                "block".into(),
                [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z, 0.0].map(f64::to_bits),
                Highlight::None,
            ));
            key.push(crate::viewport3d::item_key("block", &b.at, Highlight::None));
        }
        // MFG-041: the power dissipation density view.
        if self.view3d.power_density {
            aids.extend(crate::thermal_ui::density_meshes(&s.doc, space));
        }
        aids.extend(crate::thermal_ui::air_meshes(
            &s.doc,
            space,
            self.view3d.air,
        ));
        // P3D-011: the drilling view's holes and cut-outs.
        if self.view3d.drilling_view {
            aids.extend(self.drilling_meshes(space));
            key.push(("drilling".into(), [0; 7], Highlight::None));
        }
        if let Some(from) = self.view3d.tracking {
            aids.extend(crate::routing3d_ui::tracking_meshes(
                &s.doc, space, from, tolerance,
            ));
        }
        for m in &aids {
            let first = m.positions.first().copied().unwrap_or_default();
            let last = m.positions.last().copied().unwrap_or_default();
            key.push((
                "aid".into(),
                [
                    first.x,
                    first.y,
                    first.z,
                    last.x,
                    last.y,
                    last.z,
                    f64::from(m.color[0]),
                ]
                .map(f64::to_bits),
                Highlight::None,
            ));
        }
        self.view3d.points = points;
        self.view3d.labels = blocks
            .iter()
            .filter(|b| !b.label.is_empty())
            .map(|b| (b.front(), b.label.clone()))
            .collect();
        if self.view3d.shows(&key) {
            return;
        }
        let mut models = Vec::new();
        let mut missing = Vec::new();
        // P3D-011: placements at 50 % transparency in the drilling view.
        let drilling_view = self.view3d.drilling_view;
        let alpha = |id: &ObjectId| {
            if ducts.contains(id) {
                FILLED_DUCT
            } else if drilling_view || clear.contains(id) {
                0.5
            } else {
                1.0
            }
        };
        let simplified: std::collections::HashSet<ObjectId> = blocks
            .iter()
            .flat_map(|b| b.members.iter().copied())
            .collect();
        let color_of = |highlight: Highlight| match highlight {
            Highlight::Colliding => collision,
            Highlight::Selected => SELECTED_COLOR,
            Highlight::None => ITEM_COLOR,
            Highlight::Path => PATH_ITEM_COLOR,
            Highlight::Open => OPEN_COLOR,
            Highlight::HalfJoined => HALF_JOINED_COLOR,
            Highlight::Joined => JOINED_COLOR,
        };
        let mut bodies = Vec::new();
        for (id, hash, t, highlight) in &items {
            // What a block stands for is still picked, and still carries what stands on it.
            if let Ok(model) = self.model3d(hash) {
                bodies.push(Body::new(*id, model, *t));
            }
            if simplified.contains(id) {
                continue;
            }
            let mut color = color_of(*highlight);
            color[3] *= alpha(id) * opacity.get(id).copied().unwrap_or(1.0);
            match self.drawn3d(hash) {
                Ok(model) => models.push(Placed {
                    model,
                    at: *t,
                    color,
                    // A highlight has to be seen on parts with colours of their own too.
                    own_colors: *highlight == Highlight::None,
                }),
                Err(e) => missing.push(e),
            }
        }
        for (at, lo, hi) in clearances {
            models.push(Placed {
                model: Arc::new(Drawn::new(&Model::cuboid(
                    lo + CLEARANCE_INSET,
                    hi - CLEARANCE_INSET,
                ))),
                at,
                color: CLEARANCE_COLOR,
                own_colors: false,
            });
        }
        for b in &blocks {
            // Coloured as one of its members is, see-through as the first one shown.
            let members = || items.iter().filter(|(id, ..)| b.members.contains(id));
            let highlight = members()
                .map(|(.., h)| *h)
                .find(|h| *h != Highlight::None)
                .unwrap_or(Highlight::None);
            let mut color = color_of(highlight);
            if let Some((id, ..)) = members().next() {
                color[3] *= alpha(id) * opacity.get(id).copied().unwrap_or(1.0);
            }
            models.push(Placed {
                model: Arc::new(Drawn::new(&Model::cuboid(b.min, b.max))),
                at: b.at,
                color,
                own_colors: highlight == Highlight::None,
            });
        }
        if let Some(e) = missing.first() {
            self.status = format!("A 3D model could not be loaded: {e}");
        }
        self.view3d.set_items(key, aids, models);
        self.view3d.picker = Arc::new(Picker { bodies });
    }

    /// The project's import settings (P3D-048).
    fn import3d_options(&self) -> ImportOptions {
        let s = &self.settings;
        ImportOptions {
            definition: s.text(p3::IMPORT_DEFINITION_SETTING),
            step: step::Settings {
                detail: u8::try_from(s.int(p3::IMPORT_DETAIL_SETTING).clamp(1, 5)).unwrap_or(3),
                separate: s.bool(p3::IMPORT_SEPARATE_SETTING),
                correct_normals: s.bool(p3::IMPORT_CORRECT_NORMALS_SETTING),
                ..step::Settings::default()
            },
        }
    }

    /// Keeps `o` as the project's import settings; the ones that did not change stay unset.
    fn set_import3d_options(&mut self, o: &ImportOptions) -> Result<(), String> {
        let old = self.import3d_options();
        let changed = [
            (
                old.definition != o.definition,
                p3::IMPORT_DEFINITION_SETTING,
                Value::Text(o.definition.clone()),
            ),
            (
                old.step.detail != o.step.detail,
                p3::IMPORT_DETAIL_SETTING,
                Value::Int(o.step.detail.into()),
            ),
            (
                old.step.separate != o.step.separate,
                p3::IMPORT_SEPARATE_SETTING,
                Value::Bool(o.step.separate),
            ),
            (
                old.step.correct_normals != o.step.correct_normals,
                p3::IMPORT_CORRECT_NORMALS_SETTING,
                Value::Bool(o.step.correct_normals),
            ),
        ];
        for (_, key, value) in changed.into_iter().filter(|(c, ..)| *c) {
            self.set_setting(key, value).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Import of 3D data (P3D-048, MFG-039): STEP file `file` as `target` in a new layout
    /// space named after it, with the project's import settings. The new layout space opens.
    /// It waits for the file; the dialog reads it in the background.
    /// `scheme` is the design space scheme.
    pub fn import_3d(
        &mut self,
        file: &Path,
        target: Target,
        scheme: &str,
    ) -> Result<ObjectId, String> {
        self.check_import3d(target)?;
        let mut options = self.import3d_options();
        let mut chosen = Chosen::new(self, ImportScheme::GROUP, ImportScheme::default());
        if target == Target::DesignSpace {
            chosen.select(self, scheme)?;
            options.step.detail = chosen.values.detail;
        }
        let loaded = load(
            file,
            &self.project_file()?,
            &target.step(options.step),
            &Progress::default(),
        )?;
        let rows = rows(&loaded.items, &chosen.values, &options.definition);
        self.finish_import3d(file, target, &options.definition, loaded, &rows)
    }

    fn check_import3d(&self, target: Target) -> Result<(), String> {
        if target == Target::LayoutSpace && !self.is_macro_project() {
            return Err("3D data is imported only into macro projects".into());
        }
        Ok(())
    }

    /// Opens the import dialog for `file`.
    fn open_import3d(&mut self, file: PathBuf, target: Target) {
        self.import3d_dialog = Some(ImportDialog {
            file,
            target,
            options: self.import3d_options(),
            scheme: Chosen::new(self, ImportScheme::GROUP, ImportScheme::default()),
            job: None,
            defining: None,
            choosing: None,
            error: None,
        });
    }

    /// Reads the dialog's file on a thread of its own.
    fn start_import3d(&mut self, d: &mut ImportDialog) -> Result<(), String> {
        self.check_import3d(d.target)?;
        let mut options = d.options.clone();
        match d.target {
            Target::LayoutSpace => self.set_import3d_options(&options)?,
            Target::DesignSpace => options.step.detail = d.scheme.values.detail,
        }
        let project = self.project_file()?;
        let progress = Arc::new(Progress::default());
        let (file, p, shared) = (d.file.clone(), project.clone(), progress.clone());
        let settings = d.target.step(options.step);
        d.job = Some(Job {
            project,
            progress,
            thread: std::thread::spawn(move || load(&file, &p, &settings, &shared)),
        });
        Ok(())
    }

    /// The read items as one command, and their layout space opened. `rows` say what those of
    /// a design space become.
    fn finish_import3d(
        &mut self,
        file: &Path,
        target: Target,
        definition: &str,
        loaded: Loaded,
        rows: &[Row],
    ) -> Result<ObjectId, String> {
        let name = file
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let (label, (space, changes)) = match target {
            Target::LayoutSpace => {
                let plain: Vec<p3::Imported> =
                    loaded.items.iter().map(|(i, _)| i.clone()).collect();
                (
                    "Import 3D data",
                    p3::import(doc, p.root, &name, &plain, definition)?,
                )
            }
            Target::DesignSpace => {
                let items: Vec<Defined<'_>> = loaded
                    .items
                    .iter()
                    .zip(rows)
                    .map(|((i, m), r)| Defined {
                        imported: p3::Imported {
                            name: r.item.clone(),
                            ..i.clone()
                        },
                        model: m,
                        definition: r.definition.clone(),
                        base: r.base,
                    })
                    .collect();
                (
                    "Import design space",
                    seized_core::design_space::import(doc, p.root, &name, &items)?,
                )
            }
        };
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        for (i, m) in loaded.items {
            self.models3d.insert(i.hash, m);
        }
        self.selection3d.clear();
        self.open_layout_space(space)?;
        self.report_missing_faces(&loaded.missing);
        Ok(space)
    }

    /// Says how many faces of an imported file are missing, and why the first one is
    /// (ADR-0241): the import went on without them, so nobody else would notice.
    pub(crate) fn report_missing_faces(&mut self, missing: &[String]) {
        if let Some(first) = missing.first() {
            self.status = self
                .i18n
                .tr("{n} faces of the file could not be read and are missing: {reason}")
                .replace("{n}", &missing.len().to_string())
                .replace("{reason}", first);
        }
    }

    /// Unite (P3D-026): the selected items become one, their models concatenated and stored as
    /// a new model whose origin is `handle`, a frame in the first item's coordinates.
    pub fn unite_items(&mut self, ids: &[ObjectId], handle: &Rigid) -> Result<ObjectId, String> {
        let s = self.session().ok_or("no project is open")?;
        let items: Vec<(String, Rigid)> = {
            let first = s
                .doc
                .get(*ids.first().ok_or("Select the items to unite")?)
                .ok_or("the item no longer exists")?;
            ids.iter()
                .filter_map(|id| s.doc.get(*id))
                .map(|o| {
                    (
                        o.text(p3::MODEL_KEY).to_string(),
                        p3::relative(&s.doc, first, o),
                    )
                })
                .collect()
        };
        let to_handle = handle.inverse();
        let mut merged = Model::default();
        for (hash, t) in &items {
            if hash.is_empty() {
                continue;
            }
            merged.append(&self.model3d(hash)?.transformed(&to_handle.then_inner(t)));
        }
        let hash = seized_store::models::store(&self.project_file()?, &merged)?;
        self.models3d.insert(hash.clone(), Arc::new(merged));
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes) = p3::unite(doc, ids, &hash, handle)?;
        self.commit_3d("Unite", changes)?;
        self.selection3d = vec![id];
        Ok(id)
    }
}

/// The settings of an import into a layout space (P3D-048).
fn options_ui(ui: &mut egui::Ui, i: &I18n, o: &mut ImportOptions) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Function definition"));
        ui.text_edit_singleline(&mut o.definition).labelled_by(l.id);
    });
    detail_ui(ui, i, &mut o.step.detail);
    ui.checkbox(&mut o.step.separate, i.tr("Separate items"));
    ui.add_enabled(
        !o.step.separate,
        egui::Checkbox::new(
            &mut o.step.correct_normals,
            i.tr("Correct normal vectors and orientation"),
        ),
    );
}

pub(crate) fn detail_ui(ui: &mut egui::Ui, i: &I18n, detail: &mut u8) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Degree of detailing"));
        ui.add(egui::Slider::new(detail, 1..=5)).labelled_by(l.id);
    });
}

/// A function definition as a button with its name; whether it was clicked to change it.
fn definition_button(ui: &mut egui::Ui, i: &I18n, key: &str) -> bool {
    let name = seized_core::function_definitions::library()
        .get(key)
        .map_or(key.to_string(), |d| i.tr(d.name()).to_string());
    ui.button(if name.is_empty() { "…".into() } else { name })
        .on_hover_text(i.tr("Choose the function definition"))
        .clicked()
}

fn choose(k: usize, key: &str) -> Option<(usize, DefinitionsDialog)> {
    Some((
        k,
        DefinitionsDialog {
            choosing: true,
            selected: Some(key.to_string()),
            ..Default::default()
        },
    ))
}

/// The design space scheme (MFG-039): the degree of detailing, and the table of what CAD
/// designations become.
fn scheme_ui(ui: &mut egui::Ui, i: &I18n, state: &mut AppState, d: &mut ImportDialog) {
    if let Err(e) = d.scheme.bar(ui, i, state) {
        d.error = Some(e);
    }
    detail_ui(ui, i, &mut d.scheme.values.detail);
    ui.collapsing(i.tr("Function definitions"), |ui| {
        let rows = &mut d.scheme.values.assignments;
        let mut remove = None;
        egui::Grid::new("assignments").striped(true).show(ui, |ui| {
            let heads =
                ["CAD designation", "Function definition", "Item"].map(|t| ui.strong(i.tr(t)).id);
            ui.end_row();
            for (k, a) in rows.iter_mut().enumerate() {
                ui.text_edit_singleline(&mut a.designation)
                    .labelled_by(heads[0]);
                if definition_button(ui, i, &a.definition) {
                    d.choosing = choose(k, &a.definition);
                }
                ui.text_edit_singleline(&mut a.item).labelled_by(heads[2]);
                if ui.small_button("-").on_hover_text(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
        if let Some(k) = remove {
            rows.remove(k);
        }
        if ui.button(i.tr("Add designation")).clicked() {
            rows.push(Assignment {
                designation: "*".into(),
                definition: d.options.definition.clone(),
                item: String::new(),
            });
        }
    });
}

/// The size of an object's picture in the define items list, in points.
const PREVIEW: (u32, u32) = (72, 54);

/// The define items list (MFG-039): a picture, the CAD designation, the function
/// definition, the item's name and whether the enclosure stands on it, per object.
fn define_ui(ui: &mut egui::Ui, i: &I18n, d: &mut ImportDialog) {
    let Some(defining) = &mut d.defining else {
        return;
    };
    let height = PREVIEW.1 as f32;
    let mut drawn = false;
    ui.label(
        i.tr("Objects marked as placement area carry the enclosure; without one, all of them do."),
    );
    egui::ScrollArea::vertical().max_height(360.0).show_rows(
        ui,
        height,
        defining.rows.len(),
        |ui, range| {
            for k in range {
                let (imported, model) = &defining.loaded.items[k];
                let row = &mut defining.rows[k];
                // One picture a frame: a file can hold thousands of objects.
                if row.preview.is_none() && !std::mem::replace(&mut drawn, true) {
                    row.preview = Some(preview(ui.ctx(), k, model));
                }
                ui.horizontal(|ui| {
                    ui.set_height(height);
                    let size = egui::vec2(PREVIEW.0 as f32, height);
                    match &row.preview {
                        Some(t) => {
                            ui.image((t.id(), size));
                        }
                        None => {
                            ui.allocate_space(size);
                            ui.ctx().request_repaint();
                        }
                    }
                    let l =
                        ui.add_sized([160.0, 20.0], egui::Label::new(&imported.name).truncate());
                    if definition_button(ui, i, &row.definition) {
                        d.choosing = choose(k, &row.definition);
                    }
                    field(ui, &mut row.item, 140.0).labelled_by(l.id);
                    ui.checkbox(&mut row.base, i.tr("Placement area"));
                });
            }
        },
    );
    if ui
        .button(i.tr("Keep in the scheme"))
        .on_hover_text(
            i.tr("Puts these function definitions into the table; save the scheme to keep them"),
        )
        .clicked()
    {
        for ((imported, _), row) in defining.loaded.items.iter().zip(&defining.rows) {
            let known = d.scheme.values.assignment(&imported.name);
            let item = if row.item == imported.name {
                String::new()
            } else {
                row.item.clone()
            };
            if known.is_some_and(|a| a.definition == row.definition && a.item == item) {
                continue;
            }
            d.scheme.values.assign(Assignment {
                designation: imported.name.clone(),
                definition: row.definition.clone(),
                item,
            });
        }
    }
}

/// A picture of `model` from the south-west.
fn preview(ctx: &egui::Context, k: usize, model: &Model) -> egui::TextureHandle {
    let scale = 2;
    let size = (PREVIEW.0 * scale, PREVIEW.1 * scale);
    let mut camera = seized_geom::view3d::Camera::default();
    if let Some((lo, hi)) = model.bounds() {
        camera.fit(lo, hi, (f64::from(size.0), f64::from(size.1)));
    }
    let placed = Placed {
        model: Arc::new(Drawn::new(model)),
        at: Rigid::IDENTITY,
        color: ITEM_COLOR,
        own_colors: true,
    };
    let img = seized_io::raster3d::render(&[], &[placed], &camera, size, [[1.0; 4]; 2]);
    ctx.load_texture(
        format!("import {k}"),
        egui::ColorImage::from_rgba_unmultiplied([size.0 as usize, size.1 as usize], img.as_raw()),
        egui::TextureOptions::LINEAR,
    )
}

/// The function definitions dialog of the import, and its choice.
fn choosing_ui(state: &mut AppState, ctx: &egui::Context, i: &I18n, d: &mut ImportDialog) {
    let Some((k, mut dialog)) = d.choosing.take() else {
        return;
    };
    let answer = egui::Window::new(i.tr("Function definitions"))
        .id(egui::Id::unique("import3d_definitions"))
        .collapsible(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| dialog_ui(state, ui, i, &mut dialog))
        .and_then(|r| r.inner)
        .unwrap_or(Answer::Open);
    match answer {
        Answer::Open => d.choosing = Some((k, dialog)),
        Answer::Closed => {}
        Answer::Chosen(key) => {
            let row = match &mut d.defining {
                Some(x) => x.rows.get_mut(k).map(|r| &mut r.definition),
                None => {
                    let rows = &mut d.scheme.values.assignments;
                    rows.get_mut(k).map(|a| &mut a.definition)
                }
            };
            if let Some(definition) = row {
                *definition = key;
            }
        }
    }
}

/// The import dialog (P3D-048, MFG-039): the settings, the progress of the reading, and for
/// a design space what its objects become.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.import3d_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut run = false;
    egui::Window::new(match (d.target, &d.defining) {
        (Target::LayoutSpace, _) => i.tr("Import 3D data"),
        (Target::DesignSpace, None) => i.tr("Import design space"),
        (Target::DesignSpace, Some(_)) => i.tr("Define items"),
    })
    .id(egui::Id::unique("import3d"))
    .open(&mut open)
    .show(ctx, |ui| {
        ui.label(d.file.display().to_string());
        ui.add_enabled_ui(d.job.is_none(), |ui| match d.target {
            Target::LayoutSpace => options_ui(ui, &i, &mut d.options),
            Target::DesignSpace if d.defining.is_none() => scheme_ui(ui, &i, state, &mut d),
            Target::DesignSpace => {
                if let Err(e) = d.scheme.bar(ui, &i, state) {
                    d.error = Some(e);
                }
                define_ui(ui, &i, &mut d);
            }
        });
        if let Some(job) = &d.job {
            ui.add(egui::ProgressBar::new(job.progress.share()).show_percentage());
            if ui.button(i.tr("Cancel")).clicked() {
                job.progress.cancel();
            }
        } else {
            run = ui.button(i.tr("Import")).clicked();
        }
        if let Some(e) = &d.error {
            ui.colored_label(egui::Color32::RED, e);
        }
    });
    choosing_ui(state, ctx, &i, &mut d);
    if !open {
        // Closing the window ends the reading; its thread stops at the next face.
        if let Some(job) = &d.job {
            job.progress.cancel();
        }
        return;
    }
    if run {
        d.error = None;
        match d.defining.take() {
            None => d.error = state.start_import3d(&mut d).err(),
            Some(x) => match state.finish_defined(&d, x) {
                Ok(_) => return,
                Err(e) => d.error = Some(e),
            },
        }
    }
    if d.job.as_ref().is_some_and(|j| j.thread.is_finished())
        && let Some(job) = d.job.take()
    {
        let loaded = job
            .thread
            .join()
            .unwrap_or_else(|_| Err("The import ended unexpectedly".into()));
        let defining = loaded.map(|loaded| Defining {
            project: job.project,
            rows: rows(&loaded.items, &d.scheme.values, &d.options.definition),
            loaded,
        });
        match defining {
            Ok(x) if d.target == Target::DesignSpace => {
                d.choosing = None;
                d.defining = Some(x);
            }
            Ok(x) => match state.finish_defined(&d, x) {
                Ok(_) => return,
                Err(e) => d.error = Some(e),
            },
            Err(e) if e == step::CANCELLED => {}
            Err(e) => d.error = Some(e),
        }
    }
    if d.job.is_some() {
        // Nothing else redraws the window while the thread reads.
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    state.import3d_dialog = Some(d);
}

impl AppState {
    /// Ends the dialog's import, in the project it was started for.
    fn finish_defined(&mut self, d: &ImportDialog, x: Defining) -> Result<ObjectId, String> {
        if self.project_file()? != x.project {
            return Err("The project of this import is no longer open".into());
        }
        self.finish_import3d(&d.file, d.target, &d.options.definition, x.loaded, &x.rows)
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "layout_space.import_step",
            "Import 3D data…",
            "Import a STEP file into a new layout space of this macro project",
        ),
        |s: &mut AppState, _| {
            let Some(file) = s
                .picker
                .open_file(&s.projects_dir, crate::picker::FileKind::Step)
            else {
                return Ok(());
            };
            s.open_import3d(file, Target::LayoutSpace);
            Ok(())
        },
    );
    r.enabled_when("layout_space.import_step", |s| {
        s.can_edit() && s.is_macro_project()
    });
    crate::step_macro_ui::register(r);
    r.register(
        ActionDef::new(
            "layout_space.import_design_space",
            "Import design space…",
            "Import a STEP file from a mechanical CAD system as a protected enclosure in a new layout space",
        ),
        |s: &mut AppState, _| {
            let Some(file) = s
                .picker
                .open_file(&s.projects_dir, crate::picker::FileKind::Step)
            else {
                return Ok(());
            };
            s.open_import3d(file, Target::DesignSpace);
            Ok(())
        },
    );
    r.enabled_when("layout_space.import_design_space", AppState::can_edit);
    r.register(
        ActionDef::new(
            "layout_space.unite",
            "Unite",
            "Merge the selected items of a layout space into one item; only undo straight afterwards separates them",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.start_tool3d(crate::tools3d_ui::Command::Unite)
                .map_err(crate::actions::fail)
        },
    );
    r.enabled_when("layout_space.unite", |s| {
        s.can_edit() && s.selection3d.len() >= 2
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::macro_box as mb;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../seized-io/tests/data/step")
            .join(name)
    }

    #[test]
    fn a_step_file_imports_into_a_macro_project_and_united_items_undo() {
        // P3D-048 AC: an imported STEP file renders as items of a new layout space named
        // after it. DEV-062: they refuse edits until lifted. P3D-026 AC: two united solids
        // are one item in the tree; undo separates them.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        assert!(
            s.import_3d(&fixture("two_solids.step"), Target::LayoutSpace, "")
                .is_err(),
            "macro projects only"
        );
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        s.set_setting(p3::IMPORT_SEPARATE_SETTING, Value::Bool(true))
            .unwrap();
        let space = s
            .import_3d(&fixture("two_solids.step"), Target::LayoutSpace, "")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.get(space)
                .unwrap()
                .text(seized_core::layout_space::NAME_KEY),
            "two_solids"
        );
        let ids: Vec<ObjectId> = p3::items_in(doc, space).iter().map(|o| o.id).collect();
        assert_eq!(ids.len(), 2);
        assert!(
            seized_store::models::models_dir(&s.project_file().unwrap())
                .read_dir()
                .unwrap()
                .count()
                == 2
        );
        // The view shows the axes and both items.
        assert_eq!(s.view3d.layout_space, Some(space));
        s.sync_view3d();
        assert_eq!(s.view3d.scene.models.len(), 2);
        // Protected: uniting is refused until the protection is lifted.
        assert!(s.unite_items(&ids, &Rigid::IDENTITY).is_err());
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system(
                "lift",
                ids.iter()
                    .map(|i| seized_core::protection::set_suspended(*i, true))
                    .collect(),
            )
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let parts: usize = ids
            .iter()
            .map(|i| {
                s.models3d[doc.get(*i).unwrap().text(p3::MODEL_KEY)]
                    .triangles
                    .len()
            })
            .sum();
        let one = s.unite_items(&ids, &Rigid::IDENTITY).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            p3::items_in(doc, space)
                .iter()
                .map(|o| o.id)
                .collect::<Vec<_>>(),
            [one]
        );
        s.sync_view3d();
        assert_eq!(s.view3d.scene.models.len(), 1);
        let united = &s.view3d.scene.models[0].model;
        assert_eq!(united.corners.len(), 3 * parts, "both solids' triangles");
        s.undo(1).unwrap();
        assert_eq!(p3::items_in(&s.session().unwrap().doc, space).len(), 2);
    }

    #[test]
    fn unsupported_files_are_refused_with_the_entity_named() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        let text = std::fs::read_to_string(fixture("cylinder.step"))
            .unwrap()
            .replace("ADVANCED_FACE", "BLOBBY_FACE");
        let bad = tmp.path().join("bad.step");
        std::fs::write(&bad, text).unwrap();
        let e = s.import_3d(&bad, Target::LayoutSpace, "").unwrap_err();
        assert!(e.contains("BLOBBY_FACE"), "{e}");
        assert_eq!(
            seized_core::layout_space::count(&s.session().unwrap().doc),
            0
        );
    }

    #[test]
    fn a_cancelled_import_leaves_the_project_as_it_was() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let project = s.project_file().unwrap();
        let progress = Progress::default();
        progress.cancel();
        let e = load(
            &fixture("cylinder.step"),
            &project,
            &step::Settings::default(),
            &progress,
        )
        .unwrap_err();
        assert_eq!(e, step::CANCELLED);
        assert!(!seized_store::models::models_dir(&project).exists());
    }
}
