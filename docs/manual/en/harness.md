# Wire harnesses

A wire harness is a bundle of wires with connectors, made on a board and then built into a machine. This chapter covers the harness library, designing the harness in 3D, the nailboard drawing for production, and the link to the schematic.

## Basics

<a id="harness-project"></a>
### Library, project and documents

* A harness library holds the parts for harnesses: wires, connectors, terminals, seals, protections, with 2D and 3D views.
* A harness project has variants. Each variant has 3D documents, nailboards, cable drawings and reports.
* There are two kinds of 3D document. In a workspace you work at the real position in the machine. On a workdesk the harness lies flat, without a machine around it.

Harness projects and libraries are files of their own, beside the schematic project.

<a id="harness-steps"></a>
### The way of a harness

1. Take connectors and wires from the schematic.
2. Place the connectors in 3D and draw bundles between them.
3. Route the wires through the bundles. Lengths and diameters follow.
4. Derive the nailboard and the reports.

## Proceed as follows

<a id="harness-definitions"></a>
<!-- help: panel:Wire harnesses; Delete; Rename; #harness_new_window; Export wire harness data; Synchronize wire harness data -->
### Define harnesses in the schematic

{cmd:data.harness_navigator} lists the wire harnesses and cable units of the schematic project. **New** creates a definition. **Place** in its context menu draws it as a box around its devices on a page. In the properties of plugs, wires and cables enter the name of their harness.

**Export…** writes the data of a harness for a harness program. **Import…** reads changes back and shows them for approval first, with a column for each property. **Only relevant columns** hides those without a change. An export takes the selected harnesses, or everything with **Apply to entire project**.

<a id="new-harness"></a>
<!-- help: New harness project; #harness_structure; #harness_project_files; #harness_restore; #harness_delete -->
### Create a harness project

* {cmd:harness.project_wizard} asks for name, folder and the number of variants.
* {cmd:harness.project_from_schematic} creates one with the data of the open schematic.
* {cmd:harness.project_structure} shows variants and documents. The context menu adds, copies and revises them. Project files such as data sheets can be attached there too. A sign marks each drawing and report that is out of date: **Update** on it or on a node above it fills it again.

At the project's node the structure window lists its **Electrical options**, and at a variant's node the **Electrical configurations**: each is a name with the options it has. Change them in the table. A new name goes to everything that uses the old one, and a deleted option leaves its configurations and objects. You can also paste rows from a spreadsheet.

**Save as template** on the project keeps its options, configurations, active library and description for new projects. **File**, **New** lists these templates under **Harness projects**: double-click one and give the new project a name and a location. **Save as template** on a workspace or workdesk keeps its settings, and **Add from template** makes a new one with them.

{cmd:harness.restore_backup} brings a project back under a new name, or over the old one with **Overwrite existing project**. To remove a project, right-click it under **File**, **Open** and choose **Delete project from history…**. Its files stay unless you tick **Delete project files**, and its backups stay unless you tick **Delete project backup files** too.

For machine cabling choose **Cable assembly (machine cabling in cablespaces)** in the wizard. Such a project has cablespaces instead of workspaces and workdesks:

1. Import the machine as a 3D model.
2. Bring in the parts, cables, cable units and wire harnesses with {cmd:harness.hub} or the document panel's **Import**. In a cablespace units and harnesses are not made by hand.
3. Route the cables, then look at the tasks list for bending radii, missing attached parts and contradictions.

<a id="hub"></a>
<!-- help: #harness_hub; #harness_hub_sources; #harness_hub_progress; #harness_hub_filter; #harness_hub_export -->
### Take over schematic data

1. Open {cmd:harness.hub} and click **Import project**. Choose a schematic project or an exchange file, then the wire harnesses and cable units to show. For a project the **Layout spaces** tab brings its enclosures, rails and ducts along.
2. Click an item's **Place** and then its position in the 3D view. **Place all** places what is selected, a cable with its connectors. Wires and cables whose ends are placed follow by themselves.
3. After changes in the schematic click **Update**. Yellow items differ from the document, and each offers what puts it right: **Replace**, **Reconnect**, **Reposition**, **Delete**, **Reset nesting** or **Assign wire harness**.

Placed items are grey. The context menu excludes an item, marks it for deletion in the schematic or selects its object in the document. **Place setting** says how it is placed the next time: as its library part, as a rapid prototype, or as an accessory with or without graphics. The heading's context menu hides columns.

**Filter editor** builds filters from conditions and keeps them with the document or for the whole project. **Manage sources** changes what is shown, and **Disconnect** makes room for another source.

**Export to schematic** writes the selected parts, wires and cables with their lengths to an exchange file. In the schematic, synchronize the wire harnesses with that file.

Under **Schematic platform properties** the document panel shows the values the schematic gives a selected object. They can stand in labels and property tags.

<a id="harness-lists"></a>
<!-- help: #harness_import_wizard -->
### Take over lists from text files

**Import** in the document panel reads bundles, connectable objects, their names alone or wires from a CSV or text file in UTF-8.

1. Choose the file, and a template if you have saved one.
2. Tick the characters that separate the columns. The first rows show below as they are read. You can leave out rows by their first character and limit the columns and rows.
3. Say which column holds what. Columns named like the fields are found by themselves, and a field can stay without a column. Bundles have two tables, so these two steps come twice.
4. Set the options. **Update existing ones** with **Update changed objects** moves or connects again what the document has, by name and part number. **Save as template** keeps the settings for the next file.
5. Click **Start import**. The result lists what was made, changed and left out.

