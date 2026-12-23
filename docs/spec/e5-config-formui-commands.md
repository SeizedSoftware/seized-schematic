# Configurator: Form UI Designer and Commands

## Overview
The Seized Schematic configurator generates projects (schematics, parts data, program text, exchange files) from a rule- and formula-driven model. This area covers the two ways a user or an automated job drives that model. First, the **form UI**: a declarative, XML-described user interface that lets a configurator author build custom views, input masks, tables, trees and navigation on top of the model, so that end users can parameterise a plant without touching the model itself. Second, the **command library**: a fixed set of named, argument-taking operations (generate schematics, import/export, manage libraries, send mail, zip, job-server helpers, ...) that form UI buttons, formulas, scripts and unattended job definitions can invoke. A final requirement lists the configurator workbench keyboard shortcuts. The form UI is rendered by interchangeable front ends (desktop and web client); the model, formula language, parameters and actions it relies on are specified in other configurator areas.

## Concepts and data model

### Terms
| Term | Meaning |
|---|---|
| Form UI document | One XML document attached to a library component (class). Root element `uis`; contains any number of `form` pages plus pop-up page kinds (`messageForm`, `fileSelectionForm`). |
| Form (page) | One addressable page of a form UI document, identified by a unique page id, shown as one page of the component editor. |
| Project component | An instance object in the project model; the "receiver" of most elements is a formula that resolves to a project component, a parameter, a list or a plain value. |
| Library component / class | The definition from which project components are instantiated; form UIs defined on a class are inherited by subclasses. |
| Parameter | A named, typed value slot on a component (string, integer, double, Boolean, list, map ...). Read as `parameter('Name').value` or the shorthand `$Name`; only the first notation is writable. |
| Receiver | The object an element reads from / writes to. It is always a formula (no leading `=` needed for attributes named receiver, root, children, link, text of label where stated). |
| Context object (`this`) | The component for which the page is currently shown; default receiver origin for formulas. |
| Action | A user-invocable unit (compiled library action with a `run` method, a component method, or a command) that is bound to a form UI element and receives an argument list. |
| Command | A library object offering one or more `execute` overloads; see commands section. |
| Job definition / job server | Unattended execution of an action list, optionally triggered by a web service or file arrival (specified in a separate area; referenced here by the job-server commands). |

### Formula and value conventions used by all form UI attributes
- Any attribute whose description says it can be calculated accepts either a literal or a formula. A formula is written with a leading `=`; inside the formula, string literals use single quotes. Attributes that are defined as "formula to the object" (receiver, root, children, link, case `on`, loop receiver, switch receiver, label/action/tooltip `text` where stated) are always evaluated as formulas, with or without a leading `=`.
- Formulas in `tab` attributes and in `tabbedPane` content are evaluated only when the page that contains the tabbed pane is first built; later changes do not update tab titles.
- Colors are written `r,g,b`, three decimal integers 0-255, e.g. `255,100,100`.
- Fonts are written `name-style-size` with style one of `regular`, `bold`, `italic` (e.g. `Arial-bold-14`). Always giving all three parts is recommended so desktop and web client render alike. Documented examples also use style-only shorthand (e.g. just `bold`) which selects that style at the system font and size.
- Boolean attributes accept `true` / `false`. Where a source description lists two "true" meanings for visibility, `false` always means hidden/disabled.
- Names of attributes and elements are case sensitive except where examples show mixed case for the same element (`colgroup`/`colGroup`, `columnfilter`/`columnFilter`); Seized Schematic shall treat element names case-insensitively for those tags.

### Shared attribute families
| Family | Attributes | Rule |
|---|---|---|
| Visibility | `visible` (default `true`) | Hides the element (and children). On a `form` it hides the page from the page list but the page can still be navigated to. |
| Read-only | `readonly` (no default) | Inherited from the nearest enclosing container that sets it (form, tabbedPane, tab, group, line, table, colGroup/col, rowGroup/row, td, pureTable, column, include, browser); a child may override the inherited value. |
| Width | `hSize`, `hSizeMin`, `hSizeMax` (desktop: characters, web: pixels); `hSizePx`, `hSizeMinPx`, `hSizeMaxPx` (always pixels) | If both a max in characters and a max in pixels are given, the pixel value wins and the character value is ignored. |
| Height | `vSize`, `vSizeMin`, `vSizeMax` (desktop: characters, web: pixels); `vSizePx`, `vSizeMinPx`, `vSizeMaxPx` (pixels) | Same rule as width. |
| Appearance | `bColor` (background), `fColor` (foreground/font color), `font` | Defaults come from the system theme. |
| Tooltip | `tooltip` attribute or `tooltip` child | See tooltip requirements. |
| Identity | `id` | Unique within a form UI document where required (form, messageForm, fileSelectionForm, formContentArea, input, action). |

### Element nesting overview
The nesting rules below are the contract of the form UI schema. Seized Schematic shall ship a machine-readable schema (XSD) with the same rules so external XML editors can validate documents.

| Area | Elements |
|---|---|
| Structure | `uis`, `form`, `tabbedPane`, `tab`, `messageForm`, `fileSelectionForm`, `messageIcon`, `messageText`, `pathLocation`, `fileFilters`, `ext`, `fileButtonArea`, `formContentArea`, `cancelButton`, `noButton`, `okButton`, `yesButton` |
| Placement and grouping | `group`, `line`, `gap` |
| Field types | `label`, `input`, `progressBar` |
| Tables | `table`, `colGroup`, `col`, `rowGroup`, `row`, `td`, `pureTable`, `column`, `filters`, `columnFilter` |
| Images | `img` |
| Tree | `tree`, `treeNode`, `treeNotifications` |
| Actions | `action`, `tabNotifications`, `onEnter`, `onClickEvent`, `performEvent` |
| Loops and conditions | `loop`, `switch`, `case`, `default` |
| Placeholders | `instantiation` |
| Nesting | `include` |
| Navigation | `open`, `link`, `dialog`, `command` |
| Web content / mail | `browser`, `mailto` |
| Tooltips | `tooltip` |
| Validation | `inputValidators`, `numberRangeValidator`, `contentValidator`, `keyValidator` |

Allowed children per container (union of what the documented tables and examples use; where the source tables and its own examples disagree, the union is allowed):
- `uis`: `form` (any number). `form`: action, group, img, include, input, instantiation, label, line, loop, open, progressBar, table, td, plus tabbedPane, pureTable, tree, switch, browser, mailto (examples use them).
- `tabbedPane`: tab, loop. `tab`: action, browser, group, img, include, input, instantiation, label, line, loop, mailto, open, progressBar, pureTable, switch, tabbedPane, table, tabNotifications, td.
- `group`: action, group, img, include, input, instantiation, label, line, loop, open, progressBar, table. `line`: action, img, include, input, instantiation, label, open, progressBar, gap.
- `table`: colGroup, include, loop, rowGroup, td. `colGroup`: col. `rowGroup`: row. `td`: action, group, img, include, input, instantiation, label, line, loop, mailto, open, progressBar, table.
- `pureTable`: column (any), filters (0..1). `column`: action, img, input, label, switch. `filters`: columnFilter (any).
- `tree`: treeNode (0..1), treeNotifications (0..1). `loop`: action, img, include, input, instantiation, group, label, line, loop, open, tab, table, td.
- Elements that accept a `tooltip` child (0..1): action, img, input, instantiation, label, mailto, open (and tooltip-capable columns via attribute).

### Rendering and client differences
Two front ends render the same document: the desktop client and a web client. Differences that requirements below rely on: character vs pixel size units; file selection (native dialog vs upload); tooltips with page content are desktop-only; save by keyboard/icon is desktop-only; the browser-link-to-source feature works only with one of the two desktop renderers; read-only text fields may look different per OS theme.

### Command library model
- A command is a library object with one or more `execute` overloads; overloads are selected by argument count/types. A command is invoked (a) from a form UI `action`/`performEvent`/`command` element by its qualified name with an argument list, (b) from a formula by looking up the command type and calling `execute`, (c) from a script by performing `execute` on the command type, (d) from a job definition action list, (e) from the context menu of a component through an action.
- Arguments: strings (paths, names), Booleans, lists, objects (project, project component, root object of the mechatronic or of a discipline structure). Where a command accepts "a project or project component" it may be given the object itself or the name/path of a project. A "root object" is the top component of the mechatronic structure or of one discipline (ECAD, text, ...) structure.
- Seized Schematic command ids used below follow `area.operation` (areas: `ecad`, `engineering`, `jobserver`, `textdiscipline`, `customizing`). They are Seized Schematic names.
- Web-client behaviour: commands that open a produced file return a download URL instead of launching a viewer; files produced outside the project's workspace folder cannot be downloaded.

## Requirements

### ECU-001 Form UI definition language and schema `[ext]`
**Shall:** Seized Schematic shall let configurator authors define user views on the model as declarative XML form UI documents that are rendered independently of the UI technology.
**Details:**
- A form UI is an XML document describing a user interface over the mechatronic/project model; it is shown through adapters in a desktop client, a web browser client or another rich client, without changing the document.
- Syntax rules: elements are tags in angle brackets with matching close tags; elements with no content may self-close; attributes control look and behaviour and are written inside the opening tag.
- The document begins with an XML declaration giving XML version and character encoding (UTF-8 default); the encoding declared there is used to interpret the file.
- Comments use the standard XML comment syntax and may span single lines or whole blocks of markup (commenting out a section disables it).
- Nesting rules (which elements may contain which, and with what multiplicity) are defined by a schema shipped with the product (see Concepts); Seized Schematic shall ship that schema file in its install folder so third-party XML editors can validate documents.
- Seized Schematic shall provide a built-in XML editor with schema-aware assistance for form UI documents and a demo/sample model whose form UI elements can be copied into new projects.
- Third-party editors may also be used to author the file.
**Acceptance:** Open a form UI file that violates the nesting rule (e.g. a `col` directly under `table`) in the built-in editor and in an external validator using the shipped schema; both report the violation.

