# The program window, settings and help

The program window has a ribbon with the commands, panels you can dock around the graphical editor, and a status bar. This chapter explains them, how to adapt them to your work, and how to use this manual.

## Basics

<a id="window"></a>
<!-- help: panel:Graphical editor -->
### The program window

* The ribbon shows the commands on tabs. Tabs that need an open page, such as Insert, Edit and View, appear when a page is open.
* **Find command** at the top right finds a command by its name. It also reaches commands that have no place on the ribbon or that a narrow window cuts off.
* The arrow buttons at the top left go back and forward through views and pages, next to undo and redo.
* **File** opens the project and program commands as a full page. Escape returns to the project.
* The graphical editor shows open pages as tabs. The panels around it list and edit the project's data.
* The status bar under the editor shows the running command and what it expects, the cursor position, the grid and the snap modes. Click an entry to switch it. A # there means that the project has outdated connections, * that the open page or layout space has, and ~ that routing in a layout space is outdated. A + means that **Extended log** is on: it records every command to help find a fault, and a click ends it.
* The line at the bottom of the window reports what the last command did.

Every change is saved at once. There is no save command, and undo still works after you close and reopen the project.

<a id="view"></a>
### Moving around on a page

| Input | Effect |
|---|---|
| Mouse wheel | scrolls; with Shift sideways |
| Ctrl and mouse wheel | zooms around the cursor |
| Drag with the middle or right mouse button | moves the page |
| {cmd:view.zoom_page} | fits the page into the window |
| {cmd:view.zoom_window} | shows an area you pick by two corners |
| Escape | ends the running command |

A setting swaps scrolling and zooming for people used to CAD programs.

The position in the status bar counts grid steps from the top left of the page (RX to the right, RY downwards). Click it to see millimetres instead.

<a id="panels"></a>
<!-- help: Workspaces -->
### Panels and workspaces