A file with bundles has a section `[ControlPoints]` with name, X, Y and Z, and a section `[Bundles]` with name, colour and points. Bundles that name the same point meet there. A part the library lacks becomes a task, or a prototype with **Use rapid prototype parts**.

<a id="harness-3d"></a>
<!-- help: #harness_document_panel; #harness_part_navigator; #harness_part_placing; #harness_draw_path; #harness_accessories_dialog; #harness_connections_editor; #harness_auto_place -->
### Design the harness in 3D

1. Open a workspace or a workdesk.
2. {cmd:harness.part_navigator}: find a part and click its position. A double-click on the part puts it on the object you selected before, where that has a mounting point for it. The arrow keys go through several mounting points and Enter takes one. While the view waits for your click, only the placing options stay open. Switch **Place by click** off to see the list again.
3. {cmd:harness.draw_bundle}: draw the bundle from connector to connector. {cmd:harness.draw_wire} draws a wire between two pins.
4. {cmd:harness.wire_harness_create} makes a harness of the connected objects.

The navigator lists the parts of the library chosen in its toolbar. The category tree narrows the list down. Under **Query** set the number of pins, hide kinds of pins and parts, and add conditions, which must all hold. **Start query** runs it and **Stop active query** shows every part again. The right pane shows the part's picture, properties and documents. The same list opens wherever a library part is asked for.

Above the view are the handles and what your clicks aim at.

* Click an object to select it. Ctrl+click adds one. Alt+click lists all objects at that spot. Drag a frame to the right to select what lies inside it, or to the left to select what it touches too.
* **Move**, **Rotate** and **Scale** show handles on the selection. Drag one. The outline shows where the objects go, with everything that is mounted on them.
* Click a selected path's points and drag them. Drop the end of a wire on a pin to connect it there. {cmd:harness.control_point} adds a point.
* While you draw or place, the next point goes where the mark is. **On surfaces**, **In free space** and **On key points** choose what it may take. X, Y and Z hold it to an axis, with Shift to a plane.
* While you place a part, R turns it and G holds it by its next point.
* The right button finishes what you draw. Otherwise it opens the commands of the object under it.

The document panel beside the view has the tree and the **Properties** of the selection. Type a position or an angle there and the object goes to it, unless it is **Anchored**. **Alternative parts** with **Replace** puts another part of the same kind in its place. **Supplier** is whom this one object is ordered from. **Routing** says through what a wire may be led. The documents and properties of the library part are below. **Quick actions** above the tree shows or puts away the buttons of the rows.

The home button under the navigation cube goes to the home view. With Shift it keeps the view as it is for that.

To place a cable, choose **Place cable** and its part, then draw it. When it ends in the open, its levels follow: jackets, twisted groups and wires.

1. The window names the level and the end whose turn it is. Click points for its way, then the pin it goes to.
2. The right button ends it at its last point. Without a point it stays where the level around it ends.
3. Wires on a grouped pin are assigned to its pins in the window that opens at the end.

A cable that carries a connector at each end asks which to **Place first**. Choose the other under **Place now** to put it down with the next click, without points in between. **Release cable end** in the cable's context menu frees an end from its connector.

A ribbon cable goes to ribbon grouped pins only. It runs through one with the **Inline** property. Under **Organizers** each of its points can be folded, or sends off a branch with the wires you choose.

The **Tree view** of the document panel lists every object under what it belongs to. A connector holds its pins, a pin the wires on it, a wire its two ends. The keys + and - open and close the selected row, * and / all of them. While you draw a wire, click a pin in the tree to use it. The context menu of a row has its commands, for example **Activate wire** or **Connect shield**.

The document panel beside the view shows the properties of what is selected. It has sections for ties and labels, protections, options, dimensions and tasks. Seals, plugs and wire terminals can be placed for all pins at once with **Auto place attached parts**.

* A wire terminal comes with the crimp applicators of its part. Choose one for it under **Attached parts**; reports and wire lists show it.
* A label shows its text and the value of each variable under **Ties, labels and accessories**.
* The ends of a conductive shield have **Connect** and **Disconnect** under **Shield ends**, once its cable is attached to a connector.

<a id="harness-align"></a>
<!-- help: #harness_align; #harness_aid -->
### Align, repeat and annotate

* {cmd:harness.align_surfaces}, {cmd:harness.align_edges} and {cmd:harness.align_points}: click the surface, edge or point of the object that moves, then the one it goes to. {cmd:harness.align_auxiliary} does it with handles, mounting points and coordinate systems. The preview shows the result. N turns the object to the other side, and under **Locked axes** you choose what may not change. The space bar starts the last of these commands again.
* {cmd:harness.copy_shape} takes the course of the selected path and {cmd:harness.paste_shape} gives it to another. Ctrl+click the path near an end to start from that end.
* **Create pattern** under **Patterns** in the document panel repeats the selected parts in rows and columns. The view shows the copies before you make them, and the ring turns them. **Mandatory accessories** and **Optional accessories** come along when ticked. A pattern is moved, replaced and deleted as a whole.
* {cmd:harness.auxiliary_point}, {cmd:harness.auxiliary_line}, {cmd:harness.auxiliary_plane} and {cmd:harness.auxiliary_system} are drawn by clicks and help to place other things. A part you place on one follows it.
* {cmd:harness.annotation}: click what the note is about, then where the text goes. Click free space first for a note without a line.

At a simply folded point of a ribbon cable two arms show how the cable comes in and goes out, with the angle between them. Drag one and that side of the cable turns, with Ctrl in steps.

