//! Inserting and editing connection symbols (T4.3, ADR-0042; spec CON-004…011): angles,
//! T-nodes, double junctions and jumpers placed with each click until cancelled, Ctrl and
//! mouse movement paging their variants; the prompt dialog for the target choice; drawing
//! over a connection symbol to exchange it; the variant list on double-click; break points
//! on autoconnect lines; diagonal connections from two clicks.

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use crate::tools::Tool;
use seized_core::command::Change;
use seized_core::connection_symbol::{self as cs, Insertion, Kind, Placement};
use seized_core::object::ObjectId;
use seized_core::symbol::{Direction, VariantName};
use seized_geom::Point;

/// The prompt dialog of an insertion, or the variant list of a placed connection symbol
/// (CON-004…007).
#[derive(Debug, Clone, PartialEq)]
pub struct JunctionDialog {
    pub choice: Placement,
    /// Inserting: the page and point the click chose.
    pub insert_at: Option<(ObjectId, Point)>,
    /// Editing a placed one (double-click).
    pub edit: Option<ObjectId>,
    /// Whether the branch of a piping junction carries a substance of its own (PRE-050).
    pub separate: bool,
}

/// An insert command of a connection symbol (CON-007, CON-008, CON-011).
pub struct Command {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub number: u32,
    /// The variant it starts with.
    pub variant: VariantName,
    pub shortcut: Option<&'static str>,
}

/// The insert commands of the special library's symbols (the shortcuts after GED's key list).
pub const COMMANDS: [Command; 10] = [
    Command {
        id: "insert.angle",
        label: "Angle",
        description: "Insert angles: the lines of a connection turn the corner",
        number: cs::ANGLE,
        variant: VariantName::D,
        shortcut: Some("F3"),
    },
    Command {
        id: "insert.t_node",
        label: "T-node",
        description: "Insert T-nodes: a connection branches with the order of its targets",
        number: cs::T_NODE,
        variant: VariantName::D,
        shortcut: Some("F7"),
    },
    Command {
        id: "insert.double_junction",
        label: "Double junction",
        description: "Insert double junctions: two joined T-nodes",
        number: cs::DOUBLE_JUNCTION,
        variant: VariantName::A,
        shortcut: None,
    },
    Command {
        id: "insert.jumper",
        label: "Jumper",
        description: "Insert jumpers: one point distributed to its neighbours",
        number: cs::JUMPER,
        variant: VariantName::A,
        shortcut: Some("Shift+F8"),
    },
    Command {
        id: "insert.break_point",
        label: "Interrupt connection",
        description: "Cut the autoconnect line clicked with an invisible break point",
        number: cs::BREAK_POINT,
        variant: VariantName::A,
        shortcut: None,
    },
    Command {
        id: "insert.diagonal_connection",
        label: "Diagonal connection",
        description: "Connect two points over the diagonal: a start point, then an end point",
        number: cs::DIAGONAL,
        variant: VariantName::A,
        shortcut: None,
    },
    // PRE-042, PRE-050, PRE-051: what is drawn on pipings.
    Command {
        id: "insert.direction_arrow",
        label: "Direction arrow",
        description: "Insert arrows that show which way a piping flows, in place of the automatic ones of the line",
        number: cs::DIRECTION_ARROW,
        variant: VariantName::A,
        shortcut: None,
    },
    Command {
        id: "insert.junction_gap",
        label: "Gap",
        description: "Interrupt one of two pipings that cross without a junction; Ctrl and mouse movement choose which",
        number: cs::GAP,
        variant: VariantName::A,
        shortcut: None,
    },
    Command {
        id: "insert.piping_junction",
        label: "Piping junction",
        description: "Insert junctions of pipings: the piping runs straight through and a branch starts",
        number: cs::PIPING_JUNCTION,
        variant: VariantName::A,
        shortcut: None,
    },
    Command {
        id: "insert.piping_junction_angular",
        label: "Piping junction (angular)",
        description: "Insert junctions of pipings: the piping turns the corner and a branch starts",
        number: cs::PIPING_JUNCTION_ANGULAR,
        variant: VariantName::A,
        shortcut: None,
    },
];

/// The English name of a direction, lower case, for variant descriptions.
fn side(d: Direction) -> &'static str {
    match d {
        Direction::Up => "above",
        Direction::Down => "below",
        Direction::Left => "left",
        Direction::Right => "right",
    }
}

