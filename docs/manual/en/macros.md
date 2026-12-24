# Macros and variants

A [macro](glossary.md#macro) is a piece of a project you use again: a motor starter, a PLC card, a whole page, a 3D model. This chapter shows how to save and insert macros, how to make them configurable, and how to switch parts of a project on and off.

## Basics

<a id="macro-kinds"></a>
### Kinds of macros

| Kind | Holds |
|---|---|
| Window macro | an area of a page, with symbols, graphics and data |
| Symbol macro | a single symbol or a small group, inserted like a symbol |
| Page macro | one or more whole pages |
| [3D macro](panel.md#macros-3d) | items of a layout space with their 3D models |

One macro file can hold several variants, A to P, for example for one, two or three motors. It can also hold several representation types, such as multi-line and overview.

<a id="macro-project"></a>
### Macro projects

You can save a macro straight from a page. For a library, keep the macros in a project of their own, a macro project. There, a macro box surrounds each macro and holds its name, variant and description, and all files are generated in one go.

<a id="placeholder-idea"></a>
### Placeholder objects and project options

Two tools make a design variable:

* A [placeholder object](glossary.md#placeholder) binds properties to variables, such as part numbers or texts, and holds value sets for them. Choosing the set "4 kW" fills all of them.
* A [project option](#options) switches pages or objects of a project on and off, for example an optional pump.

## Proceed as follows

<a id="save-macro"></a>
<!-- help: Save as macro; Assign parts data; Delete object -->
### Save a macro

1. Select the elements and choose {cmd:edit.save_macro}. For pages choose {cmd:page.save_macro}.
2. Enter the **File name** and choose **Variant** and **Representation type**.
3. **Define handle** sets the point the macro hangs on when you insert it.
4. Click **OK**. If the variant exists, the program asks before it replaces it.

Under **Extras**, **Assign parts data…** binds properties to data of the part the macro is later inserted for, for example the current to a text in the macro.

<a id="insert-macro"></a>
<!-- help: Choose macro; Insert macro; Insertion mode; Assign function templates -->
### Insert a macro

1. Choose {cmd:insert.macro} and a macro of the list, or take the macro from the [insert center](devices.md#insert-center). The preview shows the picture, the **Description** and the **Source project**. **Other file…** opens a macro outside the macros folder.
2. Choose the **Variant** and click the position. Ctrl and moving the mouse goes through the variants before you click.
3. The **Insertion mode** asks what happens to the [device tags](glossary.md#device-tag): keep them, or number them anew.
4. If the macro has placeholder objects, choose a value set for each.

{cmd:page.insert_macro} inserts page macros. Here Ctrl and a click chooses several, and the preview also shows the **Number of pages**. For each macro you then say where its pages go.

<a id="update-macros"></a>
<!-- help: Exchange macro variant; Update macro; Settings: Update macros / Exchange macro variant -->
### Update and exchange inserted macros

* {cmd:edit.update_macro} replaces a placed macro by the current content of its file. The device tags stay. {cmd:edit.update_all_macros} does this for the whole project.
* {cmd:edit.exchange_macro_variant} replaces it by another variant.
* {cmd:settings.macro_update} says which data of the project stay and which come from the file.

This works for macros inserted with their macro box.

<a id="macro-boxes"></a>
<!-- help: Macro box; panel:Macros; Prepare for automatic generation; Generate macros automatically -->
### Build a macro library

1. Create a macro project and draw the content.
2. Draw a {cmd:insert.macro_box} around each macro and enter the macro's name and variant. The name can hold folders.
3. {cmd:data.macro_navigator} lists all macros of the project.
4. {cmd:macros.prepare} sets the handles and groups the boxes with their content.
5. {cmd:macros.generate} writes all files.

Everything inside the box belongs to the macro. {cmd:edit.macro_box_assign} chooses the content by hand instead.

{cmd:edit.group_device} joins the multi-line main function of a device and its pair cross-reference main function into a device group. A device group stays together: deleting its placement and placing it again takes all its functions.

<a id="placeholders"></a>
<!-- help: Placeholder object; Assign value set; panel:Placeholder objects -->
### Make a macro configurable

1. Select the objects whose data vary and choose {cmd:insert.placeholder}.
2. On the tab **Assignment** choose each property that varies and enter a variable name.
3. On the tab **Values** create value sets and enter a value for each variable.
4. Save the macro.

{cmd:data.placeholder_navigator} lists the placeholder objects. {cmd:edit.placeholder_assign_set} chooses another set later.

<a id="options"></a>
<!-- help: Project options; Section; panel:Project options -->
### Switch parts of a project on and off

1. Select pages or objects and choose {cmd:data.project_option_section}. Enter a group and an option, for example `Drive` and `With brake`.
2. Assign further objects to the section where needed.
3. {cmd:data.project_options} switches options on and off. In a group, one option at most is on.

Objects of an option that is off are not in the project's pages, reports and checks, but they are kept. {cmd:data.project_options_navigator} lists the options and can show an option that is off as a faint image.

## Reference

<a id="macro-sources"></a>
### Where macros come from

* The macros folder in the settings holds your macros. {cmd:master.update_macro_collection} reads it again for the insert center.
* {cmd:macros.from_dxf} makes macros from drawings, and {cmd:macros.from_step} makes [3D macros](panel.md#macros-3d) from STEP files.
* The [parts catalog](parts.md#catalog) offers macros of manufacturers' parts.
* A part names its macro. Then the macro is inserted when you place the part's device.