<a id="harness-look"></a>
<!-- help: #harness_measure -->
### Find, measure and look inside

* **Find and view** in the document panel searches the document. Choose a kind of object and what to compare, then type the value. Click a column head to sort the results. A click selects the object, a double-click zooms to it, and the right button opens its commands.
* {cmd:harness.measure}: choose **Linear distance** or **Continued distance**, then click the points. The right button ends a chain, and the window shows the total. Delete takes the measurement away, and so does the next command. On a page of a drawing the points go to the control points near them.
* **Cutting planes** cut the models open that allow it. Give a new plane a name, then click **Pick a surface** and a surface of the model, or type its direction. The slider moves the plane.
* **Views** keep how you look at the document. **Add view** keeps the view you have now. The right button on a view replaces, applies or deletes it.
* {cmd:harness.show_auxiliary} shows or hides what helps to place things: auxiliary objects, notes and the coordinate systems, handles and mounting points of the parts.

The part navigator lists under **Placement history** what you placed since the document was opened, and under **Bookmarks** the parts you use often. A double-click places the part as its type asks: a wire or a cable is drawn, a seal or a label attached. Bookmarks are your own and work in every project, whatever library it uses. **Add bookmarks** takes them from the open library, with Ctrl several at once.

<a id="harness-attach"></a>
<!-- help: #harness_attach -->
### Attach parts and lay protections

Choose the part in the part navigator first.

1. {cmd:harness.attach}: click what the part goes on, in the view or in the tree. A cavity seal goes on a pin with a wire, a cavity plug on a pin without one. A wire terminal goes on a wire end or a pin, a cable tie or a label on a path. Any other part becomes an accessory of what you click.
2. On a grouped pin you are asked for the pin.
3. Click the next place, or press Esc to stop.

An object you selected before takes the part at once. {cmd:harness.attach_graphical} gives a wire terminal or an accessory its geometry. {cmd:harness.attach_accessory} attaches any part for the lists and reports only.

Ties and labels keep their distance along the path when the path changes. **Repeat cable tie** spreads them evenly, on a surface protection over what that covers.

{cmd:harness.place_protection} lays a tape, sleeve or tube over the bundles between the points you click. Points in the open make a bundle of their own. With **Stretch and shrink** under **Surface protections**, each click on a neighbouring bundle covers it, or uncovers it again.

<a id="harness-trays"></a>
### Place cable trays and ducts

1. {cmd:harness.place_cable_tray} or {cmd:harness.place_cable_duct}, then set width and height. For a duct choose a part, or leave the part empty for a rapid prototype.
2. Click the points. Started on a face, the open side points away from that face.
3. **Angle** holds the next segment of a tray or duct to an angle. **Vertical** makes a tray climb; back in **Horizontal**, the first point levels it out.

A tray that starts or ends on another is joined to it. Drag the common end and all of them follow. Into a duct with fingers wires go at the nearest slot, into a solid one at its ends. Hold the pointer over a tray or duct to see the length of the segment.

<a id="harness-points"></a>
<!-- help: #harness_points -->
### Join, split and loop bundles

* {cmd:harness.merge_points}: click what is moved, then where it goes. A point of a bundle goes onto another bundle and makes a branch there. A bundle and a clip, a leading part or a component join the same way. What was joined stays together when one of them moves.
* {cmd:harness.merge_bundles}: click the point where two bundles meet. One bundle is left.
* {cmd:harness.split}: click a bundle or a cable tray where it is to be split.
* {cmd:harness.place_loop}: click where a path stores extra length. Set diameter, turns or the length under **Organizers**.

* {cmd:harness.remove_special}: click a splice, fuse, light, capacitor or resistor on a path, then where it goes. A control point stays on the path.

Each command goes on until you press Esc. In the tree you can click clips and components too.

A splice or another special component you place on a path sits on it and moves with it.

<a id="harness-prototypes"></a>
<!-- help: #harness_prototype -->
### Work without a library

A rapid prototype stands for a part you do not have yet. No library is needed.

1. Open **Rapid prototypes** in the document panel and click a kind, or use its command, for example {cmd:harness.prototype_cable}.
2. Set size, colour, wires or pins, then click **Continue** or press the right mouse button. Without **Show before placing**, the project's defaults are used at once.
3. Draw the wire or cable as any other, or click where the part goes. The space bar takes the last prototype up again.

A dashed square marks prototypes in the tree. With one selected, the same section adds wires and pins and changes its properties. For a branched ribbon cable it asks for the pin new wires go to. {cmd:harness.replace} puts a library part in its place.

<a id="harness-replace"></a>
<!-- help: #harness_mismatch; #harness_update_parts -->
### Replace and update parts

1. Choose the new part in the part navigator and select what it replaces, objects of one kind.
2. {cmd:harness.replace}. Names, places and wire ends stay. If the new part lacks something that is in use, for example a pin with a wire, nothing is replaced and a window lists what is missing.

{cmd:harness.update_parts} lists the parts that are newer in the library. Tick those you want and click **Update**.

<a id="harness-reconnect"></a>
<!-- help: #harness_reconnect -->
### Move a wire to another pin

{cmd:harness.reconnect}: click the wire or ribbon cable, then the pin its end leaves, then the pin it goes to. On a part with several pins, choose the pin in the window. Repeat, or press Esc.

<a id="harness-cable-units"></a>
<!-- help: #harness_cable_unit -->
### Put objects into cable units

