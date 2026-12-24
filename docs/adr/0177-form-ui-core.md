# ADR-0177: Form UI core

**Status:** accepted (2026-11-24) · **Spec:** ECC-024, ECU-025, ECU-039, ECU-045 (T11.7) · **Builds on:** ADR-0172
(model store and unit of work), ADR-0174 (formulas), ADR-0176 (commands)

## Context

A form UI is an XML document on a library class that describes pages over the model. Each page has labels, inputs
and action buttons, and is shown as a page of the component editor for an instance of that class (ECC-024, ECU-005).
Values are read with `$Name` and written through `parameter('Name')` (ECU-039). Action buttons run commands with an
argument list (ECU-025). Edits reach the model only on save, from Ctrl+S or a save button on the form (ECU-045).

The full element catalogue is large: tables, trees, loops, validators, navigation and more (ECU-005 to ECU-046).
T11.7 builds the core that the rest hangs on. Later tasks (T11.42–T11.49) add the remaining elements to the same tree
and renderer.

## Decision

* **A form UI document is text on its class.** The XML is stored as the class's `config_class.form_ui` property.
  * It travels with the model file and its unit of work like every other class property.
  * It is inherited with the class: a subclass shows the superclass's pages plus its own, and a page whose id it
    redefines replaces the inherited one (ECU-040).
* **The element tree lives in `seized-core`; the XML reader lives in `seized-io`.** `uis` → `form` pages → elements.
  * The core elements are `group`, `line`, `gap`, `label`, `input` (`text`, `check`, `combo`) and `action`.
  * Each element keeps the shared attributes it uses: `visible`, `readonly` (inherited from the nearest container
    that sets it), `id`, `title` and `text`.
  * XML is read with `roxmltree` in `seized-io`, as every other XML format is, so `seized-core` stays free of
    parsers. The tree, inheritance and the receiver resolution are core and tested there.
  * Structure the core rejects (a second root, a `form` without `id` or `title`, duplicate page ids, a child where
    the nesting rules forbid it) is a parse error with the line.
  * Elements the core does not build yet parse as *unsupported*. They render as a marked placeholder naming the tag,
    so a document written for the full catalogue still opens.
* **Parameters are bound by formula.** `$Name` and `parameter('Name')` (and `.value` on it) read a value. An input's
  `receiver` must name a parameter through `parameter('Name')`, optionally on another component
  (`mc.parameter('Name')`); the parser resolves it to *(component, parameter)* when the page is built.
  * `$Name` stays read-only, as ECU-039 requires; a receiver written with it is an error decorator on the input.
  * `key` and `write` (reading one field and writing another) come with the element catalogue.
