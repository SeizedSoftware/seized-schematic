# Pages and output

A project's documentation consists of pages: schematics, panel layouts, overviews, reports and external documents. This chapter covers the page navigator, the commands for pages, comments, printing and the exchange with PDF, image and DXF/DWG files.

## Basics

<a id="page-types"></a>
### Page types

The page type decides what a page can hold and how it behaves.

| Page type | Use |
|---|---|
| **Schematic multi-line** | circuit diagrams with one line per conductor |
| **Schematic single-line** | circuit diagrams with one line per cable or circuit |
| **Overview** | devices in overview, for example PLC cards with all their channels |
| **Fluid power schematic** | hydraulics, pneumatics, cooling and lubrication |
| **Function overview (fluid power)** | operational sequence sheets and GRAFCET |
| **P&ID** | process and instrumentation diagrams |
| **Pre-planning** | plant structure before the detail exists |
| **Topology** | routing paths in the plant |
| **Panel layout** | mounting panels and doors to scale |
| **Graphics** | free drawings without electrical logic |
| **Title page / cover sheet** | the first page of the documentation |
| **External document** | a file shown as a page of the project |
| **Report** | made by the program, see [reports](reports.md) |

On schematic pages the program connects components by itself. On graphics pages it does not.

<a id="page-names"></a>
### Page names