1. Select the objects and choose {cmd:harness.add_to_cable_unit}. A single object goes straight into the only unit there is.
2. Otherwise choose the unit and tick what goes in: with a cable, its connectors, labels, ties and protections are offered too. You can select more objects meanwhile.
3. **OK** adds them. With nothing ticked, an empty unit is made.

An object is in one unit at most. **Modify cable unit** in the menu of a unit shows its content.

<a id="harness-groups"></a>
<!-- help: #harness_related -->
### Group objects in boxes, complex entities and terminal strips

The document panel makes the groups, each in a section of its own: **Boxes**, **Complex entities** and **Terminal strips**.

1. Select the objects and choose **Add to box**, **Add to complex entity** or **Add to terminal strip** in the section or in the menu of an object.
2. With several groups of that kind, click the one you mean in the tree.
3. For a complex entity, the window **Related objects** shows what comes along because it is needed, such as the connectors of a cable. Tick what else belongs to it.

A box can lie in another box. A graphical accessory leaves its box together with the part it sits on.

To use a part of a design again, select it and press {cmd:edit.copy}. {cmd:edit.paste} makes a complex entity of the copies in the open document, also in another project or in a second running Seized Schematic. A cable brings its connectors. Names that the document has given already are counted on: X1 becomes X2. The copies lie on the places of the originals, so move them afterwards.

Terminals carry the name of their strip before their own, such as X1:3. **Place all accessories** puts the accessories of a strip in line behind its last terminal, in the order of its **Part sorting**.

<a id="harness-workdesk"></a>
<!-- help: #harness_bend; #harness_dimension; #harness_background -->
### Work on a workdesk

1. {cmd:harness.bend_segment}: click the point a path bends at, then the point beside it on the side that turns. The mouse turns that side in the steps of the radial grid. Click to keep it. Esc ends.
2. Every segment of the selected path has a dimension. Click one to edit it: type a new **Segment length** or **Distance** and choose under **Anchor point** which end stays. **Flipped** puts it on the other side and **Additional space** moves it away. Del removes it and **Regenerate** in the document panel brings removed ones back.
3. {cmd:harness.import_drawing} lays a DXF or DWG drawing behind the harness. Click its lower-left corner, then where its right edge goes. {cmd:harness.import_image} does the same with a picture, by two opposite corners. Instead of clicking, type the position and the size and choose **Place**.

A chosen drawing or picture shows its size, scale, rotation and border colour as properties. A picture can lose its **Keep aspect ratio**. The project keeps a copy of the file. The lines of a drawing are shown, not its texts. A DWG needs the converter from the settings.

On nailboards and cable drawings a picture is placed with {cmd:draw.image}. Its **Border colour** draws a line around it.

<a id="harness-route"></a>
<!-- help: #harness_routing -->
### Route wires through bundles

In the routing window choose what wires may use, for example bundles and cable ducts, and click **Auto route all**. **Manual route** takes the segments you click, also for a surface protection. **Route path segment** pulls a path through one more segment; click the path itself first to choose which stretch goes there. The diameter of each bundle follows from the wires in it.

<a id="harness-tasks"></a>
<!-- help: panel:Tasks -->
### Check the harness with the tasks list

1. {cmd:harness.tasks} docks the tasks list on the right.
2. **Perform task processing** checks the open document: bending radii, collisions, stripping lengths, missing seals, newer parts and much more. Run it again after changes.
3. Click a task to select what it is about, or double-click to zoom to it.
4. **Resolve task** puts it right. In blue it does so by itself, otherwise it opens what you need, for example the part navigator. Tasks without the button are resolved by hand.

**Resolve all tasks** takes every blue one. **Resolve selected tasks** takes the ticked ones, if all of them are blue. Both are in the menu of a task too.

You can add tasks of your own. Resolved, they stay in the list, struck through. In the **Task manager** you tick the kinds of task a filter shows, and save, export or import filters.

Cable units are checked with every change. One that is not valid is not offered for cable drawings.

<a id="nailboard"></a>
<!-- help: #harness_nailboard_wizard; #harness_nailboard_sources; #harness_board_window -->
### Create a nailboard

1. {cmd:harness.nailboard_create} asks for a template, the harnesses, an electrical configuration and the display configuration.
2. The nailboard is a page at a scale of 1:1. Move branches so that they fit the board; the lengths stay.
3. The nailboard window has the display settings, tables and dimensions.
4. **Move segment** turns a branch: click it, then click its new direction. **Move component** moves a whole harness or a part of it.
5. **Shrink segment** draws a long stretch shorter, with a gap. Click two points and then how long the stretch is drawn. Dimensions keep the true length.
6. **Place nail**, **Annotation** and **Spider diagram** work in the same way: click what they belong to, then where they stand. Esc ends a command.
7. After changes in 3D, update it under **Drawing source**. Your arrangement stays.

{cmd:harness.cable_drawing_create} makes drawings of cables with connectors at their ends. It asks the same questions.

<a id="nailboard-objects"></a>
<!-- help: #harness_board_compare_wizard -->
### Find, move and highlight objects on a drawing

The nailboard window stays beside an open nailboard or cable drawing. It follows the page you work on. If you closed it, {cmd:harness.drawing_window} shows it again.

