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
<!-- help: Parts database; SQL Server database; Cloud parts database -->
### Choose or create a parts database

1. Choose {cmd:tools.parts_database}.
2. Choose the file with **Browse…**, or create an empty database with **New…**.

{cmd:tools.sql_server} connects to an SQL Server database or creates one. With a database on the server, the program works on a local copy and asks when both sides have changed.

<a id="edit-parts"></a>
<!-- help: #parts_editor; Paste data; Function definition; #parts_key_list; Connection categories -->
### Edit parts

1. Open {cmd:master.parts}.
2. Find the part in the tree or the list, or type in **Find**. To create one, right-click a group and choose **New**.
3. Edit the properties on the tabs. **Filled** and **All** decide how many you see. Changes are saved as you make them.

* **Copy** and **Paste data** take over chosen parts of another part, for example only the function templates.
* The tab for function templates lists the functions with their connection points. The first is the [main function](glossary.md#main-function).

<a id="assign"></a>
<!-- help: #part_selection; Add part; #parts_tab_device_selection; #part_comparison; Select trade -->
### Assign a part to a device

1. Double-click the device and open the tab **Parts**.
2. Click **…** in the row, choose the part and click **OK**. Double-clicking takes the part too.
3. When the part's data differ from the device's, choose for each value whether to **Overwrite** or **Retain** it.

**Device selection…** offers only parts that suit the functions of the device. In the part selection you can filter, search and compare up to ten parts side by side.

<a id="bill-of-materials"></a>
<!-- help: panel:Bill of materials; #bom_chooser -->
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

In parts management, **Import…** reads parts from an archive, CSV, XML, ECLASS or BMEcat file. Choose what happens with parts that exist already. A field assignment says which column goes to which property. **Export…** writes the selected parts or all.

<a id="catalog"></a>
<!-- help: Parts catalog portal; #catalog_feedback; Request a part -->
### Get parts from a catalog

1. Choose {cmd:parts.catalog} and search by number, manufacturer or product group.
2. Tick the parts and choose **Import**, or **Insert macro** to place a macro on the page.
3. If a part is missing, **Request this part…** sends a request.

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
* **Property schemes** give parts a set of your own [user-defined properties](editing.md#user-properties).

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
