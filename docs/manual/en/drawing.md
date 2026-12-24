# Drawing and dimensioning

The graphical editor draws lines, shapes, texts, images and dimensions on every page type. These elements carry no electrical meaning. Circuits are made of [symbols](devices.md).

## Basics

<a id="commands"></a>
### How drawing commands work

A command stays active until you press Escape, so you can draw several elements in a row. The status bar says what the command waits for. Some commands end with Space, for example a polyline.

With **Design mode** in the status bar on, an editing command such as {cmd:edit.move} first asks for the element, then for a base point and a target. With it off, select the elements first.

<a id="precision"></a>
### Exact positions

| Aid | Effect |
|---|---|
| **Snap to grid** | points jump to the grid of the page. The grid in the status bar offers your sizes, takes another one typed, and **Store this grid size** adds it to them |
| **Object snap** | points jump to ends, middles, centres and crossings of elements |
| **Quick snap** | placed symbols snap onto connection lines; holding Q does the same for a moment |
| X or Y after the first point | keeps the next point level with the last, or straight above it |
| `<` | switches the orthogonal mode: horizontal, vertical, off |
| {cmd:view.base_point} | shows and enters coordinates relative to a point you pick |

Typing a number while a command runs opens the **Input box** next to the cursor. Enter picks the point there.

## Proceed as follows

<a id="shapes"></a>
<!-- help: Colour -->
### Draw lines and shapes

1. Choose a command, for example {cmd:draw.line}, {cmd:draw.polyline}, {cmd:draw.rectangle}, {cmd:draw.circle}, {cmd:draw.arc}, {cmd:draw.ellipse} or {cmd:draw.spline}.
2. Pick the points the status bar asks for.
3. Double-click the element to change its colour, line type, line thickness, fill and layer.

The value **From layer** takes the format of the element's [layer](#layers). The dialog for the colour offers a palette, or takes any colour.

<a id="coordinates"></a>
<!-- help: Coordinate input; Relative coordinate input; Select increment -->
### Enter coordinates

* {cmd:view.coordinate_input} takes X and Y in the coordinate system you choose.
* {cmd:view.relative_input} takes a distance, or an angle and a length, from the last point.
* {cmd:view.increment} sets how far the arrow keys move the cursor.

<a id="texts"></a>
<!-- help: Insert text; Text properties; Insert special text -->
### Insert texts

1. Choose {cmd:draw.text}, enter the text and its format, click **OK** and place it.
2. Double-click a text to change it. With {cmd:edit.direct_editing} on, you edit it in place.

* {cmd:draw.special_text} shows a property of the page or project and follows its changes.
* {cmd:draw.path_function_text} is taken as function text by the components in its column of a schematic.
* An **Alignment box** limits the text's width and height. {cmd:edit.fit_texts} shrinks texts that are too long for theirs.
* {cmd:edit.dock_text} ties a text to another, so that both move together.

Texts can have [several languages](translation.md).

<a id="images"></a>
<!-- help: Image file; Copy image file; Hyperlink; QR code -->
### Insert images, hyperlinks and QR codes

* {cmd:draw.image}: choose the file, then draw the frame. **Copy into the project** stores the image in the project. **Keep source directory** only refers to the file.
* {cmd:draw.hyperlink} is a text that opens a file, a web page or a new mail. Ctrl and click opens it.
* {cmd:draw.qr} makes a QR code from a text. **Insert property** adds page or project data, so that each page gets its own code.

<a id="dimensions"></a>
### Dimension a drawing

1. Choose the kind, for example {cmd:draw.dim_linear}, {cmd:draw.dim_aligned}, {cmd:draw.dim_continued}, {cmd:draw.dim_baseline}, {cmd:draw.dim_incremental}, {cmd:draw.dim_angular} or {cmd:draw.dim_radius}.
2. Pick the points. Ctrl picks the middle between two points.
3. Pick where the dimension line goes.

The value always belongs to the measured points. When you stretch an element together with the points of its dimension, the value follows. The page scale changes the size of the text, not the value.

<a id="edit"></a>
<!-- help: Scale; Duplicate; Grid -->
### Change elements

| Command | Effect |
|---|---|
| {cmd:edit.move} | moves; Ctrl copies. Copied devices are numbered as at [pasting a macro](macros.md#insert-macro) |
| {cmd:edit.duplicate} | several copies at equal distances |
| {cmd:edit.rotate}, {cmd:edit.mirror}, {cmd:edit.scale} | turn, mirror or resize about a point you pick |
| {cmd:edit.stretch} | moves the points inside a window, the rest stays |
| {cmd:edit.cut_off} | removes a section between crossings |
| {cmd:edit.change_length} | makes a line or an arc longer or shorter |
| {cmd:edit.fillet}, {cmd:edit.chamfer} | round or bevel corners |
| {cmd:edit.grid} | divides rectangles into rows and columns |
| {cmd:edit.copy_format}, {cmd:edit.assign_format} | take over colour, line and text format |
| {cmd:edit.align_horizontally}, {cmd:edit.space_vertically} | arrange texts |

Click to select, drag a window to select several. A window drawn from right to left also takes what it only touches. {cmd:edit.select_same_type} selects all elements of a kind.

<a id="clipboard"></a>
<!-- help: Copy; Cut; Paste -->
### Copy and paste

{cmd:edit.copy}, {cmd:edit.cut} and {cmd:edit.paste} work on pages, elements and texts, also between projects. While you place the copy, X or Y keeps it level with the original.

A user setting keeps several clipboards, for elements and for pages separately. Then each copy gets a description, and pasting asks which one. **Preview** shows the page or the elements you copied.

<a id="groups"></a>
<!-- help: Block properties -->
### Group elements and make blocks

* {cmd:edit.group} makes elements react as one. {cmd:edit.ungroup} separates them. With {cmd:edit.grouping} off you can pick single elements of a group.
* {cmd:edit.block} merges graphics and texts into one element with a name. {cmd:edit.block_properties} shows what it holds, {cmd:edit.break_up} separates it again.
* {cmd:edit.foreground} and {cmd:edit.background} decide what covers what.

<a id="layers"></a>
<!-- help: panel:Layer management; Change layer assignment; Select layer -->
### Work with layers

Every element lies on a layer. {cmd:view.layers} opens the table of all layers. It sets the line type, thickness, colour and font size that elements take with **From layer**, and whether the layer is **Visible**, goes to **Print**, is **Locked** or lies in the **Background**.

* A new layer copies the chosen one. Layers of the program cannot be deleted.
* **Find objects** lists what lies on a layer.
* **Change layer assignment…** moves objects from one layer to another, on a page, in a layout space or in the whole project.
* **Export…** and **Import…** carry a layer configuration to other projects.

Elements on background layers can only be changed with {cmd:view.edit_background} on.

## Reference

<a id="display"></a>
### What the page shows

| Command | Shows or hides |
|---|---|
| {cmd:view.grid} | the grid |
| {cmd:view.invisible} | elements that are set invisible |
| {cmd:view.empty_texts} | texts without content |
| {cmd:view.insertion_points} | the insertion points of texts |
| {cmd:view.external_targets} | external connection points |
| {cmd:view.cable_connection_points} | connection points for cables |

These marks are never printed or exported.