1. The tree lists everything on the drawing. Click a row to select it, with Ctrl or Shift for several. **Filter** keeps only the rows that match. The signs in a row hide, lock or highlight the object.
2. **Properties** shows the selected objects. Type a position, or use the buttons to move, turn and scale by a step. The lengths of the harness stay.
3. **Environment** in the tree holds the grids. **Snap to global grid** puts points on it, whether the grid is shown or not.
4. Under **Views**, **Save view** keeps the part of the sheet you see. A view can also bring back the highlights it was saved with.
5. **Highlight colours** are the project's own. They are offered wherever you highlight something permanently.
6. A whole harness is a row of its own under **Wire harnesses**. Its **Scale ratio** draws it smaller or larger, for example 1:2. Dimensions keep showing the true lengths.
7. A text you wrote yourself can show a value of the drawing or the project. Select it and click **Formula…**.
8. An imported drawing is one row under **Free symbols**. Its name is the file's until you change it. Under **Properties** you can also turn it about three axes and set its height **Z**. The page shows it from above, and a higher symbol covers a lower one.

To compare two nailboards, select one in the project's structure and click **Compare…**. Choose the second nailboard, the kinds of objects and the properties. The results stand under **Compare** in the nailboard window. Double-click a result to go to the object, on the second nailboard if only that one has it. An object that only got another name shows as one result, **Name**.

Press H to hide the selected objects. **Isolation** shows only what you selected, and commands reach nothing else, until you switch it off. With **Interactive visibility** the page shows hidden objects in pale colours: a click shows one again, the right button hides one. Under **Search** you find objects as in a 3D document.

<a id="nailboard-sheet"></a>
### Add a border and a header, and print

1. Under **Borders and headers**, choose a drawing border or a drawing header from the library, click **Place border** or **Place header**, and click its lower left corner on the page.
2. Open a header in the list to see its fields. They show the general info of the drawing. Switch **Lock value** off to type your own text. The library keeps its header as it is.
3. Under **Print frames**, click **Place print frame** and click the lower left corner of what you want to print. Set the paper, the scale and, for a large drawing, the number of columns and rows. Each field of the frame prints on one sheet.
4. Choose a printer for the frame and click **Print**. {cmd:project.print} prints the frames of a drawing too. **Properties…** opens the settings of the printer. The paper you choose there is the paper of the frame.

Without a print frame the page prints on one sheet. The frame itself is never printed.

<a id="nailboard-template"></a>
### Reuse a drawing as a template

Under **Drawing template**, choose what a template keeps, then click **Save as template…**. A new drawing takes a template in its first steps, an existing one with **Apply template…**. The tables fill themselves from the harnesses of the new drawing.

<a id="harness-display"></a>
<!-- help: #harness_display_configurations -->
### Set how drawings look

{cmd:harness.display_configurations} holds the display configurations of the project. One configuration says how every kind of object looks in nailboards and in cable drawings.

1. Choose a configuration, or type a name and click **Add** or **Clone**.
2. Choose **Nailboard** or **Cable drawing**, then the kind of object on the left. Its colours, sizes and other settings are on the right.
3. **Decorations** adds a text, a value or a symbol beside each object of a kind. A formula can say when it is shown.
4. **Item numbers** gives each type of part its own numbers, with text before and after them.

**Wire symbols** draws a symbol of the library for each wire, inside the 2D pin that the wire connects to. **Choose from library…** picks it.

A cable drawing shows the first 2D view of a part. **Place additional views** puts the others beside it. With **Show wire symbols** off, a selected symbol shows no wires in its pins.

**Place 2D drawing…** in the nailboard window puts a drawing header, a border, a nail or a symbol of the library where you click. Its texts with a formula follow the document. With **At a control point** ticked you pick a control point first, and the drawing stays beside it.

A drawing changes when you choose the configuration in its nailboard window and click **Apply**. **Avoid display configuration** lets the selected objects keep their own look.

<a id="harness-tables"></a>
<!-- help: #harness_table_window -->
### Place tables, item numbers and a raster on a drawing

These are in the nailboard window, under **Tables and balloons** and **Raster**.

1. Choose the kind of table, for example a parts list, a wire list or the drawing's notes, and click **Place table**. Tables of connectors and of other single parts also ask for the part.
2. **Edit…** opens the settings of the table: its title, columns, filter, order and look. **Edit together…** changes every table of the kind.
3. A table without settings of its own looks as the display configuration says. **Follow the display configuration** takes its own settings away again.
4. **Balloons for all** puts the item number of the parts list beside every part. **Balloons for selected** does so for the parts you select. A balloon you move keeps its place beside its part.
5. A raster divides the drawing into fields. Wire lists can then say in which field a part is.

Tables, balloons and the raster are drawn again when you update the drawing.

A filter is a list of conditions, joined by **And** or **Or**. A group in the list is joined the other way. You can also type the filter, for example `Length > 100 AND Color LIKE R*`.

<a id="harness-instructions"></a>
<!-- help: #harness_instructions; #harness_instructions_pdf -->
### Write a work instruction

1. {cmd:harness.instructions} opens the list for the open 3D document. **Add scenario** begins an instruction. Double-click it to open it.
2. Turn the view, hide, highlight or cut what the step is about, and click **Add step**. The step keeps the view as it is.
3. Double-click a step to write its **Short description** and **Details**. The buttons above the text make the marked words bold, italic or underlined and its lines a list. The toggles say which parts of the view the step brings back.
4. **Replace view in the step with current view** corrects the view later. **Previous step** and **Next step** go through the instruction, on the last step **Add step** goes on writing. With **Apply view when changing steps** the 3D view follows.

Drag scenarios and steps to put them in order. Ctrl and Shift choose several for **Copy**, **Done**, **Reset** and **Delete**. **Paste** also works in another document or project: it finds hidden and highlighted objects by their names there.

