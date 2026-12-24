# Pre-planning and P&I diagrams

Pre-planning describes a plant before its details exist: areas, machines, measuring points and drives. The detailed schematics are generated from it later.

## Basics

<a id="segments"></a>
### Segments and planning objects

* A structure segment orders the plant, for example a building, a line, a conveyor.
* A planning object is something you will build, for example a drive. It can carry parts, texts and a [macro](glossary.md#macro) for the schematic.
* A PCT loop holds the measuring and control functions of one task, for example `T 101` for a temperature.

A segment definition says which kinds of segments exist in the project, which data they have and what may lie below them.

<a id="flow"></a>
### From plan to schematic

1. Build the tree of segments, by hand, from templates or from a list.
2. Draw a P&I diagram, or a pre-planning page with boxes. This is optional.
3. Assign macros and generate pages from them.
4. Later changes go in either direction.

## Proceed as follows

<a id="navigator"></a>
<!-- help: panel:Pre-planning; #preplanning_tree_view; Delete planning objects -->
### Build the plant structure

1. Open {cmd:data.preplanning_navigator}.
2. Choose **New segment…** in the context menu and choose its definition.
3. Enter designation and data. **Number PCT loops** gives loops their numbers.
4. **New device (planning object)…** creates a planning object from a part.

**Insert link** shows a segment at a second place in the tree without doubling it. Dragging a segment moves it, with Ctrl held it is copied, with Ctrl+Shift held a link is made.

**Tree view…** chooses what the tree shows below the segments: PLC addresses, function templates, linked functions, pages, documents.

<a id="segment-data"></a>
<!-- help: Segment; #segment_choice; #segment_macro_choice; #segment_part; #preplanning_part -->
### Enter a segment's data

Double-click a segment. The dialog has the tabs its definition shows. **OK** stores everything as one step.

* The first tab holds designation, description and identifiers. The column **Complete** shows an identifier with those of the segments above. **Determine new counter** numbers the product aspect.
* A **Segment template** fills the empty fields. A label in the warning colour marks a value that differs from the template.
* **PLC** lists the planned inputs and outputs. The symbolic address is put together from the segments above and the row. **Select for use…** takes an address the project has already. **Return** takes rows out and keeps their addresses in the assignment list. Rows no PLC connection point has taken yet are in the [assignment list](plc.md#assignment-list) as **planned**, are exported with it, and take their addresses from an imported one.
* **Documents / pages** holds files and project pages.
* **Macro** names the macro for the schematic, and the values of its [placeholder objects](macros.md). A value set fills all values of a placeholder object. **Property reference…** takes a value from the segment instead.
* **Parts** and **Function templates** describe the device. **Find…** copies the templates of a part without choosing the part.

<a id="definitions"></a>
<!-- help: Configure segment definitions -->
### Define the kinds of segments

{cmd:data.segment_definitions} changes the kinds of segments of the project. The program's own definitions can be changed but not deleted.

1. Enter the identifying name with your company's abbreviation in front, for example `ACME.Pump`, choose the basic definition and click **New**. **Copy** takes the settings of the selected definition.
2. Under **Configuration** set the displayed name, the icon, the display format and where segments of this kind can be inserted.
3. Under **Segment properties** choose the properties the segments show, in their order, with default values.
4. Under **Numbering / availability** set how designations are counted and which data the segments have.
5. **OK** stores all changes as one step, **Cancel** drops them.

A definition in use cannot be deleted. **Do not use anymore** keeps it from being offered for new segments. **Export…** and **Import…** carry definitions to other projects.

<a id="templates"></a>
<!-- help: panel:Segment templates; Segment template; #template_children_choice; #template_superfluous -->
### Use templates

{cmd:data.segment_template_navigator} holds templates: segments with values, parts, PLC addresses, function templates and segments below them. Below **Other templates** it holds pipe classes and substances.

* To make a template, choose **New segment template** in the context menu of a segment definition, or drag a segment from the pre-planning navigator into the tree.
* The window of a template has the tabs of a segment of its definition. The first tab holds its name, its description and the **Subordinate segment templates**. Their order is the order of the segments made from them.
* To make a segment from a template, drag it into the pre-planning navigator or onto a pre-planning or P&I page. Subordinate templates make segments below it.
* To assign a template to a segment that exists, hold Ctrl and Shift while you drop it there, or choose it in the segment's window. Only empty fields are filled. Values that differ from the template are highlighted.
* **Reset to segment template** restores the template's values at a segment. **Update segments** brings changes of a template to the segments made with it. What you entered by hand stays.
* Drag an unused template onto another definition of the same kind to change it, or hold Ctrl to copy it.
* Select several templates and choose **Properties** to change the subordinate templates they share.
* A pipe class with parts offers only these parts at the segments, connections and devices of the pipe class.

<a id="import"></a>
<!-- help: Import pre-planning data; Field assignment; Synchronize pre-planning data -->
### Import a list

**Import pre-planning data…** reads a table, for example a list of measuring points.

1. Choose the file. Of a workbook also choose the **Table**: a sheet, a named range, or the rows a filter shows. Of a text file choose the **Separator**.
2. Choose the **Target segment**. The list goes below it.
3. Choose a **Field assignment**, or make one with **Edit…**. Each row takes one column of the list to a property. Columns with the same level fill one segment. Mark at least one property of each level as **Identifying**. A green dot shows that the list has the column. A **Filter** takes only the rows with this value.
4. Click **Synchronize…** and check the table: new, changed, identical and deleted rows. Grey cells differ from the project. Point at one to see the project's value.
5. Click **OK**. Every row is applied with its action, also those a filter hides.

Reading the same list again later changes only what differs. To update known segments wherever they are, give the level 0 to a column with the **Object ID**. The levels below it are found by their designation.

<a id="pid"></a>
<!-- help: panel:Pipings -->
### Draw a P&I diagram

1. Create a page of the type **P&ID**.
2. Place symbols from the delivered library `PID_Symbol`, or choose **Place** at a segment in the [navigator](glossary.md#navigator).
3. Lines between them are pipings. {cmd:insert.piping_definition_point} gives a piping its name, its pipe class, its substance and its state.
4. {cmd:data.pipings_navigator} lists the pipings. {cmd:edit.piping_route} shows which lines belong to one and changes it.
5. The library `PCT_Symbol` holds the symbols of PCT loops, `PCT_Symbol_50` the same at half size. Placing one makes a loop, or draws the loop you place from the navigator. The tab **Symbol data** of the loop changes its type later, and the symbol follows.

The project setting **Additional representation types** says which pages refer to each other when one device is drawn on both, for example a P&I diagram and a circuit diagram.

<a id="pipings"></a>
<!-- help: Piping definition point; Delete piping; Regenerate connections; Piping junction; Direction arrow; Gap -->
### Define pipings

A piping is the way of one substance through the diagram. Its data come from piping definition points on its lines.

1. Choose {cmd:insert.piping_definition_point} and click a line. Drag across several lines to place one point on each. The properties hold the name, the pipe class, the substance, its state and the diameter. **Place** in the navigator sets a further point of the same piping.
2. The flow runs from the source to the target of the piping. A pump decides it, else the piping planning object, else the point that lies first on the page. **Exchange source and target** turns it round.
3. {cmd:edit.piping_route} highlights the lines of the selected point's piping. Click a line to take it out of the piping or back in. Hold Shift to go past a component. Space ends.
4. {cmd:insert.piping_junction} and {cmd:insert.piping_junction_angular} branch a piping. With **Separate substance at junction** the branch carries data of its own.
5. {cmd:insert.junction_gap} interrupts one of two lines that cross. {cmd:insert.piping_interruption} hides a line between two points. Both change the drawing only.
6. {cmd:insert.direction_arrow} places an arrow on a line. To get arrows on all pipings, switch on **Display direction arrows automatically** in the project settings. An arrow you place takes the place of the automatic one on its line.
7. {cmd:insert.container} and {cmd:insert.container_box} draw containers. {cmd:insert.container_connection_point} adds their connection points. A connection point inside a container belongs to it, also after you move one of the two.

While you place a symbol over a line, it turns to fit the line and the flow. Tab goes on to the next variant that fits.

The project setting **Piping-oriented connection logic** gives all connections of a piping its flow direction. Switch it off only for old projects. The program then offers to regenerate the connections.

<a id="boxes"></a>
<!-- help: Delete segments; Select a segment definition -->
### Draw with boxes

On a page of the type **Pre-planning** draw {cmd:insert.structure_segment_box} and {cmd:insert.planning_object_box}. A box inside another lies below it in the tree. {cmd:insert.cable_planning_object} and {cmd:insert.piping_planning_object} connect boxes.

* {cmd:insert.structure_segment_polygon} and {cmd:insert.planning_object_polygon} draw a box point by point. The Space key completes it.
* A segment can be drawn on several pages. Its first placement is the main one, the others carry two small squares, and all refer to each other.
* A copied box is a new segment with the next free number. It goes below the segment whose box you paste it into. When you move a box into another one, its segment moves along in the tree.
* When you delete the last placement of a segment, a window asks whether to delete the segment as well. **Configure representation** adds columns to its list.

<a id="select-structure"></a>
<!-- help: #structure_sort -->
### Sort the segments of a macro

Window macros and page macros take along the segments drawn in them. If you insert one on a P&I page, **Select structure** opens. The segments of the macro stand on one side, those of the project on the other.

1. Select segments of the macro and the segment of the project they belong below. Choose **Insert**.
2. If a segment is in the project already, select both and choose **Assign**. The segment of the project takes over the drawing.
3. **Undo** takes a segment back. **OK** is possible once every segment has a place.

To have the segments inserted without the question, choose a structure segment in the page's properties.

<a id="detailed"></a>
<!-- help: Update detailed planning; Select representation type and variant -->
### Generate and update the schematic

1. Give a planning object function templates, PLC addresses or a macro in its properties.
2. Place it. Drag it from the navigator onto a page, or choose **Place** in the context menu. The functions of its templates hang on the cursor, one per click. **Place as** chooses the representation type, whatever the type of the page. A template or PLC address dragged alone places only its function.
3. To make pages from macros, drag planning objects into the page navigator or choose **Generate new page from macro**. Dropped on a page, the macros begin there while it has room. If a macro has several representation types or variants, a window asks which to place.
4. If the component exists already, choose **Assign** and click it. The segment hangs on the cursor, and the component that a click would take is highlighted. A 3D item in a layout space can be assigned as well. **Split** removes the link again.
5. After changes in the pre-planning, choose **Update detailed planning…**. It works on the selected segments and everything below them. Choose what is updated: the macros, [device tags](glossary.md#device-tag) and symbolic addresses, the values of placeholder objects, piping data or parts. Parts are replaced only after you confirm it.

{cmd:edit.linked_segment} opens the segment that a selected component is linked to.

The project settings under **Pre-planning** decide whether several macros share a page, whether they stand side by side or below each other, and whether generated pages and functions are protected.

## Reference

<a id="planning-settings"></a>
<!-- help: #depth_properties -->
### Tables in the project settings

* **Measurands** and **Processing functions** list the identifiers offered for PCT loops and their functions, with a description each.
* **Depth** holds rules for the pre-planning depth. A rule names a segment definition and up to ten **Mandatory properties**. The check run reports the segments that lack one of them.

<a id="planning-reports"></a>
### Reports from the pre-planning

The [reports](reports.md) for pre-planning list segments, planning objects, loops and pipings with their parts. Parts lists count the parts of a planning object as well, until a component of the schematic that is linked to it has the same part. Switch the category **Pre-planning parts** off to leave them out.

* **Hook-up**: the form draws the reporting macro of the first hook-up part of each planning object. In a form of your own, choose **Macro of the part** for a graphic placeholder.
* *Function list VDI 3814* counts the PLC addresses of each planning object and shows the software functions you enter. *BACnet object list* lists the objects with their addresses. {cmd:data.function_list_properties} adds the properties for both to your project. Enter their values in the segment's properties.
* Automation scheme: the sample project *Building automation* has a P&I page that shows below each planning object how many addresses of each kind it has. The tab **Display** in the properties of a placed segment decides which of its properties stand at its box.

<a id="planning-checks"></a>
### Checks of the pre-planning

The [check run](projects.md) compares the pre-planning with itself, with its templates and with the pages. It reports segments without a definition, segments below a template that has changed, differing macro data, and pipings that start, end or change their pipe class other than planned. What is planned and not yet placed is reported when you switch check 23014 on in a check scheme.
