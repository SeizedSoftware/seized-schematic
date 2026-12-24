# Parts

Parts are what you order: contactors, terminals, cables, enclosures. The parts database holds their data for all projects. This chapter covers the database, assigning parts to devices, and getting parts from catalogs and files.

## Basics

<a id="parts-database"></a>
### The parts database and the project

The parts database is one file, an SQL Server database, or a database on the data management server. All projects use it. When you assign a part, the project stores a copy, so that it stays complete on another computer. {cmd:data.parts_sync} compares both.

<a id="part-content"></a>
### What a part holds

* Order data: part number, manufacturer, order number, price, descriptions in several languages.
* Function templates: the functions the device has, for example a coil and four contacts with their connection points. They make device selection and [placing a device](devices.md#new-device) possible.
* Accessories, and the items of an assembly.
* [Technical data](#technical) for panel building: size, [macro](glossary.md#macro), 3D model, connection point positions, drilling pattern, power dissipation.

A part can have variants with the same part number. For example, one enclosure can have a variant with and one without a mounting panel.

## Proceed as follows

<a id="open-database"></a>
<!-- help: Parts database; SQL Server database -->
### Choose or create a parts database

1. Choose {cmd:tools.parts_database}.
2. Choose the file with **Browse…**, or create an empty database with **New…**.

{cmd:tools.sql_server} connects to an SQL Server database or creates one. The server is SQL Server 2017 or newer, or Azure SQL. Type its name, with the port or the instance where it has one. **Choose…** beside the database lists those your login may open. With a database on the server, the program works on a local copy and asks when both sides have changed.

Parts are selected from the same database unless you choose another under **Part selection**, for example a database of released parts while you prepare new ones in parts management:

* A file under **Own file**, taken with **Use**.
* **Own SQL Server database…** has its own server, sign-in and database.
* **Use the database of parts management** goes back to one database for both.

<a id="cloud-parts"></a>
<!-- help: Cloud parts database; Upload parts data; Delete local cloud data -->
### Share parts through the cloud

1. Open {cmd:data.cloud} and choose a database under the parts databases. The program works on a local copy of it.
2. {cmd:parts.cloud_sync} compares the copy with the cloud. When either side has something new, you choose which one is kept. The program also asks at its start, and when parts management opens and closes.

{cmd:parts.cloud_upload} brings parts into the cloud: the parts you selected in parts management, every part, or a whole parts database file. The target is a new or an existing cloud database. Designers can also upload into the parts library, into a collection, and release the parts at once.

Parts with faults do not go up: duplicate parts, faulty properties, or the same ERP/PDM number on two parts. They are listed under **Messages** in parts management.

{cmd:data.cloud_delete_local} removes the local copies of cloud parts databases and cloud master data.

<a id="database-format"></a>
### Upgrade a database of an older version

A new version of the program can store parts in a new format. A database in an older one opens read-only until you upgrade it; the program asks when you open it with {cmd:tools.parts_database} and keeps a back-up of the old file first. An SQL Server database is upgraded the same way, for everybody who uses it.

Earlier versions of the program open an upgraded database read-only. Upgrade a shared database only when every workstation has the new version.

<a id="edit-parts"></a>
<!-- help: #parts_editor; #parts_editor_maximized; Paste data; Function definition; #parts_key_list; Connection categories; Termination processing types -->
### Edit parts

1. Open {cmd:master.parts}.
2. Find the part in the tree or the list, or type in **Find**. To create one, right-click a group and choose **New**.
3. Edit the properties on the tabs. **Filled** and **All** decide how many you see. Changes are saved as you make them.

* **Copy** and **Paste data** take over chosen parts of another part, for example only the function templates.
* The tab for function templates lists the functions with their connection points. The first is the [main function](glossary.md#main-function).
* **Maximize** gives parts management the whole program window, **Restore** its former size.
* Ctrl+click on a web address in a property opens it in the browser.
* **Favorite** marks a part for the [insert center](devices.md#insert-center); tags are entered beside it.

<a id="assign"></a>
<!-- help: #part_selection; #bom_chooser; Add part; #parts_tab_device_selection; #part_comparison; Select trade -->
### Assign a part to a device

1. Double-click the device and open the tab **Parts**.
2. Click **…** in the row, choose the part and click **OK**. Double-clicking takes the part too.
3. When the part's data differ from the device's, choose for each value whether to **Overwrite** or **Retain** it.

**Device selection…** offers only parts that suit the functions of the device. In the part selection you can filter, search and compare up to ten parts side by side.

<a id="bill-of-materials"></a>
<!-- help: panel:Bill of materials -->
### Work with the bill of materials

{cmd:data.parts} lists the parts of the whole project, by device or by part.

* **Add part…**, **Exchange part…** and **Quantity…** work on many devices at once.
* **Add project part…** adds a part that belongs to no device, for example documentation.
* The **List** has a column for the **Placement** on a mounting panel and one for the **Representation type**. A right-click on a column title chooses more columns.
* A double-click opens the properties of the placed part. For a part that is not placed yet, it opens **Edit part…** in the navigator.
* **Renumber item numbers…** gives the parts their item numbers.
* **Export…** writes the list, **Import…** reads changes back.

<a id="synchronise-parts"></a>
<!-- help: Synchronize parts; Delete stored part properties -->
### Synchronise parts and database

{cmd:data.parts_sync} shows the parts of the project beside those of the database, with the newer side marked. Move parts either way.

**Delete stored properties…** removes chosen data from the project's copies, for example the prices before you hand the project over.

<a id="import-export"></a>
<!-- help: Export parts; Import parts -->
### Import and export parts

In parts management, **Import…** reads parts from an archive, CSV, XML or BMEcat file. Choose what happens with parts that exist already. A field assignment says which column goes to which property. **Export…** writes the selected parts or all.

<a id="eclass"></a>
<!-- help: ECLASS scheme; Application classes; ECLASS properties; Assign part properties -->
### Import a manufacturer's ECLASS catalog

A manufacturer's BMEcat catalog describes its articles with ECLASS classes and properties. An ECLASS scheme says which part properties they fill.

1. In the import, open **…** beside **ECLASS scheme** and enter a name.
2. **Load dictionary…** reads the files of your ECLASS release, XML or CSV. ECLASS licenses them, so the program brings none. This is needed once.
3. On **Class structure**, **New class…** adds the classes of the catalog. Choose the product groups their parts get.
4. On **BMEcat data fields**, choose where the general data go, for example the description.
5. On **Property assignment**, **New property…** adds properties of these classes, as a tree with blocks (**Advanced**) or as a list (**Basic**). Click the button in the row to choose the part properties. A property with several values fills them from top to bottom. With a condition, the row counts only where another property has the value you enter.
6. On **Settings**, enter the **Manufacturer prefix**: with `ABC`, article 4711 becomes part `ABC.4711`. The program can also make connection point patterns and drilling patterns from the connections and mounting points in the catalog.
7. Choose **Save**, then the file and **Import**. A **File type** with an ECLASS release refuses catalogs of another release.

Values are converted to the unit the part property has, for example cm to mm. Articles without a number are left out, and the messages say what did not fit.

<a id="catalog"></a>
<!-- help: #catalog_portal; #catalog_feedback; #catalog_request -->
### Get parts from a catalog

1. Choose {cmd:parts.catalog} and search for a number or a word. `+fuse` must occur, `-blue` must not. **Filter** narrows by manufacturer, product group, catalog, classification and kind of data.
2. Choose **Insert part** to import a part and place it on the open page, or **Insert macro** to place its macro only.
3. To take several parts, tick them, choose **Add to download list**, and then **Import** in the list.
4. If a part is missing, **Request this part…** sends a request. Everybody in your organization sees what becomes of it.

**Selectors** holds what the manufacturers offer: a selection aid asks for values and shows the parts that have them. A name with an arrow is a configurator. It opens on the manufacturer's page in your browser, and the parts you configure there come into your download list once you confirm them.

The same catalog is on the start page of the server, for a look in the browser: with the pictures of a part in 2D and 3D, its drawings as DXF, and the list of requests.

The portal needs a connection to a catalog server, set in the settings.

<a id="check-parts"></a>
<!-- help: Check parts; Check parts database; Optimize database -->
### Check and repair the database

* **Check parts** in parts management finds incomplete parts, for example without a size. The messages are listed on a tab.
* {cmd:tools.parts_database} also checks the file for damaged entries and repairs them.
* **Optimize database** makes the file smaller and faster after many changes.

<a id="configure-parts"></a>
<!-- help: Tree configuration; Preselection lists; Write protection; Property schemes; Migrate free properties -->
### Set up parts management

* **Tree configuration…** chooses the levels of the tree, for example manufacturer above product group.
* **Preselection lists** are lists of allowed parts, for example those of one customer. The part selection can be limited to one.
* **Write protection…** locks properties, for example those your ERP system maintains.
* **Property schemes** give parts a set of your own [user-defined properties](editing.md#user-properties). **Export all…** and **Import…** carry the schemes to another workstation.
* **Termination processing types…** adds types of your own to the list that connection points choose from, with a text in every language.

## Reference

<a id="technical"></a>
<!-- help: Drilling pattern frame -->
### Technical data for panel building

| Data | Used for |
|---|---|
| Width, height, depth | the size on the mounting panel and in 3D |
| Macro | the drawing or 3D model that is placed |
| Mounting clearance | the free space the program keeps around the device |
| Connection point pattern | where wires end, for routing in 3D |
| Drilling pattern | holes and cut-outs in the mounting panel or door |
| Power dissipation | the [thermal calculation](panel.md#thermal) |

In a macro project, {cmd:insert.drilling_pattern_frame} marks holes in a drawing. {cmd:edit.generate_drilling_patterns} writes them into the parts database.

The window of a frame has a tab **Data** with its name and origin, and a tab **Display** for the texts beside it. **Move origin** lets you click the point the holes are measured from.