**Export to PDF…** writes the chosen scenarios, or all when none is chosen. Choose the paper, the font and how many **Steps on a page** there are. The export to HTML takes the instructions along too.

<a id="harness-html"></a>
<!-- help: #harness_html -->
### Pass on a 3D harness as a web page

1. {cmd:harness.export_html} writes 3D documents to one file that any browser opens, also without a network. Choose the folder and the **File name**.
2. Tick the documents, or a variant for all of its documents. **With the saved views** and **With the work instructions** add those of each document.
3. **Paths in 3D exports** says how wires and bundles are written. **Drawing of HTML files** can be set to Canvas 2D for browsers without 3D graphics.
4. Choose **Export**.

The page opens as you see the document now: its camera, what is hidden or highlighted, and the cutting planes. The reader turns the model, clicks an object for its properties, chooses a view or goes through the steps of a work instruction and marks them done. The marks stay in the reader's browser.

<a id="harness-reports"></a>
<!-- help: #harness_report_wizard; #harness_report; #harness_report_settings; #harness_bom_ids; #harness_translation_editor -->
### Create reports

{cmd:harness.report_create} creates a table, for example a parts list or a cutting list. Click a column header to sort by it, and right-click it to hide the column. **Settings…** has all columns, the filter and the options of the report. Then choose **Export**. A report shows, sorts and adds up the same rows on screen and in the file.

A report keeps its rows until you update it. When the project has changed since then, the report says **Out of date**: choose **Update** to fill it again. **Update** on a node of the project tree updates every report and drawing below it. An export writes the rows of the last update.

**Project BOM IDs** gives each part of the project a number that stays the same in all reports. Tick **Use Project BOM ID in bill of material reports** there to show it in the parts lists. {cmd:harness.translation_editor} holds the texts of reports and drawings in other languages. To show a report or drawing in one of them, tick **User-defined translation** in its settings and choose the language.

**Process to** hands a report to another program that you name in the settings for each type of report. You can go on working while it runs.

<a id="harness-settings"></a>
### Set defaults for harness work

{cmd:settings.open} has three groups of pages for harnesses: **Harness projects**, **Harness library** and **Harness data exchange**. They count at three levels.

1. Your own settings hold colours, separators, folders and the units of the library. They go with you from project to project.
2. The project's settings hold the grids of the workdesk, the names in the trees, the electrical classes and the style sheets of the reports. Everyone who opens the project gets them.
3. The open drawing or 3D document has its own page. A new document takes over the project's values. Changing the project later does not change documents that exist.

With **Keep the original file** on, a 3D model you import keeps its file. **Save original file…** writes it out again unchanged.

A name in a tree is a template of properties and separators. Drag the pieces into the order you want, or use the arrows. A separator with **Hide beside empty values** disappears when the value beside it is empty.

The hub has **Additional settings**: which pins and wires it adds, and under **Property tag schemes** what stands on the tag of each kind of item. To take schemes to another project, type a file name there and click **Export**, then **Import** in the other one.

In the window of the rapid prototypes, **Save as the project's defaults** makes new prototypes of that kind start with the settings you see.

<a id="harness-library"></a>
<!-- help: #harness_library; #harness_library_upgrade; New library; Connect to library; New part; Import external data; #harness_library_statistics; #harness_library_save; #harness_library_batch; #harness_library_import; #harness_library_import_result; #harness_awg_chart -->
### Maintain the harness library

1. {cmd:harness.library_new} creates a library, {cmd:harness.library_open} opens one.
2. **New part…** creates a part of a type, for example a connector with its pins. **Import external data…** reads parts from tables and exchange files.
3. The 2D window of a part holds its drawing for nailboards. The 3D window holds its model, its pins and the points where wires leave.

The window shows the categories on the left, the parts of the chosen category in the middle and their data on the right. Click a category with the right mouse button to rename, export or delete it. The keys + and - open and close the chosen category, * and / all of them. A double click on a part opens it in its own tab. What the categories are divided by, such as manufacturer or status, is set in the settings on the page **Category tree**.

A new part is a draft until you save it. **Save** shows which parts have errors; a part with an error is not saved. Closing the tab of a draft asks the same.

**Export library…** and **Import library…** carry parts to another library. When a part is already there, choose whether to overwrite it, to keep both or to skip it. **Reload categories** files parts without a category under their type and supplier. **Batch actions…** change all parts at once, for example **Complete from function definitions**, which gives parts the pins and wires their function definitions name, **Statistics** counts them, and **AWG chart** lists the wire sizes in millimetres.

A library from an older version is upgraded when you open it. A backup is made first.

<a id="harness-master-data"></a>
<!-- help: #harness_library_master; #harness_synchronizer -->
### Keep a library in step with other master data

A harness library holds its part data itself. When your company keeps them in another parts database, a synchronizer carries every saved change from one to the other.

1. Open the library and choose **Master data…** in its Library menu. Choose the parts database, a file or one on a server.
2. Choose **Synchronizer…** in the same menu and click **Start synchronizer**. It goes on when you close the program.
3. **History** shows what was carried over last, and what failed and why.

A saved part whose data have not reached the master data yet is grey in the list. When both sides changed the same part, the later change wins. A part goes over with everything that belongs to it.

Under **Settings** you set how often the synchronizer looks for changes, whether it starts after login, and which libraries it keeps in step. When the setting **Integrated synchronization with master data** is on, the program does the work itself while the library is open; a dot in the status bar shows the state. On a server an administrator can install the synchronizer as a service, see the server's documentation.

