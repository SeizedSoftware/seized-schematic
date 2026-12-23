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
<!-- help: Segment; #segment_choice; #segment_macro_choice -->
### Enter a segment's data

Double-click a segment. The dialog has the tabs its definition shows. **OK** stores everything as one step.

* The first tab holds designation, description and identifiers. The column **Complete** shows an identifier with those of the segments above. **Determine new counter** numbers the product aspect.
* A **Segment template** fills the empty fields. A label in the warning colour marks a value that differs from the template.
* **PLC** lists the planned inputs and outputs. The symbolic address is put together from the segments above and the row. **Select for use…** takes an address the project has already. **Return** takes rows out and keeps their addresses in the assignment list.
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
<!-- help: panel:Segment templates; #segment_template -->
### Use templates

* {cmd:data.segment_template_navigator} holds templates: segments with values, parts and segments below them. Assign one to a segment, or create a segment from it. **Reset to segment template** restores its values. Pipe classes and substances are there too.

<a id="import"></a>
<!-- help: Import pre-planning data -->
### Import a list

**Import pre-planning data…** reads a table, for example a list of measuring points.

1. Choose the file and click **Read**.
2. Assign the columns to levels, properties and the segment definition. Mark the column that identifies a row.
3. Check the table: new, changed, identical and deleted rows. Click **OK**.

Reading the same list again later changes only what differs.

<a id="pid"></a>
<!-- help: panel:Pipings -->
### Draw a P&I diagram

1. Create a page of the type **P&ID**.
2. Place symbols from the delivered library `PID_Symbol`, or choose **Place** at a segment in the [navigator](glossary.md#navigator).
3. Lines between them are pipings. {cmd:insert.piping_definition_point} gives a piping its name, its pipe class, its substance and its state.
4. {cmd:data.pipings_navigator} lists the pipings. {cmd:edit.piping_route} shows which lines belong to one and changes it.

<a id="boxes"></a>
### Draw with boxes

On a page of the type **Pre-planning** draw {cmd:insert.structure_segment_box} and {cmd:insert.planning_object_box}. A box inside another lies below it in the tree. {cmd:insert.cable_planning_object} and {cmd:insert.piping_planning_object} connect boxes.

<a id="detailed"></a>
<!-- help: Update detailed planning -->
### Generate and update the schematic

1. Give a planning object a macro in its properties.
2. **Generate new page from macro** in the context menu makes the page.
3. After changes in the pre-planning, **Update detailed planning…** carries them over. Choose what is updated: [device tags](glossary.md#device-tag), the values of placeholder objects, piping data or parts.

## Reference

<a id="planning-reports"></a>
### Reports from the pre-planning

The [reports](reports.md) for pre-planning list segments, planning objects, loops and pipings with their parts.
