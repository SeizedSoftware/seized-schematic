# PLC

PLC cards, their channels and their addresses are project data like all other devices. You can start from the drawing, from an address list, or from the PLC program's configuration.

## Basics

<a id="plc-model"></a>
### Cards, channels and stations

* A PLC box is the card. Its [device tag](glossary.md#device-tag) goes to the connection points inside.
* A PLC connection point is one channel or supply point. It has a designation, an address, a symbolic address and a function text.
* A **Configuration project** holds a CPU with its stations and racks. The property **CPU: Name** at each card says which CPU it belongs to. Addresses are unique within a CPU.

<a id="where-to-start"></a>
### Three ways to work

| You have | Start with |
|---|---|
| nothing yet | draw the cards, then [address](#address) them |
| an address list | the [assignment list](#assignment-list) |
| a hardware configuration | [import](#exchange) it, then [generate the pages](#generate) |

## Proceed as follows

<a id="draw-plc"></a>
### Draw a card

1. Choose {cmd:insert.plc_box} and draw the box.
2. Place the points inside: {cmd:insert.plc_point_di}, {cmd:insert.plc_point_do}, {cmd:insert.plc_point_ai}, {cmd:insert.plc_point_ao}, the supplies and {cmd:insert.plc_bus_port}.
3. Wire the points like other components. The function text of the connected device goes to the point.

An overview page can show the same card with all its channels. The points on both pages refer to each other.

<a id="plc-navigator"></a>
<!-- help: panel:PLC; Edit rack; Move PLC inputs/outputs; Use existing PLC points -->
### Work in the PLC navigator

{cmd:data.plc} shows the cards by device, by address, by channel or by rack.

* **Edit rack…** orders the cards and numbers their positions.
* **Move PLC inputs/outputs…** moves the data of a channel, such as address and text, to a free one. The wiring on the page stays.
* {cmd:data.plc_reuse} lets drawn points take over [unplaced](glossary.md#unplaced) ones that a part or an import created.

<a id="address"></a>
<!-- help: Address PLC connection points; Start addresses -->
### Assign addresses

1. Select cards or points and choose {cmd:data.plc_address}.
2. Enter the start addresses for digital and analog inputs and outputs, and the **Scheme**.
3. Check the preview. Addresses in red exist more than once in the CPU.

{cmd:data.plc_start_addresses} calculates the start address of each card from the data lengths of the cards before it.

<a id="assignment-list"></a>
<!-- help: Assignment list; Use addresses -->
### Edit and exchange the assignment list

{cmd:data.plc_assignment_list} shows all addresses of a CPU with symbolic address, data type and text.

* Change cells, or add addresses that no point uses yet.
* **Export assignment list** and **Import assignment list** exchange the list with the PLC program.
* {cmd:data.plc_use_addresses} gives selected points free addresses from the list.

<a id="number-by-plc"></a>
<!-- help: Number using PLC data; Preview of numbering using PLC data; PLC-data numbering schemes -->
### Number wiring by address

{cmd:tools.number_plc} names the terminals, pins and devices connected to a point after its address, for example terminal `I0.1`. A [scheme](glossary.md#scheme) says which parts of the data to use and how far the numbering goes. The preview shows old and new names.

<a id="exchange"></a>
<!-- help: Export PLC data; Import PLC data -->
### Exchange data with the PLC program

* {cmd:data.plc_export} writes a configuration project as AutomationML. Errors of the PLC check stop the export, so run the [check](reports.md#check) first.
* {cmd:data.plc_import} reads such a file. New cards appear unplaced. **Check parts before import** lists missing parts and imports nothing.
* **Start "Generate PLC schematic"** opens the [generation](#generate) for the imported cards.
* A value the file leaves empty never overwrites yours. What the file no longer has is marked for deletion, and the check lists it.
* A new card without a device tag in the file gets one with a question mark, such as `?A1`.

<a id="generate"></a>
<!-- help: Generate PLC schematic; Start page -->
### Generate pages from PLC data

1. Select the cards in the [navigator](glossary.md#navigator) and choose {cmd:data.plc_generate_schematic}.
2. Choose what to generate: single-line, multi-line, overviews or rack overviews, and the start pages. The button beside a start page opens its full name with the structure identifiers.
3. The table shows the macro file of each card. It comes from the part. The status says what is missing.
4. Select a card to choose the wiring macros of its points. Those already on a page are found. **Properties (global)** edits the card and returns to the table.
5. Click **Calculate pages** to see how many pages come out, then **Generate**.

## Reference

<a id="plc-settings"></a>
<!-- help: PLC-specific settings -->
### PLC-specific settings

{cmd:data.plc_schemes} holds the schemes of identifiers, data types and address formats per PLC family: for example that a digital input is written `I0.0` with eight bits per byte. Copy a delivered scheme to change it. The project settings choose the scheme in use.

{cmd:data.plc_fill_data_types} gives points without a data type the usual one. {cmd:data.plc_copy_network_names} gives the slaves of a network the network name of their master.
