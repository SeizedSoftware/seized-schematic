# Panel layout in 2D and 3D

This chapter covers mounting the devices of a schematic: on 2D pages to scale, or in a 3D layout space. From there come drawings with dimensions, wire lengths, drilling data and the heat calculation.

## Basics

<a id="two-ways"></a>
### 2D or 3D

| | 2D page | 3D layout space |
|---|---|---|
| Needs | the width and height of the parts | also depth, or a 3D model |
| Gives | a drawing to scale with a legend | also views from all sides, wire routing, collisions, machining |

Both use the devices and parts of the schematic. A part placed in one is still listed as [unplaced](glossary.md#unplaced) in the other.

<a id="layout-space"></a>
### Layout spaces, mounting surfaces and handles

A [layout space](glossary.md#layout-space) is a 3D room for one enclosure or panel. An enclosure, a mounting panel, a rail and a door have mounting surfaces. A device needs a surface to stand on. When you place it, it sits with its rear on the surface and hangs on its handle, usually the lower left corner.

<a id="view-3d"></a>
<!-- help: panel:3D view -->
### Moving in the 3D view

{cmd:view.view3d} opens the view.

* Hold the middle mouse button and move to pan. With Shift the view turns. A setting swaps the two.
* The mouse wheel zooms.
* The cube at the corner turns the view: click a side, an edge or a corner. {cmd:view3d.home} returns to the start.

## Proceed as follows

<a id="panel-2d"></a>
<!-- help: panel:2D panel layout; Extension and distance; Panel layout settings; Update main elements -->
### Lay out a panel in 2D

1. Create a page of the type **Panel layout** and set its scale, for example 1:5.
2. Draw a {cmd:insert.mounting_panel}, and rails and ducts from the parts database.
3. {cmd:data.panel_layout_navigator} lists the parts of the devices with the quantity still unplaced.
4. Select parts, choose **Place on mounting rail** or **Place on mounting panel**, and click. Several parts go side by side.

* {cmd:insert.locked_area} keeps an area free.
* The program refuses to place parts over each other. You can accept such a place for one part.
* A rail is any line, polyline, polygon, rectangle or spline you drew. Parts stand on it side by side and turn with it.
* A part is drawn by its [macro](glossary.md#macro) when it has one, else as a rectangle. **Settings…** in the navigator opens the **Panel layout settings**: the **Rotation angle**, the handle and where size and look come from.
* **Update part dimensions** takes over changed sizes from the parts database.
* **Update main elements** gives the main functions the parts of the selected placements, for panels drawn before the schematic.

The navigator shows a **Tree** or a **List**. A check mark means that a part is placed. The tree is **Identifier-based** or, with a level for the macros of the parts, **Macro-based**. Hold Ctrl or Shift to select several rows. A double-click goes to the part on its page. A right-click on a column title chooses the columns of the list. **Part preview** shows the part you selected last.

<a id="legend"></a>
<!-- help: Edit legend item -->
### Create an enclosure legend

A legend numbers the parts on a panel and lists them. {cmd:insert.window_legends} hangs the legend of each panel of the page on the cursor, one after the other: click where it goes. The report type for enclosure legends puts it on its own page. {cmd:edit.legend_items} changes order and numbers; for a layout space, its [navigator](glossary.md#navigator) has the same command.

<a id="panel-3d"></a>
<!-- help: panel:Layout spaces; panel:3D mounting layout -->
### Build a cabinet in 3D

1. Open {cmd:data.layout_spaces_navigator} and create a layout space.
2. Place an **Enclosure** or a **Free mounting panel**, then rails and ducts. Enter positions and lengths as numbers.
3. {cmd:data.mounting_layout_3d_navigator} lists the devices. Select some and the mounting surface, and click **Place**. They are placed one after the other at the **Distance** you enter.
4. Items that would collide are refused and shown in colour.

The context menu of the layout space navigator hides, copies, turns, groups and aligns items, and measures distances.

<a id="models-3d"></a>
<!-- help: #import3d; #import3d_definitions -->
### Use 3D models

* {cmd:layout_space.import_step} reads a STEP file into a [macro](glossary.md#macro) project. Unite its parts, generate mounting surfaces and save it as a 3D macro. Name the macro at the part. **Degree of detailing** sets how finely curves are drawn. **Separate items** makes every object of the file an item of its own.
* {cmd:layout_space.import_design_space} reads an enclosure from a mechanical CAD system into a new layout space. **Import** reads the file and then lists its objects: give each its **Function definition**, and **Import** again finishes. The assignments can be kept as a **Scheme**.
* A large file takes a while. **Cancel**, or closing the dialog, ends the import and leaves the project as it was.
* A part without a model is shown as a box of its size.

<a id="route-wires"></a>
<!-- help: panel:Wiring manager -->
### Route the wires in 3D

1. Place ducts, and routing paths where wires run outside ducts.
2. {cmd:routing3d.generate} joins them into a network.
3. {cmd:routing3d.route} leads every connection from its start to its end and calculates its length. A wire enters a duct opposite its connection point.
4. {cmd:routing3d.wiring_manager} lists the connections with length and status. It says why a connection could not be routed. **Export** writes the data for cutting machines.

Lengths follow the paths and the connection points of the parts. If a part has no connection point pattern, the wire ends at its edge.

<a id="model-views"></a>
<!-- help: Model views -->
### Make drawings from the 3D layout

1. On a page, insert a model view and draw its frame.
2. Choose the layout space, the viewpoint, the scale and the dimensioning.
3. {cmd:tools.model_views} lists all views. **Update** redraws those that are out of date.

<a id="busbars"></a>
<!-- help: Busbar (bending); Copper rail; Bending tables -->
### Bend copper busbars

1. {cmd:insert.copper_busbar} places a busbar from a part and a form.
2. {cmd:edit.copper_rail} changes length, angles and bends, and stacks several bars into a bundle.
3. {cmd:settings.bending_tables} holds how much length a bend uses, per thickness and radius. The unfolded length comes from it.

<a id="thermal"></a>
<!-- help: #thermal_results -->
### Calculate heat and weight

* {cmd:tools.power_dissipation} adds up the power dissipation of the placed parts for each air-conditioning field. Give the enclosure, or single devices, the number of their field first.
* {cmd:tools.power_distribution_check} reports fields where one half gets much more heat than the other.
* {cmd:view.power_density_3d} colours the devices by the heat for their area.
* {cmd:tools.enclosure_weight} adds up the weight.

The values come from the parts. A part without a value counts as nothing.

<a id="machining"></a>
<!-- help: Machining export; #export3d; Production planning -->
### Give data to production

* {cmd:tools.machining_export} writes holes and cut-outs of panels and doors as DXF or for a machine. A machine scheme assigns drills to diameters.
* {cmd:file.export_3d} writes layout spaces as STEP, VRML, IFC or glTF. The settings of a format are kept as a **Scheme**. **Apply to entire project** takes all layout spaces.
* {cmd:file.export_design_space} writes one STEP file per part and an XML list of where the parts stand, for a mechanical CAD system.
* {cmd:file.export_production_planning} writes the machining of enclosures as AutomationML.
* {cmd:view.drilling_view_3d} shows all holes through the devices.

## Reference

<a id="view-commands"></a>
### What the 3D view can show

| Command | Shows |
|---|---|
| {cmd:view.mounting_aids} | mounting surfaces, points and handles |
| {cmd:view.connection_points_3d} | connection points with their direction |
| {cmd:view.routing_network_3d} | the paths wires can take |
| {cmd:view.drilling_view_3d} | holes and cut-outs |