The full page name is the structure of the page and its name, for example `=M1+CAB/2`. It is unique in the project. A name such as `2.1` makes the page a subpage of page 2. The order of the [structure identifiers](projects.md#identifiers) and the page names give the output order.

<a id="exchange-formats"></a>
### Which format for what

| Format | Out | In | Use |
|---|---|---|---|
| PDF | yes | comments only | documentation with jumps, for review and archive |
| Image files | yes | on pages | manuals and web pages |
| DXF | yes | yes | exchange with CAD programs |
| DWG | with converter | with converter | exchange with AutoCAD |

DWG needs the ODA File Converter, a free program you install yourself. Name it in the settings under Interfaces, **DWG converter**. Without it, use DXF.

## Proceed as follows

<a id="navigator"></a>
<!-- help: panel:Pages; panel:Graphical preview -->
### Find and open pages

{cmd:view.navigator} shows the pages as a **Tree** or a **List**. A double-click opens a page. {cmd:page.next} and {cmd:page.previous} go through the pages in output order.

* The **Filter** at the top limits the pages shown, see [filters](application.md#filter).
* **Page types** groups the tree by type.
* Several pages can be selected with Ctrl and Shift. The commands of the right-click menu work on all of them.
* Dragging pages onto another structure or project moves them; with Ctrl they are copied.
* In the list, F2 edits the cell under the cursor.

{cmd:view.preview} opens the **Graphical preview** with small images of the pages.

<a id="new-page"></a>
<!-- help: New page -->
### Create a page

1. Choose {cmd:page.new}.
2. Enter the structure and the page name. The program offers the next free name.
3. Choose the **Page type** and enter a **Description**.
4. Click **OK**. **Apply** creates the page and keeps the dialog open for the next one.

For a page of the type **External document**, choose the file with **Browse…**. Tick **Copy into the project's documents folder** so that backups contain it.

<a id="page-properties"></a>
<!-- help: Page properties -->
### Change page properties

{cmd:page.properties} edits the properties of the selected pages: name, description, type, **Plot frame**, scale, grid and your own properties. With several pages selected, empty fields stay unchanged.

A page without its own plot frame uses the one from the project settings.

<a id="number-pages"></a>
<!-- help: Number pages; Update path designations -->
### Renumber pages

1. Select the pages and choose {cmd:page.number}.
2. Enter **Start** and **Increment**.
3. Choose how the names are formed:
   * **Structure-oriented** starts again in each structure.
   * **Keep interval** keeps gaps between the numbers.
   * **Keep text** keeps letters in the name.
   * **Retain subpages** keeps subpages below their page.
4. Check the preview. Targets marked with `*` would overwrite existing pages.

{cmd:page.update_paths} numbers the columns of all pages again after the path settings changed.

<a id="copy-pages"></a>
<!-- help: Insert pages; Copy pages from project -->
### Copy and move pages

Copy pages in the [navigator](glossary.md#navigator) with {cmd:edit.copy} and {cmd:edit.paste}. {cmd:page.copy_from_project} takes pages from another project: choose the **Source project**, click **Load**, tick the pages and copy them.

Before pages are inserted, a dialog shows source and target of each page:

* Type another target, or use **Number…** and **Edit structures…** for all of them.
* **Automatic page name** puts the pages after the last page of their target structure.
* **Overwrite** replaces pages of the same name.
* **Device tags of the copies** decides whether the devices keep their tags or get new numbers.

<a id="delete-pages"></a>
<!-- help: Delete pages -->
### Delete pages

Select the pages and choose {cmd:page.delete}. The program asks first. Undo brings the pages back.

<a id="print"></a>
<!-- help: Print; Select attached documents -->
### Print

1. Choose {cmd:project.print}.
2. Choose the **Printer** and which **Pages** to print: **Current page**, **Marked**, **Entire project** or **Changed pages only**.
3. Under **Settings** choose the **Paper format** and the scale. **Print to scale 1:1** keeps the drawing's size, **Scale to page** fills the paper.
4. Check the preview at the right and click **Print**.

**Scope of printing** also prints documents that pages link to. **Select attached documents…** chooses among them.

<a id="export-pdf"></a>
<!-- help: Export PDF -->
### Export a PDF

1. Choose {cmd:project.export_pdf}. The selected pages are exported; **Apply to entire project** exports all.
2. Enter the **PDF file** or choose it with **Browse…**.
3. Choose the **Output**: **Colour**, **Grayscale** or **Black and white**.
4. Click **OK**.

[Cross-references](glossary.md#cross-reference), [interruption points](glossary.md#interruption-point) and [device tags](glossary.md#device-tag) become jumps in the PDF. More options are under **General**:

| Option | Effect |
|---|---|
| **Output languages** | one PDF with all languages, or one after the other |
| **Archiving format PDF/A-1b** | for long-term archives |
| **Read-only** | can be read and printed, not changed; not together with PDF/A |
| **Optimise for quick web display** | a browser shows the first page while the rest still loads |
| **Generate file names** | one file, or files named after the pages or after properties; what gets the same name goes into one file |
| **Generate subdirectories** | with several files: folders from the page tree or from properties, where a **Directory separator** in the format starts another folder |
| **Bookmarks** | by [structure identifier](glossary.md#structure-identifier) or by page type |
| **Copy externally linked documents to the output directory** | links still work at the receiver's |

**Output 3D models** adds the [layout spaces](glossary.md#layout-space) that model views on the pages show, each on a page of its own at the end. Every PDF reader shows a picture there. In a reader with 3D support, such as Adobe Acrobat, a click on it starts the model, and you can turn it. {cmd:file.export_3d_pdf} starts from the layout spaces instead: the ones chosen in the navigator, or the open one. **Output pages with model views** puts the pages that show them first.

**Device tree and device pages** adds a tree of the devices and a page for each device with its data. A [scheme](glossary.md#scheme) stores all options under a name.

<a id="export-images"></a>
<!-- help: Export image files -->
### Export images

{cmd:project.export_images} writes one image per page. Choose the **Target directory**, the **File type**, the **Colour depth** and the **Width in pixels**.

<a id="export-dxf"></a>
<!-- help: Export DXF/DWG; Attribute definition -->
### Export DXF or DWG

1. Choose {cmd:project.export_dxf}.
2. Choose a **Scheme** and the **Output directory**, then click **OK**.

**Edit scheme…** opens the tables that say how layers, colours, fonts and line types are named in the file. Components can be written as blocks with their properties as attributes; the tab **Attributes** chooses which. File names come from a number, the page names or a format.

<a id="import-dxf"></a>
<!-- help: Import DXF/DWG; Macros from DXF/DWG -->
### Import DXF or DWG

* {cmd:project.import_dxf} makes a graphics page from each drawing. **Assign pages** shows which page each file becomes.
* {cmd:draw.dxf} inserts a drawing into the open page.
* {cmd:macros.from_dxf} makes a [macro](macros.md) from each file, for example from a manufacturer's drawings.

**Scaling** can fit the drawing to the page, use factors you enter, or keep its size.

<a id="comments"></a>
<!-- help: Comment; Import PDF comments; panel:Comments -->
### Review with comments

1. {cmd:insert.comment_text}, {cmd:insert.comment_rectangle} and {cmd:insert.comment_polygon} put a comment on the page. Enter the text in the dialog.
2. {cmd:tools.comments_navigator} lists all comments with author, date and status. Double-click one to go to it. The **Filter** above the list limits it, for example to open comments.
3. Answer in the comment's properties. The tab **History** shows every change.

For a review by somebody without the program:

1. Export the project as a PDF and send it.
2. The reviewer adds comments in a PDF program.
3. {cmd:tools.comments_import} reads the file. Each comment appears at its place on the page. A PDF from another program does not say which project pages it shows: the dialog then asks you to assign them.

## Reference

<a id="page-count"></a>
### Page numbers and counters

{cmd:page.count_per_property} counts pages that agree in a property chosen in the project settings. [Plot frames](glossary.md#plot-frame) can then show, for example, "sheet 2 of 5" for each function.
