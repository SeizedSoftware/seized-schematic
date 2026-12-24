//! "Add to" for boxes, complex entities and terminal strips (HWS-031, HWS-034, HWS-035):
//! the selection goes into the only group there is, else into the one chosen in the tree
//! next. Adding to a complex entity lists first what is related to the objects: what they
//! need, which comes along, and what lies on them or ends at them, which can.

use eframe::egui;
use seized_core::harness_boxes as bx;
use seized_core::harness_complex as cx;
use seized_core::harness_doc as hd;
use seized_core::harness_library::ItemType;
use seized_core::harness_terminal_strips as ts;
use seized_core::object::{Document, Object, ObjectId};

use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

/// The kinds of group objects are added to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Box,
    Entity,
    Strip,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Box, Group::Entity, Group::Strip];

    pub fn label(self) -> &'static str {
        match self {
            Group::Box => "Add to box",
            Group::Entity => "Add to complex entity",
            Group::Strip => "Add to terminal strip",
        }
    }

    /// What to do while the group is still to be chosen.
    fn prompt(self) -> &'static str {
        match self {
            Group::Box => "Choose the box in the tree",
            Group::Entity => "Choose the complex entity in the tree",
            Group::Strip => "Choose the terminal strip in the tree",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Group::Box => bx::CLASS,
            Group::Entity => cx::CLASS,
            Group::Strip => ts::CLASS,
        }
    }

    /// Whether `o` can be added to a group of this kind.
    pub fn takes(self, o: &Object) -> bool {
        match self {
            Group::Box => {
                bx::box_of(o).is_none()
                    && (o.class == bx::CLASS
                        || o.class == hd::PLACEMENT_CLASS && bx::admits(hd::item_type(o)))
            }
            Group::Entity => o.class == hd::PLACEMENT_CLASS || o.class == hd::PATH_CLASS,
            Group::Strip => {
                hd::item_type(o) == Some(ItemType::Terminal) && o.text(ts::STRIP_KEY).is_empty()
            }
        }
    }

    /// The groups of this kind in `document` that can take `objects`.
    pub fn targets(
        self,
        doc: &Document,
        document: ObjectId,
        objects: &[ObjectId],
    ) -> Vec<ObjectId> {
        doc.children(document)
            .filter(|o| o.class == self.class() && !objects.contains(&o.id))
            .map(|o| o.id)
            .collect()
    }
}

/// Objects waiting for the group they go into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adding {
    pub group: Group,
    pub objects: Vec<ObjectId>,
}

/// Objects going into a complex entity with what is related to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relating {
    entity: ObjectId,
    objects: Vec<ObjectId>,
    /// The optional ones wanted too.
    wanted: Vec<ObjectId>,
}

impl AppState {
    /// Add to (HWS-031, HWS-034, HWS-035): the selection goes into the only group of its
    /// kind, else the next row chosen in the tree says into which.
    pub fn add_to_harness_group(&mut self, group: Group) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let objects = self.selection3d.clone();
        if objects.is_empty() {
            return Err("Select the objects first".into());
        }
        match group.targets(self.project_doc()?, document, &objects)[..] {
            [] => Err(match group {
                Group::Box => "Create a box first",
                Group::Entity => "Create a complex entity first",
                Group::Strip => "Create a terminal strip first",
            }
            .into()),
            [one] => self.add_harness_objects(group, one, objects),
            _ => {
                self.harness_clicks_anew();
                self.harness_adding = Some(Adding { group, objects });
                Ok(())
            }
        }
    }

    /// The row chosen in the tree while objects wait for their group. A row of another kind
    /// leaves them waiting.
    pub(crate) fn add_harness_to_row(&mut self, id: ObjectId) -> Result<(), String> {
        let a = self.harness_adding.clone().ok_or("Nothing to add")?;
        if self
            .project_doc()?
            .get(id)
            .is_none_or(|o| o.class != a.group.class())
        {
            return Err(a.group.prompt().into());
        }
        self.add_harness_objects(a.group, id, a.objects)?;
        self.harness_adding = None;
        Ok(())
    }

    fn add_harness_objects(
        &mut self,
        group: Group,
        to: ObjectId,
        objects: Vec<ObjectId>,
    ) -> Result<(), String> {
        match group {
            Group::Box => self.add_to_harness_box(to, &objects),
            Group::Strip => self.add_to_harness_strip(to, &objects),
            Group::Entity => {
                let document = self.required_harness_document()?;
                let r = cx::related(self.project_doc()?, document, to, &objects);
                if r == cx::Related::default() {
                    return self.add_to_harness_entity(to, &objects);
                }
                self.harness_relating = Some(Relating {
                    entity: to,
                    objects,
                    wanted: Vec::new(),
                });
                Ok(())
            }
        }
    }
}

