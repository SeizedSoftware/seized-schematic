# Symbol libraries, forms and plot frames

Symbols, [plot frames](glossary.md#plot-frame), forms for reports and [macros](glossary.md#macro) are [master data](glossary.md#master-data). They lie in folders that all projects share, and each project keeps a copy of what it uses. This chapter shows how to edit them and how to keep both sides equal.

## Basics

<a id="master-data"></a>
### Shared folders and project copies

A project stores the libraries, plot frames and forms it uses. It therefore looks the same on every computer and does not change when somebody edits the shared folder. To take over changes, synchronise the project.

The settings name the folders, under the directories of the station or the company. A named set of folders is a directory scheme.

<a id="editors"></a>
### The three editors

The symbol editor, the form editor and the plot frame editor work alike:

* Opening a symbol, form or plot frame shows it as a page. Your project waits in the background.
* You draw with the usual [drawing commands](drawing.md). The tab **Master data** has the special elements.
* Saving writes the files into the shared folder. Closing the editor returns to your project.

<a id="form-structure"></a>
### How a form works

A form is the template of a [report](reports.md) page. Dynamic areas say what happens to its content:

| Area | Printed |
|---|---|
| **Header**, **Footer** | once per report or page |
| **Data header area** | above each group of data |
| **Data area** | once for each entry, for example each terminal |
| **Conditional area** | only when the condition is met |

Placeholder texts in an area are filled with the properties of the entry. Special texts show data of the page or the project.

## Proceed as follows

<a id="project-libraries"></a>
<!-- help: Symbol libraries; Update symbol libraries -->
### Choose the symbol libraries of a project

1. Choose {cmd:master.symbol_libraries}.
2. Add a library with **Add symbol library…**. The preceding sign decides the order in the symbol selection.
3. {cmd:master.update_symbol_libraries} takes over changed graphics from the files. The functions of placed symbols stay as they are.

<a id="synchronise"></a>
<!-- help: Synchronize project; Synchronize system master data; Shipped master data -->
### Synchronise master data

* {cmd:master.synchronize_project} shows the project's master data and the shared folders side by side. Transfer items in either direction.
* {cmd:master.update_project} replaces older items of the project. {cmd:master.complete_project} fetches what the project uses but does not hold.
* {cmd:master.synchronize_system} compares the shared folders with what came with the program. After an update of the program, it asks at the start whether to take over new items.

<a id="backup-master-data"></a>
<!-- help: Back up master data; Restore master data -->
### Back up master data

{cmd:master.backup_master_data} writes master data of one type into a backup file. {cmd:master.restore_master_data} brings them back, into their folder or into a subfolder.

<a id="cloud-master-data"></a>
<!-- help: Cloud master data; Synchronize cloud master data -->
### Share master data through the server

{cmd:data.cloud_master_data} compares your folders with the [scheme](glossary.md#scheme) on the [data management server](collaboration.md) and transfers items. When the server has newer master data, the program offers to download them at the start. In the lists, a symbol library is one item.

The transfer runs in the background. The status bar shows how far it is, and **Stop** ends it after the file in hand. The symbol libraries concerned cannot be edited until it ends. Files you put into the folders of a cloud scheme yourself are chosen for upload the next time you open the window.

<a id="symbols"></a>
<!-- help: Open symbol; New symbol; Symbol properties; Copy symbols; Close symbol editor -->
### Create and edit a symbol

1. Choose {cmd:master.new_symbol}. Choose the library, a number and a name. Or open an existing one with {cmd:master.symbols}, or copy one with {cmd:master.copy_symbols}.
2. Draw the graphics.
3. Place the connection points with {cmd:insert.symbol_point}.
4. Place the properties the symbol shows with {cmd:insert.symbol_property}.
5. {cmd:master.check_symbols} finds missing or doubled connection points.
6. {cmd:master.save_symbols}, then {cmd:master.close_symbol_editor}.

{cmd:master.symbol_properties} sets the name and the [function definition](glossary.md#function-definition): what the symbol is for the program. With **Topology symbol** it is made for topology pages of the scale you enter. Paths then end at its insertion point, and it has no connection points.

<a id="symbol-details"></a>
<!-- help: New variant; Connection point; Number connection points; Place property; Arrangements; Contact image of the symbol -->
### Variants, connection points and property positions

* {cmd:master.new_variant} makes a turned or mirrored variant from an existing one. Up to eight variants are usual.
* A connection point has a direction: a line can only meet it from there. Tab turns it before you place it.
* {cmd:master.number_symbol_points} numbers the points of a variant by position.
* {cmd:master.symbol_arrangements} stores several arrangements of the property texts under names.
* {cmd:master.symbol_contact_image} decides where the contact image goes.

<a id="library-files"></a>
<!-- help: New symbol library; Symbol library properties; Import symbol library; Copy and scale symbol library; Export symbols; Import symbol; Print symbol library -->
### Manage library files

* {cmd:master.new_symbol_library} creates a library, {cmd:master.symbol_library_properties} describes and exports it.
* {cmd:master.import_symbol_library} reads a library from an exchange file. {cmd:master.export_symbols} and {cmd:master.import_symbol} exchange single symbols.
* {cmd:master.scale_symbol_library} copies a library to another grid, for example from 4 mm to 5 mm.
* {cmd:master.print_symbol_library} prints all symbols on overview pages.

<a id="forms"></a>
<!-- help: New form; Open form; Copy form; Form properties; Check form; Dynamic area -->
### Create a form for a report

1. Copy a delivered form with {cmd:master.copy_form}, or start one with {cmd:master.new_form}.
2. {cmd:master.form_properties} sets how it fills: rows, columns, their size and the direction.
3. Draw the areas, for example {cmd:insert.form_area_data}.
4. Place the [placeholder texts](#form-elements).
5. {cmd:master.check_form} lists what is wrong.
6. {cmd:master.save_forms}. Choose the form in the report settings of the project.

{cmd:view.form_paths} shows the rows and columns the report will use.

<a id="form-elements"></a>
<!-- help: Placeholder text; Special text; Insertion point of next form -->
### Placeholder texts in forms

* {cmd:insert.form_placeholder}: choose the property the text shows. The list offers the data the report type has.
* {cmd:insert.form_special_text}: a property of the page or the project.
* {cmd:insert.form_next_form}: where another form continues on the same page.
* {cmd:edit.assign_to_form_area} moves texts into another area.

<a id="plot-frames"></a>
<!-- help: Open plot frame; New plot frame; Copy plot frame; Print plot frames; Plot frame properties; Title block field -->
### Create a plot frame

1. Copy one with {cmd:master.copy_plot_frame} or start with {cmd:master.new_plot_frame}.
2. {cmd:master.plot_frame_properties} sets the sheet size and the columns and rows. They are the paths that [cross-references](glossary.md#cross-reference) name.
3. Draw the title block and place its fields with {cmd:insert.frame_field}, for example the project name or the page description. **Segment property** shows data of the [pre-planning](preplanning.md) segment the page belongs to.
4. {cmd:edit.replace_path_texts} puts the column and row texts at the edges again after a change.
5. {cmd:master.save_plot_frames}.

The project settings choose the plot frame for new pages. A page can have its own.

<a id="outlines"></a>
<!-- help: Open outline; New outline; Copy outline; Outline properties -->
### Create outlines for machining and profiles

An outline is a closed drawing in millimetres, a file of the macros folder. It opens beside your project like a plot frame, and all drawing tools work on it.

1. Choose {cmd:master.new_outline}. The type stays: **Outline (extrusion)** for the profile of a rail or a wiring comb, **Outline (NC record generation)** for a cut-out a machine mills, **Form (copper)** for the path of a [bent copper rail](panel.md#busbars).
2. Draw it with lines, polylines, rectangles, circles and arcs. The red circle is the origin: the point that lies on the line you place a rail along. {cmd:edit.move_outline_origin} moves it.
3. {cmd:master.check_outline} finds gaps, doubled elements and outlines nested too deep. {cmd:master.clean_up_outline} removes what an outline must not have and dissolves blocks.
4. {cmd:master.close_outline_editor} saves all open outlines and returns to your project.

You can also drop outline files on the program window. Parts name outlines in their [drilling patterns](parts.md#technical).

<a id="outline-points"></a>
<!-- help: Outline definition point -->
### Say what a profile carries

Definition points tell the 3D view what can be mounted on an extrusion outline. Place them with the snap on, clockwise around the outside:

* {cmd:insert.outline_mounting_surface}: two points on one straight edge give a surface along the rail.
* {cmd:insert.outline_mounting_surface_nc} gives a surface that is machined. {cmd:insert.outline_field_size} beside it sets the size the machine sees.
* {cmd:insert.outline_guide_rail} gives a line devices clip on. {cmd:insert.outline_guide_rail_aligned} takes a second click for the direction.
* {cmd:insert.outline_comb_front} (two points) and {cmd:insert.outline_comb_rear} (one point) say where wires pass through a wiring comb.

A double-click on a point changes its number and what it shows. Then choose the outline under **Outline** in the options of {cmd:view3d.user_rail} or {cmd:view3d.wiring_comb}.

<a id="nc-records"></a>
<!-- help: NC outline record; Generate drill hole; Generate fin; Generate drilling patterns/outlines -->
### Prepare an outline for a milling machine

1. {cmd:insert.nc_record}: choose the machine, the cutter and how it approaches, then click the start point on a straight edge, at least 2 mm from a corner. Each machine has one record per outline.
2. {cmd:insert.nc_drill} adds drill holes. The list offers the diameters of the machine's scheme.
3. {cmd:insert.nc_fin} leaves a bridge in the cut that holds the piece.

Red is the cutter in the sheet, green the cutter above it, blue a pilot hole. {cmd:view.next_nc_record} and {cmd:view.previous_nc_record} switch between the machines. Look at the path before you close the outline: the program does not check whether the machine can mill it.

{cmd:master.import_nc_file} reads a Perforex/Secarex file: a milled outline becomes an outline file, drill cycles become a drilling pattern of the parts database.

<a id="function-definitions"></a>
<!-- help: Function definitions -->
### Look up function definitions

{cmd:master.function_definitions} is the list of everything a symbol can be, by category and group. For each definition it shows the connection points and the attributes, for example whether it can be a [main function](glossary.md#main-function).

You can add definitions of your own beside the delivered ones, which stay as they are:

1. Select the definition that comes closest and choose **New…**.
2. Choose or type the **Category** and the **Definition group**, and type the **Name**.
3. Set the number of **Connection points**. **Logic…** says what each of them does.
4. Under **Store in** choose the **Project**, the **User library** or both.
5. Confirm with **OK**.

The user library is a file in the folder of the symbol libraries. You find its definitions in every project, and so does everyone who uses that folder. A project keeps the definitions it uses, and so do macros, symbols and exported parts. You can pass them on without your library.

**Edit…** changes a definition everywhere in the open project. The number of connection points stays while the definition is in use. **Delete** takes a definition that the project does not use out of the project and the user library.

## Reference

<a id="editor-navigation"></a>
### Moving between symbols and variants

{cmd:master.next_symbol} and {cmd:master.previous_symbol} go through the open symbols and stay on the same variant. {cmd:master.delete_variant} removes the variant shown.