### ECU-002 Form UI editor and renderer choice `[ext]`
**Shall:** Seized Schematic shall open a component's form UI pages in a dedicated editor that uses the full window area and offers a choice of rendering engine.
**Details:**
- Two rendering engines are selectable (a native style and a toolkit style); the choice is offered in the context menu before picking which form UI page to open: first the renderer, then the page.
- A default renderer may be set in the settings and also through a startup argument in the application's startup configuration. If a default is configured the renderer prompt is skipped; if none is configured the native renderer is used. A startup value of `all` forces the renderer prompt to appear before the page prompt.
- The editor has no side menu so the whole screen is available for the page. Pages reached through navigation elements open in the same editor (unless the navigation element says otherwise, see `open`).
- Refresh: while the editor has focus, F5 reloads data of the displayed page from the model.
- Opening a page puts the editor into a modified/"change" state; changes reach the model only on save (see save requirement).
**UI:** Context menu entry on a project component: choose renderer, then choose page.
**Acceptance:** Set no default renderer, open a page: native renderer is used; set the default to the other engine and reopen: no prompt appears and that engine renders.

### ECU-003 Start the configurator on a given form page and full-screen kiosk mode `[later]`
**Shall:** Seized Schematic shall be startable so that a specified form page is shown directly, optionally in a full-screen perspective showing only that page.
**Details:**
- Direct start: a startup argument in the application's startup configuration names the absolute path of the component containing the page followed by a page selector with the page id (`<absolute component path>#Page:<id>`). The configurator opens that page after start.
- Full-screen perspective: a dedicated perspective shows only the configured form UI editor full screen. The target object (absolute name) and the page id are set by two startup arguments; the perspective itself is selected by a startup argument that must appear before the virtual-machine argument block of the startup file.
- The page id in the full-screen settings is the id attribute of the `form` element (e.g. an order-data page).
- Related shortcut: switching between full-screen and normal view is also listed in the shortcut table.
**Acceptance:** Put a page id and component path in the startup settings, restart: the application opens on that page (and, with the perspective enabled, shows only that page full screen).

### ECU-004 Navigate from a rendered element to its source definition `[ext]`
**Shall:** Seized Schematic shall let the author jump from an element shown on a rendered page to its definition line in the form UI source.
**Details:**
- With the editor focused, a toggle key combination (Ctrl+Alt) overlays a small arrow on every rendered element; pressing it again hides the arrows.
- Clicking an arrow opens the form UI XML in a new text editor with the cursor on the element's definition.
- Available only for the native renderer; not for the other renderer or the web client.
**Acceptance:** Press the toggle, click the arrow on a label: the XML source opens with the cursor on that label tag.

### ECU-005 Form UI element catalogue and structure rules `[ext]`
**Shall:** Seized Schematic shall implement the full catalogue of form UI elements (listed under Concepts) with the nesting rules, so that any document valid under the reference schema renders.
**Details:**
- The catalogue groups elements as structure, placement/grouping, field types, tables, images, tree, actions, loops and conditions, placeholders, include, navigation, web page, mail, tooltips and validation.
- `uis` is the single root with no attributes; each `form` appears as its own page of the component editor.
- Document authors may omit the `uis`/`form` wrappers only in documentation snippets; real documents must contain them.
- A very large number of nested UI containers (group, line, tab and their children) or deep nesting of included pages can exhaust operating system window handles on the desktop client and produce a "no more handles" error; Seized Schematic shall document this limit, and should either avoid the problem (virtualise containers) or surface a clear error that suggests reducing container count and nesting depth.
**Acceptance:** Validate a sample document containing one instance of every element against the schema; it passes and every element renders.

### ECU-006 Root, pages (`uis`, `form`) and page attributes `[ext]`
**Shall:** Seized Schematic shall support the `form` element as a page with title, unique id, appearance and visibility settings.
**Details:**
- Attributes of `form`: `id` (required, any string, unique in the document; used as the reference for navigation/include), `title` (required, any text; may be a formula, e.g. a switch on a language parameter, so the title can be multilingual; language changes take effect after reloading the page), `img` (optional png/gif/jpg; replaces the page icon), `readonly` (optional; true makes all input fields in the page read-only, inherited by children unless overridden), `bColor` (optional background `r,g,b`), `visible` (optional, default true; false removes the page from the page list), `lazy` (optional, default false; see below).
- `lazy=true`: when the model changes only values read directly from model objects (such as visible/enabled flags bound directly to a model value) are updated; values computed by formulas are not recomputed. `lazy=false`: the page is rebuilt after each change and all formulas are recalculated.
- Allowed children: see Concepts (action, group, img, include, input, instantiation, label, line, loop, open, progressBar, table, td, plus further containers used by examples).
- Multiple `form` elements under one `uis` create multiple pages, listed by title in the page chooser, in document order.
- Example behaviours to verify: a page with a custom image shows that image in the page list; a page with `visible=false` is not listed; a page with a background color renders with it.
**UI:** Page chooser lists visible forms by title with their icon.
**Acceptance:** Document with five forms (one hidden, one with image, one with background color): chooser shows four entries, with the image and the color as specified.

### ECU-007 Tabbed panes and tabs `[ext]`
**Shall:** Seized Schematic shall support `tabbedPane` containing static or generated `tab` elements, each hosting a form UI content area.
**Details:**
- `tabbedPane`: optional `readonly` (true makes the whole tab view read-only). Children: `tab` and `loop` (to generate tabs from a list at run time, e.g. one tab per station with the loop variable in the tab title).
- `tab`: required `title` (name shown on the tab header), optional `readonly` (inherits from pane; overrides). Children: the content set listed in Concepts, including nested `tabbedPane`, `pureTable`, `browser`, `mailto`, `switch`, and a `tabNotifications` element.
- Attribute formulas of tabs are evaluated only the first time the page containing the pane is built; a title that changes afterwards is not refreshed.
- To run an action when a tab is entered, use `tabNotifications` containing `onEnter` containing one or more `performEvent` (see events requirement). `tabNotifications` has no attributes and exactly one `onEnter`.
- Too many tabs/groups/lines or very deep nesting can raise the "no more handles" error; remedy: reduce container count and nesting depth.
**Acceptance:** A pane with three static tabs and a loop-generated set of tabs (one per station object): all tabs appear, names come from the objects; entering a tab with an onEnter event runs the action once per entry.

### ECU-008 Message pop-up forms `[ext]`
**Shall:** Seized Schematic shall support `messageForm` pop-up windows with icon, text and Yes/No/OK/Cancel buttons that trigger actions.
**Details:**
- A message window is defined by a title, an icon, a message text and a button area. It is opened by an `open` element in another form or from a graph diagram, using its id.
- `messageForm` attributes: `id` (required), `title` (required). Children (each 0..1): `messageIcon`, `messageText`, and a button area element (named `formButtonArea` in the message form).
- `messageIcon`: required `type` ∈ Question (question mark in a blue circle), Information (exclamation mark in blue circle), Warning (exclamation mark in yellow triangle), Error (X in red circle). No children.
- `messageText`: required `text`, either literal or a formula (leading `=`), and may reference expressions such as counts of existing objects; `\n` creates a line break inside a formula string.
- Buttons `yesButton`, `noButton`, `okButton`, `cancelButton`: each optional in the area; no attributes; each contains at most one `performEvent` that defines the action to run when clicked (action name plus argument list). A button with no event just closes the window. A button element is present = button is shown.
- Typical combination: Question icon with Yes/No where Yes runs an action with the current object as argument.
**UI:** Modal window with icon at left, text, and the configured buttons.
**Acceptance:** Define a Question message with yes and no; clicking yes runs the configured action with the passed arguments, no closes without running anything.

### ECU-009 File selection forms `[ext]`
**Shall:** Seized Schematic shall support `fileSelectionForm` windows that let the user pick a file and hand its absolute path to an action.
**Details:**
- Opened with an `open` element referencing its id; may also be opened from a graph diagram.
- Attributes: `id` (required), `title` (required). Children (each 0..1): `fileButtonArea`, `fileFilters` (desktop only), `pathLocation` (desktop only).
- `pathLocation`: required `text` = directory path where the dialog starts.
- `fileFilters` contains any number of `ext` elements; `ext` has a `name` attribute giving a permitted file mask (e.g. `*.csv`). If more than one `ext` exists, the dialog shows a drop-down to choose the active filter.
- `fileButtonArea` allows only `okButton` and `cancelButton` (0..1 each). OK should always carry an action; Cancel may be omitted if it should do nothing. In the action's `performEvent`, the selected file path need not appear in the argument list: the system appends the absolute path of the chosen file as the last argument before calling the action's `run` method. (A formula variable for the selection may also be referenced in the arguments.)
- Desktop client: native file-open dialog with filters. Web client: a custom window that lists the selected file, shows an upload progress bar and status, and starts the native chooser from a button; the file is uploaded to the server.
- Client/server behaviour: the path given to the action is the server-side temporary path, not the client path (e.g. client `c:\test\BOM.csv` becomes a temp path on the server). Uploaded files are held in a per-session temporary folder under the web server's temp directory; that folder is deleted when the session ends, so results that depend on the file must not be needed afterwards.
**UI:** Dialog with title, optional directory, file masks, OK/Cancel.
**Acceptance:** Open the form with two masks and an OK event: the chooser starts in the configured directory, offers both masks, and the action receives the absolute path as its last argument.