<a id="harness-window3d"></a>
<!-- help: #harness_pin_mapping -->
### Build a part in the 3D window

**3D window** at the top of the part's page shows the part alone in the 3D view. The library window steps aside meanwhile; **Harness library** brings it back, **Close** ends the 3D window. On the left is the tree of everything in the part, on the right are the commands and the properties of the selection.

1. Choose a body, for example **Cylinder**, and click its points in the view. The size is shown while you move. The right mouse button ends a chain of points, Space repeats the last command, Esc leaves it.
2. Select by a click or by a frame; Ctrl adds to the selection. **Move** and **Rotate** under the handles show arrows and rings to drag. With Ctrl a ring turns in steps of 15°. Del deletes the selection.
3. **Import …** reads one or more files: STEP (also compressed), IGES, IFC, 3MF, glTF, STL, OBJ, VRML, Collada, 3DS, or DXF with 3D objects. An assembly keeps its parts as a tree. What cannot be read is named in the status bar. **Import 3D macro** takes the body, handles and mounting points of the macro named in the mounting data; the first time this happens by itself. **Update connection point pattern** puts the pins where the macro or the connection point pattern has them.
4. Place the pins, the handles and the leading paths. **Pin mapping** connects the pins of an assembly with the pins of the parts inside it.

Shift+click puts the object under the mouse into the middle of the view. Alt+click lists everything that lies under the mouse. **Zoom to area** enlarges a frame that you draw.

<a id="harness-window2d"></a>
<!-- help: #harness_window2d_table; #harness_symbol_derivation -->
### Draw a part in the 2D window

**2D windows** at the top of the part's page shows the drawings that stand for the part in nailboards and cable drawings. A part can have several; the plus and minus buttons beside their names add and remove one. The tree is on the left, the commands and the properties of the selection are on the right.

1. Choose a shape, for example **Rectangle**, and click its points. You can also type the values in the bar below the drawing. The right mouse button ends a chain of points, Space finishes it too, Esc leaves the command.
2. Drag an object to move it, or one of its small squares to change its shape. **Rotate** below the drawing shows a ring; with Ctrl it turns in steps of 15°.
3. **Annotation** puts a note with a line to a point. When the line starts at a corner, it follows that corner.
4. **Table…** asks for the cells first, then for two corners. The cells can come from a text file or an XML file. A double click on the table opens its settings again.
5. **Import drawing** reads a DXF or DWG file; click where its lower left corner goes.

**Symbol derivation…** makes the drawing from the 3D window. Turn the part on the left until it shows what you want, choose the lines, and click **Update** to see the symbol on the right. **Derive** puts it into the window.

The properties of a 2D pin say whether it is round or square, how large it is, its colour, and whether nailboards show it. A double click on a text opens its formula; in a wire symbol this works on every element. A formula can test the wire: **Is one of** compares with a list such as `black; GN`, and **Choose text** turns yes and no into two texts.

Undo and Redo work on the part while its window is open.

<a id="harness-styles"></a>
### Give bodies a material and paths a hatch

A material says how a body looks in 3D. A hatch says how a path looks in nailboards and cable drawings. Both have a name and lie in the harness library.

1. On the page **Style library** of the library window click **Material** or **Hatch** beside **Create**, and give the style a name.
2. For a material choose the colours and the transparency; the ball shows the result. **Browse…** adds an image to the material. Choose it as **Diffuse map** to lay it on the body, as **Normal map** to make the body look bumpy, or as **Reflection map** to let the body mirror it. One image covers 100 mm.
3. For a hatch switch on **Outline** for shapes beside the path, and the lines that run across it. The preview shows a straight path.
4. Select a body in the 3D window of a part, or an object in the 3D document, and choose the style. A surface protection has both in its part data.

A path or a protection can look different in one drawing only: select it there and switch on **Own hatch on this drawing** in the drawing's window.

In a project, **Edit** beside the choice changes the look of this object alone; the library stays as it is. **Reset** takes the style away. Click a style in the list with the right mouse button to copy or delete it; Del deletes it too.

<a id="harness-library-search"></a>
### Find parts in the library

Choose a saved query above the list and it starts at once. **Quick search** looks in part numbers, designations, descriptions, families and free properties. **Stop** shows everything again.

Under **Query** you make your own: click **Add condition**, choose a property, a comparison and a value. **Update/save** keeps the query under its name. The search field at the top of the program finds library parts and placed objects too.

<a id="harness-part-links"></a>
<!-- help: #harness_part_chooser -->
### Choose accessories and other linked parts

Open the part and go to **Additional info**. **Add…** under **Accessories** or **Alternative parts** opens the component navigator. It lists only parts that fit; choose several with Ctrl. An accessory has a count or a length, and may be placed graphically. The Del key removes the selected row.

The same navigator chooses the crimp applicators of a wire terminal and the connectors of a cable.

<a id="harness-functions"></a>
<!-- help: #harness_function_chooser -->
### Assign pins to function definitions

A part with pins has the tab **Function definitions**. Its number says how many pins still need one; until then the part is not saved.

1. **Assign default function definitions** makes fitting definitions for all pins.
2. Drag a pin onto another definition, or to **Unassigned pins** to take it out.
3. **Generate pins based on function definition** makes the pins a definition still lacks.

## Reference

<a id="harness-keys"></a>
### Keys in the 3D document

