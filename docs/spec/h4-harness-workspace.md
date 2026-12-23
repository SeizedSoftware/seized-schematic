# Harness Design: 3D Harness Workspace

## Overview
The Seized Schematic harness design module is a separate 3D wire-harness and cable-assembly design environment. Its documents come in three flavours: a free-form 3D **workspace**, a grid-based, dimension-driven **workdesk** (a flattened, manufacturing-oriented variant of the same scene), and a **cablespace** (used for installation-style routing). In these documents the engineer places connectable objects, wires, cables, bundles, protections and accessories, groups them into wire harnesses, cable units, boxes, complex entities and terminal strips, validates the result with a task list, and exchanges data with the Seized Schematic electrical schematic module and the 3D panel layout module. Derived documents (nailboard, cable drawing, reports) are generated from this model; they are out of scope here except where they constrain the 3D model. Everything in this area is an optional extension to the core electrical CAD and is therefore tagged `[later]` unless stated otherwise.

## Concepts and data model

### Documents and environments
| Term | Meaning |
|---|---|
| Workspace | 3D document with free placement; coordinates are global 3D coordinates. |
| Workdesk | 3D document in which start, end and control points snap to a global grid, objects carry editable "active dimensions", and the command bar offers Cartesian/polar and absolute/relative input. |
| Cablespace | Third 3D document type with its own settings group (up-direction axis etc.); cable trays may be placed in it. |
| Part navigator | Dialog used to choose a library part before placement; supports queries (e.g. by number of pins or pin type). |
| Component library | The separate parts catalog from which placeable items come. A library item may define accessories, mappings, fixed lengths, families, cavity sizes, etc. |
| Rapid prototype part | A part created on the fly in the 3D document without a library entry (see rapid prototyping requirements); replaceable later by a library part. |