/// The Add to button of `group` in its section of the document panel, or what it waits for.
pub fn button(state: &AppState, ui: &mut egui::Ui, i: &I18n, group: Group, asks: &mut Vec<Ask>) {
    if state
        .harness_adding
        .as_ref()
        .is_some_and(|a| a.group == group)
    {
        ui.horizontal(|ui| {
            ui.strong(i.tr(group.prompt()));
            if ui.button(i.tr("Cancel")).clicked() {
                asks.push(Box::new(|s: &mut AppState| {
                    s.harness_adding = None;
                    Ok(())
                }));
            }
        });
    } else if ui.button(i.tr(group.label())).clicked() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.add_to_harness_group(group)
        }));
    }
}

/// What is related to the objects going into a complex entity (HWS-034).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut r) = state.harness_relating.clone() else {
        return;
    };
    let (Ok(doc), Some(document)) = (state.project_doc(), state.open_harness_document_id()) else {
        state.harness_relating = None;
        return;
    };
    let i = state.i18n.clone();
    let all: Vec<ObjectId> = r.objects.iter().chain(&r.wanted).copied().collect();
    // What a wanted object needs comes with it.
    let needed = cx::related(doc, document, r.entity, &all).mandatory;
    let offered = cx::related(doc, document, r.entity, &r.objects).optional;
    let row = |id: ObjectId| {
        use seized_core::harness_tree::{Row, label};
        let kind = doc.get(id).and_then(hd::item_type).map(ItemType::label);
        [
            Some(label(doc, Row::Object(id))),
            kind.map(|k| i.tr(k).into()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<String>>()
        .join("  ")
    };
    let name = doc
        .get(r.entity)
        .map_or(String::new(), |e| e.text(hd::NAME_KEY).to_string());
    let needed: Vec<String> = needed.into_iter().map(row).collect();
    let offered: Vec<(ObjectId, String)> = offered.into_iter().map(|id| (id, row(id))).collect();
    let mut open = true;
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new(i.tr("Related objects"))
        .id(egui::Id::unique("harness_related"))
        .open(&mut open)
        .default_size([380.0, 320.0])
        .show(ctx, |ui| {
            ui.strong(name);
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    if !needed.is_empty() {
                        ui.label(i.tr("These are needed and come along:"));
                        for text in &needed {
                            ui.add_enabled(false, egui::Checkbox::new(&mut true, text));
                        }
                    }
                    if !offered.is_empty() {
                        ui.label(i.tr("These belong to them and can come along:"));
                        for (id, text) in &offered {
                            let mut on = r.wanted.contains(id);
                            if ui.checkbox(&mut on, text).changed() {
                                r.wanted.retain(|x| x != id);
                                if on {
                                    r.wanted.push(*id);
                                }
                            }
                        }
                    }
                });
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if ok {
        let all: Vec<ObjectId> = r.objects.iter().chain(&r.wanted).copied().collect();
        if let Err(e) = state.add_to_harness_entity(r.entity, &all) {
            state.status = e;
        }
    }
    state.harness_relating = (open && !ok && !cancel).then_some(r);
}
