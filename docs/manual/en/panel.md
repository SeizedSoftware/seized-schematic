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

<a id="select-3d"></a>
### Selecting in the 3D view

* The item under the mouse is outlined. A click selects it, together with its group. Ctrl and a click adds an item or takes it out.
* Alt and a click lists all items at the spot, also those behind.
* Drag a frame from left to right to select what lies inside. Drag it from right to left to select what it touches too.
* Drag a selected item to move the selection. With Ctrl you drag a copy.
* A double-click opens the properties. The right mouse button offers the commands for the selection.

## Proceed as follows

<a id="panel-2d"></a>
<!-- help: panel:2D panel layout; Extension and distance; Panel layout settings; Update main elements; Mounting panel -->
### Lay out a panel in 2D

1. Create a page of the type **Panel layout** and set its scale, for example 1:5.
2. Draw a {cmd:insert.mounting_panel}, or place one from the parts database, and rails and ducts from the parts database.
3. {cmd:data.panel_layout_navigator} lists the parts of the devices with the quantity still unplaced.
4. Select parts, choose **Place on mounting rail** or **Place on mounting panel**, and click. Several parts go side by side.

* {cmd:insert.locked_area} keeps an area free.
* The program refuses to place parts over each other. You can accept such a place for one part.
* A rail is any line, polyline, polygon, rectangle or spline you drew. Parts stand on it side by side and turn with it.
* A part is drawn by its [macro](glossary.md#macro) when it has one, else as a rectangle. **Settings…** in the navigator opens the **Panel layout settings**: the **Rotation angle**, the handle and where size and look come from.
* A mounting panel from the parts database is always drawn by its macro. When it has none, the program asks whether to use the dimensions of the part.
* **Update part dimensions** takes over changed sizes from the parts database.
* **Update main elements** gives the main functions the parts of the selected placements, for panels drawn before the schematic.

The navigator shows a **Tree** or a **List**. A check mark means that a part is placed. The tree is **Identifier-based** or, with a level for the macros of the parts, **Macro-based**. Hold Ctrl or Shift to select several rows. A double-click goes to the part on its page. A right-click on a column title chooses the columns of the list. **Part preview** shows the part you selected last.

<a id="placement-properties"></a>
<!-- help: Properties (part placement); Properties (mounting panel); #placement_part_chooser -->
### Edit a placed part or a mounting panel

Double-click a placed part or a mounting panel.

* The first tab holds the device tag. For a placed part it also has the function definition, the part and the **Representation type**. **…** beside the part exchanges it, and the drawing follows.
* **Detailed panel layout** is for a part drawn a second time, for example enlarged. It is not counted again.
* A mounting panel has the tab **Parts** when it is a **Main function**.
* **Add properties…** adds rows to the table: tick the properties you need. The cross in a row removes the property with its value.
* **Display** and **Format** arrange the texts, as for a [component](devices.md#component-properties). The texts turn with the part.

<a id="legend"></a>
<!-- help: Edit legend item -->
### Create an enclosure legend

A legend numbers the parts on a panel and lists them. {cmd:insert.window_legends} hangs the legend of each panel of the page on the cursor, one after the other: click where it goes. The report type for enclosure legends puts it on its own page. {cmd:insert.cut_out_legends} does the same for the drilling views of the page: their legend lists each cut-out with its position and size. {cmd:edit.legend_items} changes order and numbers; for a layout space, its [navigator](glossary.md#navigator) has the same command.

<a id="look-around-3d"></a>
### Look around in the 3D view

* Drag with the middle mouse button to move the picture, with Shift to rotate it. The settings swap the two. The wheel zooms where the mouse is. {cmd:view3d.rotate_mode} lets the left button rotate.
* Click a face, an edge or a corner of the cube at the top right to look from there. The same viewpoints are in the **3D view** group of the **View** tab, from {cmd:view3d.front} to {cmd:view3d.nw}.
* With the mouse over the view and no command running, 7 looks from the top, 1 from the front, 3 from the right and 5 from the south-west. With Ctrl, 7, 1 and 3 show the opposite side and 5, 6 and 4 the other corners. Ctrl+8 and Ctrl+2 turn the picture by a right angle.
* {cmd:view3d.set_home} keeps the present viewpoint, and {cmd:view3d.home} goes back to it.

The keys with Ctrl, and those of the home view, can be changed in {cmd:settings.keys}.

<a id="panel-3d"></a>
<!-- help: panel:Layout spaces; panel:Layout space views; panel:3D mounting layout; Device dimensions; #part3d -->
### Build a cabinet in 3D

1. Open {cmd:data.layout_spaces_navigator} and create a layout space.
2. In the 3D view choose **Place**, then **Enclosure** or **Free mounting panel**. Set the size in the line above the view and click where it stands. Or click **Part…** there and choose a part of the parts database: an enclosure then comes with the doors, mounting panels and locked areas its part has, or as its 3D macro draws it.
3. Choose **Place**, then **Mounting rail** or **Wire duct**. Click the start point and the end point on the mounting panel. The command goes on with the next one until you press Esc. **Part…** gives rails, ducts and mounting panels the size of a part, too. {cmd:view3d.adopt_length} and {cmd:view3d.place_centred} make one as long as another, beside it or half way to a second one. **Busbar system** takes two clicks as well. **Part…** gives it the rails, their spacing and the **Supports** its part names; if something is missing there, the program says what. Rails longer than the delivery length of their part are put together of several.
4. {cmd:data.mounting_layout_3d_navigator} lists the devices. Select some, with Ctrl or Shift several, click **Place devices**, and click on a rail or a panel in the view. They stand side by side at the **Distance** you set, between their edges or **Centre to centre**. With a smaller **Quantity** one click places only so many; change the distance if you like and click near the end of the row, where the rest goes on. You can also drag them onto the surface. When a part has no width, height or depth, the program asks for them first. A cube marks the devices that are placed; a double click shows them in the view, and **Delete placement** takes them out again. **New device…** makes a device from a part of the parts database and places it with the next click. An assembly whose part has distributed placement switched on shows its parts below the device: each click places the next one, and **Place** beside a part takes that one alone.

The preview shows where a click places. If a part can be mounted in several ways, **Used drilling pattern** above the view chooses which holes it needs. The preview turns red where items would collide, and the program refuses such a place.

* Corners, middles and centres of holes are caught when the mouse is near them. **Snap to grid** catches the crossings of a grid on the surface.
* Ctrl and two clicks give the point half way between them.
* A door in front of the panel does not matter: the click goes to the panel behind it. **Activate directly** shows one surface alone, from the front and with its grid.
* When the mouse rests on a surface for a second, the surface gets a frame and the mouse stays on it. For another surface, choose **Release surface** above the view, or right-click an item in the layout space navigator and choose **Go to (graphic)**.
* A device or rail needs a mounting surface. If the item has none, start {cmd:view3d.mounting_surface} without ending the placement, and click a face. Then the placement goes on.
* {cmd:view3d.next_handle} changes the handle the item hangs on, for an enclosure or a mounting panel its corner. **With regard to mounting clearance** keeps the free space that the part needs between the handle and the item. On a rail, devices are held by their middle. A device whose 3D macro has a handle of its own can hang on that: choose **Graphical macro** under **Handle** above the view.
* If that handle permits certain mounting points only, the device goes to those and nowhere else, and the view marks them. Untick **Extended handle logic** above the view to place it freely.
* Where several mounting surfaces lie on the same spot, or a device can also go to a mounting point, a base point or a mounting grid there, a list opens. Choose an entry with the arrow keys or a click, the view shows where the part goes, and press Enter or double-click. On a point the device is turned as the point is. After **Snap to mounting grid** the next devices go to the crossings of the grid without asking; **Snap to** above the view changes that.
* Lines lead from the device in hand to the devices it is connected with, as far as they are placed. **Connection preview** above the view hides them.
* You can type a value instead of clicking: X and Y on the surface, `angle<length`, or a length towards the mouse. After the first point, X and Y count from it. The first digit opens an input box beside the mouse, Enter takes the value and Esc closes the box. Tick **Input box** above the view to keep it open while a command runs.
* A mounting panel or an enclosure stands free in the layout space. Tick **Integrate into enclosure hierarchy** above the view to hang it below the item you put it on, so that both move together. To change this later, start {cmd:view3d.move}, tick or untick the option and put it down again.

**Tree** and **List** switch the layout space navigator between what stands on what and a sorted list. A double click on an item brings it into sight. With the right mouse button, **List with preselection** lists the selected items alone, and **Edit in table** opens their properties in a table. Locked areas and cut-outs stand under the mounting surface they are on, where you can delete them. **Configure representation** sets what the names of items show, here and in the 3D view. {cmd:view3d.only_mounting_panels} and {cmd:view3d.only_doors} leave the rest out of the view, and {cmd:view3d.show_all} brings everything back.

{cmd:view3d.simplified} makes a full cabinet easier to read and faster to turn: a terminal strip becomes one block with its device tag, and 3D macros, rails and wire ducts become plain cuboids. It applies to the layout spaces chosen in the navigator, or else to the open one, also to what you place there later. Nothing moves, and you can still click every part. Use the command again to see all details. **Simplify terminal strips** and **Simplify 3D macros, rails and wire ducts** in the 3D settings say what is reduced.

<a id="views-3d"></a>
### Save a view of a cabinet

1. Open {cmd:view.layout_space_views}. The panel shows the views of the layout space that is open, and can fly out from the margin of the window like any other panel.
2. Turn the 3D view as you want it, hide what is in the way, click one of the ten tiles, and click **Add current view**. A double click on an empty tile does the same.
3. Type a name for it.

Each tile shows a picture of its view. **Use view** or a double click on the tile brings it back. **Viewing angle** and **Visibility** set whether it changes the direction, what is hidden, or both. Each tile can have a key of its own in the settings of the shortcuts.

<a id="copy-layout-space"></a>
<!-- help: Paste layout spaces -->
### Copy layout spaces

1. In {cmd:data.layout_spaces_navigator}, click a layout space with the right mouse button and choose **Copy** or **Cut**. To take several, click them with Ctrl first.
2. Click **Paste layout spaces…** in the navigator of this project or of another one.
3. Check the table. Each line has a source and what it becomes. **Automatic layout space name** numbers the copies on from the highest number; without it you type the names. Without **Overwrite** a name that exists is refused.
4. Change the structure identifiers where the copy belongs to another part of the plant. Devices that had the identifier of their layout space get the new one. **Reset** brings back the identifiers of the source.

Saved views are not copied.

<a id="edit-3d"></a>
<!-- help: #view3d_measurement; Update part placement; Merge surfaces; #enclosure_part; Choose the macro variant -->
### Change a 3D layout

1. Select the items in the 3D view.
2. Choose a command under **Edit** or **Align** above the view, or with the right mouse button.
3. Click what the line above the view asks for.

| Command | What it does |
|---|---|
| {cmd:view3d.move} | Moves the selection from a base point to a target. **Move by offset** above the view moves it by **Offset X**, **Offset Y** and **Offset Z** without a click. An item put down on another surface belongs to it from then on |
| {cmd:view3d.duplicate} | Copies in the same way. **Total** says how many there are in all. The project's insertion mode decides whether the copies get new numbers in their device tags and grouping signs; set to ask, the program shows the **Insertion mode** first. The same goes for a pasted layout space |
| {cmd:view3d.group} | Selects several items together from then on. A handle you define on one of them, under **Mounting aids**, becomes the handle of the group: **Move** and **Duplicate** then hold the group there and ask only for the target |
| {cmd:view3d.rotate_90} | Turns the selection on its surface by a right angle |
| {cmd:view3d.rotate} | Turns the selection about its middle by any **Angle**. The edge or auxiliary line you pick gives the direction of the axis; while the mounting aids are shown, the axes of mounting points can be picked too. The end you click nearer to sets the direction |
| {cmd:view3d.change_length} | Moves the nearer end of a rail, a duct or one rail of a busbar system. A typed number is the change in length |
| {cmd:view3d.fit} | Ends the selected rails and ducts at one point |
| {cmd:layout_space.unite} | Makes one item out of several. The point you click is its handle |
| {cmd:view3d.align_horizontal} | Puts the middles on one line |
| {cmd:view3d.space_horizontal} | Makes the gaps equal |
| {cmd:view3d.line_up_left} | Closes the gaps |
| {cmd:view3d.line_up_end} | Closes the gaps and moves the row to the end of the rail you click. Red squares mark the ends |
| {cmd:view3d.measure} | Measures between two points or edges. A window shows the shortest distance and the coordinates. **Parallel to mounting surface** counts them on the surface both share, without the height |
| {cmd:view3d.auxiliary_line} | Draws a line whose ends and crossings are caught |
| {cmd:view3d.parallel_line} | Draws a line parallel to an edge or another line, through the point you pick. A click selects a line. Drag it or use {cmd:view3d.move} and {cmd:view3d.duplicate} as for items, and {cmd:view3d.delete} to remove it |
| {cmd:view3d.mounting_point} | Defines a point that catches items when they are placed. The red line shows its X axis: {cmd:view3d.rotate_90} turns it by a right angle, **Angle** by any other. **Offset X**, **Offset Y** and **Offset Z** move it away from the spot you click. Handles and base points work in the same way. While {cmd:view.mounting_aids} shows them, click one to select it, then drag, turn or delete it as an item |
| {cmd:view3d.mounting_surface} | Makes a mounting surface of the face you click and opens its properties. When other faces lie in the same plane, they are framed in yellow and the program asks whether to merge them into one surface. While {cmd:view.mounting_aids} shows the surfaces, click the edge of one to select it |
| {cmd:view3d.surface_size} | Sets the usable area of a mounting surface. Click the surface, then drag its sides or type by how much a side moves out. What stands on it stays where it is. The space bar ends the command |
| {cmd:view3d.field_size} | Sets in the same way the area of a mounting surface that is machined. Without it the whole surface counts |
| {cmd:view3d.locked_area} | Keeps a rectangle of a mounting surface free. {cmd:view3d.restricted_area} keeps only cut-outs away. **Offset X** and **Offset Y** move the corners away from where you click. {cmd:view3d.area_size} moves the sides as for a mounting surface; the properties of the area in the layout space navigator have its **Width** and **Height** |

A double click on a handle in the layout space navigator opens its properties, as on every mounting aid. They have the tab **Handle logic**. Untick **All mounting points permitted** and assign the mounting points the handle may go to. The list on the left holds the points of the project. **New** adds the name of a point that the project does not have yet. Do this before you save the 3D macro.

When a part has got new dimensions or another 3D macro, right-click its placements in the layout space navigator and choose **Update part placement**. This also updates what is below the entry. The program lists the items first. A device is drawn anew on the same corner, and what is mounted on it stays. A rail or duct keeps its length and its middle and takes the height and the depth of the part as its profile. A mounting panel grows or shrinks from its lower left corner. When you chose parts in the 3D layout first, **Update main elements** in the menu of the layout space gives them to the devices on the schematic pages with the same full device tag.

To see several layout spaces at once, right-click one in the layout space navigator and choose **Open in new window**. The commands above a view work in the window you clicked last. A command that is still running ends when you click into another window.

To replace an enclosure, right-click it in the layout space navigator and choose **Exchange parts…**. Choose the new part and, when its 3D macro has several, the variant. What is mounted in the enclosure stays on the same spot of the same panel. What has no mounting surface in the new enclosure is listed below **Incorrectly placed** until you move it to a surface. Accessories stay when the new part names them too. Close gaps to the enclosures beside it by hand.

To exchange what stands on two mounting surfaces, choose {cmd:view3d.exchange_surfaces} and click the first one, or a device on it. It turns light green, its items darker green. Then click the other one, which is yellow. The view shows where everything goes before you click. Instead of clicking, press Tab to go through the mounting surfaces and the space bar to take the one shown. Shift+Tab goes back.

The properties of an item have the tab **Part placement (3D)**. **Used drilling pattern** chooses one of the drilling patterns of the project for this item instead of those of its part. An item that is **Immovably attached to superior item** takes that item along when you move it, as a door takes its enclosure. **Display** says which properties the labels of the view show, and an arrangement saved there under a name can be used by every item with the same function definition. **Function templates** lists what the part defines its device to consist of.

**Transparency (%)** in the properties of an item lets you see what is behind it. At 100 % the item is not drawn. **Mounting clearances** in the context menu of the layout space navigator shows the free space that parts need as see-through bodies, and the collision check keeps it free.

The colours of the 3D view are in the settings, on the page **3D**.

<a id="models-3d"></a>
<!-- help: #import3d; #import3d_definitions; #step_macros -->
### Use 3D models

* {cmd:layout_space.import_step} reads a STEP file into a [macro](glossary.md#macro) project. Unite its parts, define its mounting surfaces, handles and base points under **Mounting aids** above the view, and save it as a 3D macro. Name the macro at the part. **Degree of detailing** sets how finely curves are drawn. **Separate items** makes every object of the file an item of its own.
* {cmd:layout_space.import_design_space} reads an enclosure from a mechanical CAD system into a new layout space. **Import** reads the file and then lists its objects: give each its **Function definition**, and **Import** again finishes. The assignments can be kept as a **Scheme**.
* A large file takes a while. **Cancel**, or closing the dialog, ends the import and leaves the project as it was.
* A device whose part names a 3D macro as its **Graphical macro** is placed as the macro draws it. A part without one is shown as a box of its size.

<a id="macros-3d"></a>
<!-- help: #layout_space_structure; Layout space -->
### Save and insert 3D macros

A 3D [macro](glossary.md#macro) holds items of a layout space with their models, like a window macro holds a part of a page.

1. Select the items and choose {cmd:view3d.save_macro}. Without a selection the whole layout space is saved.
2. Enter the **File name**, the **Variant** and a **Description**. **Define handle** lets you click the point the macro hangs on. Without it, that is the upper left corner of the first item.
3. To place it, choose {cmd:view3d.insert_macro}, or take it from the insert center, and click on a mounting surface. Above the view you choose the **Variant**, the handle, the **Angle** and the distances. **Change rotation angle** turns the macro by a right angle. {cmd:view3d.next_handle} goes through the corners, the middles and the handle of the macro itself.

In a macro project, the structure of a macro is made in the layout space navigator:

* Drag an item onto another one to attach it there, or onto the layout space to detach it. It stays where it is.
* **Create assembly** in the context menu puts the selected items together. **Break up assembly** takes them apart again.
* **New placeholder object** makes properties of the selected items and of the layout space [variable](macros.md#placeholders).
* **Properties** of a layout space holds its name, its **Structure identifiers** and the macro it becomes. Under **Macro definition**, **New** adds a further name, so that one layout space gives several macros.

{cmd:macros.generate} writes the 3D macros of all layout spaces together with the other macros. {cmd:macros.from_step} makes a 3D macro of each STEP file you choose.

<a id="interpret-3d"></a>
<!-- help: #interpret3d -->
### Define an imported enclosure like a similar one

An imported enclosure is only a set of bodies. If a similar one is already defined, its definitions can be taken over.

1. Turn the import so that it stands as it will be mounted. Select its items.
2. Choose {cmd:view3d.interpret}. Without a selection you drag a frame around the items.
3. Tick one or more templates. **Project-specific** lists the layout spaces, enclosures and panels of all open projects, **Part-specific** the parts that have a 3D macro.
4. With several templates, **Matching results** shows how similar each one is, the most similar first. Pick one and choose **OK**.

The items get the function definitions, names, colours and transparency of the template, and its mounting surfaces, handles and mounting points in their own size. If the template is an enclosure, they are put together under a new one. Items that match nothing stay selected, so that you define them by hand.

<a id="route-wires"></a>
<!-- help: panel:Wiring manager; Routing path network -->
### Route the wires in 3D

1. Place ducts. Where wires run outside ducts, draw paths with {cmd:view3d.routing_path}: each click goes on from the last one until Esc, and the ends of ducts and paths catch the click.
2. {cmd:routing3d.generate} joins them into a network.
3. {cmd:routing3d.route} leads every connection from its start to its end and calculates its length. A wire enters a duct opposite its connection point.
4. {cmd:routing3d.wiring_manager} lists the connections of whatever you select last: a layout space, a device, a page or a connection. Each has its length, its status and the first message about it. Click a status to see only its connections. The context menu leads to the connection and its ends in the schematic and in the 3D view, and routes. **Export…** [writes the data for wire processing machines](#wire-fabrication).

Lengths follow the paths and the connection points of the parts. If a part has no connection point pattern, the wire ends at its edge. A tilde (~) in the status bar says that a duct or path was changed since the network was generated.

Routing also ends each wire as its connection point asks. For a crimp or a cable lug it adds the part the connection point pattern names. If the pattern names none, it takes a part from the parts database that fits: a sleeve by cross-section and length, a cable lug by its range, a crimp contact by its type and diameter. **Permissible conductor types** in the pattern holds the conductor classes allowed, one digit each: 56 allows classes 5 and 6. A wire that does not fit gets a message.

A connection drawn through a current transformer or another device with a feedthrough also runs through that device in the cabinet. Its connection point pattern needs both feedthrough points.

In {cmd:settings.open}, the project settings **Routing connections** add an extra length to every wire, in millimetres and in percent, for each trade. They also say how wires end at devices without a connection point pattern. The value `maximum` tries both directions and takes the longest track, so no wire is too short.

Wires show the display colour that {cmd:data.connection_tables} gives their colour code.

{cmd:view3d.routing_path_properties} gives a path a length of its own, for the slack at a door for example.

<a id="routes"></a>
<!-- help: #wiring_connections -->
### Change where wires run

The menu **Routes** above the 3D view has the commands. Paths you can pick show a small ring in their middle.

* {cmd:view3d.change_route} moves wires from one path to another. Click the source path, then the target path. The window **Connections** lists the wires on the source path: tick those to move. With **Several paths** you pick any number of each, and the space bar ends the choice. An unrouted wire has a ring too and can be put on a path. A moved wire keeps to the path you gave it, whatever the connection filters say.
* {cmd:view3d.entry_point} makes the wires of the selected devices enter the network at the duct, path or cut-out you click.
* {cmd:view3d.routing_connection} connects two connection points that no page connects. Click a point, or a device and then one of its points in the list. **Route connection freely** leads it outside the ducts. Draw it in the schematic later: the project check reports it until then.
* {cmd:routing3d.filter} says which wires may use the selected ducts and paths. The values come from the project settings.
* {cmd:view3d.track_network} colours all that wires can reach from a duct or path. A click on another one switches to it.
* {cmd:view.routing_paths_3d} shows only what wires may run through and makes the rest see-through. **Connection filter** limits it to some values.
* {cmd:routing3d.fill} shows how full ducts and paths are: green, yellow near the limit, red above it. Call it again after a change. {cmd:view.fill_3d} hides it.

A click on a wire selects its connection.

{cmd:routing3d.free_route} leads the selected connections outside the ducts: wires and tubes along curves, pipes with elbows. If nothing is selected, drag a frame around the devices. Escape ends the command.

Pipes have straight segments and elbows. {cmd:view3d.move_bend} moves a segment or an elbow, {cmd:view3d.new_bend} pulls a new bend out of one, {cmd:view3d.delete_bend} takes an elbow out, {cmd:view3d.bend_radius} gives an elbow a radius of its own, and {cmd:view3d.bend_angle} an angle other than 90°. Click the ring, then one of the arrows, then the new place, or type the distance. A radius needs no arrow: pull inwards, or type it. An elbow tighter than the part allows is bright blue.

<a id="nets"></a>
<!-- help: #phase_busbars; #assign_phase_busbar; #phase_busbar_dt; #phase_busbar_part; #optimize_nets; #net_preview; #net_chains -->
### Join devices with fewer wires

To use a phase busbar, choose {cmd:routing3d.phase_busbars} and drag a frame around the devices. The window lists the connections that start and end inside it. Select those the busbar makes and click **Generate phase busbar connection**: they need no wire any more. **Assign phase busbar…** gives them a DT and a part. Place the busbar from the 3D mounting layout navigator: near the points it joins, it lies down on them. A busbar without a 3D macro asks for its size.

{cmd:routing3d.optimize_nets} makes daisy chains: it connects the points of each net along the shortest way, measured through the ducts for nets of up to 40 points. It works on the nets of the selected connections or devices, or on the entire project. The preview shows the new connections before you accept them. Bridges, jumpers and other fixed connections stay. Nets above the maximum are skipped and listed in the system messages.

For an order of your own, select a connection of the net and choose {cmd:view3d.optimize_nets}. The net's devices are red. Click them in the order of the wire: yellow has one wire, green needs no more. N starts another chain. When everything is joined, the program asks whether to close the chains into a ring and to route them.

{cmd:routing3d.undo_net_optimization} returns to the connections of the schematic.

<a id="wire-bundles"></a>
<!-- help: #bundle_connections; #bundling_scheme; #bundling_criteria; #bundle_preview -->
### Number wire bundles

1. Route the wires, select them in the connections navigator and choose **Bundle…** in its context menu. {cmd:routing3d.bundle} takes the selection of the 3D view.
2. Click **New** and then **…** in the row. Give the scheme a filter, for example all red wires. **Sorting** says which wires belong together. **New bundle if property value has changed** starts a new bundle within them.
3. Add more schemes. They run from top to bottom, and each takes only wires that no scheme above has taken.
4. Set the limits for one bundle, if any, and click **OK**. The preview shows the numbers. Type another number to move a wire to another bundle.

Sorting by the X, Y or Z position of the source puts wires from the same layer of connection points together. **Grouping sign for item designation** makes a bundle for each enclosure or mounting panel.

<a id="routing-aids"></a>
<!-- help: #routing_aid_properties; #routing_accessory_part -->
### Lead wires outside ducts

The menu **Routing aids** places what guides wires where there are no ducts. {cmd:routing3d.generate} takes them into the network.

* {cmd:view3d.curve} draws a curve through the points you click, and the space bar ends it. O holds the next point to one axis or plane. G turns the direction at the last point, B bends the curve more there, Shift+B less.
* {cmd:view3d.control_point} adds a point to a curve, {cmd:view3d.curve_run} moves one, and {cmd:view3d.align_curve} makes an end leave parallel to an edge. With Shift it leaves the other way.
* {cmd:view3d.routing_range} draws a space in which wires take the direct way, behind a mounting panel for example.
* {cmd:view3d.wiring_cutout} draws an opening through a panel. Each wire through it gets the **Extra length**.
* {cmd:view3d.aid_size} moves a corner of a range or cut-out along an arrow. For a cut-out, the view shows the distances to what lies beside it.
* A wiring comb brings a cut-out with it. Choose an **Outline** above the view while you place the comb: its wiring comb points say where the opening is.
* {cmd:view3d.clamp}, {cmd:view3d.tie} and {cmd:view3d.protection} hold and protect wires. **Part selection…** gives them a part, which then counts in the bill of materials. If the part has a 3D macro, the clamp looks like it, and wires take the routing path in the macro. {cmd:routing3d.check_bundles} reports ties and protections whose wires are too thin or too thick for them.

Double-click a curve, range or cut-out to change its points or its size as numbers. The layout space navigator lists all routing aids.

<a id="connection-points"></a>
### Set where wires leave a device

The connection points come from the part. To change them for one placed device:

1. Choose {cmd:view3d.connection_point} above the view, in the menu **Routing**.
2. Click the face the wires leave from, then the place of the point. **Designation** names it. Left empty, it gets the next free one.
3. {cmd:view3d.connection_point_direction} turns one point, or all points of a device, towards a face you click.

The properties of the device list the points under **Connection point pattern**. **Status** compares each with the part. **Local connection point pattern** says that the device has points of its own. Take the tick away to return to those of the part. **Adapt connection point pattern** adds the points the device has in the schematic.

**Generate connection point pattern**, in the context menu of the item in the navigator, writes the points into the parts database as a new pattern. Rename it there and assign it to parts.

<a id="model-views"></a>
<!-- help: #model_views; #model_view_dialog; #model_view_objects; #model_view_schemes -->
### Make drawings from the 3D layout

1. On a page, choose {cmd:insert.model_view} and click two corners of its frame. {cmd:insert.drilling_view} and {cmd:insert.copper_unfold} make the other kinds of view the same way.
2. On the tab **View**, choose the layout space, the viewpoint, the style and the scale. Without **Basic items** the view shows the whole layout space. The button beside them opens the list of its 3D objects: what you select there is drawn with everything mounted on it.
3. **Item labeling** says which items get texts, and which properties those show. **Display** arranges the properties of this view, **Rectangle** sets the frame in numbers, and **Format** gives it a line.
4. Choose **OK**. The view is drawn.

To change a view, double-click its frame. With a view selected, these commands help:

* {cmd:edit.model_view_visibility} hides single 3D objects in this view only. In the tree a tick counts for an object and all below it, in the list for the object alone.
* {cmd:edit.model_view_update} draws the view again after the layout changed. The program marks views that are out of date.
* {cmd:edit.model_view_center} and {cmd:edit.model_view_move} place the picture in its frame.
* Drag a text of the view to move it, with Shift in finer steps. It stays there when the view is updated. {cmd:edit.model_view_reset_texts} puts it back.

A scheme for **Item labeling** or **Selection scheme** holds rows. Each is for a kind of 3D object, a function definition, or both. The first row that fits an object counts, so put the special ones above the general ones. **From layout space** takes the texts the layout space shows.

A scheme for **Automatic dimensioning** says what the view dimensions by itself. The tab **Items** lists the objects, down to a hierarchy level. Rails and busbars get their length. Of other objects in a row, the first one is dimensioned, and again the first one after a gap. The tab **Dimensioning** sets where measuring begins and on which side the dimensions stand. **Dimension cut-outs** adds the cut-outs of mounting surfaces. A dimension is only right where the view looks straight at the mounting surface. If it does not, the program says so: turn on **Apply viewpoint to mounting surface**. Updating a view renews its automatic dimensions and keeps yours. A dimension you draw in a view shows the true length, not the one on paper. Hold Ctrl and pick two points to measure from their middle.

{cmd:tools.model_views}, {cmd:tools.drilling_views} and {cmd:tools.copper_unfolds} list the views of each kind by layout space. There you update, freeze, number and delete them, or generate pages from templates. A frozen view keeps its picture whatever happens to the layout.

On the tab **Templates**, a template says which pages to generate. The **Filter** takes a scheme of the layout space navigator: each item that passes gets a page. Without a filter each layout space gets one. The format comes from the fields below, or from a **Macro**: draw one page the way you want it, save it as a window or page macro and choose the file here. The pages take their identifiers from **Start page** and, where **Page sorting** says so, from the item. Generating the project reports updates these views too and adds the missing ones.

{cmd:edit.go_to_all_representations} on a device lists the views that show it too, and highlights its lines there.

Auxiliary lines of the layout space appear dashed. A view of single items shows only the lines beside them.

<a id="busbars"></a>
<!-- help: Busbar (bending); Copper rail; Bending tables; #copper_part -->
### Bend copper busbars

1. Draw the form in the outline editor ({cmd:master.new_outline}, type **Form (copper)**): lines from the origin on, one after the other.
2. Choose {cmd:insert.copper_busbar}. Give the part, the form and the bending radius. **Flat bending** bends over the wide side, **Edgewise bending** over the narrow side. If the part's 3D macro has a bent busbar in it, the macro gives the form and the radius.
3. Click where the busbar goes. N puts it into a new copper bundle; on a busbar it joins the bundle of that one. **Turned by 180° behind the surface** in the line above the view puts it on the back.

A click selects the whole copper bundle, with Shift one busbar. The layout space navigator lists the bundles under **Copper bundles**. While you place a busbar, the bundle it joins has a coloured outline; **Active copper bundle colour** in the 3D settings changes the colour.

To shape a busbar, choose one of these and click a grip. You can type a value instead of the last click.

* {cmd:view3d.copper_length} moves an end.
* {cmd:view3d.copper_angle} turns everything beyond a bend. An angle of 0 takes the bend out.
* {cmd:view3d.copper_positions} moves a bend or a leg along its arrows. Both ends stay.
* {cmd:view3d.copper_new_position} adds a bend: click the end that stays, then the place. A wide side gives a flat bend, a narrow side an edgewise one.

{cmd:edit.copper_rail} shows the copper bundle, the radius of each bend and the unfolded length. **Prefabricated** protects the shape.

A busbar placed on another one takes over its cut-outs. If you switch off the automatic update in the settings, use {cmd:view3d.copper_cut_outs} after a change. Click a busbar and then a leg of another one to give cut-outs on by hand.

{cmd:settings.bending_tables} holds how much length a bend uses, per thickness and radius. The unfolded length comes from it. Click a radius or an angle in the table to change or delete it.

<a id="thermal"></a>
<!-- help: #thermal_results; Calculate total power dissipation -->
### Calculate heat and weight

* {cmd:tools.power_dissipation} adds up the power dissipation of the placed parts for each air-conditioning field. Give the enclosure or mounting panel, or single devices, the number of their field in their properties first. The dialog lists the fields. **Display all fields in the project** adds those of the other layout spaces. You can enter the temperatures and how the housing stands there.
* {cmd:tools.power_distribution_check} reports fields where one half gets much more heat than the other.
* {cmd:view.power_density_3d} colours the devices by the heat for their area.
* {cmd:view.airflow_3d} draws where devices take in cold air (blue) and blow out warm air (red). For a climate control unit it is the other way round. {cmd:view.cooled_area_3d} shows how far its cold air reaches. {cmd:view.airflow_area_3d} shows the areas to keep free.
* {cmd:tools.enclosure_weight} adds up the weight.

The values come from the parts. A part without a value counts as nothing. An assembly without a weight has that of its components. The airflow comes from the placement's properties under **Thermal design**: the angles (0 is straight away from the mounting surface, 90 is up), the reach and the area to keep free. The 3D macro of a part can bring them.

<a id="cut-outs"></a>
<!-- help: Cut-out; Locked area -->
### Place holes and cut-outs

1. Choose {cmd:view3d.cutout} or {cmd:view3d.cutout_pattern}. The line above the view has the type and the sizes, or the drilling pattern.
2. Click where the hole goes. {cmd:view3d.next_handle} changes the corner or side that sits on the mouse, and several cut-outs can be placed in a row at one distance.
3. Double-click a cut-out to change its type, its size or its place as numbers.

{cmd:view3d.area_size} moves the sides of a locked area. A locked area takes no devices, a restricted cut-out area takes no holes. A hole of a rail or duct that would lie in it moves along the item to the nearest free place.

<a id="machining"></a>
<!-- help: Machining export; #export3d; Production planning -->
### Give data to production

* {cmd:tools.machining_export} writes holes and cut-outs of panels and doors as DXF or for a machine. A machine scheme assigns drills to diameters. The export uses the values in the window; saving the scheme keeps them for the next time.
* The cutter runs inside the edge of a cut-out. An NC outline is milled by its record for the machine; without one the message after the export says that it was milled like a standard cut-out. With **Rework fins** a second program takes off what holds the sheet.
* {cmd:file.export_3d} writes layout spaces as STEP, VRML, IFC or glTF. The settings of a format are kept as a **Scheme**. **Apply to entire project** takes all layout spaces.
* {cmd:file.export_3d_pdf} writes layout spaces as a PDF whose 3D models can be turned, see [Export a PDF](pages.md#export-pdf).
* {cmd:file.export_design_space} writes one STEP file per part and an XML list of where the parts stand, for a mechanical CAD system.
* {cmd:file.export_production_planning} writes the machining of enclosures as AutomationML.
* {cmd:view.drilling_view_3d} shows all holes through the devices.

<a id="wire-fabrication"></a>
<!-- help: #wirefab_export; #wirefab_report; #wirefab_machine; #wirefab_format; #wirefab_part_chooser -->
### Export wires for a machine

1. Route the wires. Select them in the wiring manager, a navigator or the 3D view, or select nothing for the whole project.
2. Choose {cmd:tools.wire_fabrication}, or **Export…** in the wiring manager.
3. Choose the machine. **General wires parts list** is a table any program reads.
4. Choose a **Scheme**. **…** opens the machine's schemes: folder, file name, limits, commands and labels.
5. Click **OK**. The result shows how many wires were exported, where the files are, and which wires the machine cannot process and why.

A wire is exported once. **Export manufactured wirings again** repeats it. Wires that are too short are written with the machine's shortest length.

The files are tables with a column for each value. They are not the machines' own file formats, so the machine's software has to read a table.

In a scheme, the tabs depend on the machine. **Conductor termination processing** says what a crimp or a cable lug means for the machine, and **Machine command** says which command does it up to a cross-section. For Komax, **Wire termination processing** has a row for each step at a wire end. A row with a part number applies only to wires that got that part. **Labeling** puts texts together from **Format elements**. **Update** adds rows for what the routed wires have.

The shipped scheme cannot be changed. Type a name and click **New…** to make your own. The company settings **Wire fabrication** switch machines off that you do not have.

<a id="wire-removal"></a>
<!-- help: #wirefab_removal -->
### List wires that are no longer needed

{cmd:tools.wire_removal_list} lists wires that were exported and whose connection was deleted since. Without **Only deleted connections** it also lists wires that changed their length.

<a id="category-terminations"></a>
<!-- help: #wirefab_categories -->
### Set terminations by connection category

A connection point pattern normally says how a wire ends there. For patterns without that, open the project settings **Wire termination processing** and click **Termination by connection category…**. Give each category, such as **Screw** or **Push-in**, a termination. The default termination applies to connection points without a category.

## Reference

<a id="view-commands"></a>
### What the 3D view can show

| Command | Shows |
|---|---|
| {cmd:view.mounting_aids} | mounting surfaces, points and handles |
| {cmd:view.connection_points_3d} | connection points with their names, on see-through devices |
| {cmd:view.connection_directions_3d} | the direction wires leave each point in |
| {cmd:view.routing_network_3d} | the paths wires can take |
| {cmd:view.drilling_view_3d} | holes and cut-outs |
