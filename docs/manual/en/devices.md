# Symbols and devices

A schematic is made of symbols. Each symbol is a function of a device: a coil, a contact, a motor. This chapter covers placing symbols, device tags and their numbering, the device navigator, and planning devices before you draw.

## Basics

<a id="device"></a>
### Devices, functions and symbols

* A device is what you buy and mount, for example a contactor. Its name is the [device tag](glossary.md#device-tag), for example `=M1+CAB-K1`.
* A device has functions: the coil is its [main function](glossary.md#main-function), the contacts are its auxiliary functions. The main function carries the parts.
* A function can be placed on several page types: in the multi-line schematic, in an overview, on the mounting panel. Its data exists once.
* A function can also be [unplaced](glossary.md#unplaced). It is then in the device navigator, but on no page yet.

The [function definition](glossary.md#function-definition) says what a function is, for example "coil, 2 connection points". It decides how the program treats the symbol. {cmd:master.function_definitions} shows them all.

<a id="cross-references"></a>
### Cross-references

Functions of one device refer to each other by themselves. Below a coil, the contact image lists the contacts and where they are; a contact shows where its coil is. Ctrl and click on a [cross-reference](glossary.md#cross-reference) jumps there. The project settings choose the format.

<a id="numbering-basics"></a>
### Device tags are numbered on their own

When you place a symbol, the program offers the next free tag: the identifier from the function definition, such as K for a contactor, and a counter. The [numbering formats](#numbering-formats) decide the pattern. A question mark in a tag, such as `-X?`, says that no tag was given yet.

## Proceed as follows

<a id="place-symbol"></a>
<!-- help: Symbol selection -->
### Place a symbol

1. Choose {cmd:insert.symbol}.
2. Choose the library and the symbol, or type into **Direct entry**. The preview shows the variants of the symbol, turned and mirrored.
3. Click **OK** and click the position on the page. Before you click, Ctrl and moving the mouse goes through the variants.
4. Check the properties and click **OK**. The same symbol is ready for the next position. Escape ends.

Project settings decide which [symbol libraries](libraries.md) are offered.

<a id="component-properties"></a>
<!-- help: Properties (components); Full DT; Connection point logic; Property selection -->
### Edit the properties of a component

Double-click a component. The tabs depend on what it is:

| Tab | Content |
|---|---|
| first tab, named after the kind | device tag, connection point designations, function text |
| **Display** | the properties shown beside the symbol, their place, format and present value |
| **Symbol / function data** | the symbol, its variant and the function definition; **Logic…** shows how the connection points behave |
| **Parts** | the [parts](parts.md#assign) of the device |

* **…** beside the device tag splits it into structure, identifier and counter.
* A new tag at the main function renames all functions of the device.
* **Add properties…** below the table offers all other properties. Tick those you need and enter their values.
* Fields with several entries, such as the connection point designations, take one entry per line.

<a id="insert-center"></a>
<!-- help: panel:Insert center; Insert center; Assign tags; Tag management -->
### Use the insert center

{cmd:insert.insert_center} opens a panel with everything a page can take: symbols, devices from the parts database, and [macros](glossary.md#macro). Double-click an item, or drag it onto the page.

* **Recent** holds what you used last, **Favorites** what you marked with the star.
* Tags group symbols by your own words. Give a symbol a tag in its context menu; {cmd:master.tags} manages them.
* **Find** searches in all folders.
* The preview of a device shows what will hang on the cursor: its macro, or the symbols of its function templates.
* **Customize the insert center** hides folders and limits what is offered per page type.

<a id="boxes"></a>
<!-- help: Structure box -->
### Draw device boxes and structure boxes

* {cmd:insert.device_box} gives its device tag to everything inside. Use it for devices that have no symbol, with connection points placed at its edge.
* {cmd:insert.structure_box} gives a structure to everything inside, for example another location for a push button in the field.
* {cmd:insert.locked_area}, {cmd:insert.macro_box} and {cmd:insert.plc_box} have their own purposes: see [panel layout](panel.md), [macros](macros.md) and [PLC](plc.md).

Boxes can lie inside each other. The next box around a component counts.

<a id="device-navigator"></a>
<!-- help: panel:Devices; Delete functions; Rename device; Place device -->
### Work in the device navigator

{cmd:data.devices} shows every device with its functions, placed and unplaced. A double-click goes to the function on its page.

* **Place…** or dragging a function onto the page places it. A device made from a part places its functions one after another: N goes to the next one, Space starts again with the first, Escape leaves the rest unplaced. An enclosure part or another mechanical device goes into the open layout space instead, all of it together.
* If a part of the device has a macro, the macro is placed instead. The variant that holds most of the functions you chose comes first. Press Backspace before you place it to choose another macro or **Individual functions**.
* With the project setting **Consider macro when generating devices** a device also gets the functions that only other variants of its macro hold. They stay unplaced.
* **Rename…** renames a device with all its functions.
* **Delete** removes functions from the project. {cmd:edit.delete_placement} only takes them off the page and keeps the data.
* **Go to (graphic)** and {cmd:edit.go_to_all_representations} find a function on all pages.
* {cmd:data.exchange_devices} swaps the tags of two devices.

<a id="new-functions"></a>
<!-- help: New function; Generate functions -->
### Create functions before you draw

1. Choose **New functions…** in the device navigator's context menu.
2. Enter the **Full DT** and choose the **Function definition**.
3. For several at once, enter a **Numbering pattern**. `1-10` gives ten functions, `1a,1b` gives two.

The functions are unplaced. Drag them onto a page when you need them.

<a id="new-device"></a>
<!-- help: New device; Device selection -->
### Create a device from a part

* **New device…** in the device navigator: choose a part. The program creates the device with all functions the part has.
* {cmd:data.device_selection} works the other way: it offers the parts that suit the functions you have already drawn. **Automatic filter active** hides parts that do not suit.

<a id="device-list"></a>
<!-- help: Device list; #device_list_chooser -->
### Plan with a device list

**Device list…** in the device navigator holds the parts you plan to use, with the number allowed and the number already used.

1. Add parts with **New** and **Add part…**, or read a list with **Import…**.
2. **Insert device** places one. **Assign** gives the part to the selected device.

<a id="function-texts"></a>
<!-- help: Synchronize function texts -->
### Give all functions of a device the same text

{cmd:data.sync_function_texts} lists the functions of a device with their function texts. Choose one text and transfer it to all. {cmd:data.sync_device} does the same for the other properties of the device.

<a id="number-devices"></a>
<!-- help: Number devices; Numbering preview -->
### Renumber devices

1. Select devices or pages, or nothing for the whole project, and choose {cmd:tools.numbering}.
2. Choose the **Format**, the start value and the increment for each identifier.
3. Tick **Preview of result**, click **OK**, and check the old and new tags. You can still change a new tag in the table.
4. Click **Apply**.

<a id="numbering-formats"></a>
<!-- help: Numbering formats; Identifiers; Identifier subclasses; Select subclass -->
### Set up how devices are numbered

* {cmd:tools.numbering_formats}: per group of devices, whether new ones are numbered and how the tag is built, for example page, identifier and column: `-1K3`.
* {cmd:tools.identifiers}: which letters a function definition takes. The first one is the default.
* {cmd:tools.identifier_subclasses}: finer classes with a description, as IEC 81346-2 has them. In the device tag field, **Select subclass…** offers them.

<a id="syntax-check"></a>
<!-- help: DT syntax check -->
### Correct device tags with a wrong syntax

The project settings can require a syntax for device tags. When you enter a tag that breaks it, the program marks the wrong characters. **Cancel** lets you correct it, **Ignore** keeps it as it is.

<a id="designations"></a>
<!-- help: Connection point designations -->
### Set up connection point designations

{cmd:tools.designation_sets} holds, per function definition, the designations new functions are offered, for example `13;14` and `23;24` for contacts. Each row is one set. A part that is assigned brings its own designations along.

<a id="block-formats"></a>
<!-- help: Format; #replacement_texts -->
### Show several properties in one text

A block property joins several properties into one text beside a symbol. Its **Format** dialog builds it:

1. Choose an element on the left and add it: a property of the device, of its page, of its project, a separator or a line break.
2. Set its options, for example the minimum number of digits, and when it is hidden.
3. Check the **Preview**.

**Replacement text** shows other words for a value, for example "Yes" for 1.

## Reference

<a id="go-to"></a>
### Go from function to function

| Command | Goes to |
|---|---|
| {cmd:edit.go_to_counterpiece} | the main function, or the partner of an [interruption point](glossary.md#interruption-point) |
| {cmd:edit.go_to_cross_referenced} | the functions named in the cross-references |
| {cmd:edit.go_to_all_representations} | every place where the device is shown, in the layout spaces too |
| {cmd:edit.go_to_part_assemblies} | the reports that name the device's parts |