### ECU-010 Pop-up content areas `[later]`
**Shall:** Seized Schematic shall support `formContentArea`, a container that defines a form UI shown in a pop-up window.
**Details:**
- Attributes: `id` (required), `title` (required), `bColor`, `img`, `visible` (default true), `lazy` (default false; same meaning as for `form`).
- Children: action, browser, group, img, include, input, instantiation, label, line, loop, mailto, open, progressBar, pureTable, switch, table.
**Acceptance:** A content area defined with a table is displayed in a pop-up when referenced and refreshes lazily only when `lazy=true`.

### ECU-011 Group container `[ext]`
**Shall:** Seized Schematic shall provide a `group` container that frames and optionally collapses a set of elements.
**Details:**
- Attributes: `title` (required text of the group header), `font` (title font; default system font), `bColor` (default system), `twistie` (default true: group can be collapsed/expanded by a triangle at the left border; false: always expanded, no triangle), `expanded` (default true: group starts expanded; false: starts collapsed), `readonly`, `visible` (default true), and the width/height families (`hSize`, `hSizeMax`, `hSizeMaxPx`, `hSizeMin`, `hSizeMinPx`, `vSize`, `vSizeMax`, `vSizeMaxPx`, `vSizeMin`, `vSizeMinPx`).
- Triangle pointing down = expanded and collapsible; pointing right = collapsed. `expanded` is only the initial state at page open.
- Groups nest. See the nesting overview for children.
- Handle exhaustion warning applies (many groups/lines/tabs).
**Acceptance:** A group with `expanded=false` opens collapsed; clicking the triangle expands; a group with `twistie=false` shows no triangle.

### ECU-012 Line and gap `[ext]`
**Shall:** Seized Schematic shall provide `line` to lay out child elements on a single row and `gap` to insert a fixed horizontal space inside a line.
**Details:**
- `line`: optional `readonly`, `visible` (default true). Children: action, img, include, input, instantiation, label, open, progressBar (and gap).
- `gap`: optional `hSizePx` width in pixels; no children; only meaningful between two elements within a line.
- Example behaviours: a line with a check box followed by a label; a line with a label, a 100-pixel gap, then a text box.
- Many lines contribute to handle exhaustion (see structure requirement).
**Acceptance:** A line with label, gap of 100 px, text input: input starts 100 px after the label.

### ECU-013 Label `[ext]`
**Shall:** Seized Schematic shall provide a `label` element that shows static or computed text with alignment, wrapping, scrolling and link options.
**Details:**
- Content: the text between the tags (not calculable), or the `text` attribute, which is a formula without a leading `=` (e.g. a component name expression).
- Attributes: `bColor`, `fColor`, `font`, `hSize`, `hSizePx`, `hSizeMax`, `hSizeMaxPx`, `hSizeMin`, `hSizeMinPx`, `vSize`, `vSizePx`, `vSizeMin`, `vSizeMinPx`, `tooltip` (text or page reference), `visible` (default true), `link` (formula to the navigation target object), `style`, `text`.
- `style` values: left, center, right (alignment); multi, multi center, multi right (text wrapped where line-break characters occur); horizontal (left, horizontal scrollbar); vertical, vertical center, vertical right (wrapped at line breaks with vertical scrollbar); multi horizontal vertical; multi horizontal; wrap (automatic wrapping); wrap vertical (automatic wrapping plus vertical scrollbar).
- `link`: makes the label a link to the object/parameter given by the formula (for example the parameter itself); the label is not drawn blue/underlined and the link is followed only while the Alt key is held.
- Child: `tooltip` (0..1).
**Acceptance:** Label with `link` to a parameter: Alt+click navigates to the parameter; plain click does nothing; label with style `wrap` wraps automatically.

### ECU-014 Input element: types and attributes `[ext]`
**Shall:** Seized Schematic shall provide an `input` element that edits or selects a value through text boxes, combo boxes, radio groups, check boxes, password boxes or toggle buttons.
**Details:**
- `type` (default text): `text` (text box; also usable in pureTable), `combo` (drop-down list; usable in pureTable), `radio` (radio buttons), `check` (check box; also in pureTable), `password` (characters shown as asterisks), `toggle` (latching button).
- Required: `receiver` (formula to the object that holds the value), `id` (listed required in the reference; Seized Schematic should make it optional when unreferenced, but accept it).
- `key`: field of the receiver object that is read; `write`: field of the receiver object that receives the value (used to read from one field and store into another, e.g. show name, store comment).
- Appearance: `bColor`, `font`, `hSize`/`hSizeMax`/`hSizeMaxPx`/`hSizeMin`/`hSizeMinPx`/`hSizePx`, `vSize`/`vSizeMax`/`vSizeMaxPx`/`vSizeMin`/`vSizeMinPx`/`vSizePx` (units per Concepts), `visible`, `readonly` (true = grayed field, combo list cannot be opened), `tooltip`, `link` (Alt+click navigates).
- Combo-only: `values` (list of display/stored pairs, see next requirement), `editable` (true: any value may be typed in addition to listed ones; a typed value not in the list shows with a yellow background, also in other fields showing that value), `autoselect` (default false; with a single available value, editable=false and no default, true auto-selects it and shows it in italics), `visibleItemCount` (rows shown before scrolling).
- Text style (for type text): multi, multi right, multi center, vertical, vertical right, vertical center, horizontal, wrap, wrap vertical, meaning multi-line editing with the indicated alignment/scroll bars/automatic wrapping.
- Radio style: horizontal (default) or vertical.
- Toggle: `img` (image on the button; typically a formula choosing an image based on the state) and `text`.
- Numeric entry restriction: Integer parameters accept only digits and a sign; double parameters accept digits, sign, decimal point and exponent letter `e`.
- Selection values of a combo must be unique, otherwise displayed items are indistinguishable.
- Pasting into a non-editable combo accepts only values that match list entries and silently ignores others.
- `inputValidators` child (see validation requirements) and `tooltip` child (0..1).
- Examples to support: text bound to a component's name; read-only gray box; comment text box with separate read/write field; width-limited box (text truncated); text box with Alt link and fixed font; multi-line input; combo without values (uses the parameter's allowed values); editable combo; combo with tooltip.
**Acceptance:** Combo with `editable=false` bound to a parameter with four allowed values shows those four; pasting an unlisted value is ignored.

### ECU-015 Input value lists, pairs, radio, check and toggle behavior `[ext]`
**Shall:** Seized Schematic shall support explicit display/stored value pairs, references as combo values, and the Boolean semantics of check and toggle inputs.
**Details:**
- Value list syntax: a list of pairs `Pair{displayed, stored}` inside `values`; the displayed text may differ from the stored value (e.g. show 1, 2, 3 but store "one", "two", "three").
- If `values` is omitted for combo or radio, the choices come from the allowed values defined on the bound parameter (e.g. four cardinal points); radio count equals number of values.
- Combo values may store references to project components (e.g. pair of a label and `this`). The generated stored formula in the parameter checks that the referenced component still exists and evaluates to null otherwise.
- Radio buttons are arranged horizontally by default; `style=horizontal|vertical` forces it.
- Check box stores a Boolean parameter; label text is usually placed beside it in a `line`.
- Toggle button stores a Boolean: pressed = true and stays visually pressed; pressing again = false. Two different images (formula-selected from the state) show the state.
**Acceptance:** A radio group with pairs (1→one, 2→two, 3→three) stores "two" when the second button is clicked.

### ECU-016 Consistency of non-editable choices across pages `[later]`
**Shall:** Seized Schematic shall keep non-editable drop-down lists and radio groups consistent with the parameter value when the same parameter is displayed in several controls.
**Details:**
- If one control (editable combo) changes the parameter to a value that is not in the list of another control (non-editable combo or radio group), the second control shows no value / no selected button instead of showing a stale or invalid value.
- Initial state: all controls show the original value (e.g. North). After one control writes a value not in the other's list (e.g. Northern), the others clear.
**Acceptance:** Two combos and one radio group bound to one parameter; type a new value into the editable combo; the non-editable combo is blank and no radio is marked.

### ECU-017 Progress bar `[ext]`
**Shall:** Seized Schematic shall provide a `progressBar` element that shows the progress of long-running configurator actions.
**Details:**
- Attributes: `type` (default text): `both` (bar with percent), `graphic` (bar only), `text` (percent only); `bColor`, `fColor` (bar color), `font`, `visible` (default true), `hSizeMax`.
- No children.
- Progress values are supplied by the running action/command.
**Acceptance:** A progress bar with `type=both` shows bar and percentage while an action runs.

### ECU-018 Text formatting: fonts, colors, line breaks, special characters `[ext]`
**Shall:** Seized Schematic shall interpret font, color, line-break and special-character conventions uniformly in all text-bearing elements.
**Details:**
- `font` = `type-style-size`, style required (regular/bold/italic); `fColor` = `r,g,b`; default text color is black when not set.
- Line break inside text content or text attributes: numeric character reference for line feed (decimal 10); inside formula strings a backslash-n escape.
- Special characters cannot be typed directly in text or in formulas of attributes and must use named entities (`&quot;`, `&amp;`, `&apos;`, `&lt;`, `&gt;`); numeric references are allowed in text. Consecutive spaces collapse to one unless written as numeric references for blank (decimal 32).
- A literal `>` is auto-converted to its entity; `<` and `&` are not allowed raw and block saving the editor until replaced.
**Acceptance:** A label containing three consecutive blanks shows one; with three blank references it shows three.