| Key | Command |
|---|---|
| P | {cmd:harness.part_navigator} |
| C | {cmd:harness.place_connector} |
| W | {cmd:harness.draw_wire} |
| B | {cmd:harness.draw_bundle} |
| M | {cmd:harness.move} |
| R | {cmd:harness.rotate} |
| Ctrl+Alt+S | {cmd:harness.scale} |
| Alt+M | {cmd:harness.move_segment} |
| . | {cmd:harness.control_point} |
| Ctrl+T | {cmd:harness.attach_graphical} |
| Ctrl+M | {cmd:harness.manual_route} |
| Ctrl+A | {cmd:harness.select_all} |
| H | {cmd:harness.hide} |
| S | {cmd:harness.show} |
| Ctrl+H | {cmd:harness.hide_others} |
| Alt+H | {cmd:harness.show_all} |
| A | {cmd:harness.interactive_visibility} |
| Ctrl+I | {cmd:harness.isolate} |
| Ctrl+P | {cmd:harness.highlight} |
| Shift+P | {cmd:harness.remove_highlight} |
| Ctrl+Shift+P | {cmd:harness.remove_highlights} |
| V | {cmd:harness.show_auxiliary} |
| Z | {cmd:harness.zoom_area} |
| L, J, K | {cmd:harness.aim_surface}, {cmd:harness.aim_free}, {cmd:harness.aim_key_point} |
| Shift+C | {cmd:harness.toggle_cutting} |
| Ctrl+B | {cmd:harness.add_bookmark} |
| 1, 3, 4, 6, 7, 9 | Views from the front, rear, left, right, top and bottom |
| 5, 0 | Isometric view, whole document |
| 8, 2 | Turn the view clockwise or back |
| Keypad dot, with Ctrl | {cmd:view3d.home}, {cmd:view3d.set_home} |
| Space | Repeat the last command that waits for clicks |

<a id="harness-keys-placing"></a>
### Keys while placing in 3D

These keys work while a command waits for points or a part is in hand. Z then locks the axis instead of zooming, so the key is shown in red in the keyboard shortcuts.

| Key | Command |
|---|---|
| X, Y, Z | {cmd:harness.lock_x}, {cmd:harness.lock_y}, {cmd:harness.lock_z} |
| Shift+X, Shift+Y, Shift+Z | {cmd:harness.lock_yz}, {cmd:harness.lock_xz}, {cmd:harness.lock_xy} |
| T | {cmd:harness.turn_placed} |
| G | {cmd:harness.switch_system} |
| Right arrow, left arrow | {cmd:harness.next_mounting_point}, {cmd:harness.previous_mounting_point} |
| N | {cmd:harness.reverse_alignment} |
| Backspace | {cmd:harness.remove_last_point} |

<a id="harness-keys-drawing"></a>
### Keys in nailboards and cable drawings

| Key | Command |
|---|---|
| M, R, Ctrl+Alt+S | {cmd:harness.move}, {cmd:harness.rotate}, {cmd:harness.scale} |
| Alt+M | {cmd:harness.move_segment} |
| A | {cmd:harness.segment_base} |
| Ctrl+L | {cmd:harness.add_gap} |
| Alt+F | {cmd:harness.free_drawing} |
| Alt+V | {cmd:harness.free_grid} |
| Alt+B | {cmd:harness.visible_grid} |
| Alt+C | {cmd:harness.invisible_grid} |
| Alt+K | {cmd:harness.key_points} |
| Ctrl+Plus, Ctrl+Alt+Plus | {cmd:harness.forward}, {cmd:harness.to_front} |
| Ctrl+Minus, Ctrl+Alt+Minus | {cmd:harness.backward}, {cmd:harness.to_back} |
| H, S | {cmd:harness.hide}, {cmd:harness.show} |
| Ctrl+H, Alt+H | {cmd:harness.hide_others}, {cmd:harness.show_all} |
| Ctrl+G, Ctrl+Shift+G | {cmd:harness.group}, {cmd:harness.ungroup} |
| Space | Repeat the last command |

<a id="harness-keys-library"></a>
### Keys in the library's part windows

These keys work in the 2D and the 3D window of a library part unless it says otherwise.

| Key | Command |
|---|---|
| M, R, Ctrl+Alt+S | {cmd:harness.move}, {cmd:harness.rotate}, {cmd:harness.scale} |
| H, S | {cmd:harness.hide}, {cmd:harness.show} |
| Ctrl+H, Alt+H | {cmd:harness.hide_others}, {cmd:harness.show_all} |
| Ctrl+G, Ctrl+Shift+G | {cmd:harness.group}, {cmd:harness.ungroup} |
| Ctrl+A, Z | {cmd:harness.select_all}, {cmd:harness.zoom_area} |
| Ctrl+F2 | {cmd:harness.add_window2d} |
| Ctrl+Shift+F2 | {cmd:harness.remove_window2d} |
| L, J, K, P | {cmd:harness.aim_surface}, {cmd:harness.aim_free}, {cmd:harness.aim_key_point}, {cmd:harness.aim_plane} (3D only) |
| . | {cmd:harness.control_point} (3D only) |
| Ctrl+S, Ctrl+Shift+S | {cmd:harness.save}, {cmd:harness.save_all} |
| Ctrl+N, F5 | New part and {cmd:harness.library_reload}, with the mouse over the library window |
| F2, Ctrl+N | {cmd:harness.rename_document}, {cmd:harness.project_wizard}, with the mouse over the project structure |

In every list with a button to add something, Insert adds an entry while the mouse is over the list. All keys can be changed in the keyboard shortcuts.

The digits, plus and minus of the keypad work like those of the main keys.