* **Inputs write into the model's unit of work at once.** The editor's modified mark is the model's dirty state, and
  Save (Ctrl+S, the editor's Save button, or an action running `config.save`) writes the unit of work.
  * ECU-045 asks that changes reach the model only on save. The unit of work (ADR-0172) is exactly that boundary:
    nothing reaches the file until Save, and Discard drops it.
  * A second, editor-local draft layer would have made labels on the same page show stale values until saved. ECU-039's
    acceptance needs a label showing `$Place` to agree with the input bound to `parameter('Place')`.
* **Action elements run commands.** `name` is a command id (ADR-0176). `arguments` is a comma-separated list of
  formulas evaluated on the page's component, run through `run_config_command`. `readonly` disables the button.
  * Library actions with a `run` method and component methods (`:Name`) need the scripting API (T11.50 onward) and
    are refused with a message until then.
* **Pages open in the workbench as editor tabs.** A tab is (component, page id). An instance's context menu lists its
  pages by title (visible ones, document order). The page renders with egui, one renderer: ECU-002's second renderer
  choice has no meaning in a single-toolkit program.

## Alternatives considered

* **Form UI documents as files beside the model.** The spec allows files, but a file outside the model escapes the
  unit of work, the model's transport and the exchange file. Import and export of the XML text cover editing
  outside the program.
* **A schema-driven generic tree (every tag and attribute as strings).** This would accept everything and check
  nothing. Typed elements let the parser reject structure errors where they are written, and let the renderer match
  exhaustively, so a new element cannot be forgotten.

## Amendment (T11.42): the schema and the editors

* **One table holds the catalogue and its nesting rules** (`seized_io::config_form_schema`), in the spec's names
  and cases: which children each container may hold (any catalogue element where the spec gives no rule) and which
  it may hold once. The parser checks every document against it before reading it, so a violation anywhere, inside
  elements the core does not build yet too, is an error with its line.
* **The XSD is generated from the same table** and kept beside the code (`crates/seized-io/schemas/formui.xsd`); a
  test fails when the file and the table disagree (`SEIZED_BLESS=1` regenerates it), and where `xmllint` is
  installed a test validates with it. The XSD allows any attribute and text; the 0..1 limits are the built-in
  check's alone, since an XSD choice cannot say them. `colGroup` and `columnFilter` are declared in both cases.
* **The XML editor** is an editor tab per class (`Open in the XML editor` on the class's form UI page). Its source
  view colours tag names, attribute names, values and comments; Ctrl+Space offers the tags the enclosing element
  may hold (or an attribute's predefined values), and accepting a tag inserts it with its closing tag and puts the
  cursor between them. The problems the rules find are listed with their lines and lead to them. The design view
  shows the document as a tree (elements, attributes, text, comments, processing instructions); a node's popup
  menu shows it in the source. Save writes the class, refused while the document has a problem.
* **Elements know their source line.** With the arrows shown (Ctrl+Alt, or the page's toggle), each rendered
  element has an arrow that opens the class's document in the XML editor with the cursor on its tag. The page
  knows which class's document defines it, inherited pages included.
* **F5** drops text typed into a page's inputs but not entered, so the page shows the model's values again. The
  page itself is drawn from the model every frame, so there is nothing else to reload.
* **One renderer** (unchanged): ECU-002's choice of engine has no counterpart, and the "no more handles" limit of
  ECU-005 does not arise in an immediate-mode UI that holds no window handles per element.

## Amendment (T11.43): pages, tabbed panes and pop-ups

* **Formulas see a scope** (`config_form::Scope`): the component the page is shown for and the loop variables
  bound around the element, so a loop's `variable` reaches the formulas inside it.
* **Pages** carry their image (shown beside their title in the page list), background colour (`r,g,b`) and `lazy`
  flag. A lazy page keeps the texts its formulas give (labels, captions, titles) until F5; inputs, visibility and
  read-only stay live, since they read the model directly. A page that is not lazy recomputes every frame.
* **Tabbed panes** show their static tabs and one per item of a `loop` (its `variable` bound for the tab's title and
  content). Tab titles are evaluated once, when the pane is first built, and kept. Choosing another tab runs its
  `onEnter` events in document order (ECU-026); choosing the tab already shown runs nothing.
* **Pop-ups are part of the document**: `messageForm`, `fileSelectionForm` and `formContentArea` sit beside the
  `form`s under `uis` and are found by id on the component's class and its superclasses. A message form is a window
  with its icon, text and buttons; a button runs its `performEvent`, if any, and closes the window. A file selection
  form asks for the file at once in its folder (relative to the model folder) with its masks, then runs OK with the
  chosen file's absolute path appended to its arguments, or Cancel. A content area is a page in a window, lazy as a
  page is. The message form's button area is `formButtonArea`, as ECU-008 names it; the catalogue gains it.
* **Opening a pop-up** is the command `config.open_popup` (component, pop-up id), which a page's `action` runs
  until the `open` element, which will call the same, comes with navigation (T11.47).

## Amendment (T11.44): fields

* **Labels** take a `style` (left, center, right alignment; `wrap` wraps automatically, the `multi` styles keep their
  line breaks; `horizontal` and `vertical` scroll) and a `link`: Alt+click selects the component the formula gives
  (or the component of the parameter it names) in the workbench; a plain click does nothing. Inputs take a `link`
  too.
* **Inputs** are text (multi-line with the multi, vertical and wrap styles), password, check, toggle (a latching
  button storing a Boolean), combo and radio. A field is the receiver's parameter, or with `key` a field of the object
  the receiver gives (a parameter, `name`, or `comment`), written into `write` (the same when not given); a project
  component now has a comment of its own. An Integer or Real parameter's text field drops what a number cannot hold.
* **Choices** (`values`) are formulas separated by commas, each `Pair{displayed, stored}` (a reference to a
  component as the stored value included) or a plain value, a bare word being its text; without `values` they are
  the parameter's selection values. A combo or radio group whose value is not among its choices shows nothing
  (ECU-016). An editable combo is a text field with its list beside it; a typed value outside the list is marked
  yellow. `autoselect` stores the only choice of a list nobody can type into and shows it in italics. A non-editable
  combo has no text to paste into, so a pasted value is ignored. The model still refuses a value outside a
  parameter's selection values (ECM-012); ECU-016's controls with lists of their own bind parameters without them.
* **Progress bars** show the progress the running action reports through the command `config.progress` (percent),
  as bar and percentage, bar alone or percentage alone.
* **Formatting** (ECU-018): `font` is `name-style-size` or a style alone (bold, italic, size apply; a `monospace` or
  `courier` name gives the monospace family), `fColor` and `bColor` are `r,g,b`. Typed whitespace in element content
  collapses to one blank; characters written as references (`&#32;`, `&#10;`, entities) are kept as written, so
  three blank references show three blanks and `&#10;` breaks the line.

## Amendment (T11.45): tables

* **Static tables** (`table`) flow their cells (`td`, and the cells a `loop` emits once per item) left to right over
  `columns` columns and down, merged by `colSpan` and `rowSpan` (formulas allowed); a cell goes to the next free
  place it fits in. Column widths come from `col` (over its `colGroup`, a `col` winning) in pixels, percent or
  `n*` shares of what is left, the rest shared equally; the table's `width` is pixels or percent of the space.
  Alignment, background colour and read-only come from the cell, else its column; row heights from `row` in a
  `rowGroup`, else the tallest cell. Cells are drawn row by row into their rectangles; a cell spanning rows is drawn
  when its last row is known.
* **Data tables** (`pureTable`) show one row per item of `receiver` with `variable` bound, through the shared table
  widget (UI-031: resizing, reordering, header double-click sorting ascending, descending, original). A cell's text
  for sorting, filtering and copying is its label's text or its input's value; sorting is natural. Sort, filters and
  column widths are the table's layout, kept in the user's table memory under `form:<class>:<page>:<id>`.
* **Filters** are a row of fields over the columns, starting from the predefined `columnFilter`s (`type="combo"`
  lists the column's values). A filter is a glob (`*`, `?`) matching the start of the text, or all of it when it
  ends with `<`; `caseSensitive` is per column.
* **Selection** is of rows, or of cells with `selectionMode="cell"`: click, Ctrl+click to add or remove, Shift+click
  for a range. A column's `selectionReceiver` gets the selected rows' `selectionValue` (else the cell text) as a
  List, Set or Bag for a parameter of that type, else the first. Ctrl+C copies the selection as tab- and
  line-separated text; Ctrl+V parses the clipboard as such and writes the selected input cells (one value fills all
  of them). The table takes these two events before its cells are drawn, so a focused cell input does not paste
  the text a second time.

## Amendment (T11.46): images, trees, loops and placement

* **Images** (`img`): `src` is a formula giving a quoted path, an image value (ECF-039, e.g.
  `type('L.Arrow').image.rotate90.scale(2)`) or an image object. Relative files are read from the model's folder
  (the install folder has no meaning for a model kept with its project). The image is scaled, flipped, then turned
  clockwise in quarter turns, drawn as a textured quad; a disabled image is greyed. `tooltip` is text.
* **Trees** (`tree`): `root` gives the root component; `treeNode`'s `children` (default: the node's subordinate
  components), `name` (default: the node's name) and `icon` are formulas with the node bound as `node`. Nodes with
  children fold, the root open. A click runs `onClickEvent`'s `performEvent`s in document order with `node` bound.
  Drawing stops 32 levels deep, so a children formula going round in circles ends.
* **Actions and events see the variables where they are**: an `action` in a loop or data-table row, a tab's
  `onEnter` in a generated tab and a tree's click evaluate their arguments with the loop item, row or node bound.
* **Loops** (`loop`) repeat their children once per item anywhere elements stand, besides in tables and tabbed
  panes.
* **Switches** (`switch`) pick, per row, the first `case` whose `on` equals the receiver (as a value or as text),
  else the `default`; each holds at most one label or input. Reading refuses a switch without a case, without
  exactly one default, or with two cases on the same value; `on` and `variable` on the default are ignored. A
  data-table column whose element is a switch sorts, filters, copies and pastes what the chosen case shows.
* **Instantiation** (`instantiation`): `receiver` gives a placeholder of the page's component by name, or a list of
  a component and a name. The candidates are the instantiable classes visible from the owner of the placeholder's
  type. Link and button insert the only candidate directly, otherwise (or with `alwaysShowDialog`) open the
  selection dialog (the candidates and the number of components to insert); `combo` inserts on choosing, `combo
  link` and `combo button` on the link or button. `name` is a formula evaluated on the owner, default the class's
  simple name, a running number appended to a name taken. Inserted components get their extension points filled as
  on a drop. Lists are filled when drawn (`prefetch` makes no difference).
* **Includes** (`include`): page `ref` of the component `receiver` gives, drawn for it (its own read-only state and
  class), framed, with `showButtons`: DELETE removes the component, MOVE offers its owner's other placeholders that
  take its class and moves it onto the chosen one. Includes nest at most 8 deep.

## Amendment (T11.47): navigation and tooltips

* **Every catalogue element is built now**, so the placeholder for elements not built yet is gone: an element the
  schema check lets through but the reader does not know is an error.
* **Tab order** is egui's: widgets in the order they are drawn, lines left to right, then down.
* **Open** (`open`): `ref` and the caption follow the attribute convention (text, or a formula with a leading `=`);
  the caption is `text` and the content joined with a blank, whitespace collapsed. A `ref` that is a web address
  (`http://`, `https://`, `www.`) opens in the system browser; otherwise the receiver must have that page, or an
  error is reported, and it opens in that component's editor tab (another project's component included, e.g. with
  `absRef('Q.M2')` as the path utility). `type="doubleclick"` is a label opening on a double click only. Commands on
  a plain `open` run before navigating.
* **Dialogs** (`dialog`): the page in a modal window over the page that opened it, its title a formula, its buttons
  `ok|cancel|yes|no` (default `ok|cancel`); a dialog with OK must have an ok command (reading refuses it otherwise).
  `before` and `beforebuild` commands run before it opens, `after` once it is set up; a button runs its command,
  then the `closed` ones; Esc or a click beside it cancels. Commands run on the opener's component with its
  variables. A data-table column's `doubleclick` command runs with the row bound.
* **Link child** (`link` under `label`): a plain click opens the page; Alt+click keeps following the `link`
  attribute.
* **Mnemonics**: `&` before a character in an action's, an open's or a mailto's caption underlines it and makes
  Alt+character press it; `&&` is an ampersand.
* **Web pages** (`browser`): the page itself in the form; see the amendment on web pages below.
* **Mail** (`mailto`): a link or button opening a `mailto:` URL with to (several separated by commas or
  semicolons), cc, bcc, subject and body percent-encoded; the body may be the content.
* **Tooltips**: text (`tooltip` attribute or child) on labels, inputs, actions, opens, mailtos and images; a page
  (`Path#Page:id`, or a `tooltip` child with `page`) opens, when the pointer is on the element, in a window of its
  own that stays until closed: closing keeps what was changed in it, Esc undoes every model step taken since it
  opened.

## Amendment (T11.48): inheritance, validation, errors and start options

* **Inheritance** stays as built in T11.7: a component's pages are its class's and its superclasses', a redefined
  id replacing the inherited page in its place.
* **Validators** (`inputValidators` under a text input or an editable combo): the key validator drops typed
  characters its expression does not match as a whole; the content validator's expression must match the whole
  entry; the number range validator's bounds are formulas (a literal included), the entry a number between them
  (a decimal comma is taken), an empty entry passing; its message is text or a `=` formula reading `start` and
  `end`. They apply in that order. Expressions are fancy-regex (Perl style with look-around and back-references,
  close to Java's dialect; Java-only constructs such as possessive classes `\p{javaLowerCase}` are not supported).
  An entry failing a check is red with the message on hover, at every drawing (so also when the page is built), and
  Enter or leaving the field does not store it: it stays as typed. Reading refuses a validator twice or without its
  required attributes.
* **Error decorators**: an element that cannot be built (a broken receiver, formula or attribute) is a red mark
  whose hover text, and accessible name, is the error.
* **Start options** (settings `user.configurator.start_editor` = `Path#Page:id`, else `start_component` and
  `start_form`): at start the configurator opens with that page; with `user.configurator.form_perspective` the
  window shows only that page, full screen, F11 switching to the normal view and back. The renderer option of the
  reference (Swing or SWT) has no counterpart: there is one renderer.
* **Library import from a form**: the command `config.import_libraries` (root, libraries) adds libraries to the
  project's imports and saves the model; with `config.update_extensions` a form's two buttons give the tutorial's
  flow.

## Amendment (T14.26): every attribute, and the design view as an editor

* **The schema knows the attributes.** `config_form_schema` lists each element's attributes, which of them are
  required, and what they hold (text, a number, usually one of a few values). The check, the shipped `formui.xsd`,
  the content assist and the design view read this one list. A contract test renders a page per attribute and fails
  when an attribute of the schema has no such test, so that a page never accepts what it does not apply.
* **Sizes** (`hSize`, `vSize`, their `Min`, `Max` and `Px` forms) are characters or pixels; the size lies between
  the limits, a dialog, tooltip window, group and data table take them as the fields do. A maximum below the natural
  height scrolls a container and cuts a button.
* **Data tables**: `freezeLeft` and `freezeRight` are numbers of columns. The table is then drawn as up to three
  panes with one scroll position; each pane keeps its widths. Widths a page gives go before the fitting the
  preferences ask for.
* **An `include` in a table** takes the cells of the page's tables, and cells the page holds outside a table, with the
  page's component as `this`.
* **A content area** with `visible` false does not open. An `open` with the same component and page family stays in
  its editor tab.
* **A page tooltip** closed with the pointer still on its element opens again only after the pointer has left it.
* **The design view edits**: elements, attributes, text, CDATA, comments and processing instructions are added,
  changed, moved and removed through the popup menu of a node. An edit replaces its place in the source text
  (`config_form_outline`), not the whole document, so the author's layout and the comments stay.
* **Formulas in the source** have the content assist of the formula fields. It reads the class model where there is no
  component to evaluate on (`config_assist`): `mc` is the class a component is installed in, else those that can hold
  it; the variable of a block or of a surrounding loop is an item of its list.
* The source view's five colours are preferences.

## Amendment (T14.26): web pages in a form

* **The web view of the system** (ECU-036, crate `seized-webview`): WebView2 on Windows and WKWebView on macOS through
  `wry`; WebKitGTK on Linux. A browser engine of our own would add more to the program than all the rest of it, and
  would need security updates of its own. `type` is accepted and means nothing: each system has one engine.
* **Linux: a process of its own.** The program starts itself a second time with `--web-view`; that process loads
  WebKitGTK when it runs, puts its X11 window into the program's and ends with it. Linking to the library would keep the
  program from starting where it is not installed, and GTK wants the main thread and changes the locale of its process.
  Under Wayland no program can put its window into another's: there, and without WebKitGTK, the form shows the address
  as a link that opens the browser, and why.
* **On top.** Such a view is a window of the system's above all the program draws. So it is as large as the seen part of
  its place, and hidden while a window, menu or tooltip of the program lies over it. A click beside it gives the keys
  back to the program.
* **What a page may do.** Addresses are `http`, `https` and `file`; `javascript:` and others stay text. A page gets
  no camera, microphone or position, and a link to a new window opens in the browser. `readonly` keeps clicks and keys
  from it. The program and the page exchange nothing.
* **Size.** Without attributes a page takes the width there is and is 300 pixels high.
* **The web configurator** shows the page in a frame without the right to steer the form's page, with the link below,
  since many sites forbid being framed.