### ECU-019 Static tables: `table`, `colGroup`/`col`, `rowGroup`/`row`, `td` `[ext]`
**Shall:** Seized Schematic shall support grid layouts built from `table` with optional column and row groups and cell elements.
**Details:**
- `table`: `columns` (number of columns; cells flow left-to-right, top-to-bottom, so a table of n columns and m rows needs n*m `td`), `width` (pixels or percentage of available width), `align` (left default, center, right: alignment in the enclosing element), `border` (px, calculable), `boColor` (border color), `cellPadding` (px between cell content and border, calculable), `cellSpacing` (px between cells and to the table border, calculable), `readonly`, `visible` (default true).
- For nested tables with percentage inner width set the outer table's `cellPadding` to 0, otherwise the width drifts on every refresh.
- `colGroup`: `span` (number of columns the settings apply to), `width` (pixels, percent, or shares like `3*` meaning proportional share), `align` (left default, center, right), `valign` (bottom, middle default, top), `bColor`, `readonly`; children `col`.
- `col`: same attributes; `span` for consecutive columns; settings override those of the enclosing colGroup. Shares example: widths 4*,3*,2* in a 450 px table give 4/9, 3/9, 2/9.
- `rowGroup`: `height` (px), `readonly`; children `row`. `row`: `height`, `readonly`; overrides rowGroup.
- `td`: `align` (left default, center, right; "centre" accepted too), `valign` (top/middle default/bottom), `bColor`, `colSpan` (cells merged in a row; constant or formula), `rowSpan` (cells merged down; constant or formula, e.g. `=1+1`), `readonly`, `visible` (default true). Children: see Concepts.
- `include` inside a `table` inserts cell definitions (`td`) from another page of a given receiver.
- `loop` inside a table generates repeated groups of cells (each pass emits the full cell group).
- Tables may nest; a nested table can be aligned inside a cell.
**Acceptance:** A 5-column table with a `colSpan=2` cell in row 1 and a `col` override for width and alignment renders cells merged and overridden as specified.

### ECU-020 Data table (`pureTable`) behavior `[ext]`
**Shall:** Seized Schematic shall provide a `pureTable` that shows large amounts of model data, one row per item of a list, with per-column sorting, filtering, selection, clipboard copy/paste and persistent user layout.
**Details:**
- `receiver` (required): formula returning a list; the table iterates the list, one row per item; the number of rows below the header equals the list size. `variable`: name bound to the current row item in column formulas.
- Each column holds exactly one of `label` or `input` per cell; `input` types allowed: check, text, combo (reference lists check and text only in `column`; Seized Schematic shall support at least check and text, combo desirable).
- Size: `width` (integer pixels, or `fitToForm` = full form width), `minWidth`/`maxWidth` (only with `fitToForm`), `height` (integer pixels or `fillForm` = full form height), `minHeight`/`maxHeight` (only with `fillForm`), `rows` (displayed rows), `rowsMin` (min rows; cannot be below 3), `rowsMax`, `freezeLeft` / `freezeRight` (number of fixed columns at left/right edge; the source types them as Boolean-like but describes a count; Seized Schematic shall treat them as integers), `columnsMax` (max number of visible columns besides frozen ones; only together with freeze attributes).
- `selectionMode`: `row` (default) or `cell`. `readonly`, `visible` (default true).
- Sorting: clicking a column header cycles unsorted → ascending → descending → unsorted; default order is iteration order; the chosen sort is stored persistently per user.
- Filtering: see filter requirement; entered/selected filter values are stored persistently.
- Column width: initial from column attributes; user can drag widths; manual widths stored persistently.
- Editing a cell: a single click opens the editor with entire content selected; a double click opens it with the caret at the mouse position; Enter or F2 opens it with all content selected.
- Selection and clipboard: in cell mode Ctrl+C copies one cell; Ctrl-click extends selection by cell; Shift-click selects a range; in row mode a click selects a row. Ctrl+V pastes spreadsheet-style clipboard text: columns separated by tab, rows by line break, cells optionally in double quotes, a double quote inside written twice. Pasting rules: if the clipboard has as many values as selected cells they fill the selection in order; if fewer, only the first cells are filled; if it holds exactly one value, that value is written to every selected cell.
- A row can run an action on double-click (via `command` event=doubleclick child of a column, taking e.g. the row item as argument).
- Example behaviours: header can hold a literal line break (\n); table limited to N rows shows scrollbar; table with 7 columns, 1 frozen left and 2 frozen right, max 5 rows shows scrollbars for the rest.
**Acceptance:** Table of 50 components sorted descending by Name persists after reopening; paste of one value into 3 selected cells fills all three.

### ECU-021 Data table columns `[ext]`
**Shall:** Seized Schematic shall support `column` definitions inside `pureTable` with heading, sizing, selection capture, visibility and per-cell content.
**Details:**
- `heading` (required): column title; `\n` inside the text inserts header line breaks.
- Width: `hSize`, `hSizeMax`, `hSizeMin` (characters on desktop, pixels on web) and the `...Px` variants; `readonly`, `tooltip`, `visible` (default true; may be a formula, e.g. hide column N when a selector parameter equals N).
- Cell content (children): `label`, `input` (check, text, optionally combo), `img` (an image in each row), `action` (e.g. a button per row), `switch` (conditional content; see switch requirement).
- `selectionReceiver`: formula to an object (usually a parameter) that stores the user's selection from this column; if the object is a collection, multiple rows may be selected and all are stored (multiple choice). `selectionValue`: formula whose result is stored instead of the selected cell's text (e.g. a qualified name combining component and row name).
- Typical uses: a combo elsewhere on the page fed from the selection collection; an info button per row calling an action with literal arguments; an image column.
**Acceptance:** Selecting three rows in a column with a collection-typed selectionReceiver stores three values; a column with `visible` formula false is not displayed.

### ECU-022 Data table filters `[ext]`
**Shall:** Seized Schematic shall support predefined and interactive per-column filters in `pureTable` through `filters` and `columnFilter`.
**Details:**
- `filters` (no attributes) holds one `columnFilter` per column in column order; absent `filters` or empty columnFilter = no restriction. A filter row appears under the header.
- `columnFilter` attributes: `type` (default text): `text` = free-text filter; `combo` = drop-down listing all distinct values of that column; `filter` (required for text) = predefined filter text with wildcards `*` and `?`; a `<` character limits matching to strings that end at that character; `caseSensitive` (default true); `style` (default / multi): `multi` shows the drop-down values as check boxes for multiple selection.
- Predefined filters appear in the filter row and can be overwritten by the user. If a predefined filter is loosened and more rows result, a scrollbar appears.
- Selected combo values and typed text are stored persistently.
**Acceptance:** Text filter `St21*` shows only matching rows; with `caseSensitive=false`, `st21*` also matches.

### ECU-023 Images `[ext]`
**Shall:** Seized Schematic shall provide an `img` element that shows images from files or from image objects stored in the model, with transformations.
**Details:**
- `src` (required): a formula; either an absolute/relative path (relative to install folder) to an external image, written as a quoted string (single quotes, backslashes doubled), or a reference to an image object of the library. Server (UNC) paths are not supported.
- `tooltip`, `visible` (default true); child `tooltip`.
- Image-object methods (combinable by chaining): disable (grayed), flipH, flipV, rotate90, rotate180, rotate270, scale(factor).
- An image register object can return different images by object type: given a context object and a class it yields the class icon; given an instance it yields the instance icon.
- New form UIs should prefer image-object references to file paths. Formats png, gif, jpg.
**Acceptance:** `img` referencing an image object with `.rotate90.scale(2)` shows it rotated and doubled.

### ECU-024 Project tree view `[ext]`
**Shall:** Seized Schematic shall show part of the project model as an expandable tree configured by formulas, with optional click actions.
**Details:**
- `tree`: `root` (required formula returning the root project component), `bColor`, `fColor`, `hSize`, `vSize`, `visible`; children `treeNode` (0..1), `treeNotifications` (0..1).
- `treeNode` (no children): `children` (formula producing the list of directly subordinate components; the loop variable is `node`), `name` (formula for the display label, e.g. prefix plus node name), `icon` (image per node, e.g. chosen by a parameter value).
- `treeNotifications` holds exactly one `onClickEvent`, which contains `performEvent` elements run when the user clicks a node; the clicked node is `node` in the argument formulas, the page object `this`.
- Example behaviours: icons depending on a parameter; click calculates a value from the node's parameter and writes it to another parameter that a label displays.
**Acceptance:** Tree with `children` set to the flattened component list; clicking a node runs the action with that node's parameter.

### ECU-025 Action element `[ext]`
**Shall:** Seized Schematic shall provide an `action` element that executes a library action, command or component method when clicked.
**Details:**
- `name` (required): absolute name of a compiled library action (must define a `run` method) or of a command; or `:MethodName` (leading colon) for a component method. Component methods are instance methods (self = project component) or class methods (self = library component); if no instance method matches, a suitable class method is used.
- `arguments`: list passed to `run`/method (formula); `type` (default link): `link` = hyperlink text with leading image, `button` = push button with image; `text` (calculable) or element content as caption; `img` (default action image) and `showIcon` (default true) control the image (a source example uses `showImg`; accept both); `readonly` (default false; true = disabled); `refresh` (default true: element is rebuilt after each model change); `bColor`, `fColor` (link only), `font`, `visible`, `tooltip`, `id`, all size attributes (hSize..., vSize...); child `tooltip`.
- Examples: link with colored background; link with tooltip; button; disabled button; link passing a parameter value and `this`; calling an instance method with an icon.
- An action may call a command and a command may show progress via a progress bar.
**Acceptance:** `action type=button readonly=true` is shown disabled; enabling it and clicking runs `run` with the argument list.

