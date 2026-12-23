# Fluid power, topology and single-line

This chapter covers three special views of a machine: hydraulic and pneumatic schematics, the routing paths of a plant, and circuit diagrams with one line per circuit.

## Basics

<a id="fluid-idea"></a>
### Fluid power schematics

On a page of the type **Fluid power schematic** you work as on an electrical one: place symbols, connect them, assign parts. What differs:

* The lines are hoses and pipes. Their data are the diameter, the pressure and the length.
* The device tags follow DIN ISO 1219-2: plant, medium, circuit and item number.
* Each part belongs to a trade: hydraulics, pneumatics, cooling, lubrication, gas or process.

A valve and its solenoid are one device. The solenoid is on the electrical page, the valve on the fluid page, and both refer to each other.

<a id="topology-idea"></a>
### Topology

A topology page shows where devices stand in the plant and the paths cables can take, for example trays. The program then finds the way of each cable and its length.

<a id="single-line-idea"></a>
### Single-line schematics

On a page of the type **Schematic single-line** one line stands for a whole circuit or cable. The same devices can appear in the multi-line schematic too. Their data exist once.

## Proceed as follows

<a id="draw-fluid"></a>
### Draw a fluid schematic

1. Create a page of the type **Fluid power schematic**.
2. Place symbols from the delivered library `Fluid_Symbol`, or a finished circuit from the macros folder `Fluid power`. Lines connect by themselves, see [connections](connections.md).
3. Enter the device tags, with the same circuit number for all devices of a circuit.
4. If a part suits several trades, the program asks for the right one.
5. {cmd:insert.cable} on a fluid page draws the line of a conduit, a piping or a hose line across the connections in it. The [filter](devices.md) **Hose lines** and its neighbours in the device navigator show only these.

The basic project `Hydraulics` shows all this: device tags after ISO 1219-2, a power unit, two cylinders and configured hose lines.

<a id="fluid-tags"></a>
<!-- help: #fluid_dt_selection -->
### Tag fluid devices after ISO 1219-2

1. In the project settings, turn on **Use trade identifier as identifier (media code)**. A new valve on a hydraulics page then gets a tag such as `H1.3`: media code, circuit number and item number.
2. In the properties of a device, **Select DT…** shows the circuits and items in use. Choose the number of an item, or click **Next** at a circuit for its next free one.
3. {cmd:tools.numbering} has a table for fluid devices: a start value and an increment for the items of each circuit.
4. {cmd:edit.edit_in_table} can show media code, circuit and item number in columns of their own.

<a id="hoses"></a>
<!-- help: Configure hose lines; Edit hose line; Hose line configurator; Format type code; Select manufacturer; Select fitting; #hose_format_element; #hose_free_properties; #hose_part_chooser -->
### Configure hose lines

1. Select hoses, or nothing for all, and choose {cmd:data.configure_hose_lines}.
2. Select rows and click **Edit…**. Choose the hose type, the manufacturer and the fittings on both sides, and enter the length.
3. **OK** writes the data and the type code to the hoses.

**Settings…** opens the hose line configurator. It holds manufacturers, hose types, fittings and which of them go together. **Format type code** says how the type code is built from the data.

<a id="topology"></a>
<!-- help: panel:Topology; Generate topology functions; Change route; #path_contents_window; Order lengths; Connection filter -->
### Route cables through the plant

1. Create a page of the type **Topology**, with a plan of the building in the background if you have one.
2. Place {cmd:insert.routing_point} at corners and branches, and connect them with {cmd:insert.routing_path}. Enter the length of each path.
3. Select devices in the device navigator and place them with {cmd:insert.topology_function}. Each gets a symbol made for the scale of the page.
4. {cmd:topology.route} finds the shortest way for each selected connection, or for all when none is selected, and stores path and length. Routed connections are drawn along their paths, the others as direct lines.
5. For another floor, place {cmd:insert.partial_routing_path_up} on a routing point, then {cmd:insert.partial_routing_path_down} on the point of the other floor. The two belong together, and cables pass from one to the other.