/// How target variant `k` of `number` drawn as `variant` routes, for its radio button:
/// each entry with several targets, as "from above: below, right" (CON-004).
pub fn describe(i: &I18n, number: u32, variant: VariantName, k: u16) -> String {
    let Some(symbol) = cs::library().symbols.get(&number).cloned() else {
        return String::new();
    };
    cs::routes(&symbol, variant, k)
        .into_iter()
        .filter(|r| r.to.len() > 1)
        .map(|r| {
            let to: Vec<&str> = r.to.iter().map(|d| i.tr(side(*d))).collect();
            format!("{} {}: {}", i.tr("from"), i.tr(side(r.from)), to.join(", "))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// What tells variant `variant` of `number` from the others, for its radio button: its
/// connection directions; which line a gap interrupts, where an arrow points.
fn variant_label(i: &I18n, number: u32, variant: VariantName) -> String {
    let lib = cs::library();
    let Some(v) = lib
        .symbols
        .get(&number)
        .and_then(|s| s.variants.get(&variant))
    else {
        return variant.label().into();
    };
    let sides: Vec<&str> = match kind_of(number) {
        Some(Kind::Gap) => vec![i.tr(match variant {
            VariantName::A => "the vertical line",
            VariantName::B => "the horizontal line",
            _ => "both lines",
        })],
        Some(Kind::DirectionArrow) => vec![i.tr(side(cs::pointing(variant)))],
        _ => v.points.iter().map(|p| i.tr(side(p.direction))).collect(),
    };
    format!("{} ({})", variant.label(), sides.join(", "))
}

fn kind_of(number: u32) -> Option<Kind> {
    cs::library()
        .symbols
        .get(&number)
        .and_then(|s| s.connection.as_ref().map(|c| c.kind))
}

impl AppState {
    /// Starts placing symbol `number` of `library` chosen in the insert center or the symbol
    /// selection: a component, or for the special library its connection-symbol command
    /// (ADR-0042). `existing` are unplaced functions to place, which a connection symbol
    /// cannot take.
    pub fn start_placing(
        &mut self,
        library: String,
        number: u32,
        variant: VariantName,
        existing: Vec<ObjectId>,
    ) -> Result<(), String> {
        if self.start_loop_symbol(&library, number, &existing)? {
            return Ok(());
        }
        // CAB-047: picked in the insert center, a partial routing path is placed on a
        // routing point like by its command.
        let partial = self.session().is_some_and(|s| {
            seized_core::component::symbol(&s.doc, &library, number)
                .is_some_and(|s| s.function.as_deref() == Some(seized_core::routing::PARTIAL_PATH))
        });
        if partial && existing.is_empty() {
            self.start_tool(Tool::PartialPath {
                up: number != cs::PARTIAL_PATH_DOWN,
            });
            return Ok(());
        }
        if library != cs::LIBRARY {
            self.start_tool(Tool::PlaceSymbol {
                library,
                number,
                variant,
                ctrl_travel: 0.0,
                first: None,
                existing,
            });
            return Ok(());
        }
        if !existing.is_empty() {
            return Err("A connection symbol carries no function to place".into());
        }
        self.start_connection_symbol(number, variant);
        Ok(())
    }

    /// Starts inserting connection symbol `number` (CON-007): the user settings say how a
    /// junction starts; in the mixed mode the last choice for this symbol comes back.
    pub fn start_connection_symbol(&mut self, number: u32, variant: VariantName) {
        // ADR-0107: bundle connection points are placed by their own command.
        if seized_core::bundle::SYMBOLS.contains(&number) {
            self.start_bundle_point(number, variant);
            return;
        }
        let tool = match number {
            cs::PARTIAL_PATH_UP | cs::PARTIAL_PATH_DOWN => Tool::PartialPath {
                up: number == cs::PARTIAL_PATH_UP,
            },
            cs::BREAK_POINT => Tool::InterruptConnection,
            // ADR-0043: picked in the insert center, it places on lines like its command.
            cs::DEFINITION_POINT => Tool::PlaceDefinitionPoint {
                variant: Some(variant),
            },
            // ADR-0045: picked in the insert center, it is inserted like its command.
            cs::INTERRUPTION_POINT | cs::INTERRUPTION_POINT_THROUGH => {
                Tool::PlaceInterruptionPoint {
                    number,
                    variant,
                    ctrl_travel: 0.0,
                    name: Vec::new(),
                }
            }
            cs::NET_DEFINITION_POINT => Tool::PlaceNetPoint,
            cs::PIPING_DEFINITION_POINT => Tool::PlacePipingPoint { object: None },
            cs::PIPING_INTERRUPTION => Tool::InterruptPiping { first: None },
            cs::POTENTIAL_DEFINITION_POINT | cs::POTENTIAL_CONNECTION_POINT => {
                Tool::PlacePotentialPoint {
                    connection_point: number == cs::POTENTIAL_CONNECTION_POINT,
                    variant,
                    ctrl_travel: 0.0,
                    data: Vec::new(),
                }
            }
            cs::DIAGONAL => Tool::PlaceDiagonal {
                variant,
                first: None,
                ctrl_travel: 0.0,
            },
            _ => {
                let ins = Insertion::from_settings(&self.settings);
                let mixed = self.settings.text(cs::DRAW_JUNCTIONS_SETTING) == cs::DRAW_EITHER;
                let choice = self
                    .junction_choices
                    .get(&number)
                    .copied()
                    .filter(|_| mixed)
                    .unwrap_or(Placement {
                        number,
                        variant,
                        target_variant: ins.target_variant,
                        specify_targets: ins.specify_targets,
                        draw_as_point: ins.draw_as_point,
                    });
                Tool::PlaceConnectionSymbol {
                    choice,
                    ctrl_travel: 0.0,
                }
            }
        };
        self.start_tool(tool);
    }

    /// A pick of the connection-symbol commands; `None` when another command runs.
    pub fn connection_symbol_pick(
        &mut self,
        page: ObjectId,
        p: Point,
        tol: f64,
    ) -> Option<Result<(), String>> {
        match self.tools.active.clone() {
            Tool::InterruptConnection => {
                self.tools.on_page(page);
                Some(self.interrupt_connection(page, p, tol))
            }
            Tool::PlaceDefinitionPoint { variant } => {
                self.tools.on_page(page);
                Some(self.place_definition_point(page, p, tol, variant))
            }
            Tool::Contributed { .. } => {
                self.tools.on_page(page);
                let p = self.constrain(p);
                Some(self.pick_for_interaction(page, p))
            }
            Tool::PlaceNetPoint => {
                self.tools.on_page(page);
                Some(self.place_net_point(page, p, tol))
            }
            Tool::PlacePipingPoint { object } => {
                self.tools.on_page(page);
                Some(self.place_piping_point(page, p, tol, object))
            }
            Tool::EditPipingRoute { pdp } => {
                self.tools.on_page(page);
                Some(self.edit_piping_route(page, p, tol, pdp))
            }
            Tool::InterruptPiping { .. } => {
                self.tools.on_page(page);
                Some(self.interrupt_piping(page, p, tol))
            }
            Tool::PlacePotentialPoint {
                connection_point,
                variant,
                data,
                ..
            } => {
                self.tools.on_page(page);
                let p = if connection_point {
                    self.constrain(p)
                } else {
                    p
                };
                Some(self.place_potential_point(page, p, tol, connection_point, variant, &data))
            }
            Tool::Track(tracked) => {
                self.tools.on_page(page);
                Some(self.track_at(page, p, tol, tracked))
            }
            Tool::PlaceInterruptionPoint {
                number,
                variant,
                name,
                ..
            } => {
                self.tools.on_page(page);
                let p = self.constrain(p);
                let mut placement = seized_core::interruption::Placement::new(variant, name);
                placement.number = number;
                Some(self.place_interruption_point(page, p, &placement))
            }
            Tool::PlaceBundlePoint {
                number, variant, ..
            } => {
                self.tools.on_page(page);
                let p = self.constrain(p);
                Some(
                    self.place_bundle_point(page, p, number, variant, "")
                        .map(|_| ()),
                )
            }
            Tool::PlaceConnections { queue } => {
                self.tools.on_page(page);
                Some(self.place_next_connection(page, p, tol, queue))
            }
            Tool::PlaceDiagonal { variant, first, .. } => {
                self.tools.on_page(page);
                let p = self.constrain(p);
                let Some(a) = first else {
                    if let Tool::PlaceDiagonal { first, .. } = &mut self.tools.active {
                        *first = Some(p);
                    }
                    return Some(Ok(()));
                };
                if let Tool::PlaceDiagonal { first, .. } = &mut self.tools.active {
                    *first = None;
                }
                Some(self.place_diagonal(page, variant, a, p))
            }
            Tool::PlaceConnectionSymbol { choice, .. }
                if matches!(
                    kind_of(choice.number),
                    Some(Kind::DirectionArrow | Kind::Gap)
                ) =>
            {
                self.tools.on_page(page);
                Some(self.place_piping_mark(page, p, tol, choice))
            }
            Tool::PlaceConnectionSymbol { choice, .. } => {
                self.tools.on_page(page);
                let p = self.constrain(p);
                let prompt = Insertion::from_settings(&self.settings).prompt;
                if prompt && kind_of(choice.number) != Some(Kind::BreakPoint) {
                    self.dialog = Some(Dialog::Junction(JunctionDialog {
                        choice,
                        insert_at: Some((page, p)),
                        edit: None,
                        separate: false,
                    }));
                    return Some(Ok(()));
                }
                Some(self.place_connection_symbol(page, p, choice).map(|_| ()))
            }
            _ => None,
        }
    }

    /// Places (or, drawing over one, exchanges) a connection symbol as one undoable step.
    pub fn place_connection_symbol(
        &mut self,
        page: ObjectId,
        at: Point,
        choice: Placement,
    ) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let exchanging = cs::at_point(doc, page, at).is_some();
        let (id, changes) = cs::place(doc, page, &choice, at)?;
        let label = if exchanging {
            "Exchange connection symbol"
        } else {
            "Insert connection symbol"
        };
        let label = self.i18n.tr(label).to_string();
        self.commit_on_page(page, label, changes)?;
        self.junction_choices.insert(choice.number, choice);
        Ok(id)
    }

    fn interrupt_connection(&mut self, page: ObjectId, p: Point, tol: f64) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let Some((_, changes)) = cs::interrupt(doc, page, p, tol)? else {
            return Err("Click an autoconnect line".into());
        };
        let label = self.i18n.tr("Interrupt connection").to_string();
        self.commit_on_page(page, label, changes)
    }

    fn place_diagonal(
        &mut self,
        page: ObjectId,
        variant: VariantName,
        a: Point,
        b: Point,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (_, changes) = cs::place_diagonal(doc, page, variant, a, b)?;
        let label = self.i18n.tr("Diagonal connection").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// The variant list of a placed junction (CON-007: not for angles), for a
    /// double-click on `id`.
    pub fn junction_dialog(&self, id: ObjectId) -> Option<JunctionDialog> {
        let doc = &self.session()?.doc;
        let o = doc.get(id)?;
        let c = cs::ConnectionSymbol::of(o)?;
        let r = seized_core::component::SymbolRef::of(o)?;
        let kind = kind_of(r.number)?;
        let has_variants = kind.is_junction()
            || matches!(
                kind,
                Kind::DirectionArrow | Kind::Gap | Kind::PipingJunction
            );
        if r.library != cs::LIBRARY || !has_variants {
            return None;
        }
        Some(JunctionDialog {
            choice: Placement {
                number: r.number,
                variant: r.variant,
                target_variant: c.target_variant(),
                specify_targets: c.specifies_targets(),
                draw_as_point: c.drawn_as_point(),
            },
            insert_at: None,
            edit: Some(id),
            separate: matches!(
                o.get(seized_core::piping::SEPARATE_KEY),
                Some(seized_core::value::Value::Bool(true))
            ),
        })
    }

    pub(crate) fn apply_junction_dialog(&mut self, d: &JunctionDialog) -> Result<(), String> {
        if let Some((page, at)) = d.insert_at {
            let id = self.place_connection_symbol(page, at, d.choice)?;
            if d.separate {
                let label = self.i18n.tr("Connection symbol").to_string();
                let apart = crate::piping_tools_ui::separate(id, true);
                self.commit_on_page(page, label, vec![apart])?;
            }
            return Ok(());
        }
        let Some(id) = d.edit else { return Ok(()) };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the connection symbol is gone")?;
        let page = o.parent.ok_or("the connection symbol is not placed")?;
        let mut changes = cs::change(doc, o, &d.choice)?;
        let apart = crate::piping_tools_ui::separate(id, d.separate);
        if let Change::SetProp { key, value, .. } = &apart
            && o.get(key) != value.as_ref()
        {
            changes.push(apart);
        }
        let label = self.i18n.tr("Connection symbol").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// The connection points of the connection symbol being placed, relative to the
    /// cursor: for the autoconnect preview and quick snap (DEV-022, GED-019).
    pub fn connection_symbol_points(&self) -> Option<Vec<(Point, Direction)>> {
        let Tool::PlaceConnectionSymbol { choice, .. } = &self.tools.active else {
            return None;
        };
        let lib = cs::library();
        let v = lib
            .symbols
            .get(&choice.number)?
            .variants
            .get(&choice.variant)?;
        Some(v.points.iter().map(|p| (p.at, p.direction)).collect())
    }

    /// Ctrl and mouse movement while placing (CON-007): angles and T-nodes turn, double
    /// junctions and jumpers, which look alike in every direction, page their target
    /// variants; a diagonal connection turns the directions of its points (CON-011).
    pub fn page_connection_symbol(&mut self, ctrl_move: f32) {
        const STEP: f32 = 40.0;
        match &mut self.tools.active {
            Tool::PlaceConnectionSymbol {
                choice,
                ctrl_travel,
            } => {
                *ctrl_travel += ctrl_move;
                if *ctrl_travel < STEP {
                    return;
                }
                *ctrl_travel = 0.0;
                let lib = cs::library();
                let Some(s) = lib.symbols.get(&choice.number) else {
                    return;
                };
                if s.variants.contains_key(&VariantName::B) {
                    choice.variant = seized_core::component::turned(choice.variant);
                } else if let Some(spec) = &s.connection
                    && !spec.targets.is_empty()
                {
                    let n = spec.targets.len() as u16;
                    choice.target_variant = choice.target_variant % n + 1;
                }
            }
            Tool::PlaceDiagonal {
                variant,
                ctrl_travel,
                ..
            } => {
                *ctrl_travel += ctrl_move;
                if *ctrl_travel >= STEP {
                    *ctrl_travel = 0.0;
                    *variant = seized_core::component::turned(*variant);
                }
            }
            _ => {}
        }
    }
}

/// The prompt dialog and variant list (CON-004…007); true when it closes.
pub fn junction_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut JunctionDialog,
) -> bool {
    let number = d.choice.number;
    let kind = kind_of(number);
    let lib = cs::library();
    let variants: Vec<VariantName> = lib
        .symbols
        .get(&number)
        .map(|s| {
            VariantName::LETTERS[..4]
                .iter()
                .copied()
                .filter(|v| s.variants.contains_key(v))
                .collect()
        })
        .unwrap_or_default();
    if variants.len() > 1 {
        ui.label(i.tr("Direction"));
        for v in &variants {
            ui.radio_value(&mut d.choice.variant, *v, variant_label(i, number, *v));
        }
        ui.separator();
    }
    if let Some(kind) = kind.filter(|k| k.is_junction()) {
        ui.label(i.tr("Target variant"));
        for (k, name) in cs::target_variant_names(kind).iter().enumerate() {
            let k = k as u16 + 1;
            let text = format!(
                "{}: {}",
                i.tr(name),
                describe(i, number, d.choice.variant, k)
            );
            ui.add_enabled_ui(d.choice.specify_targets, |ui| {
                ui.radio_value(&mut d.choice.target_variant, k, text);
            });
        }
        ui.checkbox(&mut d.choice.specify_targets, i.tr("Specify targets"));
        ui.checkbox(&mut d.choice.draw_as_point, i.tr("Draw as point"));
    }
    // PRE-050: the junction with its arrow into the branch, whatever the page shows.
    if kind == Some(Kind::PipingJunction) {
        if let Some(v) = lib
            .symbols
            .get(&number)
            .and_then(|s| s.variants.get(&d.choice.variant))
        {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(80.0, 80.0), egui::Sense::hover());
            crate::symbol_select_ui::paint_variant(ui, ui.painter(), rect, v);
        }
        ui.checkbox(&mut d.separate, i.tr("Separate substance at junction"))
            .on_hover_text(
                i.tr("The branch carries another substance: no piping data cross the junction"),
            );
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            if let Err(e) = state.apply_junction_dialog(d) {
                state.report_error(e);
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// The dialog's title for symbol `number`.
pub fn dialog_title(number: u32) -> &'static str {
    match kind_of(number) {
        Some(Kind::TNode) => "T-node",
        Some(Kind::DoubleJunction) => "Double junction",
        Some(Kind::Jumper) => "Jumper",
        Some(Kind::PipingJunction) => "Piping junction",
        Some(Kind::DirectionArrow) => "Direction arrow",
        Some(Kind::Gap) => "Gap",
        _ => "Angle",
    }
}
