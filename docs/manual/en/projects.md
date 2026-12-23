# Projects

A project holds everything about one machine or plant: pages, devices, connections, parts, reports and settings. It is a `.ssch` file with a data folder of the same name beside it. Always move or copy both, or use the commands in this chapter, which do.

## Basics

<a id="structure"></a>
### Structure identifiers

Pages and devices are ordered by [structure identifiers](glossary.md#structure-identifier). The most used are the function designation with the sign `=`, the location designation with `+` and the document type with `&`. The page `=M1+CAB/2` is page 2 of function M1 at location CAB.

The project's properties say which identifiers name pages and which name devices. {cmd:data.structure_identifiers} lists the identifiers with their descriptions and their order.

<a id="template"></a>
### Basic projects

A basic project is a template: pages, settings, structure and [master data](glossary.md#master-data) for new projects. Your company usually supplies one. Without one, a new project is empty.

<a id="modes"></a>
### Open modes and several users

Several people can open one project at the same time. While somebody edits an object, others can read it but not change it. Changes of the others appear after a refresh.

In the mode **Exclusive** nobody else can open the project. In the mode **Read-only** you cannot change it.

<a id="revisions"></a>
### Revisions

There are two ways to record what changed after a project was released:

* Change tracking: {cmd:data.revision_generate} starts a new revision. Pages you change afterwards are marked as drafts until you complete them.
* Comparison: a reference project is a write-protected copy. Later you compare the project with it and see every property that differs.

## Proceed as follows

<a id="new"></a>
<!-- help: backstage:New -->
### Create a project

1. Choose {cmd:project.new}.
2. Enter the **Project name** and the **Storage location**.
3. Choose a **Basic project**, or leave the field empty for an empty project.
4. If you want, specify the creation date and the creator. Otherwise they come from the basic project.
5. Click **Create**.

<a id="open"></a>
<!-- help: backstage:Open; Project of an older version; Synchronised folder -->
### Open a project

1. Choose {cmd:project.open}.
2. Click a recently used project, or choose the **Project file** with **Browse…**. The pin keeps a project in the list.
3. Choose the **Mode** and click **Open**.

If an older version of the program made the project, the program asks before it converts it. It first backs the project up into its directory, as a file with the ending `.sschbak` that {cmd:project.restore} reads. Older versions cannot open the converted project. To convert many projects at once, run the scheme `Project import` with {cmd:tools.automation_run}.

The program also asks when the project lies in a folder that a synchronisation service copies, because such services can damage an open database. Keep shared projects on a file server instead.

<a id="information"></a>
<!-- help: backstage:Information; #device_structure_dialog -->
### Edit project properties, structure and statistics

{cmd:app.backstage} opens the page **Information**.

* **Properties** edits the project's data, such as the job number and the customer. **New…** adds a property. **Rename** renames the project with its files.
* The structure settings there choose which identifiers name pages and devices, and which signs and separators are used. Project management changes them too, on its tab **Structure**.
* **Statistics** counts pages by type and lists who has the project open.

{cmd:project.read_customer_data} fills in an address from the parts database.

<a id="read-customer"></a>
<!-- help: Read customer data -->
### Read customer data

1. Choose {cmd:project.read_customer_data}.
2. Choose the address and whether it becomes the creator, the customer or the end customer of the project.

<a id="identifiers"></a>
<!-- help: Structure identifier management; #identifier_confirm; #new_identifier; #identifier_subs; Rename structure identifier -->
### Manage structure identifiers

1. Choose {cmd:data.structure_identifiers} and pick the kind of identifier.
2. Change designations and descriptions in the table. Move rows up or down to change the order in which pages are sorted.
3. **Apply** or **OK** carries the changes out in the whole project.

Applying renames the identifiers on all pages and devices, joins identifiers that became equal and sorts the pages again. This cannot be undone, so the program asks first.

When you type an identifier that does not exist yet, for example in the page dialog, the program asks where it belongs in the order.

<a id="basic-project"></a>
<!-- help: backstage:Create basic project -->
### Save a project as a template

{cmd:project.save_basic} saves the whole project as a basic project. Enter a **Name** and a **Folder**.

<a id="copy-delete"></a>
<!-- help: Copy project; backstage:Delete -->
### Copy or delete a project

* {cmd:project.copy} copies the project as a whole or in part, for example without its reports.
* {cmd:project.delete} closes the project and moves it to the trash of your computer, together with its data folder.

<a id="backup"></a>
<!-- help: Back up projects; Restore projects; Referenced files -->
### Back up and restore

1. Choose {cmd:project.backup}.
2. Enter a **Description** and choose the **Backup directory** and the **Method**. A backup can be split into parts.
3. Tick **Copy referenced documents into the backup** to take linked files along.
4. Click **Back up**.

{cmd:project.restore} lists the backups in a directory. Choose one or more and the **Target directory**. Before an existing project is replaced, the program lists it and asks.

{cmd:project.store_files} copies documents, images and hyperlinked files the project refers to into its folder.

<a id="management"></a>
<!-- help: Project management -->
### Manage many projects

{cmd:project.management} lists projects from the folders you load, with their properties.

1. The first time, create a database with **New database…**.
2. **Load directory…** adds the projects of a folder.
3. Select projects and choose what to do: open, copy, back up, compress, clean up, verify, export, or synchronise master data. The commands work on several projects at once.

**Remove from project management** only takes a project off the list.

<a id="management-database"></a>
<!-- help: Settings: Project management database -->
### Share project management on a server

The list of projects lies in a file, or in a database on an SQL Server that several people use together. {cmd:project.management_database} chooses it.

1. Choose **SQL Server** and enter the server, the database and how you sign in.
2. **New** creates the database and uses it from then on. If somebody has created it already, **Test connection** tries it and **OK** uses it.
3. **Used last** offers the last fifteen databases. Passwords are not stored: enter yours once after each start.

The projects themselves stay in their folders. Everybody must reach those folders under the same path, for example through the same network drive.

<a id="synchronize"></a>
<!-- help: Synchronize project data; Reorganize project; Compress project; Clean up project -->
### Keep a project tidy

* {cmd:project.sync_data} takes settings and [schemes](glossary.md#scheme) from another project.
* {cmd:tools.compress} removes data the project no longer uses, such as unplaced objects, unused master data, routing connections without a wire or the results of a comparison, as far as the chosen scheme says. A **Filter** limits it to part of the project. The system messages report what went.
* {cmd:tools.clean_up} corrects terminals, plugs, connections and PLC data by a scheme. For example it writes connection point designations from the PLC overview back to the circuit pages.
* {cmd:project.reorganize} shrinks the project's database after much was deleted.

<a id="revise"></a>
<!-- help: Generate revision; Complete pages; Complete project; Remove write protection; Edit revision data; Delete revision markers; Edit revision marker; Deleted pages; Describe the change -->
### Track changes with revisions

1. {cmd:data.revision_generate}: enter the name of the revision and a comment.
2. Work on. Every page you change is marked as a draft.
3. {cmd:data.revision_complete_pages}: enter the **Revision index**, a **Description** and the **Reason for change** for the selected pages. **Update reports before completing** brings the reports up to date first.
4. {cmd:data.revision_complete_project} completes the remaining pages and protects the project against changes. {cmd:data.revision_remove_protection} makes it editable again.

{cmd:data.revision_edit} lists the revisions with their pages, merges them, and deletes the latest. {cmd:data.revision_deleted_pages} shows what was deleted in the meantime. {cmd:data.revision_delete_markers} removes the markers from selected pages or the project. In the topology and wire harness navigators **Edit revision marker…** changes the marker of the selected items.

The project settings decide how closely changes are tracked:

* **Always prompt for the page modification description** and **Always prompt for marker text** open the dialog **Describe the change** after an edit. Cancel it, and the automatic text stays.
* **Individually mark modified elements in groups** puts a cloud around each element; without it the group has one.
* Texts that a report did not hold before have a colour of their own.

A deletion marker shows where something was deleted, and by whom. Deleting the marker brings it back; {cmd:data.revision_delete_permanently} removes it for good. A revision overview lists deleted pages when its form has **Output deleted pages** switched on.

<a id="compare"></a>
<!-- help: Generate reference project; Compare projects; Comparison results -->
### Compare a project with an earlier state

1. {cmd:data.reference_generate} makes the write-protected copy. Do this when you hand a project over. Everybody can delete a temporary one; the others need the right to delete reference projects.
2. Later, choose {cmd:data.compare_projects} and pick the reference project and what to compare.
3. The results list each difference with the old and the new value. **Go to (graphic)** shows the object on its page. **Reset to old value** takes a change back.
4. {cmd:data.revision_add_markers} marks the differences on the pages.

<a id="verify"></a>
<!-- help: Verify project; Project verification results -->
### Verify a project against a standard

{cmd:tools.verify_project} compares the project with a comparison project: settings, properties, structures and layers, and can run the project checks too. The result gives a status for each point.

<a id="protect"></a>
<!-- help: Protection; Conflict -->
### Protect objects and resolve conflicts

* Select objects and choose {cmd:edit.protection}. **Change protection** forbids changing and deleting them. **Device protection** keeps their [device tag](glossary.md#device-tag) from being renumbered.
* {cmd:edit.device_protection_on} and {cmd:edit.device_protection_off} do the latter directly.
* The conflict window appears when you edit something another person is editing. It names who that is, with telephone and e-mail if they entered them. Select them and choose **Send e-mail message** to write to them. Close the window, and the data stays readable: properties open in grey until the other person is done.

<a id="rights"></a>
<!-- help: #rights_management; #rights_import -->
### Set up users and rights

{cmd:settings.rights_management} is for administrators. Choose the operating mode, create users and permission groups, and tick which commands and data each group may use. A user gets the rights of the groups the user belongs to. Commands without a right are not offered, and the contents of windows without a right cannot be changed.

* **Import from the operating system…** takes over users and groups of this computer or its domain, **Import from the server…** the accounts and teams of the data management server. With the server's accounts, everybody signs in as the account connected to the server.
* Before you switch the mode, put a user who can sign in with it into **Administrators**. Otherwise the program refuses, because nobody could change the rights afterwards.
* **Location of the rights database** is for administrators too. For a team, put it on a shared folder that others can only read. With **Local copy of**, a workstation copies the central database at each start and works without the network with the copy.

Rights in the program do not replace those of the file system: who may write a file can change it with other programs.

<a id="sections"></a>
<!-- help: Define working sections; Define working sections as project administrator; Select editor; Subprojects -->
### Divide a project between editors

* {cmd:project.working_sections}: a working section is a part of the project described by a page filter, with its pages, layout spaces and pre-planning segments. Activate yours, and you change only that part; numbering, reports and connection updates keep to it as well. Navigators show % before the project name. **Work temporarily in entire project** lifts the limit until you switch it off.
* {cmd:project.working_sections_admin} defines the sections for everybody. The button in the editors' column opens **Select editor**, which lists the users from rights management.
* {cmd:project.subprojects} files a section off as a project of its own, for example for a supplier. The part is locked in the main project until **Store** brings it back. With **Only extend**, objects can be added to the subproject but not changed. References to the rest of the project are kept as text.
* **Store** asks first when the main project was changed in the meantime or the subproject holds more than its section. The messages name each object. Do not rename, move or delete either project before: the program warns you, because they would lose each other.

<a id="exchange"></a>
<!-- help: Import project; Edit externally; Import parts data -->
### Exchange project data with other programs

* {cmd:project.export_xml} writes the whole project to an exchange file, {cmd:project.import_xml} makes a project from one.
* {cmd:data.external_edit} writes one kind of object to a table, for editing in a spreadsheet: pages, functions, cables, connections, texts, parts, addresses and others. The scheme chooses the file type and the columns. **All project languages** gives each language a column. {cmd:data.external_import} reads the file back and changes only what was changed there.

To make new pages, functions or parts in the table:

1. Copy a row and set the number after the `/` in its first column to `0`, for example `17/0`.
2. Change what names it: the full page name, the device tag or the part number.
3. Widen the named range `ImportRange` in the spreadsheet's name manager over the new rows. Rows outside it are not read.

A part's function templates, accessories and other sub-objects have rows below their part, keyed in the second column. A template workbook formats the output: its cell `#H#` the headers, `###` the data. On a second sheet, the cells `#ID#`, `#RO#` and `#RW#` format the keys, the columns that only inform, and those you can change.

## Reference

<a id="files"></a>
### Files of a project

| File | Content |
|---|---|
| `Name.ssch` | the project file, which you open |
| `Name.sschdata` | the folder with the database, images and stored documents |

Backups are single files. A deleted project is in the trash of the operating system, not gone.