### ECU-026 Event containers and `performEvent` `[ext]`
**Shall:** Seized Schematic shall support declarative event handlers that run actions when a tab is entered or a tree node is clicked.
**Details:**
- `tabNotifications` (no attributes) → one `onEnter`; `treeNotifications` (no attributes) → one `onClickEvent`. Both event elements have no attributes and contain any number of `performEvent`.
- `performEvent`: `name` (required, absolute action name), `arguments` (list, required). No children.
- Execution order is document order.
**Acceptance:** Two performEvents in one onEnter both run, in order.

### ECU-027 Loops `[ext]`
**Shall:** Seized Schematic shall provide `loop` to repeat child elements once per item of a list.
**Details:**
- `receiver` (required): formula returning a list; `variable` (optional): name bound to the current item in children (for list 1..8 the first pass has 1, etc.).
- Children: action, img, include, input, instantiation, group, label, line, loop, open, tab, table, td. Loops may be nested, used inside tables to emit rows of cells, and inside `tabbedPane` to generate tabs.
**Acceptance:** A loop over 8 items inside a 6-column table emits 8 rows of 6 cells with computed values.

### ECU-028 Conditional cell content: `switch`, `case`, `default` `[ext]`
**Shall:** Seized Schematic shall provide `switch` for choosing which `input` or `label` appears in a data table column cell depending on conditions.
**Details:**
- `switch` requires `receiver` (formula evaluated once per row) and at least one `case` and exactly one `default`.
- `case`: required `on` (formula/value compared with the receiver result; case values must be unique); contains at most one `input` or `label`.
- `default`: required, contains one `input` or `label`; shown when no case matches. Seized Schematic shall accept and ignore `on` and `variable` attributes on default.
- Example: show a label with the stored value if the location parameter has a value, otherwise an input field to enter it.
**Acceptance:** Rows whose parameter has a value show a label, others an input; omitting `default` is a validation error.