* {cmd:data.topology_navigator} lists paths, points and targets. **Cables / connections…** shows what lies in a path.
* {cmd:topology.change_route} moves cables to another path. With the mouse, drag the middle of a path onto another path.
* **Connection filter…** in the context menu of a path chooses which connections may use it. The project settings hold the list of values. **Connection filter off** lets all pass without losing the choice.
* {cmd:insert.structure_routing_point} places a point that stands for a whole location, for example a cabinet. **Generate topology functions…** in its context menu in the navigator joins the devices of that location to it. With **Place the generated functions automatically** they are put in columns beside the point.
* To place a topology symbol before you know the device, load the library made for the page's scale with {cmd:master.symbol_libraries}: `Topology_1`, `Topology_20`, `Topology_50` or `Topology_100`. The insert center then offers its symbols. A cable line drawn on a topology page is a topology cable.
* **Order lengths…** adds up what you must order, in the lengths the supplier delivers. A summarized parts list can show the same quantities.

<a id="single-line"></a>
### Work with single-line schematics

1. Create a page of the type **Schematic single-line** and place symbols from the delivered library `IEC_single_line`.
2. Give a symbol the tag of an existing device. Both representations are then the same device.
3. {cmd:edit.swap_representation} exchanges a symbol for its counterpart. {cmd:data.sync_representations} makes the data equal.

The page decides which form a symbol gets: the insert center and the symbol selection take the single-line one here, and the multi-line one on multi-line pages. To take the other one all the same, choose the tile beside it.

A single-line terminal stands for one terminal or for the whole strip: see **Stands for** in its properties.

<a id="single-line-connections"></a>
<!-- help: #interconnect_insulation -->
### Say what a single line contains

1. Place a {cmd:insert.connection_definition_point} on the line and open its properties.
2. On the tab **Interconnect devices**, mark connection points of the device on the left and of the one on the right, and click **Generate connections**. Each pair is a multi-line connection with its own designation and colour.
3. Enter a **Cable DT** and choose the **Cable type** to put them into a cable. The dialog says how many conductors are free.

{cmd:data.interconnect_devices} does the same between any two devices, without a line. The context menu of a connection point has **Generate wire jumper**, **Add insulation…** for a wire that ends unconnected, and **Connection point logic…**. For a terminal strip you choose whether internal, external or both sides are listed.

<a id="bundles"></a>
<!-- help: Bundle connection point -->
### Draw connections as a bundle

1. Place a {cmd:insert.bundle_connection_point} where connections come together, and another where they part. The thick line between them is the bundle.
2. Double-click a point and enter the **Designation** of the connection. Each one occurs twice: where the connection enters and where it leaves. With several points selected, the fields you change go to all of them.
3. {cmd:edit.overwrite_bundle_points} replaces the designations by the colours or numbers of the selected cable's connections.

A bundle that ends at an [interruption point](connections.md#interruption) goes on at its partner. The line there becomes thick when the connections are updated.

<a id="sequence"></a>
### Draw operational sequences

On pages of the type **Function overview (fluid power)** draw what happens when.

* {cmd:insert.place_functional} places a function from the device navigator in a row of the sheet. The project settings under **Operational sequence sheets** say which texts it places and where. The placement follows the function: when you rename the device, the sheet shows the new name.
* {cmd:insert.place_functional_macro} adds the graphic of a macro. Tab changes its variant.
* {cmd:insert.sequence_arrow}, {cmd:insert.sequence_signal}, {cmd:insert.sequence_and} and {cmd:insert.sequence_or} draw the signals between the rows. Tab changes the look.

To draw a GRAFCET:

1. Click {cmd:insert.grafcet_step_with_transition} and place the first step. Tab makes it an initial step.
2. Click below the transition to add the next step. {cmd:insert.grafcet_action} adds actions at the right edge of a step.
3. {cmd:insert.grafcet_divergence}: click a step to branch into alternatives, or a transition to branch into steps that run together. Tab changes the number of branches.
4. {cmd:insert.grafcet_convergence}: click the last element of each branch, then the place where they meet. Click one branch and an earlier step to close a loop.
5. Hold Shift and click an asterisk to type the name or condition.

The lines between the elements follow when you move an element. Delete a line to take a link away.

## Reference

<a id="routing-data"></a>
### Data of a routing path

| Property | Effect |
|---|---|
| Length | goes into the length of each cable on the path |
| Fill capacity | how much of the cross-section is used |
| Connection filter | only connections that match it may use the path |