Drag a panel by its tab to dock it elsewhere, or put it in the margin as a flyout that opens when you point at its tab. The menu at the left of the tabs opens a panel in its own window. A [workspace](glossary.md#workspace) stores this arrangement under a name.

{cmd:view.workspaces} saves the current arrangement, applies, copies, renames, exports and imports workspaces. {cmd:view.reset_layout} restores the delivered arrangement.

<a id="properties-panel"></a>
<!-- help: panel:Properties; Configure properties; Property arrangements -->
### Properties panel

The panel shows the properties of what is selected and edits them in place. With several objects selected, a value you type applies to all of them.

* **All** lists every property, **Filled** those with a value, **Scheme** those of the chosen configuration.
* **Find** narrows the list by name.
* Values in grey are maintained by the program and cannot be edited.
* Click a property's name with the right mouse button for **Copy properties** and **Paste properties / values**: they take properties from one object to another, in every table of properties.

**Configure…** opens the configurations: named lists of properties, for yourself or for the project. The delivered one cannot be changed, so copy it first. {cmd:tools.property_arrangements} manages where symbols show their properties on the page.

## Proceed as follows

<a id="use-help"></a>
<!-- help: backstage:Help -->
### Use this manual

1. Press F1 in a dialog, or after a click into a panel. The manual opens at the matching topic. {cmd:help.manual} opens it where you left it.
2. Type into the search field. Part of a word is enough, and small typing errors are forgiven. Words must all occur, `"quoted words"` must stand together, and `-word` excludes a word.
3. Pick a suggestion under the field to complete the word.
4. Choose what to search in next to the field: the whole manual, one part of it, or one chapter. Suggestions follow this choice.
5. Use the language button to see the same topic in the other language.
6. Use the copy button to copy the topic's address. Paste an address into the search field to open that topic.

Underlined terms are explained in the [glossary](glossary.md). Click one to see its meaning in a small window beside the text.

<a id="customize"></a>
<!-- help: Customize; Edit; #multi_line_input -->
### Customize the ribbon

1. Choose {cmd:view.customize_ribbon}.
2. Under **Quick access** choose the commands shown at the top left, under **Ribbon** the tabs, groups and commands.
3. **New tab** and **New command group** add your own. Commands can only be added to groups of your own.
4. **Edit…** changes a command's displayed name, image, tooltip and command line. A command line runs an action with fixed parameters.
5. **Reset…** returns to the delivered ribbon. **Export ribbon…** and **Import ribbon…** carry a ribbon to another workstation.

<a id="shortcuts"></a>
<!-- help: Keyboard shortcuts -->
### Assign keyboard shortcuts

1. Choose {cmd:settings.keys}.
2. Find the command and click **Record shortcut**, then press the keys.
3. For a shortcut of two keys, one after the other, click **Add a second key** and press it. The first key then waits for the second; Esc or a click ends the wait.
4. If the keys belong to another command, **Assign anyway** takes them away from it and **Keep both** leaves them with both, which is useful when the two commands never apply at the same time.

The current assignment is listed under {table:shortcuts}.

<a id="mouse3d"></a>
### Use a 3D mouse

A 3D mouse is a knob that you push and turn to move the view. The program reads it on Linux and macOS through the free driver spacenavd, which must be installed and running. There is no such driver for Windows.

1. Put the mouse pointer over a 3D view, a page or a drawing. That view follows the knob, also when the pointer then goes to a command.
2. Push the knob sideways, up or down to move the content, and away or towards you to zoom.
3. Turn the knob to turn a 3D view. It turns about the middle of the selected objects, or of all objects when none is selected. A black dot marks this point; **Show the centre of rotation of a 3D mouse** in the settings switches it off.

To give a button a command, choose {cmd:settings.keys}, find the command, click **Record shortcut** and press the button. Every command that can have a shortcut can have a button. Speed and swapped directions are set in the driver.

<a id="settings"></a>
<!-- help: Settings; Settings from an earlier version; Import settings -->
### Change settings

1. Choose {cmd:settings.open}.
2. Type part of a setting's name into **Find**, or open a page in the tree.
3. Change the value. It applies at once.
4. **Restore defaults** resets the page.

To take settings to another computer, click a page or a group in the tree with the right mouse button and choose **Export…**. **Import…** reads it there. **Other settings areas** adds what has no page, such as keyboard shortcuts, the ribbon or favorites. **Extend target file** adds to an existing file, and **Export all** takes every page.

To take single settings along, turn on **Choose settings to export**, tick them on their pages and click **Export chosen…**. A ⚠ marks a setting that may be wrong on another computer, such as a folder. **Choose settings to import…** shows what a file holds beside your own values, and only what you tick there is taken. **Back up the replaced values first** writes your own values to a file before.

Settings have four levels: company, workstation, user and project. A setting made in the startup file is read-only. All settings are listed under {table:settings}.

After an update the program asks whether to keep the settings of the earlier version, for the user, the workstation and the company separately. Those you do not keep are reset.

<a id="filter"></a>
<!-- help: Filter; #identifier_picker -->
### Filter a list or navigator

Navigators and selection dialogs have a **Filter** line. It switches a stored filter on and off; the button beside it edits the filters.

1. Click the button with the dots beside the filter. The Filter dialog opens.
2. Create a filter and give it a **Name**.
3. **Add criterion** adds a row: a **Criterion** such as the [device tag](glossary.md#device-tag) or a property, an **Operator** and a **Value**. **Values in the project** offers what occurs.
4. **Add OR** and **Add (...)** combine rows. Without them every row must apply. **Negated** turns a row around.
5. Tick **Quick input** for a value you change often: it then shows beside the filter, without opening the dialog.
6. **Apply** shows the effect, **OK** keeps it.

Filters are yours or belong to the project, so that everyone who opens it has them. **Deactivate** shows everything again.

For [structure identifiers](glossary.md#structure-identifier) a selection with a tree and a list opens, in which you pick the identifiers to show.

<a id="undo"></a>
<!-- help: Undo history; Last action -->
### Undo several steps

{cmd:edit.undo} and {cmd:edit.redo} take one step. {cmd:edit.history} lists the steps: click one to go back to it. When several people work in a project, a step is not undone if somebody else changed the same object afterwards.

{cmd:help.last_action} shows the last command as a command line with its parameters, ready to copy into a script or a ribbon button.

<a id="messages"></a>
<!-- help: System messages; Environment check; #about -->
### When something does not work

* {cmd:view.system_messages} lists internal problems of this session. **Export CSV…** writes them to a file.
* The environment check appears at start when the computer lacks something: it says what was found, what is required and how to fix it. After a warning you can continue, after an error only exit.
* {cmd:help.about} shows the version. **File** and then **Help** also show the settings folder and the projects folder.
* {cmd:InformationPortal} opens the web page your company entered in the settings for help. Without an address it says so.

<a id="crash"></a>
<!-- help: #crash_notice -->
### After the program ended unexpectedly

Changes to projects are saved as you make them, so little or nothing is lost. At the next start the program says that it stopped and names the crash report.

* **Reopen project** opens the project that was open.
* **Pack problem report** writes an archive with the report beside it, which you can send to support. Nothing is sent by itself.

<a id="problem-report"></a>
<!-- help: #problem_report -->
### Report a problem

**Problem report…** in the library catalog of the configurator collects what support needs.

1. Describe what you did and what went wrong, and choose a **Priority**.
2. Tick what goes along: **The complete model**, the files it uses, **Plug-ins** and **Recorded database queries**.
3. **Save** writes the archive. **Save and write a mail** also opens a mail to support: attach the archive to it.

Open the archive first if you want to take something out.

<a id="updates"></a>
<!-- help: #updates; #addon_licence -->
### Get a new version or an add-on

1. Choose {cmd:UpdatesOpen}.
2. **Check now** reads the list of versions.
3. **Download** fetches a file, **Open** starts it.

**Earlier versions** lists what came before. **Add-ons** switches the optional features and installs add-ons; if one has a licence, you **Accept** it first. **Compatibility** shows the operating systems and other programs this version was tested with.

<a id="seats"></a>
<!-- help: #seats -->
### Choose a module bundle

Every module of the program is available to everyone. Only if your company runs a *seat server*, or has put a module policy beside the program, are there limits: commands of modules you do not have are missing, and data made with them can only be looked at.

1. At the first start with a seat server the window **Seats** opens. {cmd:tools.seats} opens it at any time, and so does holding Shift while the program starts.
2. Choose one of the **Bundles for you**. A bundle in use elsewhere, or not permitted to you, says so.
3. Check **Always use this bundle, without asking** if you like, and click **Start with this bundle**.

If a module is missing, choose it under **Ask for modules** and click **Send the request**. The administrator of the seat server sees it.

When the server does not answer for a longer time, the window opens by itself and stays until there is a seat again. Your work is saved.

<a id="borrow-seat"></a>
### Work without the seat server

A borrowed seat works without a connection until its period ends, for example at a construction site.

* With a connection: choose the bundle and the days, and click **Borrow**.
* Without one: open **Borrow without a connection** and click **Write request file…**. Send the file to the administrator, and load the file you get back with **Load confirmation file…**. It works once, and only on this computer.

**Extend from today** begins the period anew, **Return the seat** ends it. Both need a connection. In a remote desktop session you cannot borrow.

<a id="seat-administration"></a>
<!-- help: #seat_administration; #seat_monitor -->
### Manage a seat server

{cmd:tools.seat_administration} is for administrators. Enter the address of the server and its password.

1. **Module bundles**: click **New bundle…**, select modules on the right and add them. A static bundle sets its modules aside, a variable one takes them when it is started.
2. **Rights management**: choose who may use and borrow each bundle. Whom one entry does not permit it may not, whatever another entry allows.
3. **Apply** keeps your changes. They count only after **Update service**.

**Confirm a request file…** answers people who borrow without a connection. {cmd:tools.seat_monitor} shows who uses what now, and **Create report…** writes the usage of a period to a file. How to install the server, a standby server and the ports is described in `docs/seat-server.md` of the program's source.

<a id="exit"></a>
<!-- help: Exit -->
### Close the program

{cmd:app.exit} closes the program. Projects need no saving. At the next start the program opens the projects and the page that were open, unless the settings switch that off.

## Reference

<a id="tables"></a>
<!-- help: #customize_row; Configure representation -->
### Tables

Every table works the same way. The commands are in the context menu of the column heads:

* a double-click on a column head sorts ascending, then descending, then in the original order again;
* dragging the edge of a head changes the width, a double-click on the edge fits it to the content;
* **Configure representation…** chooses the columns;
* **Freeze panes** keeps the rows above the selected one in place while the rest scrolls;
* **Customize row…** sets the row height and bold type;
* Ctrl and the mouse wheel change the font size.

The program remembers this for each table.

Fields with several lines take Ctrl+Enter for a new line, because Enter confirms the dialog.

<a id="start"></a>
### Start options

Options in the startup file beside the program, or in the one named by `-startup FILE`, are read before anything else. An option stands on one line and its value on the next.

| Option | Effect |
|---|---|
| `-data FOLDER` | the workspace: where projects and [master data](glossary.md#master-data) are kept |
| `-configuration FOLDER` | the folder for settings |
| `-nl de` | the interface language |
| `-showlocation NAME` | shows the workspace and a name in the window title |
| `-consoleLog` | writes system messages to the console too |

On the command line you can also name a project file to open and an action to run: `seized-schematic project.ssch export /TYPE:PDFPROJECTSCHEME /EXPORTFILE:out.pdf`.

<a id="installation"></a>
### Installation variants

The same program serves all variants; only the options differ.

* Stand-alone: program, settings and projects on one computer.
* Shared: the program and the data on a file share; each workstation has its own startup file that names a local configuration folder.
* Job server and workers: `seized-schematic-cli` runs jobs without a window. See [the job server](automation.md#jobs).

A user who may write only to the folders given by `-configuration` and `-data` can run the program.