### Object families
- **Connectable object** (generic term): connectors, terminals, connectable objects, sensors/switches/pushbuttons, relays/contactors, signal devices and special components. Pins carry a full pin name and a connection point designation; the object carries a plug designation; a connector pin has a pin designation; a terminal has a level and a terminal designation.
- **Pin types**: simple pin; grouped pin (a container of "virtual pins" assigned to wires later); ribbon grouped pin; inline ribbon grouped pin (a ribbon grouped pin flagged "inline", which a ribbon cable runs through instead of ending on it). The pin type of a connector is defined only in the library. Additional pin kinds: connection pin (pin on an assembly's own connectable objects) and auxiliary pin.
- **Conductors**: wire, cable (multi-level: insulation/twist level, shields, wires), prefabricated cable (cable with up to two mapped connectable objects), ribbon cable, empty cable (cable with latent, not yet connected wires).
- **Virtual routing objects** (not in bill of materials): bundle, twist, cable tray, cable duct, control point, auxiliary objects (points, lines, planes, coordinate systems, annotations, auxiliary pins).
- **Surface protections**: loom, wrap tape, flexible tubing, braided sleeve, shrink tubing, generic surface protection. These are "source objects" placed on "target objects" (bundles).
- **Leading parts**: clip, grommet, or combined leading element with leading path(s), path end points and a clip point.
- **Special components**: splice, fuse, light, capacitor, resistor.
- **Parts**: purely mechanical items (3D models, connector housings, backshells, hook-ups, lock systems). **Assemblies/devices** bundle library items.
- **Accessories**: cable tie, label, cavity seal, cavity plug, multiple seal, wire terminal, user-defined accessory, graphical accessory, non-graphical accessory.
- **Groupings**: wire harness, cable unit, box (device box / PLC box), complex entity, terminal strip.

### Path model (shared by wires, cables, bundles, twists, surface protections, cable trays, ducts)
- A path is an ordered list of **control points**; the first and last are end points. Segments between neighbours may carry an **active dimension** (workdesk).
- **Interpolation** is either *Spline* (path passes through control points) or *Rounded corners* (straight segments, with a bending radius applied around every interior control point). The chosen interpolation is remembered and pre-selected for the next placement of any object that supports it. It can be changed afterwards in properties.
- **Placement modes** (design aids): free, on a key point, on a surface (optionally with surface offset); modes can be combined (e.g. free first, then on a key point).
- Placing a conductor end on a grouped pin or connection pin connects the entire conductor content there; individual virtual pins are afterwards mapped to wires.
- Objects can be routed ("pulled") through other objects. Allowed containment:
  | Container | May contain |
  |---|---|
  | Wire | nothing can be pulled through it |
  | Cable / prefabricated cable | nothing (no ties either); the cable itself may be pulled through bundles and leading parts |
  | Empty cable | nothing; may be pulled through bundles and leading parts |
  | Bundle | other bundles (also with protections), cables, wires |
  | Twist | other twists, bundles, cables, wires |
  | Leading part / clip | bundles, wires, cables |
  | (wire as guest) | a wire may itself be pulled through bundles, leading parts and empty cables |
- A control point is automatically removed when its owner is routed through another object.

### Wire harness ID inheritance
Cable ties, labels, cavity seals, cavity plugs, multiple seals, wire terminals, graphical and non-graphical accessories all take the wire harness identifier of the object they are attached to.

### Common stripping-length concept
Wires, insulators and shields have end properties including *Stripping length* (distance between an end object and the pin it connects to; for wires also the portion without additional insulation/shield). It can be set graphically (by ending the level on a point while placing) or numerically in properties.

## Requirements

### HWS-001 Common placement conventions in workspace and workdesk `[later]`
**Shall:** Seized Schematic shall provide one consistent set of placement interactions shared by all path-based and point-based harness objects.
**Details:**
- Command stays active after each placed point until finished; finishing is by right-click or a Finish button (some objects: right-click only; ribbon cables and workdesk bundles: Finish button; cables: right-click per level).
- Backspace removes the most recently placed control point without ending the command.
- The space bar repeats the last placement command.
- Part-based commands open the Part navigator first; if a suitable object is already selected when the command starts, the part is attached to it on confirming the navigator.
- Interpolation (Spline / Rounded corners) is selectable in the command bar for each object type that supports it and is remembered between placements.
- Design aids: free placement, on key point, on surface; combinable; each has a button and shortcut.
- Workdesk additionally: automatic snapping of start/end/control points to the global grid; switch between Cartesian and polar systems; switch between absolute and relative measurement; numeric entry of coordinates in the command bar; after placement, active dimensions are created inside the object and are editable (see HWS-036).
- Workspace additionally: points may be entered by clicking or by typing coordinates in the command bar; axis locking after the first point (for trays and ducts).
- Placement of a point offset by a distance from an existing control point (see HWS-008, HWS-012, HWS-013, HWS-023) is available in the workdesk.
**Acceptance:** Place a wire with three control points, press Backspace once, change interpolation to Rounded corners, finish; start the same command again with the space bar and verify Rounded corners is preselected.

### HWS-002 Placing wires `[later]`
**Shall:** Seized Schematic shall let the user place library or rapid-prototype wires between two pins.
**Details:**
- A wire is a conductor between pins. It may be pulled through bundles (including protected ones), leading parts and empty cables; nothing can be pulled through a wire.
- Start and end must be a pin, grouped pin or auxiliary pin. Selecting a pin in the tree view connects directly to a virtual pin inside a grouped pin; the same applies at the end.
- Intermediate guiding points are placed by click or by typed coordinates. Interpolation spline or rounded corners (bending radius) applies; changeable in properties after placement.
- Properties: *Connected pins* (read-only list in the General section); each wire end has cross-section, outside diameter and stripping length. Stripping length is editable only when the *User-defined stripping length* checkbox is on.
- Workdesk: grid snapping, Cartesian/polar, absolute/relative, active dimensions after placement.
- Entry points: Place > Conductors > Wire, or the prototype wire entry under Auxiliary.
**Acceptance:** Place a wire from pin A to a virtual pin of a grouped pin chosen in the tree; the Connected pins property lists both and the wire end stripping length is read-only until the user-defined box is ticked.

### HWS-003 Placing cables (multi-level) `[later]`
**Shall:** Seized Schematic shall support placing multi-level cables whose levels (insulation/twisted level, shields, wires) are routed and connected level by level.
**Details:**
- A cable bundles one or more conductors or fibre strands, typically in a sheath. It can be pulled through bundles and leading parts; nothing can be pulled through it and no cable tie can sit on it.
- A cable contains exactly the wires defined for it in the library; no other wire can be routed through it. Additional insulation (beyond each wire's own) and shields are editable in the properties panel.
- A shield flagged conductive in the library acts as a conductor and can be connected to a pin; a non-conductive shield cannot be connected to any pin. When a shield end is selected, dedicated properties buttons connect or disconnect it.
- An insulator may only connect to a grouped pin.
- Cable ends may go simply to grouped pins/connection pins, or one or both ends may be branched with sub-parts going to different pins or connectable objects. Cables placed with mapped connectable objects (from library mapping) at one or both ends cannot be branched.
- Placement sequence: choose cable in the Part navigator; click the start of the top-level subpart; add control points (click or coordinates; Backspace undoes); right-click to finish the top level, or click a grouped/connection pin to attach the whole cable content there; then place lower levels the same way. Wires must always end on a pin (pin, grouped pin, connection pin or auxiliary pin). The end of the superior level from which a lower level starts is highlighted.
- When finished and some wires sit on grouped pins or connection pins, the *Assign wires to pins* dialog opens (a variant of the connections editor) to map individual virtual pins to wires. In the workdesk the command ends once all elements are placed and active dimensions appear.
- Interpolation spline / rounded corners (with bending radius) as in the path model; remembered.
- Stripping length at each level can be fixed graphically or numerically (numeric when level ends on grouped/connection pin).
- A rapid-prototype cable can be placed via the prototype entry.
**UI:** Part navigator; command bar (interpolation, coordinate systems); Assign wires to pins dialog.
**Acceptance:** Place a two-level cable ending on a grouped pin; the Assign wires to pins dialog opens, and a non-conductive shield offers no connect option.

### HWS-004 Placing prefabricated cables `[later]`
**Shall:** Seized Schematic shall support prefabricated cables, i.e. cables that include up to two mapped connectable objects treated as inseparable parts of the cable.
**Details:**
- All rules of HWS-003 apply (levels, shields, stripping, branching limits, interpolation, assign dialog).
- Mapped connectable objects appear as sub-nodes of the prefabricated cable in the tree, not under the connectable objects node, and are excluded from the connectable objects report.
- Cable ends are bound (constrained) to their mapped objects: moving the object moves the cable end. The constraint of a cable end can be removed via the cable node in the tree.
- Deleting any part of a prefabricated cable deletes the entire structure. Deleting a manually connected (non-mapped) connectable object also deletes the cable; to keep the cable, first use *Deactivate wire* / *Disconnect shield* on the wires/shields connected to that object.
- Workflow without mapped objects: identical to HWS-003.
- Workflow with two mapped objects: the first connectable object is placed first, which places the left end point and connects its mapped wires; the user may instead place the second object first via a command-bar button named after the object; after the first object, the cable routing may be skipped by clicking the button for the other object. Then either route the cable by control points or right-click to auto-connect. The command ends automatically when all wires and conductive shields are mapped to pins of the two objects; otherwise the remaining elements are connected manually. When the second object is placed, the last control point is moved next to its connection point regardless of where it was placed; mapped wires connect automatically.
- Workdesk variants add grid snapping, coordinate-system switches and active dimensions.
**Acceptance:** Place a prefabricated cable with two mapped connectors; moving one connector drags the cable end, and deleting a wire of the cable deletes the whole assembly.

### HWS-005 Placing ribbon cables `[later]`
**Shall:** Seized Schematic shall support ribbon cables: flat cables with parallel wires, connected only to ribbon grouped pins.
**Details:**
- Contains exactly the library wires; may be placed with mapped connectable objects at one or both ends (then it cannot be branched).
- Control points can be straight, simple-folded or double-folded. Folded: upwards or downwards. Double-folded: upwards or downwards and oriented left or right. Folding is set in the command bar for the point being created or later in the point's general properties; position and in/out vector directions can be changed with handles; other attributes in properties.
- Branching: at any control point via the *Wires in branch* slider in the command bar; each branch must end on a different connectable object. Create further control points for the branch, connect it, then connect the remaining branch.
- Start by clicking the connector or ribbon grouped pin; a ribbon cable may be led through an inline ribbon grouped pin by clicking it; end on a connector or ribbon grouped pin.
- On completion (all branches connected) the Assign wires to pins dialog opens, except when mapped connectors have all wires connected.
- Workspace: finish by clicking the end connector. Workdesk: finish with the Finish button; grid snapping, coordinate system switches, active dimensions apply.
**Acceptance:** Place a ribbon cable with one double-folded point and a branch to a second connector; verify that branching from a cable with mapped connectors is refused.

### HWS-006 Placing empty cables `[later]`
**Shall:** Seized Schematic shall support empty cables whose complete insulation structure exists but whose wire connections are latent.
**Details:**
- Typical use: place the insulation structure first, then activate wires later through the import-wires wizard or the *Activate wire* context command.
- May be pulled through bundles and leading parts; no ties on them; nothing pulled through them.
- Interpolation as in the path model.
- Workspace sequence: select cable; click first end of the top-level subpart; control points; right-click to finish top level (or click grouped/connection pin to attach whole content); lower levels follow in same way; any level may end on a grouped/connection pin or free in space.
- Workdesk: no start-pin requirement; grid snapping; polar/Cartesian and absolute/relative; right-click finishes; active dimensions are inserted.
**Acceptance:** Place an empty cable, leave a level ending in free space, and verify no unconnected-wire warning is raised for its latent wires until they are activated.

### HWS-007 Connectable objects, connectors and terminals `[later]`
**Shall:** Seized Schematic shall place connectable objects to which wires and cables attach, supporting the four pin types.
**Details:**
- See Concepts for the object family and designations.
- Pin type is determined only in the library. A ribbon cable can connect only to an object having a ribbon grouped pin; an inline ribbon grouped pin can only be placed within a ribbon cable.
- The relation between a ribbon grouped pin and wires is edited with the connections editor, opened by the Connections button in the General section after selecting the pin or connector.
- *Wire harness separator* (Advanced section): if enabled, wire harness affiliation is not propagated across this object to other wires/cables.
- The Part navigator query can restrict connectors by pin count and pin type (normal, grouped, ribbon grouped, inline ribbon grouped).
**UI:** Part navigator query filter; properties checkbox Wire harness separator; Connections button.
**Acceptance:** Filter the navigator for connectors with a ribbon grouped pin and check only those appear; enable the separator and verify propagation stops there.

### HWS-008 Special components (splice, fuse, light, capacitor, resistor) `[later]`
**Shall:** Seized Schematic shall place special components onto bundles and their derivatives or freely in space.
**Details:**
- Placeable on bundles, wires and surface protections, or freely (to be merged later with the Merge control points command).
- Remove from bundle: context command *Remove special component from bundle* or Edit > Bundle > Remove special component; clicking a location then moves it there, leaving only a control point on the bundle.
- Displayed at library size, but enlarged if the bundle beneath grows so it stays visible.
- Wire relations are defined in the Special components editor (Connections option in properties).
- Prototype special components are created via the prototype entry and by confirming their properties.
- Workdesk offset placement: left-click an existing control point (or other special component), choose side, type Distance in the command bar and press Enter. Restrictions: on a cable control point only on the cable component containing it; on a bundle control point only on that bundle segment (bounded by start/end control points, division points or split points); on a ribbon cable control point on the cable or its branch.
**Acceptance:** Place a fuse on a bundle with a 50 mm offset from a control point on a chosen side; remove it and check a control point remains.

### HWS-009 Mechanical parts, connector housings, backshells `[later]`
**Shall:** Seized Schematic shall place purely mechanical parts into the 3D document.
**Details:**
- Typical content: 3D models for harness design, connector housings (carry pins; male or female), backshells (extra rear space for loops/jumping; protection against dust, dirt, moisture, fluids).
**Acceptance:** Place a backshell and check it appears as a part with no electrical pins.

### HWS-010 Leading parts, clips, grommets and merge/route commands `[later]`
**Shall:** Seized Schematic shall provide leading parts that guide or hold wires, bundles and cables, and the commands to connect objects to them.
**Details:**
- A leading part is a clip, a grommet or a combined element made of a point or trajectory based on a leading element; it is represented by a shape, one or several leading paths with end points, and a clip point.
- *Merge control points*: pull a bundle through a clip by selecting a bundle control point and then the clip (control point lands on the clip); or join a bundle end to a leading-path end by clicking both end points.
- *Route path segment*: click a path (or a non-end control point), then the entry end point of the leading part, then the exit end point; also works for clip points.
- Manual route and semi-automatic route need a whole body (not a control point) selected first; entering a clip/path is then identical.
**Acceptance:** Merge a bundle control point with a clip; the control point sits on the clip point.

### HWS-011 Assemblies and devices `[later]`
**Shall:** Seized Schematic shall place library assemblies/devices as units and control how they appear in reports and derived drawings.
**Details:**
- An assembly is defined in the library from other items and placed in one step.
- *Break up in bill of materials* (Advanced; default off): off = one report line for the assembly; on = assembly omitted from reports and each sub-part appears with its supplier/manufacturer, and each sub-part's own *In bill of materials* flag decides inclusion. When on, all assembly accessories are listed in the accessory report/list table under category "Others".
- *Prefer Assembly/Device symbol*: derive the assembly as a single part into nailboard/cable drawing with its 2D symbol.
- *Wire harness separator*: lets each sub-part belong to a different harness.
- Wires/cables attach to assembly-specific connectable objects through connection pins.
- Balloon behaviour by flag combination:
  | Prefer symbol | Break up | Balloons |
  |---|---|---|
  | on | off | one group on the assembly symbol; *Show accessory* adds balloons for all accessories of assembly and sub-parts |
  | on | on | one group per sub-part attached to the assembly symbol; direct accessories of the assembly not shown |
  | off | on | one group per sub-part attached to each sub-part symbol; direct accessories not shown |
  | off | off | none |
**Acceptance:** Toggle both flags and verify the four balloon outcomes.

### HWS-012 Cable ties `[later]`
**Shall:** Seized Schematic shall place cable ties on bundles, with a repeat function.
**Details:**
- Usable on bundles (including with surface protection); a tie inherits the wire harness ID of its bundle.
- Place > Others > Cable tie, choose part, then click a supported object (hover highlights candidates). If a suitable object was preselected, the tie is placed on confirming the navigator. The command repeats with space bar or button.
- *Repeat cable tie* (Edit > Organizers, after selecting a placed tie): choose in the command bar to give either the number of ties or the spacing; the other value is derived; if both are entered, the last one entered wins.
- Workdesk offset placement as for special components (HWS-008), with the same segment restrictions; for cable control points that divide cable components the tie goes on either component.
**Acceptance:** Repeat a tie with count 4 on a 300 mm bundle; spacing is derived and tie positions are evenly distributed.

### HWS-013 Labels `[later]`
**Shall:** Seized Schematic shall place labels on bundles, cables and wires.
**Details:**
- Label = adhesive or plastic tab; inherits wire harness ID of the host.
- Same selection behaviour and repeat as ties; offset placement from a control point with side and distance (segment rules as HWS-008).
**Acceptance:** Place a label 20 mm from a control point; its harness ID equals the host's.

### HWS-014 Cavity seals `[later]`
**Shall:** Seized Schematic shall place cavity seals on pins that have a connected wire.
**Details:**
- Manual placement (Place > Accessories > Cavity seal) or by the *Auto place attached parts* function; the latter requires that the seals are assigned to the connectable object in the library and were created before the connectable object.
- For a grouped pin, a dialog asks which real pin receives the seal and lists only usable pins.
- A seal takes the wire harness ID of its connectable object. Valid targets: connected pin, grouped pin.
**Acceptance:** Seal one real pin of a grouped pin through the selection dialog; unconnected pins are not offered.

### HWS-015 Cavity plugs `[later]`
**Shall:** Seized Schematic shall place cavity plugs on pins with no wire.
**Details:**
- A plug fills unused cavities. Valid targets: empty pin, grouped pin (with real-pin selection dialog showing usable pins only), special component.
- Manual or Auto place attached parts (same library prerequisites as seals); inherits the wire harness ID of its host.
**Acceptance:** Plug an unwired pin; a wired pin is not offered.

### HWS-016 Multiple seals `[later]`
**Shall:** Seized Schematic shall place multiple seals covering several cavities of a connector or special component.
**Details:**
- Only items whose library definition carries the multiple seal property accept them; target: special component or connectable object; harness ID inherited.
**Acceptance:** Place a multiple seal on a connector whose library data allows it and verify refusal on one that does not.

### HWS-017 User-defined accessories and accessory selection `[later]`
**Shall:** Seized Schematic shall allow arbitrary library items to be attached as accessories for bill-of-materials purposes and offer library-defined accessories when placing a part.
**Details:**
- User-defined accessory: attach to component parts, bundles, connection nodes, pins etc.; visible only in the tree and reports. If a suitable object is preselected, attach immediately; else click a target.
- Accessories (general): any object that serves another (e.g. a manual for a connector). Wire harness is assigned automatically when the parent has one. When a part with library accessories is placed, an *Accessories* dialog opens listing them; mandatory ones are pre-ticked; buttons select all or none. The user confirms with OK.
**UI:** Accessories dialog (list with checkboxes, select all, select none, OK).
**Acceptance:** Place a connector with two manuals (one mandatory) and check only the mandatory one is pre-ticked.

### HWS-018 Wire terminals `[later]`
**Shall:** Seized Schematic shall place wire terminals either as connectable objects or as accessories on wire ends and pins.
**Details:**
- As connectable object: anywhere in the document, listed as a connectable object (Place > Connectable objects > Wire terminal).
- As accessory: only on wire ends and pins, listed as child of the pin/wire end; placed graphically or non-graphically (default non-graphical entry; a menu variant offers graphical placement). A non-graphical terminal can later be switched to graphical via *Switch visualisation* in the tree.
- Auto place attached parts works for terminals assigned to the connectable object in the library. Harness ID inherited. If a crimp applicator is assigned, it is shown in the Advanced section; with several, one is selectable.
- Nailboard display of non-graphical terminals requires the *Show wire terminal* option in the nailboard display configuration (pin menu). Cable drawing display requires the terminal to be part of the cable unit while the connectable object it connects to is not.
**Acceptance:** Place a non-graphical wire terminal, switch visualisation, and verify it now has geometry.

### HWS-019 Non-graphical and graphical accessories `[later]`
**Shall:** Seized Schematic shall attach library items to placed components as non-graphical (report-only) or graphical accessories.
**Details:**
- Non-graphical: any library item except drawing header, drawing border, nail and 2D symbol; attachable to a pin, wire harness, cable unit, terminal strip or any library item except those four plus non-graphical wire terminal. Listed under the host in the tree; takes the host's wire harness ID regardless of the automatic-affiliation setting, hence appears in the bill of materials and in the category report (non-graphical connector in connector report etc.).
- Graphical: library items with 3D graphics and special electrical components; attachable to connectors, terminals, connectable objects, parts/connector components, special components, leading parts, terminal strips; groups items such as a terminal and its cover. Same harness and report rules.
- Accessories are placed without accessories of their own.
- Workflow: Place > Accessories > Non-graphical / Graphical, choose part, then pick host in view or tree.
**Acceptance:** Attach a non-graphical special component to a pin and find it in the special components report.

### HWS-020 Auxiliary objects `[later]`
**Shall:** Seized Schematic shall provide auxiliary points, lines, planes and coordinate systems as placement aids.
**Details:**
- Auxiliary objects can snap to existing objects, creating a constraint; placing an item on an auxiliary object also creates one.
- Snap targets: auxiliary points; both ends and the centre of auxiliary lines; vertices, centre and edge midpoints of auxiliary planes; any plane and centre of an auxiliary coordinate system.
**Acceptance:** Snap a part to a plane edge midpoint and verify a constraint exists.

### HWS-021 Annotations `[later]`
**Shall:** Seized Schematic shall provide annotations as note-like auxiliary objects.
**Details:**
- Attach to any object with key points or free anywhere; command Auxiliary > Auxiliary > Annotation: click target key point, then click text location; a leader line connects them. Clicking only once in empty space creates an annotation without line. In the workdesk the Z position may be set while placing or changed with Move.
**Acceptance:** Create one with and one without a leader line.

### HWS-022 Auxiliary pins `[later]`
**Shall:** Seized Schematic shall provide auxiliary pins to terminate unconnected wires.
**Details:**
- Non-electrical, excluded from bill of materials; allows wires to be placed before real connectors exist; wires can later be moved to real pins with Reconnect.
- Virtual auxiliary pins can exist inside grouped pins, ribbon grouped pins and special components, e.g. to park spare cable wires; wires on them do not raise the unconnected-wires task warning.
- Placed freely by click; repeat with space bar.
**Acceptance:** End a wire on an auxiliary pin and verify no unconnected-wire task appears.

### HWS-023 Control points `[later]`
**Shall:** Seized Schematic shall let users add control points onto routable objects.
**Details:**
- Virtual; placed on bundles (also protected), twists, cables, wires, cable trays; only shapes the object; auto-deleted when the owner is routed through something.
- Add anywhere by left-click; repeatable.
- Workdesk offset mode: click an existing control point (or special component), pick the side, type a Distance and Enter; same segment/component restrictions as HWS-008.
**Acceptance:** Add a control point 40 mm along a bundle segment from an existing one.

### HWS-024 Bundles `[later]`
**Shall:** Seized Schematic shall provide bundles as virtual groupings that define the path of the wires inside.
**Details:**
- Not physical; excluded from bill of materials. Contents allowed per the containment table; may be pulled through other bundles and leading parts. Ties, labels and surface protections can be placed on them.
- Interpolation spline/rounded corners as in path model.
- Empty bundle outside diameter is editable in General; with content the diameter is recalculated automatically using the algorithm chosen in settings; default colour also in settings (workspace/workdesk sections).
- Workspace sequence: Auxiliary > Prototypes > Bundle; click first point or type diameter and coordinates; further points (leading part end points and clip points can serve as intermediates); Path diameter and Interpolation (and Bending radius for rounded corners) adjustable in the command bar while placing; finish by Finish or right-click.
- Workdesk: grid snap, coordinate switches, active dimensions after finishing; bending radius shown at each control point and editable individually or for a multi-selection of points.
**Acceptance:** Pull two wires through an empty bundle and verify its diameter updates automatically.

### HWS-025 Twists `[later]`
**Shall:** Seized Schematic shall provide twists that group at least two wires and consume extra wire length.
**Details:**
- Virtual, not in bill of materials; invalid with fewer than two objects. Can be pulled through other twists, bundles and leading parts; can contain twists, bundles, cables, wires.
- *Twist factor* (1 = no effect): multiplies the wire length that fits in a given twist length (10 cm twist holds 10 cm at 1, 12 cm at 1.2, 30 cm at 3).
- Interpolation as above; routing similar to bundles but fully automatic commands such as "auto route all unrouted wires" do not route through twists.
- Empty twist diameter editable; non-empty recalculated; default colour, default diameter and calculation algorithm in settings.
- Placement as bundles (Auxiliary > Prototypes > Twist) including command-bar Path diameter, Interpolation, Bending radius, workdesk behaviour and active dimensions.
**Acceptance:** A twist with factor 1.2 and 10 cm length accommodates 12 cm of wire.

### HWS-026 Cable trays `[later]`
**Shall:** Seized Schematic shall provide cable trays as virtual routing carriers with fill monitoring.
**Details:**
- Virtual, excluded from bill of materials. Width, height and bending radius in properties; path is straight between points and bends with the radius at interior points. Dimensions are chosen at placement and are never auto-resized when conductors are routed.
- Segment *Length* property; tooltip on hover shows segment name and length. *Currently filled* = total cross-section of routed cables divided by tray cross-section; may read below 100% even if cables overflow.
- Opacity can be reduced or the tray hidden to inspect routing (e.g. bending radius violations).
- Unrouting a conductor recalculates positions of the rest to optimise space, also when switching between electrical options that each contain different conductors.
- Tray has top and bottom; conductors are placed from the top. Up direction taken from the settings axis (workspace/workdesk/cablespace) or from the supporting surface when the Surface design aid is used; later changes of the setting do not rotate existing trays.
- Two placement modes, switchable after the first point: horizontal (points parallel to the XY plane unless up axis differs) and vertical (points in the plane perpendicular to horizontal, defined by last two horizontal points). After vertical to horizontal, one extra point levels the curve; axes then unlock.
- Moving a control point along Z can drag a whole section if neighbours are not aligned; Edit > Alignment > Straighten path aligns them.
- Junctions: placing a start/end point on an existing tray splits it into two and creates a junction part that belongs to none of the three trays; junction height matches the tallest tray, widths may differ; its size is changed indirectly through control points on the connected trays; no Length property on junctions; no Routing direction on junctions.
- Split command on a control point makes two trays joined by a junction; deleting the junction leaves the trays.
- *Routing direction* (Advanced; eight choices) controls layout of routed objects as seen from the first control point with tray facing up; not carried over to segments joined by a junction.
- Command bar: width, height, bending radius, angle for next point, lock axis, switch to vertical mode; workdesk: grid snap, active dimensions.
- Related behaviours: unrouting, manual and automatic routing, tasks (empty tray check, diameter check).
**Acceptance:** Place a tray, start a second tray on it, and check three trays/one junction result and that the junction height equals the taller tray.

### HWS-027 Cable ducts `[later]`
**Shall:** Seized Schematic shall provide cable ducts for routing in cabinets and machinery.
**Details:**
- Straight segments of predefined length, solid or with breakable fingers; placed as library parts or rapid prototypes (Place > Organizers > Cable duct; Auxiliary > Prototypes > Cable duct). Height/width of library ducts cannot be changed in the document, only in the library. No auto-resize with routed content.
- Segment *Length* and hover tooltip as for trays. *Minimum fill ratio* and *Maximum fill ratio* give fill at the point where fewest and most conductors meet; computed from summed conductor cross-section over duct cross-section; spacing between conductors is ignored.
- Variant properties: *Slot width* (gap between fingers), *Finger pitch* (centre distance of neighbouring slots), *Finger width*, *Solid (no fingers)* checkbox (conductors enter only at ends), *Show slots* checkbox (slots shown only when the object is not selected or highlighted; permanently highlighted models never show slots).
- Opacity/hide for inspection; unrouting recalculates remaining conductors, also across electrical options.
- Top/bottom orientation; up-direction axis from application 3D document settings or from the surface (Surface design aid); applies only to ducts placed afterwards.
- Move on either control point changes length; Rotate rotates; Move on the body shifts the whole duct.
- Connected ducts: when two ducts lie close, auto-routing a conductor between pins near their ends connects them. "Close" = end point within the average of duct width and height plus 5 cm of the first duct's axis. Placing the second duct using the Surface design aid also enables connection. Auto routing prefers ducts aligned with the pin coordinate system Y axis.
- Placement: first point by click or typed coordinates; axis lock after the first point; second point; space bar repeats. Workdesk: grid snap, active dimensions beside the duct.
**Acceptance:** Place two ducts end to end, auto route a conductor across them and check they are marked connected.

### HWS-028 Surface protection (general placement) `[later]`
**Shall:** Seized Schematic shall place surface protections (source objects) on bundles (target objects).
**Details:**
- Types: surface protection proper, looms, wrap tapes, flexible tubing, braided sleeves, shrink tubing.
- One protection can span two or more connected bundles using Stretch surface protection / Shrink surface protection. It is placed automatically between two end points or manually between any control or end points of the targets, either on an existing bundle or free in space (other protections can then be led through it; it is then created together with a bundle).
- Workspace (Place > Surface protections > type): choose part; in properties choose *Free* (snap to bundles/protections, their control points, leading part end points, clip points) or *Surface* (place on a surface with a surface offset; no snapping to objects) or select a bundle; typed coordinates plus OK add control points; Backspace; right-click finishes.
- Workdesk: coordinate system switches, grid snap, dimensions shown per command-bar settings, Path diameter and Bending radius changeable while placing, Finish or right-click, active dimensions inserted, bending radius per control point editable individually or in bulk.
**Acceptance:** Stretch one loom over two connected bundles and verify one object spans both.

### HWS-029 Surface protection types (loom, wrap tape, braided sleeve, flexible tubing) `[later]`
**Shall:** Seized Schematic shall model loom, wrap tape, braided sleeve and flexible tubing as surface protection types with type-specific checks.
**Details:**
- Loom: generic covering of a bundle; wrap tape: protective tape; braided sleeve: knitted protection; flexible tubing: corrugated plastic tubing (abrasion, puncture, vibration, friction, heat, weather and fluid protection).
- Flexible tubing diameter check uses Inside diameter, Fill ratio and *Currently filled* = routed object diameter divided by (inside diameter times fill ratio); example: 10 mm inside, 100% ratio: 7 mm object gives 70%, 12 mm gives 120%.
**Acceptance:** Route a 12 mm object through 10 mm tubing at 100% fill and see 120%.

### HWS-030 Shrink tubing and non-graphical shrink tubing `[later]`
**Shall:** Seized Schematic shall support shrink tubing as graphical bundle protection and as a non-graphical part on connectable objects and special components.
**Details:**
- Placement same as other protections.
- Non-graphical: attach to connectable objects or special components; shown in 2D in cable drawing, centred on the connection point. Properties: *Length* (total), *Overlapping component* (on: tubing covers the component; off: tucked inside), *Outer overlap length* (covering wires, measured from connection point away from the component), *Inner overlap length* (covering component, towards it).
- Nailboard: not drawn but its properties may be used by decorations of its host. Cable drawing: drawn; appearance configurable in the cable drawing display settings (shrink tubing overlap); drawn inner and outer overlap lengths are capped at 20 mm.
**Acceptance:** A 30 mm inner overlap is drawn as 20 mm in the cable drawing.

### HWS-031 Boxes (device boxes and PLC boxes) `[later]`
**Shall:** Seized Schematic shall provide boxes to group parts into logical units.
**Details:**
- Two variants: device box and PLC box (the latter mainly for PLCs and their connection points). Used mostly with schematic-linked projects but also standalone.
- In the tree: nodes under Connectable objects; members listed flat under the box, not grouped by type.
- An object belongs to at most one box unless the boxes are nested. Boxes may be nested (child box selected first, parent selected in the target step); unlimited depth technically, two levels recommended.
- Create: Group > Box > Device box / PLC box creates an empty box; boxes can also come in through the integration hub.
- Add: select objects, Group > Box > Add to, choose box in tree (automatic if only one box), OK. Allowed: any connectable object, special components, assemblies, parts. Added objects move from their original tree node to the box node.
- Main part: Group > Box > Main part; choose in navigator a part from categories connectable objects; splice/fuse/light/capacitor/resistor; assemblies/devices; parts/connector housings/backshells/hook-ups/lock systems; place it; it represents the box in 3D and sits under the box node. When imported from a schematic, boxes may carry part numbers; a box inherits its main part's part number.
- Remove: Group > Box > Remove from; objects stay in the document; children of the selected parts leave the box too.
- Move/rotate: select box in tree and use Move or Rotate; all members transform.
- Delete (Del or context Delete): main part is deleted, members stay and return to their category nodes; members of a deleted nested box do not move to its parent box.
- Copy/paste/import of a box between documents, projects or running instances uses complex entities.
- Synchronisation from the integration hub: box type is recognised only if the main part is found in the connected library, else imported as undefined part and the part number is ignored by the filter; in the hub a box with a part number in its property tags has a main part; the main part has no own hub node. Structured view has a *Flatten substructures* toggle. Filters can use box type or main-part type.
**Acceptance:** Delete a device box with three members; members remain, return to their categories, and the main part is gone.

### HWS-032 Wire harness grouping `[later]`
**Shall:** Seized Schematic shall let users group objects into named wire harnesses, with automatic or manual propagation.
**Details:**
- A wire harness is a branching arrangement of wires and cables (tied or sheathed); most components can belong. Also used to view subsets separately in the nailboard (e.g. separate connections between several connectors in different harnesses).
- New harness names follow the name template in the document settings (3D documents, name templates, advanced).
- Create via Group > Wire harness > Create (appears in tree); assign an object via the Wire harness drop-down in the General section of its properties.
- Setting *Auto propagate wire harness affiliation* (workspace and workdesk automatisms; default on): adding an object adds everything connected to it; off: only the selected object.
- *Wire harness separator* (Advanced property of some objects) stops propagation, e.g. a PLC joining two harnesses.
- Manual propagation: assign an object, then Group > Wire harness > Propagate spreads the value to all connected objects.
- Deleting a harness in the tree (Del) removes it from all objects.
- Move/rotate whole harness: Edit > Manipulate > Move/Rotate, objects chosen before or after; around the bounding box of the whole harness; global coordinates only (local only for a one-object harness); several harnesses at once; no scaling; no positional/rotational coordinates; command bar offers Global/Local coordinate system, Position value entry (repeatable), axis-handle dragging, Cancel to end.
- Bend path segment (workdesk): select a control point as base, select a neighbouring control point, a local radial grid appears, drag to rotate the path in grid-snapped steps; Cancel/Esc ends.
**Acceptance:** With auto propagate on, assign one connector to a harness and see all connected wires included; mark the PLC separator and see propagation stop.

### HWS-033 Cable units `[later]`
**Shall:** Seized Schematic shall provide cable units as groupings of wires, cables, ties, labels etc. that drive cable drawings.
**Details:**
- Not a physical object (not in bill of materials). Created below the Wire harnesses / cable units tree node. Selected unit shows in properties: Part number, ERP number, Name, Description, free properties. Quantity of units depends only on part number.
- Properties panel has a hierarchical content tree whose structure depends on the order objects were added (a cable routed through a bundle added to the unit appears under the bundle).
- Each object belongs to at most one cable unit.
- Create: Group > Cable unit > Create; select objects (Ctrl for multiple) and *Add to cable unit*; related objects appear in the command bar content (for a cable: connected connectable objects, labels, ties, protections it runs through); checkboxes include/exclude; Remove from cable unit; Select/Deselect all; OK. An empty unit is made by OK with no selection.
- Add to existing: context command *Add to cable unit*; direct if only one unit and one candidate, else choose unit; command bar opens if more than one candidate.
- Modify: context on unit in the tree (*Modify cable unit*) or in the content area (*Add to cable unit*); add, toggle, remove, check/uncheck all; OK.
- Remove: context *Remove from cable unit* on objects in view or on items in the content list; removing a bundle keeps the cable in the unit as a top-level item.
- Automatic creation: Group > Cable unit > Generate opens *Automatic cable unit creation*; pick cables, optionally tick connected object types to include; OK creates one unit per selected cable.
**UI:** Command bar with content list, checkboxes, Add/Remove buttons; Automatic cable unit creation dialog.
**Acceptance:** Generate units for three cables and obtain three units; an object cannot be added to a second unit.

### HWS-034 Complex entities `[later]`
**Shall:** Seized Schematic shall provide complex entities as reusable, transferable groups of harness objects.
**Details:**
- Purpose: reuse an existing harness design in the same or another project. Created by Copy/Paste or Group > Complex entity > Create; tree node under Complex entities; member objects also appear under their normal category nodes.
- Naming: after the source document, after the first added object, or "Complex entity:x" with a running index.
- Create with objects: in command bar add selection (preselected objects appear immediately); mandatory dependencies are added (e.g. selecting a cable requires the connectors it is connected to); OK; result is placed on the original objects' coordinates, so it may need moving. Create empty: OK with nothing selected.
- Add: Group > Complex entity > Add to, choose entity; if relationships exist a dialog lists related objects to choose, some mandatory.
- Remove: Group > Complex entity > Remove from; objects stay in the document; objects related to the removed ones leave too.
- Copy/paste (Edit > Clipboard): between workspaces, workdesks, workdesk to workspace, cablespaces, within one document, between documents of one project, or across projects; mandatory objects added automatically with no prompt. Workspace entities can go to workspaces; workdesk entities to workdesks and workspaces; also into another running application instance.
- Import / Export (Group > Complex entity): file dialog; dedicated file format with its own extension.
- Move/rotate as a whole; delete (Del or context) removes only the entity, not its objects.
**Acceptance:** Copy a cable-with-connectors entity into another project and verify connectors arrive automatically.

### HWS-035 Terminal strips `[later]`
**Shall:** Seized Schematic shall group terminals into non-graphical terminal strips.
**Details:**
- Group > Terminal strip > Create; Add to (automatic if one strip exists, else pick in tree); Remove from via context or ribbon. Member terminals move/rotate with the strip and partly inherit its name.
- Strip position is taken from the first terminal assigned and does not change when more are added. Moving/rotating the strip uses its position as common pivot. *Move to center* in strip properties recomputes the position as the centre of all members; terminals can also be repositioned individually.
- Each member has *Terminal device position* giving its place along the strip; must be unique within the strip.
- Imported strips from the schematic module: accessory positions may depend on part sorting in strip properties (alignable accessories).
- Terminal strip accessories: all parts with 3D graphics except paths can be graphic; *Place all* on a strip places and aligns all strip and terminal accessories; accessories live under the strip node.
**Acceptance:** Add a terminal at device position 2 twice and see the uniqueness task.

### HWS-036 Active dimensions `[later]`
**Shall:** Seized Schematic shall provide editable active dimensions in the workdesk.
**Details:**
- One per section (between neighbouring control points) of wires, cables, ribbon cables (also rapid prototypes), bundles and surface protections.
- Delete via context or Del; *Regenerate* (Advanced section, with object selected) re-adds missing ones.
- Properties: *Anchor point* (Left/Right anchor buttons choose which neighbouring control point stays fixed while length changes), *Segment length* (path segment length), *Distance* (straight distance between control points), *Flipped* checkbox (other side), *Additional space* (offset from the object). Segment length and distance are editable depending on the workdesk active-dimension settings or the properties of the Active dimensions tree node.
**Acceptance:** Edit a segment length with the left anchor set and see the right neighbour move.

### HWS-037 Tasks list: framework `[later]`
**Shall:** Seized Schematic shall provide a Tasks panel that checks the 3D document and lists issues and reminders.
**Details:**
- Docked right by default; *Perform task processing* checks the document. User-defined tasks can be added (saved with the document; resolved ones are greyed and struck through).
- Filters: predefined drop-down; Task manager dialog to add, edit, delete, export and import filter configurations (dedicated export file format); configuration also by ticking task types.
- Resolve: per-task *Resolve task* button or context item; *Resolve all tasks* via panel header or context menu; *Resolve selected tasks* via multiselect. Multi-resolve unsupported for tasks needing user interaction, plugin tasks, rapid prototype tasks; button colour blue marks multi-resolve capability; selection mixing supported and unsupported disables Resolve selected. Failures show an error prompt, once per distinct error.
**Acceptance:** Select a mix of resolvable and interactive tasks and confirm Resolve selected is disabled.

### HWS-038 Tasks: geometry and routing checks `[later]`
**Shall:** Seized Schematic shall implement the geometric and routing consistency tasks.
**Details:**
- *Bending radii check*: minimum bending radius of wires, cables, empty cables and bundles carrying them is not undercut.
- *Diameter check*: configured diameter limits of empty cables, leading parts, cable trays (overflow), ducts, clips, grommets, looms, braided sleeves, flexible tubing, shrink tubing.
- *Surface protection check*: warn if a protection is disconnected.
- *Empty bundles*: no wire/cable and no protection inside.
- *Non-routed wire found*: wire not in a bundle or leading part; manual fix only.
- *Wire harness collisions*: wires, cables and bundles hitting mechanical parts or connectable object graphics; double-click zooms; ignored if one party is hidden.
- *Incorrect twist* (fewer than two wires; resolving deletes the twist), *Empty cable tray check*, *Empty cable duct check*.
- *Electrical class check*: class set in the Routing section for bundles, wires, cables, empty cables must be consistent between container and contents, honouring allow/deny lists.
- *Separation code check*: consistency of the separation code among objects routed through a bundle; only non-empty codes are checked; bundle itself excluded.
**Acceptance:** Route a wire with minimum radius 20 mm around a 10 mm bend and see a bending radius task.

### HWS-039 Tasks: connection, attached-part and length checks `[later]`
**Shall:** Seized Schematic shall implement tasks for connections, attached parts, stripping and fixed lengths.
**Details:**
- *Unconnected wires*: all virtual pins must map to a wire; warning if a wire is on a grouped pin/special component without specific pin mapping.
- *Latent wire*: inactive wires of cables/empty cables; resolving prompts for pins.
- *Wire does not fit to cavity*: compares wire to the connectable object or special component cavity size; manual resolve; skipped if cavity size is zero/unset, or if a wire terminal is on the wire end (then the attached parts' size task applies).
- *Missing attached parts*: cavity plugs, cavity seals, wire terminals, multiple seals flagged "required" (library or document) but absent.
- *Redundant attached parts*: sizes of plugs vs cavity, seals vs cavity and wire outside diameter, terminals vs wire cross-section and outside diameter; if the terminal's insulation crimp is not required, only cross-section is checked.
- *Attached parts' size*: general fit of terminals on wires and plugs in cavities.
- *Stripping length check*: stripping length must fit between pin and the end point; terminal-required stripping must match; parent protection versus child (e.g. insulation vs shield) must be consistent; auto-resolve sets recommended values or parent from children; wires without insulation are skipped.
- *Fixed length check*: cable/empty cable length vs Fixed lengths property; path with fixed length applied must meet it within tolerance; also searches cables in the same *Family* (identical family string) for a shorter/longer variant and substitutes it on resolve (opens part browser if none); example: 10 m cable reaching 6 m is replaced by a 7 m cable; a cable reaching 10 m with fixed 8 m suggests the 10 m variant.
- *Missing objects*: objects named in text imported via the import connectable object names / connectable objects / wires wizards are absent.
**Acceptance:** Resolve a fixed-length task and see the 10 m cable swapped for the 7 m family member.

### HWS-040 Tasks: grouping, library and rapid-prototype checks `[later]`
**Shall:** Seized Schematic shall implement tasks for naming, grouping validity, library status and rapid-prototype parts.
**Details:**
- *Ambiguous names*: duplicate names within one tree node; pins, control points and sub-parts exempt.
- *Wire harness ID check*: objects without a harness ID.
- *Unused wire harnesses* ("Wire harness is not used") and *Unused cable units* ("Cable unit is not used"): double-click selects in tree; resolving deletes.
- *Cable unit is not valid*: checked on every save and on demand; invalid units are not offered in the cable drawing wizard. Messages: stand-alone part without wires/cables; main segment in a loop (main segment = bundle/segment/cable without connectors; preference order: most contained objects, largest outside diameter, longest; fallback to any usable one); required items missing (paths routed into a protection/bundle in the unit not assigned to the unit; top bundle and contents must share a unit; the topmost of nested bundles needn't be assigned). Double-click highlights and zooms.
- *Terminal strip check*: terminal device position missing or duplicated; terminal designation missing or duplicated.
- *Pin function definition check*: messages when within one function definition plug designations, contact/coil indices (relays/contactors), levels (terminals), or terminal/pin designations differ, or when terminal designations differ across function definitions at the same level.
- *Obsolete parts*, *Check for highest library version* (newer exists), *Different versions of the same part* (several versions of one part in the document), *Imported 3D model version check* (newer geometry at original import directory).
- *Rapid prototype part in use*: resolve opens the navigator to replace; replaceable: connectable objects, ribbon connectable objects, splices, wires; not replaceable: cables, ribbon cables.
**Acceptance:** Save a document containing a cable unit with an unrouted-in cable and see "invalid" and exclusion from the cable drawing wizard.

### HWS-041 Data exchange hub: sources, import and update `[later]`
**Shall:** Seized Schematic shall provide an integration hub panel that loads schematic or panel layout project data and drives placement into the 3D document.
**Details:**
- Layout: Project section (Update button, source path, Import project button which becomes Manage sources once loaded, drop-down); Filter options (filter toggle, named filter selection, Filter editor button); tree area (Refresh, quick-sort/text filter, Expand/Collapse all, Additional settings).
- Import: Import project -> set properties -> Next -> data filter step (choose sources) -> Finish. A progress bar shows; the application is unresponsive during import. Update reloads the same source; source changes become visible only after reload. A new project requires Disconnect (drop-down of Manage sources) first.
- Manage sources dialog: reselect sources. *Include direct connections* may show nothing unless *Include objects not assigned to a wire harness or cable unit* is on or the harness of that connection is among sources. *Include existing objects not in project data* admits "added objects" (made in the harness module) that: belong to a source harness/unit; or have no group and the unassigned option is on; or belong to an added group; or are an added group; and are of a hub-supported type (e.g. a leading part is not listed). Added objects use a blue-plus category icon.
- Added-object display rules: graphically placed leading parts, protections, ties, labels assigned to both a harness and a unit show as harness accessories (ties/labels on protections); unassigned ones go under "Others"; accessories on wire/cable shield ends sit under their wire/cable, including labels on cables and wires.
- Hub settings include *Auto place connections* and property-tag schemes.
**Acceptance:** Load a project, change it externally, press Update, and see the new items; Include existing objects shows an added connector with a plus icon.

### HWS-042 Data exchange hub: filters `[later]`
**Shall:** Seized Schematic shall support named filters over hub items.
**Details:**
- Filter toggle; the field shows "Not activated" when off. Filter editor to view predefined, create and manage filters.
- Hub-specific criteria: *State* (Ready to place; Placed; Prerequisite missing; Part mismatch; Position mismatch; Connection mismatch; Deleted in source project; Added object), *Wire harness*, *Cable unit* (group name, empty if none), *Layout space* (source layout space name from the schematic module).
- Predefined filters are project-based and deletable; new projects start with defaults. A blank "New filter (not saved)" is document-based; it persists only after Save in the editor.
- Expression editing: And/Or operators, conditions (property, operator such as Is not blank / Is, value). Example filter: harness not blank Or type is wire harness.
**Acceptance:** Build the example filter and see only harness members.

### HWS-043 Data exchange hub: tree view, actions and states `[later]`
**Shall:** Seized Schematic shall present hub items with state-coded display and per-item actions.
**Details:**
- Columns: Hierarchy action, Item action, Items, Property tags, Place setting. Views: Category (like main tree), Structured (like schematic module's navigator; Flatten substructures toggle), List (flat; *Group under source* option groups by harness/unit). Customize columns (drag to hide, except Items), Reset columns, Auto fit columns. Keyboard: arrows, PageUp/Down, + / - expand/collapse, Ctrl/Shift multiselect.
- Item text is the full device tag; terminal device position appears in square brackets.
- Item actions: Place all (main object plus sub-objects; for a cable places connectors too); Place (single object; a cable alone places without connectors; accessories only after their parent; cavity seals only after connector wires are placed); Reposition (position mismatch); Replace (part mismatch; opens navigator if no automatic replacement or for rapid prototypes; prefabricated cable members cannot be replaced individually, delete and re-place); Reconnect (connection mismatch; retains the full device tag when objects are replaced); Delete (deleted in source); Reset nesting; Assign wire harness; Assign cable unit.
- Context menu: Synchronize selection (select in main tree), Exclude / Include (excluded items greyed incl. sub-items; accessories individually), Mark for deletion / Unmark (unplaced parts; sets the marked flag in the schematic on export; sub-items follow), Zoom to, Expand/Collapse all, Copy text.
- State styling: black default (unplaced); grey placed; grey italic strikethrough excluded; red strikethrough marked for deletion; yellow (with warning icon for deleted-in-source) for deleted in source, part, connection, position, nesting, wire harness, cable unit mismatch.
- Property tags: formula-based tags, schemes chosen under Additional settings > Scheme (re-select to switch off); predefined project-based schemes; overflow shows a grey ellipsis tag with full list; click a tag copies its text.
- Placement settings icons: non-graphical accessory, graphical accessory (default where possible), library part, rapid prototype; changeable even for placed items but applied only on next placement; accessories need the parent placed.
**Acceptance:** Change a source part number, Update, see yellow Replace state and execute it.

### HWS-044 Licensing of schematic and panel data exchange `[later]`
**Shall:** Seized Schematic shall define which installation and license conditions allow direct project import.
**Details:**
- Direct import from the schematic or panel layout project requires both applications installed on one machine; importing 3D macro/geometry from a layout space does not need an additional extension license when the harness module, cable module, schematic module or panel module is licensed. A file-based harness exchange import needs no schematic license and no co-installation.
- A license type and version are chosen in the import wizard; a Select license dialog may appear (depending on a mode setting); the license is locked for the session of the component library application until restart; "always use selected license" skips the prompt.
**Acceptance:** Import via exchange file on a machine without the schematic module and succeed without a license prompt.

### HWS-045 Schematic data mapping: product groups `[later]`
**Shall:** Seized Schematic shall map schematic product groups to harness object categories on import.
**Details:**
- Direction: bidirectional exchange; the mapping applies to parts first created in master data. Some groups cannot be created in master data and must be created in the harness module first.
- Electrical mapping: undefined/general/electrically-operated mechanical devices/special items/miscellaneous -> connectable object; relays and contactors (general, contactors, auxiliary blocks) -> relay/contactor; terminals -> terminal; terminal accessories (mounting rail, end clamp, labels, cross-connector, rails, cover, terminator, partition, plug housing/accessories, test accessories, switching lock/jumper, attachment nut) -> part; terminal tools and plug tools and measuring instruments -> tool; plugs (undefined, general, terminal, male/female/contact insert) -> connector, with plug accessories as parts; crimp contact -> wire terminal; converters, protection devices (ground-fault, motor overload, safety switch, circuit breaker, overload) -> protection device, safety fuse -> fuse; semiconductors; signal devices (display, lamp, recorder, acoustic) -> signal device; motors; resistors; sensors/switches/pushbuttons (analog, digital, limit, level, light barrier, proximity, switch) -> sensor, switch, pushbutton; transformers; modulators; capacitors; logic items; voltage sources/generators; inductors; amplifiers/controllers; power switchgear; terminators/filters; transmission paths; PLC (including card types) -> PLC; cables (general, prefabricated) -> cable, ribbon cables -> ribbon cable; field distribution devices; connections -> wire; mounting panels -> part; heater, light, rectifier, brake, coupling, valve each to its own type; connection splicer/line connector -> splice.
- Mechanical mapping: all mechanics groups (housing, housing accessories, busbars, enclosure, 19-inch technology) -> part; lock systems -> lock system; routing accessories: clamp -> leading part, tie -> cable tie, protection -> surface protection; hook-up -> hook-up.
- Anything undefined fully -> unsupported part.
**Acceptance:** Import a project with a circuit breaker and a cable clamp and obtain a protection device and a leading part.

### HWS-046 Schematic data exchange rules and properties `[later]`
**Shall:** Seized Schematic shall synchronise identity, naming, lengths, harness data, terminal strips, boxes and deletion marks with the schematic module.
**Details:**
- Direct (API-style) import carries more data than file-based exchange: with the file, e.g., a PLC placed on an overview page does not transfer its part number, some connections may be missing, and unplaced connection points lack the function text property.
- *Export to schematic* flag: off by default for parts placed from the library and for harnesses; on for everything placed from the hub or imported. Library-placed parts lack a full device tag; naming such a part with the schematic's full device tag makes the hub recognise it as placed and assign the tag. Full device tag, displayed device tag and function text are filled automatically for hub-placed parts; function text is taken from the automatic function text, falling back to the common function text if empty. Flag is user-switchable.
- Wire naming order: connection point designations, else connection colour/number, else full device tag.
- Lengths of wires, cables, shields and surface protections synchronise to the schematic module (shown inside the objects; protection lengths in the harness definition properties). The tree's bundle name goes to the connection's bundle property.
- Wire harnesses sync both ways: the export flag of a harness propagates to its members; schematic-created harnesses have it on; the harness tree name goes into the harness name / bundle group properties; part number and description sync both ways.
- Terminal strips: imported when terminals are placed in a line or share a displayed device tag (no strip definition needed). Terminal designation may be edited; level should not; connection point designation edits do not flow back.
- Device boxes: single device without box part number -> device's part number; single device with box part number -> box's; several devices -> all devices' part numbers.
- Mark for deletion syncs both ways; may be set on unplaced parts; accessories (seals, plugs, terminals, leading parts, protections) may be marked individually and then are not synchronised or are removed from the schematic project. Parts marked in the schematic and already placed offer Delete (only when all functions under it are marked); unplaced marked parts are deleted directly from the hub.
- Read-only *schematic platform properties* tab: Reload (choose project file) fills values; Add / Delete rows; Restore default; Disconnect removes the properties everywhere. They can be used in formula editors for display configurations, in 2D documents and in drawing headers in the library.
**Acceptance:** Place a library part, rename it to a schematic full device tag, and see it marked placed in the hub.

### HWS-047 Importing schematic data into workspace/workdesk `[later]`
**Shall:** Seized Schematic shall provide a wizard that imports wire harness and cable unit data from a schematic project or a harness exchange file.
**Details:**
- The exchange file is produced by the schematic module's wire harness data export. All imported objects have the export flag on.
- Wizard (platform-integration ribbon group of the workspace/workdesk): choose project or exchange file; *Use rapid prototype parts* (parts with no master data part number); *Include single-line devices*; licence type; Next; licence dialog; Data filter: All wire harnesses / cable units or individual selection; *Include objects not assigned to a wire harness or cable unit*; *Include direct connections* (imported as wires); Finish.
- Importing a different exchange file after parts were placed: parts not in the original source get Delete or Replace (same name) buttons; unplaced ones are removed directly.
- With *Auto place connections* and suitable connectable objects placed, wires and cables place automatically (shielded cables and shields excepted: placed manually). Cable end points are placed at a configured distance (settings, control points node) from the connectable objects, facing along pins in the workspace and toward the opposite object in the workdesk.
- Place cable with all components: button within the cable (available once both objects exist); wires connect automatically irrespective of the auto setting; shielded cables must be placed manually, after which wires are placed (shield need not be visible). Place empty cable: possible before objects exist; wires connect later if auto-place is on. If a component is connected to a different grouped/connection pin than in the source, wires are deactivated.
- Rapid prototype placement from the import panel: library parts can be switched to rapid prototype (connectors, connectable objects, terminals, cables, wires); if part not in library the navigator opens; ribbon variants via *Ribbon connectable object* / *Place rapid prototype ribbon cable*. A cable once placed as ribbon stays flagged ribbon until the project is reloaded.
**Acceptance:** Import with auto place on, place both connectors and see wires appear at the configured end-point distance.

### HWS-048 Accessory exchange with the schematic module `[later]`
**Shall:** Seized Schematic shall exchange accessories attached to harnesses, terminal strips, devices and pins.
**Details:**
- Graphical accessories retain a master/slave relation: moving the parent moves them; moving the accessory leaves the parent. Parent placed first, then accessory.
- Part allocation: second and later rows are accessories irrespective of Main part/Accessories flag; for wires and cable wires the flag must be Accessories. If a first row has a part number but allocation Accessories, the number is not synchronised and the part is a rapid prototype. On export back, rows two and further become Accessories except wire terminals on connections, which keep source/target allocation.
- Cavity seals and plugs: pin accessories (part number with Accessories allocation); also appear in the schematic's harness navigator below device and pin when the harness is synced; two-way.
- Wire terminals: on wire end 1 become "Part (source)", end 2 "Part (target)"; shown in harness navigator; two-way.
- Library part accessories: all parts with 3D graphics except paths and graphical wire terminals may be graphical; graphical and non-graphical live under parent; deleting the parent deletes both; non-graphical accessories of pins, cables, cable wires, wires are placed automatically with the part.
- Harness accessories (protections, leading parts, ties, labels) appear in their own categories, not under the harness node; membership is visible via property tags or General tab. Cable unit accessories: non-graphical only, same display rule.
- Terminal strip accessories: see HWS-035. Device box accessories sync from the contained devices.
- Default graphical placement for objects eligible; eligible accessory kinds: harness/cable unit: protections, labels, ties, ducts, backshells, connector housings, hook-ups, lock systems; connectable objects: connectable objects, special components, parts, leading parts; cables/wires: label. Schematic imports prompt for labels one by one after auto placement (each only on its cable/wire); panel layout imports leave labels unplaced.
**Acceptance:** Move a graphical accessory and confirm the parent stays; delete parent and both accessory kinds disappear.

### HWS-049 Export to the schematic module `[later]`
**Shall:** Seized Schematic shall export selected 3D document data to an exchange file for the schematic module.
**Details:**
- Command in the integration ribbon group. Wizard pages: Export selection (parts table), export file properties, Results.
- Options: *Export rapid prototype parts*; *Save changes into all parts after export* (sets each part's export flag to its selection state in the first page).
- Parts table: text filter over all columns; per-column filters; Edit filter button (like hub filters); sort by header, toggle direction; drag columns to reorder/hide (Devices column fixed); Customize/Reset/Auto fit columns; greyed rows explained by tooltip; tree keyboard navigation and expand/collapse.
- Results page lists errors and the created file path (double-click copies the path). Import into the schematic is its own function.
**Acceptance:** Export with A selected and B not, with save option on; A ends with export on, B off.

### HWS-050 Round-trip plugin for harness and cable unit data `[later]`
**Shall:** Seized Schematic shall offer a plugin-based round trip of harness/cable unit data with the schematic module.
**Details:**
- Needs the harness module installed with the schematic integration option; the plugin appears in the plugin settings; both licenses are required.
- In the schematic, a ribbon button creates a new project in the harness module with a new workspace document and the data in the hub; the user places and routes conductors, saves, and a button in the schematic pulls back data so harness/cable unit data carry the conductor lengths.
- Helper script: in the schematic's connections tab, Harness name and Cable unit name groups each have Set and Remove buttons that add or remove all objects of the open document to/from a harness or cable unit.
**Acceptance:** Round trip a small project and see conductor lengths in schematic data.

### HWS-051 Panel layout data import `[later]`
**Shall:** Seized Schematic shall import 3D panel layout data into the harness workspace (one way).
**Details:**
- Scope: enclosures, mounting rails, connections, busbars, mounting panels, wire ducts, terminals and terminal strips from layout spaces. All except terminals/strips are non-native geometry; terminals/strips become native parts. Positions/rotations are taken over. Only direct project import is supported (exchange file only carries schematic data); one-way only.
- Wizard: workspace open; same start as HWS-047; Data filter has a Layout spaces tab (all or selected) beside the wire harness tab; objects of both tabs import together; options: import terminals/connectable objects/special components; automatically place them (only those found in the library) at panel layout positions; per-type object options (enclosures, ducts, busbars...). Graphical accessories not placed in the layout are not auto-placed.
- Re-import: parts added/removed in the layout are added/removed (enclosure always stays); new parts get correct relative positions even if the enclosure has moved.
- In the tree each layout space has its own node, typically with enclosures; the enclosure's Advanced section toggles visibility of enclosure parts, mounting panel, mounting rails, wire ducts, wires (non-native only), busbars.
- Constraints created: cable control points are slaves of the connectable objects they connect to (master); connectable objects are slaves of the enclosure (master).
**Acceptance:** Move the enclosure after import, re-import, and verify new terminals land in the right relative position.

### HWS-052 Rapid prototyping parts: overview and placement `[later]`
**Shall:** Seized Schematic shall support rapid prototype parts generated in the 3D document without library entries.
**Details:**
- Goal: quick partial or full models. Types: wire, cable, ribbon cable, connectable object, ribbon connectable object, special components. Available in workspace and workdesk; nailboard/cable drawing can be derived. Replaceable by a library item at any time through the Tasks panel or Replace. No entry in the Placement history panel, no bookmarks; own tree icons in all four environments; otherwise behave like library counterparts. Design aids apply to wire/cable/ribbon placement.
- Placement settings show in the command bar with a *Show before placing* checkbox; off places directly; accept via Continue or right-click; invoking via space bar places directly; edits do not change the defaults.
- Wire: cross-section, outside diameter, colour.
- Cable (Auxiliary > Prototypes > Cable): outside diameter, cable colour, number of wires (at least 1), wire cross-section, wire outside diameter, wire colour, wire name prefix; only one component (insulation plus wires); insulator diameter editable after placement; non-active wires may be added.
- Ribbon cable: width, height, colour, number of wires (>= 1), wire name prefix; wires can be added.
- Connectable object: *Ribbon connectable object* toggle; shape (Only grouped pin / Cuboid / Cylinder); size; colour; number of pins; grouped pin size (diameter); pin colour; pin name prefix. Afterwards, *Connectable object type* becomes selectable; pins can be added; relations to wires via Connections editor.
- Special components (splice, fuse, light, capacitor, resistor): size (diameter), colour, number of pins, pin name prefix; pins can be added; Connections editor.
**Acceptance:** Place a prototype cable with 4 wires, prefix "W", and replace its connector prototype with a library connector.

### HWS-053 Rapid prototyping parts: properties `[later]`
**Shall:** Seized Schematic shall expose and share editable properties of rapid prototype parts.
**Details:**
- Shared for all: weight per item (value, unit), cost per item (value, unit), minimum order quantity, lead time, temperature. With the document option *Share general properties* on, editing one placed prototype of a type changes all prototypes of that type (and defaults); newly placed prototypes start with no values.
- Editable per type: wire (name, cross-section, outside diameter, colour, min. bending radius, separation code, electrical class, imprint, wire harness); cable (name, outside diameter, min. bending radius, separation code, electrical class, wire harness); ribbon cable (name, separation code, electrical class, wire harness); connectable object (reference designator, selectable, in bill of materials, connectable object type, required wire terminal / cavity seal / cavity plug, wire harness); its grouped pins and special-component pins (name, colour, fixed extra length, cavity size, preferred coating, stripping length, in bill of materials, multiple wire terminal, pin requirements, wire harness); special components (reference designator, required terminal/seal/plug, electrical options, wire harness) plus fuse (rated current, time to respond), light (power consumption, rated current), capacitor (max. voltage, capacity), resistor (resistance, power dissipation).
- Adding wires: *Add non-active wire* button adds one latent wire; *Add wire(s)* context command asks for a number (up to 100 at once); ribbon cable *Add wire* adds one (asks for an end pin when branched). Same for pins on ribbon grouped pins and special components. Non-active wires are toggled between latent and active through the wire's context menu (the toggle item is labelled *Deactivate wire*); active/non-active wires are removed with Delete or Del.
**Acceptance:** With sharing on, change cost on one prototype splice and see it on all.