### ECU-029 Instantiation of placeholders `[ext]`
**Shall:** Seized Schematic shall provide an `instantiation` element that creates library-component instances on placeholders.
**Details:**
- `receiver` (required): formula to the placeholder; `type` (required): `link` (text hyperlink with image), `button`, `combo` (instantiate immediately when an entry is chosen), `combo link` and `combo button` (choose in the list, then click the link/button to instantiate).
- `name`: name of the new instance (formula with origin at the new instance's place); default the library component's name; if the name exists a running number is appended. `text` caption; `img` replaces default image; `font`; `hSizeMax`; `hSizeMaxPx`; `readonly` (placeholder disabled); `visible`; `visibleItemCount`; `tooltip` (and child).
- `alwaysShowDialog` (default false): for link/button, true always shows the selection dialog; false suppresses it. If only one candidate exists the dialog is skipped and the component is inserted directly.
- `prefetch` (default false): true fills selection lists when the page opens (all five types), false when the list is opened. With prefetch and combo, the first item is pre-selected. Large filters can cause long loading.
- Selection dialog: a search-style dialog listing candidate library components; the user marks one and enters how many to create in one step ("number of project components").
- A name formula like station number from the count of existing objects plus the type name is typical.
**UI:** Selection dialog with a candidate table and a count field.
**Acceptance:** `combo button` does nothing on selection and instantiates on button click; `combo` instantiates on selection.

### ECU-030 Include of other pages `[ext]`
**Shall:** Seized Schematic shall provide `include` to embed another page (or cells) at the point of the element, optionally with management buttons.
**Details:**
- `ref` (required): id of the page to embed; `receiver` (required): object for which the embedded page is evaluated; `readonly`, `visible` (default true); `showButtons`: set of button ids shown for the embedded page, separated by `|` (known ids: DELETE removes the embedded object, MOVE moves it).
- Typical pattern: a loop over components with placeholders; for each, an `instantiation` when the item is still a placeholder and an `include` (with delete/move buttons) when it is instantiated, selected by `visible` formulas.
- Deep include nesting can exhaust window handles.
- No children.
**Acceptance:** `showButtons="DELETE|MOVE"` shows two buttons per embedded object.

### ECU-031 Navigation concepts `[ext]`
**Shall:** Seized Schematic shall support navigation between form UI pages, to other components' pages, to web pages and across projects.
**Details:**
- Primary navigation element is `open`; `label` and `input` can carry a `link` attribute but not with link formatting (Alt-click).
- Keyboard: editable and controllable elements are reachable with the Tab key in order top-left to bottom-right; Shift+Tab reverses.
- Navigating to a page of a different project is not built in. Pattern: create a utility library object with a class method taking an absolute path string and returning the resource object for it (via the system's resource-by-path service); use it as `receiver` of `open`.
**Acceptance:** Tab order moves left-to-right then down; an `open` using the path-resolving utility opens a page of another project.

### ECU-032 Open (navigation element) `[ext]`
**Shall:** Seized Schematic shall provide `open` to open a form page or a web page as a link, button or double-click label.
**Details:**
- `ref` (required): page id or URL (calculable, can concatenate parameter values and use entity `&amp;` between query parameters); `receiver` (required): the target object (`this` = same editor; another component = new editor for that component, existing page in the editor of that component).
- `type`: `link` (default), `button`, `doubleclick` (label that opens the page on double-click, for tables).
- Caption: `text` attribute plus text between tags, joined with one space, with whitespace/tabs/line breaks removed.
- `img`, `font`, `bColor`/`fColor` (link only), `hSizeMax`, `hSizeMaxPx`, `readonly` (disabled), `tooltip`, `visible`.
- Children: `tooltip` (0..1), `dialog` (0..1), `command` (0..1).
- When the receiver exists but `ref` is unknown, an error message is displayed.
- Shortcut: an ampersand in the caption defines an Alt mnemonic (see shortcuts).
**Acceptance:** `open` with a bad `ref` shows an error; `type=doubleclick` in a table cell opens the page on double click only.

### ECU-033 Link element `[later]`
**Shall:** Seized Schematic shall provide a `link` child element that names a page to open.
**Details:**
- `receiver` (required) and `ref` (required, form UI id or URL); no children; used as a child of elements such as `label`.
**Acceptance:** A `label` with a `link` child navigates to the referenced page.

### ECU-034 Modal dialog and dialog commands `[ext]`
**Shall:** Seized Schematic shall let `open` show its target page in a modal dialog with buttons and before/after commands.
**Details:**
- `dialog` is a child of `open`: `title` (formula text), `buttons` (ok, cancel, yes, no, joined by `|`), `hSize`, `hSizeMax`, `hSizeMin`, `vSize`, `vSizeMax`, `vSizeMin`, `visible`; children `command` (any).
- The main window is blocked until the dialog closes.
- `command`: `event` (required) ∈ before (before dialog opens), beforebuild (before page is built), after (after page built), closed (after dialog closed), ok, cancel, yes, no, doubleclick (pureTable row double click only); `name` (required, qualified action or command name); `arguments` (list).
- OK must always have a command; cancel/yes/no commands are optional.
- Commands can also be attached to a plain `open` link to run before navigating.
**Acceptance:** Dialog with ok|cancel and their commands: OK closes and runs the OK command; Cancel runs the cancel command.

### ECU-035 Mnemonic shortcuts `[ext]`
**Shall:** Seized Schematic shall support Alt-mnemonics defined by an ampersand in captions of buttons and links.
**Details:** A character preceded by `&amp;` (or numeric reference 38) is underlined; Alt+letter triggers the control as if clicked (for example `Go to &amp;Station` gives Alt+S).
**Acceptance:** Alt+S activates the button.

### ECU-036 Embedded web page `[later]`
**Shall:** Seized Schematic shall embed a web page in a form UI.
**Details:** `browser` attributes: `url` (required), `type` (webkit default = Chromium-based engine, not available in 64-bit builds of the reference; iexplorer = system Internet Explorer engine), `readonly`, `visible`, `hSize`, `hSizeMax`, `hSizeMaxPx`, `hSizeMin`, `hSizeMinPx`, `vSize`. No children. Seized Schematic should use the platform web view and may drop the engine selector.
**Acceptance:** A page with url set shows that site inside the form.

### ECU-037 Mail link `[later]`
**Shall:** Seized Schematic shall create a new e-mail in the user's mail client from a form UI link or button.
**Details:** `mailto` attributes: `to`, `cc`, `bcc`, `subject`, `body` (formula text; line break via numeric reference 10), `text` caption, `type` (link default | button), `font`, `img`, `hSizeMax`, `hSizeMaxPx`, `readonly`, `tooltip`, `visible`; body may alternatively be given as element content (then not calculable); child `tooltip`.
**Acceptance:** Clicking opens a draft with recipient, subject and body pre-filled.

### ECU-038 Tooltips `[ext]`
**Shall:** Seized Schematic shall support text and page-based tooltips on elements.
**Details:**
- Attribute `tooltip` as plain text, or as `AbsoluteComponentPath#Page:pageId` to show a form page in a pop-up (without path the page is looked up in the own component).
- Element `tooltip` (child of action, img, input, instantiation, label, mailto, open): `page` (form shown), `movable` (default true), `resizable` (default true), `showMenu` (default true; menu in the top-right with Move and Resize), `hSize`/`hSizeMax`/`hSizeMin`, `vSize`/`vSizeMax`/`vSizeMin`. Moving: drag from a free area.
- A page tooltip is fully interactive; edits are applied only if it is not closed with Esc; the user may accept or reject changed data on close.
- Not available in the web client.
**Acceptance:** Hovering a label with a page tooltip shows the page; editing a value and pressing Esc discards it.

### ECU-039 Parameter access in form UIs `[ext]`
**Shall:** Seized Schematic shall let form UI formulas read and write parameters by name.
**Details:** `parameter('Name')` returns the parameter or null; `.value` or `$Name` read the value (use the function form if the name contains characters that act as formula delimiters); writing is allowed only through `parameter('Name').value`.
**Acceptance:** Input bound to `parameter('Place')` writes; label with `$Place` shows the same value.

### ECU-040 Form UI inheritance `[ext]`
**Shall:** Seized Schematic shall inherit form UI pages from library class to subclass, with override.
**Details:** Pages defined on class A are available on subclass B; B may add pages and may redefine an inherited page by reusing its id.
**Acceptance:** Subclass shows parent pages plus its own; redefinition replaces the parent's page.

### ECU-041 Input validation framework `[ext]`
**Shall:** Seized Schematic shall validate entries in text and combo inputs with composable validators.
**Details:**
- `inputValidators` (no attributes) holds 0..1 each of `numberRangeValidator`, `contentValidator`, `keyValidator`.
- When combined, order of application is keyValidator, then contentValidator, then numberRangeValidator.
- Applies to `input` of type text or combo.
**Acceptance:** keyValidator + contentValidator for a 5-digit code rejects letters while typing and rejects 4-digit values on commit.

### ECU-042 Number range validator `[ext]`
**Shall:** Seized Schematic shall validate numeric inputs against lower and upper bounds.
**Details:** Attributes `start` (lower), `end` (upper), `message` (all required; bounds may be literals or formulas, and the formula may reference start/end values to build the message); input is converted to a number. Checked when the page is built, on Enter and on focus loss. Failure: red input background and tooltip with message. The source marks `message` with a set of event words; Seized Schematic treats `message` as text.
**Acceptance:** Range −10..20: entering 25 turns the field red with the message.

### ECU-043 Content validator `[ext]`
**Shall:** Seized Schematic shall validate the whole entry against a regular expression.
**Details:** Attributes `javaRegEx` (required; the entire input must match) and `message`. Same check moments and failure display as the number range validator. Regex dialect: Java-style; Seized Schematic shall document its dialect.
**Acceptance:** Allowed cardinal points regex rejects "Up".

### ECU-044 Key validator `[ext]`
**Shall:** Seized Schematic shall restrict typed characters by a regular expression.
**Details:** `javaRegEx` (required): each typed character must match; non-matching keys are not accepted. No `message`.
**Acceptance:** Digits-only expression blocks letter keys.

### ECU-045 Saving form UI changes `[ext]`
**Shall:** Seized Schematic shall persist form UI edits to the model on explicit save, including from a form-embedded button.
**Details:**
- Entering a page puts the editor into change state; changes affect the model only after save.
- Save by Ctrl+S or toolbar icon (desktop only). In the web client a save action is required.
- A "save active editor" action pattern: create a library action with a `run` method (one argument) calling the system API to save the active editor; place it on the form as `action type=button text="Save"` with `this` argument.
**Acceptance:** Edit a field, click the save button: model changed and editor no longer marked modified.

### ECU-046 Error decorators `[ext]`
**Shall:** Seized Schematic shall mark erroneous elements with a decorator showing details on hover.
**Details:** An element whose formula/definition is faulty gets an error icon decorator; hover shows a tooltip describing the error.
**Acceptance:** A broken receiver formula shows the decorator with the error message.

### ECU-047 Command objects, overloads and invocation `[ext]`
**Shall:** Seized Schematic shall provide commands as library objects whose algorithms are implemented in `execute` methods, callable from every automation surface.
**Details:**
- A command has at least one `execute` method; several overloads with different argument lists may coexist, and the one matching the supplied arguments is used.
- Commands are provided by plug-ins through system libraries and are bound to the user interface by actions (context-menu calls or form UI elements).
- Invocation forms: form UI `action` with `name` = command id and `arguments` = list; `performEvent`/`command` elements; formula (`type('<command>').execute(args)`); script (perform `execute` on the command type); job definition action list; direct call with an argument list in the command documentation style.
- A command that reports an error can be followed by an abort-on-error command to stop a chain (see ECU-062).
- Arguments that name a project or project component accept the object itself or (where stated) the project name / path string.
**Acceptance:** Call the same command by form action, by formula and from a job definition with identical arguments; the result is identical.

### ECU-048 Command catalogue `[ext]`
**Shall:** Seized Schematic shall ship the following commands in its system libraries (Seized Schematic ids; each is specified in the numbered requirement shown).
**Details:**
| Id | Purpose | Req |
|---|---|---|
| `ecad.run_external_script` | Run a given script of the external electrical CAD module (script path supplied) | ECU-048 (below) |
| `ecad.generate_code` | Generate the schematic for an ECAD component | ECU-050 |
| `ecad.generate_project` | Generate the electrical project | ECU-051 |
| `ecad.generate_project_from_typical` | Generate a project from a typical-definition XML | ECU-052 |
| `ecad.generate_structure` | Generate the ECAD structure | ECU-053 |
| `ecad.generate_parts_archive` | Create a parts archive for schematic components | ECU-054 |
| `ecad.generate_macro_and_parts_archive` | Create macro plus parts archive | ECU-055 |
| `ecad.generate_instruction_xml` | Create instruction XML + macros | ECU-056 |
| `ecad.open_component` / `ecad.open_pages` / `ecad.open_project` / `ecad.open_all_diagrams` | Generate and open | ECU-057..060 |
| `ecad.update_pages` | Regenerate selected pages | ECU-061 |
| `engineering.*` | General model/project commands | ECU-062..085 |
| `jobserver.*` | Job server helpers | ECU-086 |
| `textdiscipline.*` | Text discipline helpers | ECU-087 |
| `customizing.get_parts_data`, `customizing.sync_parts_xml_to_db` | Parts data exchange | ECU-049 |
- `ecad.run_external_script`: runs the specified script of the external electrical CAD application and returns when done; script path is an argument; the details of script types follow the external module.
**Acceptance:** The command browser lists all ids above with their argument signatures.

### ECU-049 Customizing commands for parts data `[later]`
**Shall:** Seized Schematic shall provide commands to read parts data out of the parts database into a mapping file and to write mapping file contents back into a data-source object.
**Details:**
- `customizing.get_parts_data(component)`: reads the parts database and writes parts data into the parts mapping XML file; argument is a mechatronic component.
- `customizing.sync_parts_xml_to_db(component)`: writes the parts data from the mapping XML file into the SQL data-source object; argument is the project component.
**Acceptance:** Run get then sync on a sample parts DB; the data-source table matches.

### ECU-050 Generate schematic code `[ext]`
**Shall:** Seized Schematic shall generate the schematic (project pages) for an ECAD component.
**Details:** `ecad.generate_code(component)`: component is an ECAD component (for example a page) in the ECAD structure. Use from form UI as an action link with the component expression as argument.
**Acceptance:** Run on a page component; the page appears in the generated project.

### ECU-051 Generate electrical project `[ext]`
**Shall:** Seized Schematic shall generate the electrical project for a mechatronic root, a schematic object, or a list of pages.
**Details:** Variants: (1) root object of the mechatronic structure for which the project is created; (2) a schematic component; (3) a list of schematic pages to create (for example pages beneath a schematic component).
**Acceptance:** Call with a list of two pages; only those pages are generated.

### ECU-052 Generate project from a typical-definition file `[later]`
**Shall:** Seized Schematic shall generate an electrical project from a typical-definition XML in the legacy single-file format.
**Details:** Argument: absolute path of the XML file.
**Acceptance:** Command on a sample file creates the project.

### ECU-053 Generate ECAD structure `[ext]`
**Shall:** Seized Schematic shall generate the ECAD structure from the mechatronic structure or a discipline structure.
**Details:** Argument: root object of the mechatronic structure or of a discipline structure.
**Acceptance:** After running, the ECAD structure tree exists.

### ECU-054 Generate parts archive `[later]`
**Shall:** Seized Schematic shall package schematic components into a parts archive file and return its name.
**Details:**
- Overloads: (root, partXmlFilepath, pictureFilepath, companyCode, targetFolderName); (root, targetFolderName); (schematic, partXmlFilepath, pictureFilepath, companyCode, targetFolderName); (schematic, targetFolderName). With a root object, all subcomponents of schematic type are collected.
- `partXmlFilepath` is the part description file; `pictureFilepath` the part image; `companyCode` must not be empty or null and is used to build an internal path, so it may contain only characters allowed in folder names; `targetFolderName`: name or relative path (stored in the project directory) or absolute path.
- In the shorter overloads the file paths and company code are taken from model parameters whose names are set in model variables (script path parameter and its argument parameter; picture, attribute, macro path parameters).
- Path normalisation: an absolute part description path is searched for a `partxml` subfolder and the structure below it is kept as relative path (e.g. `c:/temp/edz/data/partxml/myParts/part.xml` becomes `myParts/part.xml`); an absolute picture path is searched for a `picture` subfolder (`.../pictures/myPictures/part.jpg` becomes `myPictures/part.jpg`).
- Web client: the archive must be in the project's workspace folder to be downloadable (open-resource command); use a relative target folder or copy the file into the project folder afterwards with the copy command.
- Importing the archive into the electrical module creates a macro from the contents.
**Acceptance:** Call with absolute paths; the returned archive contains part description with the shortened relative path.

### ECU-055 Generate macro and parts archive `[later]`
**Shall:** Seized Schematic shall create a macro in the external electrical CAD module and pack it with metadata into a parts archive that represents a part for the parts database.
**Details:**
- Requirements: external module version 2.6 or later; the basic project template available; the enveloping macro contains a placeholder object with special variables; the external executable path is configured in settings; either "keep macro boxes in window macros" or "...in symbol macros" is on (mutually exclusive for archive generation); a valid ECAD structure exists; the script used contains actions that export a macro and clean the temporary projects.
- Overloads: (schematic, targetFolderName), (root, targetFolderName). The schematic must have exactly one page, else an error; the archive file name is the part number; the name is returned.
- Model variables: macro project template (default basic template file name); script path parameter name and script-arguments parameter name (WiringDiagram-level strings); picture-path parameter (map with `src` and `dest` folders, absolute or relative to the module's image directory — the image is stored under image directory plus relative path on import); part-attributes parameter (map; at least one of part type, group symbol macro, part number, type number, variant); macro-path parameter (relative path of created macro).
- Placeholder object variables: macro box name, macro variant, macro representation type, macro insertion point flag.
- Same web client download rule as ECU-054.
**Acceptance:** Schematic with two pages raises an error; with one page an archive named by part number is created.

### ECU-056 Generate instruction XML and macros `[later]`
**Shall:** Seized Schematic shall create an instruction XML file and macro files for a project in a target folder.
**Details:** Overloads: (root), (schematic), (root, targetFolderName), (schematic, targetFolderName). Root: collects ECAD discipline components. If no target is given, output goes to a per-user temp folder `EcExport`. Name/relative path is below the project directory; absolute allowed. When multiple projects of the same name are generated, the first macro goes to the target folder and further ones to numbered subfolders. Values in the file are influenced by the archive-generation model variables.
**Acceptance:** Generate for a root with no target: instruction XML exists in the temp export folder.

### ECU-057 Generate and open schematic for a component `[ext]`
**Shall:** Seized Schematic shall generate and open a schematic that contains only the passed ECAD component and its ancestors.
**Details:** Argument: ECAD component (page). Web client: returns a download URL (browser download dialog); the web server and the engine server must both be able to access the file (e.g. same computer).
**Acceptance:** Open for an inductive sensor component; only its path pages are included.

### ECU-058 Generate and open pages `[ext]`
**Shall:** Seized Schematic shall regenerate and open given schematic pages.
**Details:** Argument: list of discipline components; creates the project like ECU-057 if missing; if it exists the pages are created in it; existing pages are replaced. Implemented only for the electrical CAD module integration. Web client: download URL.
**Acceptance:** Run twice; pages replaced, not duplicated.

### ECU-059 Open electrical project `[ext]`
**Shall:** Seized Schematic shall open the generated electrical project.
**Details:** Variants: schematic component; mechatronic root; list of pages (opens the project containing them). Web client: download URL.
**Acceptance:** Command with root opens the project.

### ECU-060 Generate and open all diagrams of a project `[ext]`
**Shall:** Seized Schematic shall generate and open all schematics of a project.
**Details:** Argument: root object. Web client: download URL.
**Acceptance:** All diagrams of a sample project open.

### ECU-061 Update selected pages of the electrical project `[ext]`
**Shall:** Seized Schematic shall regenerate selected pages, honoring the "reuse existing project for schematic generation" preference.
**Details:**
- Argument: list of pages and/or fragments within the discipline structure.
- Preference on and page-number model variable set with valid values: output contains all pages of the existing project; only marked pages are regenerated; same page numbers replaced, new ones added at their page numbers.
- Preference on, page-number variable not set: existing pages unchanged; listed pages (or pages of listed fragments) fully regenerated and added.
- Preference off: the original project in the workspace is deleted; the new project contains only the pages of the listed fragments plus directly listed pages.
**Acceptance:** Preference off: after the command the project only contains the listed pages.

### ECU-062 Abort execution on error `[ext]`
**Shall:** Seized Schematic shall provide a command that stops all remaining commands of a chain when an earlier one failed.
**Details:** No arguments.
**Acceptance:** In a chain where step 2 fails and step 3 follows the abort command, step 3 is not run.

### ECU-063 Clear all parameter values `[ext]`
**Shall:** Seized Schematic shall delete all parameter values of a structure so that library defaults and formulas apply again.
**Details:** Argument: root object of the mechatronic or discipline structure (or the mechatronic root).
**Acceptance:** After clearing, parameters show library defaults/formula results.

### ECU-064 Copy files and folders `[ext]`
**Shall:** Seized Schematic shall copy files or folders to a target.
**Details:** Overloads: (source, destination), (source, destination, overwrite), (sources list, destination), (sources list, destination, overwrite). Absolute names; overwrite=true replaces an existing target of the same name without asking.
**Acceptance:** Copy a list of two files with overwrite=true onto existing copies; replaced without prompt.

### ECU-065 Create instance `[ext]`
**Shall:** Seized Schematic shall create an instance of a class under a parent component.
**Details:** Overloads add optional arguments: (class, parent, name); + `instantiateExtensions` Boolean controlling whether extension points of the new instance are filled; (class, parent, name, placeholderName); (… , instantiateExtensions, placeholderName). Parent may be the object or its absolute name. If the name exists a name-collision resolution runs.
**Acceptance:** Create with a taken name; the new instance gets a distinct name.

### ECU-066 Export model data to a model file `[ext]`
**Shall:** Seized Schematic shall export selected model data to a model exchange file.
**Details:** Overloads: (root) and (fileName, list of assemblies/projects to export); the assembly list holds objects (e.g. the project). Used from an action with a form button.
**Acceptance:** Button exports the project to the given path.

### ECU-067 Export project changes to a project exchange file `[ext]`
**Shall:** Seized Schematic shall export project changes to a project exchange file.
**Details:** Arguments: project name, absolute file name, `withExtensions` Boolean (include objects placed on extension points or not).
**Acceptance:** withExtensions=false leaves extension-point objects out.

### ECU-068 Import project exchange files / create project from one `[ext]`
**Shall:** Seized Schematic shall import every project in a project exchange file and create a new project from it.
**Details:** `engineering.import_project_exchange(path[, updateExisting])` imports all projects; `updateExisting` true updates already existing projects. `engineering.create_project_from_exchange(path, newProjectName)` creates a new project.
**Acceptance:** Import with updateExisting=true updates an existing project.

### ECU-069 Forceful model file import `[ext]`
**Shall:** Seized Schematic shall import a model file that carries all required information, optionally into a given object.
**Details:** Overloads: (pathToModelFile); (object, pathToModelFile) where object is a project or component.
**Acceptance:** Import the file; the project appears.

### ECU-070 Export problem report `[later]`
**Shall:** Seized Schematic shall package the model and a feedback report for support and open the mail client.
**Details:** Arguments: description (string), priority (string), includeModel (true = attach model ZIP), sendViaEmail (true = open mail client with new mail to support). The ZIP is named `Report_<priority>_<YYYY-MM-DD_HH-MM>.zip`.
**Acceptance:** With sendViaEmail=true, a mail draft with the report is opened.

### ECU-071 Import CSV `[ext]`
**Shall:** Seized Schematic shall import a project from a delimited text file through a transformation file.
**Details:** The transformation (schema) file is the first argument; an optional template file may follow; the target (project name, project, or component) comes before the CSV path unless omitted; delimiter default semicolon. Variants: (xslt, csv, delimiter); (xslt, template, csv, delimiter); (xslt, template, projectPath, csv, delimiter); (xslt, template, projectOrObject, csv, delimiter); (xslt, projectOrObject, csv, delimiter). An existing project is overwritten.
**Acceptance:** Import a semicolon CSV with the first variant.

### ECU-072 Import XML `[ext]`
**Shall:** Seized Schematic shall import a project from an XML file using a transformation file.
**Details:** Same argument patterns as CSV import without delimiter: (xslt, xml); (xslt, template, xml); (xslt, template, project, xml); (xslt, template, projectOrObject, xml); (xslt, projectOrObject, xml). Existing project overwritten.
**Acceptance:** Import transforms the XML into project components.

### ECU-073 Import Excel `[ext]`
**Shall:** Seized Schematic shall import an Excel file into a project or component using a schema and a template.
**Details:** Variants: (schema, template, xls); (schema, template, projectName, xls); (schema, template, projectOrObject, xls).
**Acceptance:** Import fills the component from the workbook.

### ECU-074 Import intermediate import files `[ext]`
**Shall:** Seized Schematic shall import a project from an intermediate import file (IMX), optionally using a template.
**Details:** `engineering.import_imx`: (imx), (projectName, imx), (projectOrObject, imx). `engineering.import_imx_with_template`: (template, imx), (template, projectName, imx), (template, projectOrObject, imx). Existing project is overwritten.
**Acceptance:** Import with project name creates/overwrites that project.

### ECU-075 Import and remove libraries `[ext]`
**Shall:** Seized Schematic shall import or remove libraries of a project by name list.
**Details:**
- Import: (root) or (root, libNames): already imported ones ignored; error if a library does not exist.
- Remove libraries: (root, libNames): not-imported ones ignored; error if it does not exist.
- Remove imported libraries and extensions: (root, libNames): deletes all instances of those libraries that were inserted via extension points, plus instances of libraries implicitly imported by them; afterwards those libraries are removed from libNames.
**Acceptance:** Remove a library not imported: no error; non-existent: error.

### ECU-076 Extension points: remove and update `[ext]`
**Shall:** Seized Schematic shall remove or update components inserted at extension points.
**Details:** Remove: scope the whole mechatronic structure (mechatronic root), below a mechatronic component, or on one placeholder (extension point). Update: removes invalid components, inserts new valid ones, leaves the rest; same three scopes.
**Acceptance:** Update after a rule change replaces only invalid inserted components.

### ECU-077 New project `[ext]`
**Shall:** Seized Schematic shall create a project with chosen libraries and initial instances.
**Details:** Arguments: engineering object, project name, list of libraries to import, list of components to instantiate.
**Acceptance:** Created project contains the libraries and instances.

### ECU-078 Open object / open generated file `[ext]`
**Shall:** Seized Schematic shall open objects, form pages and generated files.
**Details:** `engineering.open(object, name)`: name absolute or relative to the object; pages by appending `#Page:<id>` (to the object, or after a relative or absolute path). Web client: returns a URL of the file. `engineering.open_resource(project, relPath)`: opens a created file in the project.
**Acceptance:** Open with `#Page:` selector shows that page.

### ECU-079 Save object `[ext]`
**Shall:** Seized Schematic shall save model changes.
**Details:** No argument: saves all modifications. With an object: saves per that context object. In job definitions the top-level project component is referenced by absolute reference.
**Acceptance:** Chain save then export in a job.

### ECU-080 Send mail `[later]`
**Shall:** Seized Schematic shall send e-mail with HTML content and attachments from a command.
**Details:** Arguments: from (required, no validation), to, cc, bcc (at least one recipient field), subject, htmlContent, username, password (if both omitted no explicit authentication; plaintext password discouraged in favor of implicit auth), attachments (list of absolute file paths; folders not allowed; a missing file aborts with error). Server settings: mail host, port, optional user name in startup settings or application settings (also used by job server).
**Acceptance:** Missing attachment: error, nothing sent.

### ECU-081 Write JSON into a parameter (job server) `[later]`
**Shall:** Seized Schematic shall store JSON posted to a job via a web-service trigger into a map parameter.
**Details:** Only in job server with web-service trigger. Variants: (json), (json, componentPath), (json, componentPath, parameterName), (json, object), (json, object, parameterName). Default target parameter name from a model variable; parameter must exist in the top-level component or specified component. JSON can be map or array. Example: values in nested map accessed via formula chain to pick a part name; job definition with web-service trigger calls action, then save, then project exchange export. Posting JSON to the job URL triggers the run and output file.
**Acceptance:** Post JSON; order position parameter returns part name for each position.

### ECU-082 Write a JSON file into a parameter `[later]`
**Shall:** Seized Schematic shall load a JSON file into a map parameter, in both job server file-trigger and normal sessions.
**Details:** Variants: (file), (file, componentPath), (file, componentPath, parameterName), (file, object), (file, object, parameterName). Default parameter from model variable. The result is accessible with the `json` key of the loaded data. Form UI button example imports a fixed file and a combo selects the order position; label shows part name.
**Acceptance:** Button imports file; selecting position 2 yields "Fuse" for the sample file.

### ECU-083 Formula cache control `[ext]`
**Shall:** Seized Schematic shall expose commands to enable and disable the formula cache.
**Details:** Start: caches calculation results for faster recalculation. Stop: discards stored results; must be called whenever data used in formulas changed, e.g. between ECAD structure generation and schematic generation. No arguments.
**Acceptance:** After structure generation, stop cache so page numbers recalculate.

### ECU-084 Update static disabler `[later]`
**Shall:** Seized Schematic shall apply the explicit variant update to outdated projects.
**Details:** Argument: mechatronic root. Only for projects with explicit variant update enabled (setting under formulas / disabler, and per project).
**Acceptance:** Update on an outdated project applies the new variants.

### ECU-085 Zip files `[ext]`
**Shall:** Seized Schematic shall pack files or folders into a ZIP.
**Details:** Arguments: contextObject (needed only for relative target names; identifies project folder), source file/folder (in workspace or absolute; a folder includes itself recursively; trailing backslash = contents only), target name (no extension; relative → project directory). Null context allowed with absolute target.
**Acceptance:** Folder with trailing slash zips contents only.

### ECU-086 Job server commands `[later]`
**Shall:** Seized Schematic shall provide job-server helper commands.
**Details:** `jobserver.mark_file_for_download(pathOrUrl)`: marks a file so it can be downloaded from the job server UI after the job; http/https URLs passed through; files copied into the output folder. `jobserver.put_result(key, data)`: sets a key in the result data object returned by the status query (overwrites). `jobserver.set_progress_message(message)`: sets the message returned by the status query. Last two need the worker plug-in.
**Acceptance:** Status query returns the message and key.

### ECU-087 Text discipline commands `[later]`
**Shall:** Seized Schematic shall provide commands to generate and open text-discipline output.
**Details:** `textdiscipline.generate_code(root)`: generates files viewable in the navigator. `textdiscipline.generate_structure(root)`: generates component structure. `textdiscipline.open_internal(root)`: opens in the internal editor; `textdiscipline.open_os(root)`: opens in the OS default text editor (not in web client). The discipline name must be registered in the disciplines command editor. Web client returns download URL.
**Acceptance:** Generate then open in internal editor.

### ECU-088 Workbench keyboard shortcuts `[later]`
**Shall:** Seized Schematic shall provide the configurator workbench's keyboard shortcut set (user-remappable).
**Details:**
- Editing: cut Ctrl+X / Shift+Del; copy Ctrl+C / Ctrl+Ins; paste Ctrl+V / Shift+Ins; undo Ctrl+Z; redo Ctrl+Y; select all Ctrl+A; delete Del; content assist Ctrl+Space; context info Ctrl+Shift+Space; quick fix Ctrl+1; find/replace Ctrl+F; find next Ctrl+K, previous Ctrl+Shift+K; incremental search Ctrl+J / Ctrl+Shift+J.
- Text: to upper case Ctrl+Shift+X; lower Ctrl+Shift+Y; delete row Ctrl+D; add row below Shift+Enter; above Ctrl+Shift+Enter; move rows Alt+Up/Down; duplicate Ctrl+Alt+Up; copy rows Ctrl+Alt+Down; join lines Ctrl+Alt+J; word moves Ctrl+Left/Right with select (Shift) and delete (Ctrl+Del / Ctrl+Backspace); begin/end of row Home/End; begin/end of text Ctrl+Home/End; delete to end of row Ctrl+Shift+Del; select to row begin/end Shift+Home/End; toggle insert mode Ins; toggle block selection Alt+Shift+A; toggle word wrap Alt+Shift+Y; go to line Ctrl+L; word completion Alt+/; matching bracket Ctrl+Shift+P; collapse/expand Ctrl+/ and numeric-keypad plus/minus variants; indent Tab / outdent Shift+Tab in formula editing; add/remove block comment Ctrl+Shift+/ and Ctrl+Shift+\; format Ctrl+I.
- Files: new Ctrl+N; save Ctrl+S; save all Ctrl+Shift+S; close Ctrl+W / Ctrl+F4; close all Ctrl+Shift+F4; print Ctrl+P; rename F2; refresh F5; properties Alt+Enter; new menu Alt+Shift+N.
- Window: maximize view/editor Ctrl+M; next/previous editor Ctrl+F6 / Ctrl+Shift+F6; next/previous view Ctrl+F7 / Ctrl+Shift+F7; next/previous perspective Ctrl+F8 / Ctrl+Shift+F8; quick editor switch Ctrl+E; view menu Ctrl+F10; full-screen toggle Alt+F11; split editor Ctrl+_ and Ctrl+{.
- Navigation: open resource Ctrl+Shift+R; go back/forward in history Alt+Left/Right; last edit position Ctrl+Q; next/previous Ctrl+. / Ctrl+,.
- Engineering: create mechatronic component Alt+E then Alt+M; create parameter Alt+E then Alt+P; create unit Alt+E then Alt+U; build all Ctrl+B.
- Views: show view prefix Alt+Shift+Q then letter (error, error log, structure/outline, console, help sheet, search, breakpoints, variables, form).
- Run/debug: run Ctrl+F11; debug F11; resume F8; step in F5; step out F7; skip F6; run to line Ctrl+R; toggle breakpoint Ctrl+Shift+B; skip all breakpoints Ctrl+Alt+B; step filter Shift+F5.
- Others: help F1/F2; tooltip description F2; search workspace text Ctrl+Alt+G; quick search Ctrl+Alt+Shift+L; show key assist Ctrl+Shift+L; in form UI: refresh F5, save Ctrl+S, source jump toggle Ctrl+Alt, tab order Tab/Shift+Tab.
- Context-dependent: the same combination can have different actions in different contexts (e.g. F5 refresh vs step-in); contexts: windows, dialogs, text editing, debug, diagrams, tables.
- Symbols (toolbar actions) exist for saving, adding, importing, exporting, filtering, background image, synchronization (show incoming/outgoing changes, apply, conflicts), and others.
**UI:** Preferences page with category/context columns.
**Acceptance:** Rebind a shortcut; conflicts in the same context are flagged.
