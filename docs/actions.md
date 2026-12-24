# Action catalogue

Generated from the action registry (ADR-0092); do not edit by hand.

## `CalcEnclosureWeight`

Calculate total enclosure weight: Calculate every enclosure's total weight, or return one enclosure's

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project by file or name; one that is not open is opened and closed again | yes |  |  |
| `DATABASEID` | The id of an open project, where PROJECTNAME is empty | yes |  |  |
| `CABINET` | One enclosure's id: its total is returned as TotalWeight and not stored | yes |  |  |

## `CleanWorkspace`

Delete workspace: Delete a saved workspace

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Workspacename` | The workspace; CleanWorkspace: the last used without | yes |  |  |
| `Silent` | Accepted: no dialog is shown anyway | yes | 0 |  |

## `ClosePages`

Close pages: Close the selected pages in the editor

Channels: menus, command line, scripts.

## `ConvertTemplates`

Convert templates: Make basic projects of project templates in another form

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ProjectTemplate` | One template file | yes |  |  |
| `Folder` | Every template below this folder | yes |  |  |
| `FileTypes` | The templates taken from the folder: projects, backups, basic projects of an older version | yes | ALL | ALL, PROJECT, BACKUP, BASIC |
| `TargetFolder` | Where the basic projects go; beside their templates without | yes |  |  |

## `CorrectConnections`

Correct connections: Replace connection definition points that give a whole net one line format by one potential definition point, and delete the empty ones; result is how many it placed

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `Quiet` | Accepted: no message is shown anyway | yes | 0 | 0, 1 |

## `CreateEngravingText`

Create engraving text: Write every cable's engraving text from the device tags of its source and target

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `COMPLETE` | 1 keeps equal location identifiers; 0 (default) drops every shared leading identifier | yes | 0 | 0, 1 |

## `DeviceSelection`

Device selection: Assign parts to the project's devices anew, or update their device data

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `MODE` | selectDevice: part data cleared and reassigned; updateDevice: device data refreshed, parts kept | yes | selectDevice | selectDevice, updateDevice |
| `KeepSwappedConnPointInformation` | selectDevice: 1 leaves connection point designations that are the part's in another order | yes | 0 | 0, 1 |

## `EngravingText`

Engraving text: Write the engraving text of cables from the device tags of their source and target

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `CABLE` | The cable DTs, separated by semicolons; empty: all | yes |  |  |
| `COMPLETE` | 1: keep a shared mounting location | yes | 0 |  |

## `ExecuteScript`

Execute script: Run the @start function of a script with the further parameters

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ScriptFile` | The script file, with its full path | no |  |  |
| `Param1` | The first parameter of the start function; Param2, Param3, … follow | yes |  |  |

## `ExportConnectionsForEdit`

Export connections for external editing: Write project data to a file by an external editing scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ProjectName` | The project, as edit finds it; the current one without | yes |  |  |
| `CompleteProject` | 1 exports every object of the type, 0 the selected ones | yes | 0 | 0, 1 |
| `ConfigScheme` | The external editing scheme; the type's shipped one without | yes |  |  |
| `Language` | The language of multilingual texts; the project's source language without, every project language with * | yes |  |  |
| `Destination` | The file; the scheme's target without | yes |  |  |
| `ExecutionMode` | 0 exports, 1 also opens the file | yes | 0 | 0, 1 |

## `ExportEnclosureMachiningAml`

Enclosure machining (AutomationML): Export the enclosures' machining data as AutomationML

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTPATH` | An open project by file or name; the current one when empty or not open | yes |  |  |
| `DATABASEID` | The id of an open project, instead of PROJECTPATH | yes |  |  |
| `FILENAME` | The AutomationML file to write; the export dialog opens when empty | yes |  |  |
| `OVERWRITE` | 1 replaces an existing file; 0 (default) asks in the export dialog | yes | 0 | 0, 1 |
| `CONFIGSCHEME` | The export scheme of the dialog; Default when empty | yes |  |  |
| `WHOLEPROJECT` | 1 (default) every layout space; 0 those selected in the layout space navigator | yes | 1 | 0, 1 |

## `ExportFunctionsForEdit`

Export functions for external editing: Write project data to a file by an external editing scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ProjectName` | The project, as edit finds it; the current one without | yes |  |  |
| `CompleteProject` | 1 exports every object of the type, 0 the selected ones | yes | 0 | 0, 1 |
| `ConfigScheme` | The external editing scheme; the type's shipped one without | yes |  |  |
| `Language` | The language of multilingual texts; the project's source language without, every project language with * | yes |  |  |
| `Destination` | The file; the scheme's target without | yes |  |  |
| `ExecutionMode` | 0 exports, 1 also opens the file | yes | 0 | 0, 1 |

## `ExportNCData`

Machining export: Export machining data of the project or the selection: NC-DXF or drilling templates

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `MACHINETYPE` | nc_dxf, drilling_template, perforex_bc, perforex_lc, steinhauer, copper_nc, copper_dxf or pipe_bending | no |  |  |
| `MATERIALNAME` | Perforex: the material of the scheme, by name or number; copper NC: the material written | yes |  |  |
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `TARGETFILE` | Copper NC: the file for the one busbar exported, in the output directory | yes |  |  |
| `MACHINENAME` | The machine scheme; Default when empty | yes |  |  |
| `TARGETDIRECTORY` | Overrides the scheme's output directory | yes |  |  |
| `USESELECTION` | 1 exports the selection; 0 (default) the whole project | yes | 0 | 0, 1 |

## `ExportPagesForEdit`

Export pages for external editing: Write project data to a file by an external editing scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ProjectName` | The project, as edit finds it; the current one without | yes |  |  |
| `CompleteProject` | 1 exports every object of the type, 0 the selected ones | yes | 0 | 0, 1 |
| `ConfigScheme` | The external editing scheme; the type's shipped one without | yes |  |  |
| `Language` | The language of multilingual texts; the project's source language without, every project language with * | yes |  |  |
| `Destination` | The file; the scheme's target without | yes |  |  |
| `ExecutionMode` | 0 exports, 1 also opens the file | yes | 0 | 0, 1 |

## `ExportPartsForEdit`

Export parts for external editing: Write parts of the parts database to a file by an external editing scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `COMPLETEPROJECT` | 1 exports the whole parts database, 0 the parts marked in parts management | yes | 1 | 0, 1 |
| `CONFIGSCHEME` | The external editing scheme of parts; Parts without | yes | Parts |  |
| `LANGUAGE` | The language of multilingual texts; the project's source language without, every project language with * | yes |  |  |
| `DESTINATION` | The file | no |  |  |

## `ExportProductionPackage`

Export production package: Write the archive for an assembly guidance application: layout spaces with their placements and 3D graphics, pages and routed connections

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `FILENAME` | The archive to write | no |  |  |
| `INSTALLATIONSPACENAME` | The layout space; further ones as INSTALLATIONSPACENAME1, 2, … Empty exports all | yes |  |  |
| `STRUCTURE` | The structure identifiers of the layout space | yes |  |  |

## `ExportRibbon`

Export ribbon: Write the ribbon customization to a file

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `FileName` | The ribbon file; export: ribbon.toml in the projects folder without | yes |  |  |

## `ExportSegmentsTemplate`

Export segment templates: Export the project's segment definitions

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `FILENAME` | The segment template file | no |  |  |
| `DESCRIPTION` | Its description (export) | yes |  |  |

## `ExportSettings`

Export settings: Write settings to an exchange file

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Node` | USER, STATION, COMPANY or PROJECT, or a settings block such as user.gui (a project block without its category); empty for all user, workstation and company settings | yes |  |  |
| `XMLFile` | The file written; path variables allowed | no |  |  |
| `prj` | The open project whose settings are exported | yes |  |  |

## `ExportUserProperties`

Export user-defined properties: Write the project's user-defined properties to XML

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `XMLFile` | The XML file | no |  |  |
| `Project` | The project, as edit finds it | yes |  |  |
| `Overwrite` | 1: same-named properties take the file's definition (import) | yes | 0 | 0, 1 |

## `ExternalEditExport`

Export for external editing: Write project data to a file by an external editing scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ProjectName` | The project, as edit finds it; the current one without | yes |  |  |
| `CompleteProject` | 1 exports every object of the type, 0 the selected ones | yes | 0 | 0, 1 |
| `ConfigScheme` | The external editing scheme; the type's shipped one without | yes |  |  |
| `Language` | The language of multilingual texts; the project's source language without, every project language with * | yes |  |  |
| `Destination` | The file; the scheme's target without | yes |  |  |
| `ExecutionMode` | 0 exports, 1 also opens the file | yes | 0 | 0, 1 |

## `ExternalEditImport`

Import externally edited data: Read an externally edited file back into the project

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ProjectLink` | The project; the current one without | yes |  |  |
| `DataConfigurationFile` | The externally edited file | no |  |  |
| `Language` | The language of multilingual texts; the project's source language without, every project language with * | yes |  |  |
| `ProgressTitle` | Accepted: no progress window is shown | yes |  |  |

## `FormatComponentTexts`

Format component texts: Format the property texts of the selected components; ? or nothing leaves a value, bylayer clears it

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `propertyId` | Only this property's text; every one without | yes |  |  |
| `propertyIndex` | With propertyId: its index | yes | 0 |  |
| `language` | all under each other, horizontal for side by side, variable, or a language such as en | yes | ? |  |
| `height` | The font size: 3.5mm | yes | ? |  |
| `justification` | The alignment: Lower left, Basis left, Middle left, Upper left, … centre, … right, or its code from 0 to 11 | yes | ? |  |
| `angle` | The angle in degrees | yes | ? |  |
| `visible` | 1 shown, 0 hidden | yes | ? |  |
| `showtextbox` | none, rectangle, ellipse or oval | yes | ? |  |
| `setframeactive` | 1 uses the alignment box | yes | ? |  |
| `framewidth` | The alignment box's width | yes | ? |  |
| `frameheight` | The alignment box's height | yes | ? |  |
| `adjustframe` | What of the text the alignment box fixes: none, width, height or both | yes | ? |  |
| `linespacing` | The row spacing, 1 for single | yes | ? |  |
| `paragraphspacing` | The space to the texts docked to it | yes | ? |  |
| `leaderline` | 1 draws a line from the text to the component | yes | ? |  |

## `FormatConnections`

Format connections: Give the selected definition points a line format; ? or nothing leaves a value, bylayer clears it

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `width` | The line thickness: 0.35mm, 0.01inch | yes | ? |  |
| `color` | The colour by its palette number, or black, red, yellow, green, cyan, blue, magenta, white, light gray, dark gray | yes | ? |  |
| `type` | The line type: solid, dashed, dotted, dash-dot, dash-dot-dot, long dash, or its code | yes | ? |  |
| `patternlength` | The line's pattern length | yes | ? |  |

## `FormatGraphics`

Format graphics: Give the selected lines and shapes a format; ? or nothing leaves a value, bylayer clears it

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `width` | The line thickness: 0.35mm, 0.01inch | yes | ? |  |
| `color` | The colour by its palette number, or black, red, yellow, green, cyan, blue, magenta, white, light gray, dark gray | yes | ? |  |
| `type` | The line type: solid, dashed, dotted, dash-dot, dash-dot-dot, long dash, or its code | yes | ? |  |
| `patternlength` | The line's pattern length | yes | ? |  |
| `lineendstyle` | None, Arrow at the end, …, or its code | yes | ? |  |
| `visible` | 1 shown, 0 hidden | yes | ? |  |
| `filled` | No fill, Single colour, …, or its code | yes | ? |  |
| `layer` | The layer, by its number or name | yes | ? |  |

## `FormatText`

Format texts: Give the selected texts a format; ? or nothing leaves a value, bylayer clears it

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `language` | all, or variable for the project's variable language | yes | ? |  |
| `height` | The font size: 3.5mm | yes | ? |  |
| `color` | The colour by its palette number, or black, red, yellow, green, cyan, blue, magenta, white, light gray, dark gray | yes | ? |  |
| `justification` | The alignment: Lower left, Basis left, Middle left, Upper left, … centre, … right, or its code from 0 to 11 | yes | ? |  |
| `angle` | The angle in degrees | yes | ? |  |
| `font` | The font slot, 1 to 10 | yes | ? |  |
| `visible` | 1 shown, 0 hidden | yes | ? |  |
| `bold` | 1 or 0 | yes | ? |  |
| `italic` | 1 or 0 | yes | ? |  |
| `underline` | 1 or 0 | yes | ? |  |
| `showtextbox` | none, rectangle, ellipse or oval | yes | ? |  |
| `setframeactive` | 1 uses the alignment box | yes | ? |  |
| `framewidth` | The alignment box's width | yes | ? |  |
| `frameheight` | The alignment box's height | yes | ? |  |
| `adjustframe` | What of the text the alignment box fixes: none, width, height or both | yes | ? |  |
| `linespacing` | The row spacing, 1 for single | yes | ? |  |
| `layer` | The layer, by its number or name | yes | ? |  |
| `donttranslate` | 1 leaves the text out of translation | yes | ? |  |

## `GenerateFunctions`

Generate functions: Generate unplaced functions of a device by a numbering pattern; result is how many

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `DEVICENAME` | The new or existing device tag, in full | no |  |  |
| `DEFINITION` | The function definition's key | no |  |  |
| `PATTERN` | The numbering pattern of the designations, as in New functions: 1a,1b,2a-8b | no |  |  |
| `CONNECTIONPOINTS` | The connection points of a definition with a variable number | yes | 1 |  |

## `GenerateModelViewPages`

Generate model view pages: Generate a page with a model view per basic item a model view template matches

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `TEMPLATE` | The model view template by name | no |  |  |

## `GetPageProperty`

Get page property: A property of the first selected page, as PropertyValue

Channels: menus, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PropertyId` | The property's key, e.g. function_text | yes |  |  |
| `PropertyIdentName` | A user-defined property's identifying name (instead of PropertyId) | yes |  |  |
| `PropertyIndex` | The index of a multi-valued property | yes | 0 |  |

## `GetPlaceholderValue`

Get placeholder value: The value of a variable in the value set a placeholder object or a segment has selected; the set's name comes back in ValueSet

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ObjectId` | The placeholder object's or segment's identifier, or the segment's full designation | no |  |  |
| `Placeholder` | For a segment: the placeholder object of its macro, by name | yes |  |  |
| `Variable` | The variable by name | no |  |  |

## `GetProjectProperty`

Get project property: A property of the current project, as PropertyValue

Channels: menus, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PropertyId` | The property's key, e.g. function_text | yes |  |  |
| `PropertyIdentName` | A user-defined property's identifying name (instead of PropertyId) | yes |  |  |
| `PropertyIndex` | The index of a multi-valued property | yes | 0 |  |

## `GetProperty`

Get property: A property of the first object selected in the graphical editor, as PropertyValue

Channels: menus, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PropertyId` | The property's key, e.g. function_text | yes |  |  |
| `PropertyIdentName` | A user-defined property's identifying name (instead of PropertyId) | yes |  |  |
| `PropertyIndex` | The index of a multi-valued property | yes | 0 |  |

## `GetSubordinateTemplates`

Get subordinate segment templates: The names of the segment templates below a segment template, separated by semicolons

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Name` | The segment template by name | no |  |  |

## `GraphicalLayerTable`

Layer table: Export the layer table to a file or import it from one

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | IMPORT or EXPORT | no |  | IMPORT, EXPORT |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `IMPORTFILE` | IMPORT: the layer table file | yes |  |  |
| `EXPORTFILE` | EXPORT: the layer table file | yes |  |  |

## `ImportConnectionList`

Import connection data: Create unrouted connections from a wiring list with a field assignment scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `FILE` | The data source | no |  |  |
| `SCHEME` | The field assignment scheme | yes | Default |  |
| `DELIMITER` | The separator of a text source | yes | ; |  |
| `TABLE` | The sheet or named range of a workbook; empty: the first sheet | yes |  |  |
| `HEADER` | 1: a row holds the column names; 0: they are named by number | yes | 1 |  |
| `NAMEROW` | The row with the column names | yes | 1 |  |
| `HEADERROWS` | How many rows stand above the data; empty: up to the names | yes |  |  |
| `INTERNAL` | What a wiring list calls the internal side of a terminal | yes | Internal |  |
| `EXTERNAL` | What a wiring list calls the external side of a terminal | yes | External |  |
| `DELETEADDITIONAL` | 1: project items the list lacks are deleted | yes | 0 |  |

## `ImportDeviceList`

Import device data: Create unplaced devices from a device list with a field assignment scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `FILE` | The data source | no |  |  |
| `SCHEME` | The field assignment scheme | yes | Default |  |
| `DELIMITER` | The separator of a text source | yes | ; |  |
| `TABLE` | The sheet or named range of a workbook; empty: the first sheet | yes |  |  |
| `HEADER` | 1: a row holds the column names; 0: they are named by number | yes | 1 |  |
| `NAMEROW` | The row with the column names | yes | 1 |  |
| `HEADERROWS` | How many rows stand above the data; empty: up to the names | yes |  |  |
| `INTERNAL` | What a wiring list calls the internal side of a terminal | yes | Internal |  |
| `EXTERNAL` | What a wiring list calls the external side of a terminal | yes | External |  |
| `DELETEADDITIONAL` | 1: project items the list lacks are deleted | yes | 0 |  |

## `ImportPartsFromEdit`

Import externally edited parts: Read an externally edited parts file into the parts database

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `DATACONFIGURATIONFILE` | The externally edited parts file | no |  |  |
| `IMPORTMODE` | 0 adds new parts only, 1 updates existing ones only, 2 both | yes | 1 | 0, 1, 2 |
| `IDENTIFYBYNAMEINSTEADOFID` | 1 identifies parts by part number and variant | yes | 0 | 0, 1 |
| `LANGUAGE` | The language of multilingual texts; the project's source language without, every project language with * | yes |  |  |
| `SHOWIMPORTMESSAGES` | Accepted: the summary goes to the system messages | yes |  |  |
| `PROGRESSTITLE` | Accepted: no progress window is shown | yes |  |  |

## `ImportPrePlanningData`

Import pre-planning data: Import segments from a spreadsheet or text file with a field assignment scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `FILE` | The data source | no |  |  |
| `SCHEME` | The field assignment scheme | no |  |  |
| `TABLE` | The sheet or named range of a workbook; empty: its first sheet | yes |  |  |
| `FILTERED` | 1: only the rows the filter of sheet TABLE shows | yes | 0 |  |
| `DELIMITER` | The separator of a text source | yes | ; |  |
| `HEADER` | 1: the first row of a workbook's table holds the column names; a text's always does | yes | 0 |  |
| `TARGET` | The target segment's full designation; empty: the project | yes |  |  |
| `SKIPERRORS` | 1: rows that fail are skipped | yes | 1 |  |
| `OVERWRITE` | 1: existing planning objects of the same name are overwritten | yes | 1 |  |
| `UPDATEONLY` | 1: only existing structure segments and planning objects are updated | yes | 0 |  |
| `UPDATETEMPLATES` | 1: segments with a segment template are updated from it afterwards | yes | 0 |  |

## `ImportRibbon`

Import ribbon: Read a ribbon customization from a file and apply it

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `FileName` | The ribbon file; export: ribbon.toml in the projects folder without | yes |  |  |

## `ImportSegmentsTemplate`

Import segment templates: Import segment definitions the project lacks

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `FILENAME` | The segment template file | no |  |  |
| `DESCRIPTION` | Its description (export) | yes |  |  |

## `ImportSettings`

Import settings: Read settings from an exchange file

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `XMLFile` | A file ExportSettings wrote; empty to choose one | yes |  |  |
| `Node` | USER, STATION or COMPANY, or a settings block; a project block without its category; empty for all user, workstation and company settings | yes |  |  |
| `Project` | The open project project settings go to | yes |  |  |
| `Option` | What the file's settings replace | yes | UPDATE | INSERT, UPDATE, OVERWRITE |

## `ImportUserProperties`

Import user-defined properties: Add the user-defined properties of an XML file; same-named ones are kept unless Overwrite

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `XMLFile` | The XML file | no |  |  |
| `Project` | The project, as edit finds it | yes |  |  |
| `Overwrite` | 1: same-named properties take the file's definition (import) | yes | 0 | 0, 1 |

## `InformationPortal`

Information portal: Open the online information site in the browser (ECC-037)

Channels: menus, command line, scripts, ribbon customization.

## `InsertBundleConnectionPoint`

Bundle connection point: Insert a bundle connection point on the selected page

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Symbol` | 11 straight, 12 angle, 13 T-node, 14 double junction, 15 distributor T-node | no |  |  |
| `X` | Insertion point, mm | yes | 0 |  |
| `Y` | Insertion point, mm | yes | 0 |  |
| `Variant` | A to D: turned by 90° each; E to H: the same mirrored | yes | A | A, B, C, D, E, F, G, H |
| `Designation` | The connections inside the bundle, separated by , or / | yes |  |  |

## `InsertDevice`

Insert device: Start inserting a device by its part

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PartNr` | The part number; needed without PropertyIndex | yes |  |  |
| `PartVariant` | The part variant | yes |  |  |
| `ProjectId` | The project to insert into, as edit finds it; empty: the current one | yes |  |  |
| `PropertyIndex` | 1 to 50: the project part at this place of the bill of materials; 0: none, PartNr counts | yes | 0 |  |

## `InsertModelView`

Insert model view: Insert a model view of a layout space into a frame on the selected page

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `LAYOUTSPACE` | The layout space by name | no |  |  |
| `STRUCTURE` | Its structure identifier when the name is ambiguous | yes |  |  |
| `PAGENAME` | The page's full name | no |  |  |
| `X` | Lower left corner, mm | no |  |  |
| `Y` | Lower left corner, mm | no |  |  |
| `DX` | Width, mm | no |  |  |
| `DY` | Height, mm | no |  |  |
| `VIEWNAME` | The view name; empty: the next number | no |  |  |
| `DESCRIPTION` | The view description | yes |  |  |
| `ANGLE` | 0 none, 1 rotated 90 degrees counter-clockwise, 2 clockwise | yes | 0 |  |
| `STYLE` | 0 wire frame, 1 hidden lines, 2 shaded, 3 hidden lines simplified, 4 shaded simplified | yes | 1 |  |
| `VIEWPOINT` | 0 default, 1 below, 2 above, 3 left, 4 right, 5 front, 6 back, 7 SE, 8 SW, 9 NE, 10 NW, or the name | yes | 0 |  |
| `ROOTELEMENTS` | Basic items by their labels or ids, separated by ; or # | yes |  |  |
| `SCALESETTING` | 0 automatic, 1 fit, 2 manual | yes | 0 |  |
| `SCALE` | With SCALESETTING 2: n of 1:n | yes |  |  |
| `VIEWTYPE` | 0 undefined, 1 cabinet, 2 EMI (these three model views), 3 copper unfold, 4 2D drilling view | yes | 0 |  |
| `SELECTIONSCHEME` | The item selection scheme of a model view; empty: the default one | yes |  |  |
| `ITEMLABELING` | The item labeling scheme; empty: off | yes |  |  |
| `DIMENSIONING` | The scheme for automatic dimensioning; empty: off | yes |  |  |
| `OBJECTID` | Returned: the id of the new view | yes |  |  |

## `InsertSymbol`

Insert symbol: Start placing a symbol; one not found opens the symbol selection

Channels: menus, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `SymbolLibName` | The symbol library | no |  |  |
| `SymbolId` | The symbol's number | no |  |  |
| `VariantId` | The variant, 0 for A | yes | 0 |  |

## `InterconnectDevices`

Interconnect devices: Connect the connection points of two devices pairwise by unplaced connections

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Source` | The source device's full DT | no |  |  |
| `Target` | The target device's full DT | no |  |  |
| `SourcePoints` | Connection point designations, separated by semicolons; empty: every free point | yes |  |  |
| `TargetPoints` | Connection point designations, separated by semicolons; empty: every free point | yes |  |  |
| `Cable` | The cable DT; empty: wire connections | yes |  |  |

## `JobServerBrowser`

Job server in the browser: Open the job server's workers, jobs and logs in the browser (ECC-042)

Channels: menus, command line, scripts, ribbon customization.

## `JobServerOpen`

Job server: Show the job server's workers, jobs and logs (ECC-030, ECC-042)

Channels: menus, command line, scripts, ribbon customization.

## `JobWorkerStart`

Start worker: Start the job server worker of the settings (ECC-041)

Channels: menus, command line, scripts, ribbon customization.

## `JobWorkerStop`

Stop worker: Stop the job server worker once its running jobs are done (ECC-041)

Channels: menus, command line, scripts, ribbon customization.

## `NumberFluidItems`

Number item numbers: Number the item numbers of the selected fluid devices tagged after ISO 1219-2, in graphic order

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Start` | The first item number | yes | 1 |  |
| `Increment` | The step between item numbers | yes | 1 |  |

## `OpenWorkspace`

Open workspace: Apply a saved workspace

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Workspacename` | The workspace; CleanWorkspace: the last used without | yes |  |  |
| `Silent` | Accepted: no dialog is shown anyway | yes | 0 |  |

## `PartSelection`

Part selection: Let the user choose parts of the parts database and hand them to an action

Channels: menus, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Action` | The action run after the choice, with the call's other parameters and Count, PartNumber1, Variant1, PartType1, PartNumber2, …; Count is 0 when the user cancels | no |  |  |
| `SingleSelection` | 0: several parts may be chosen | yes | 1 | 0, 1 |

## `PlacePartsOnPanel`

Place on mounting panel: Place parts on the selected panel layout page's mounting panel, each next one abutting the previous

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Parts` | The parts, number[/variant]=DT, separated by semicolons | no |  |  |
| `X` | Where the first part's handle goes, mm | yes | 0 |  |
| `Y` | Where the first part's handle goes, mm | yes | 0 |  |
| `Direction` | horizontal or vertical; empty: the 2D panel layout setting | yes |  |  |

## `Preview`

Preview: Open or close the graphical preview, on a page or a macro

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `PAGENAME` | The page shown | yes |  |  |
| `MACRONAME` | The window or page macro shown instead: a file, by name or below the macros folder | yes |  |  |
| `SHOW` | 1 open, 0 close | yes | 1 |  |

## `ProjectAction`

Project action: Run an action for a project, then close the project

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The project file, with its full path | no |  |  |
| `Action` | The action to run; its parameters follow as further parameters | no |  |  |
| `NOCLOSE` | 1 keeps the project open afterwards | yes | 0 | 0, 1 |
| `OpenMode` | How the project is opened | yes | STANDARD | STANDARD, READONLY, EXCLUSIVE |

## `ProjectOpen`

Open project: Open a project in an open mode

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The project file, with its full path | no |  |  |
| `OpenMode` | How the project is opened | yes | STANDARD | STANDARD, READONLY, EXCLUSIVE |

## `RaiseEvent`

Raise event: Run the handlers loaded scripts and plug-ins have for an event of their own

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Name` | The event's name; not one of the program's own events | no |  |  |

## `RedrawEditor`

Redraw editor: Rebuild the graphical editor's image from the project data

Channels: menus, command line, scripts.

## `RegisterAddon`

Register add-on: Register an add-on: the plug-ins and scripts its descriptor lists are loaded

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `path` | The add-on folder | yes |  |  |
| `installFile` | The add-on's descriptor file | yes |  |  |

## `RegisterModule`

Register module: Load or unload a plugin

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `register` | The plugin file to load; relative to the working folder | yes |  |  |
| `unregister` | The plugin to unload, by name or file title | yes |  |  |
| `unregisterInternal` | The plugin to unload even when its unregister callback fails | yes |  |  |

## `RegisterPropertyEditor`

Register property editor: Let an action edit a property from a button in the property grids

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PropertyId` | The property's key | yes |  |  |
| `PropertyIndex` | Its index; empty: every index | yes |  |  |
| `PropertyName` | A user-defined property's identifying name, instead of PropertyId | yes |  |  |
| `ActionName` | The action that edits it (registering) | yes |  |  |
| `AllowInCellEditing` | 1: the value is also typed in the grid | yes | 0 | 0, 1 |
| `Register` | 1 registers, 0 removes | yes | 1 | 0, 1 |

## `RegisterScript`

Register script: Load a script: its actions, menu items and event handlers stay until it is unloaded

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ScriptFile` | The script file, with its full path | no |  |  |
| `RegisterAgain` | 1 replaces a loaded script of the same name | yes | 0 | 0, 1 |

## `RemoveRepresentationType`

Remove representation type: Copy macro files without their variants of a representation type; result is how many were written

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `RepresentationType` | The type by name: Multi-line, Single-line, Overview, Panel layout, … | no |  |  |
| `Source` | The macro files, * and ? allowed; without a folder those of the macros folder | no |  |  |
| `Destination` | The folder the copies go to | no |  |  |

## `RemoveRevisionData`

Remove revision data: Delete the revision markers and data that property comparison and completing pages left

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `MARKERS` | 1 deletes the revision markers | yes | 1 | 0, 1 |
| `DATA` | 1 deletes the pages' revision data and draft marks | yes | 1 | 0, 1 |
| `USESELECTION` | 1 only on the selected pages, 0 in the whole project | yes | 0 | 0, 1 |

## `RemoveSuperfluousNetPoints`

Remove superfluous net definition points: Delete the net definition points without a name or daisy chains, their data going to connection definition points; result is how many went

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `Quiet` | Accepted: no message is shown anyway | yes | 0 | 0, 1 |

## `RemoveUnusedUserProperties`

Remove unused user-defined properties: Delete the user-defined properties no object uses from the project or the parts database; result is how many

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `SOURCE` | Whose definitions | yes | PROJECT | PROJECT, PARTSDATABASE |

## `Renumber`

Renumber: Number devices, pages, terminals, cables or connections

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | DEVICES, PAGES, TERMINALS, CABLES or CONNECTIONS | no |  |  |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `USESELECTION` | 1 numbers the selection only | yes | 0 | 0, 1 |
| `CONFIGSCHEME` | DEVICES, TERMINALS, CABLES, CONNECTIONS: the numbering scheme | yes |  |  |
| `STARTVALUE` | DEVICES, PAGES, TERMINALS, CABLES: the first number | yes | 1 |  |
| `STEPVALUE` | DEVICES, PAGES, TERMINALS, CABLES: the step | yes | 1 |  |
| `PAGENAME` | PAGES: a page; PAGENAME1, … for several | yes |  |  |
| `KEEPINTERVAL` | PAGES: 1 keeps the spacing between the pages | yes | 0 | 0, 1 |
| `KEEPTEXT` | PAGES: 1 keeps the letters of page names | yes | 0 | 0, 1 |
| `STRUCTUREORIENTED` | PAGES: 1 counts per structure identifier | yes | 0 | 0, 1 |
| `SUBPAGES` | PAGES: 0 keeps subpages, 1 names them anew under each main page, 2 makes them main pages | yes | 0 | 0, 1, 2 |
| `IDENTIFIER` | DEVICES: every device of this identifier (X*) | yes |  |  |
| `POSTNUMERATE` | 1 numbers only what is flagged ?: DEVICES (default 0), TERMINALS (default 1) | yes |  | 0, 1 |
| `ALSONUMERATEDBYPLC` | DEVICES, TERMINALS: 1 also those numbered by PLC | yes | 0 | 0, 1 |
| `KEEPEXISTING` | CABLES: 1 numbers only new cables (?) | yes | 0 | 0, 1 |
| `KEEPIDENTIFIER` | CABLES: 1 keeps the identifiers | yes | 0 | 0, 1 |
| `FILTERSCHEME` | DEVICES: the function filter; the one in use when left out | yes |  |  |
| `NUMERATECABLES` | DEVICES: 1 also renames the cables named after their source and target | yes | 0 | 0, 1 |
| `PERMITSORTCHANGE` | TERMINALS: 1 lets the sorting change | yes | 0 | 0, 1 |
| `FILLGAPS` | TERMINALS: 1 uses the free numbers first | yes | 0 | 0, 1 |
| `PREFIX` | TERMINALS: a text before the number; 0 for none | yes | 0 |  |
| `SUFFIX` | TERMINALS: a text after the number; 0 for none | yes | 0 |  |
| `SEQUENCE` | TERMINALS: 0 like the sorting, 1 page-based, 2 cable-based, 3 level-based | yes | 0 | 0, 1, 2, 3 |
| `EXTENT` | TERMINALS with USESELECTION: 0 the selected ones, 1 all of their strips | yes | 1 | 0, 1 |
| `POTENTIAL_N` | TERMINALS: N terminals 0 stay, 1 stay but count, 2 are numbered | yes | 2 | 0, 1, 2 |
| `POTENTIAL_PE` | TERMINALS: PE terminals 0 stay, 1 stay but count, 2 are numbered | yes | 0 | 0, 1, 2 |
| `POTENTIAL_SH` | TERMINALS: SH terminals 0 stay, 1 stay but count, 2 are numbered | yes | 2 | 0, 1, 2 |
| `MULTIPLETERMINALS` | TERMINALS: equal designations 0 stay, 1 get one number, 2 are numbered singly | yes | 2 | 0, 1, 2 |
| `KEEPALPHA` | TERMINALS: designations with letters 0 stay, 1 keep the letters, 2 are overwritten | yes | 2 | 0, 1, 2 |
| `GROUP_1` | CONNECTIONS: the format group, from 1, STARTVALUE_1 and STEPVALUE_1 are for; GROUP_2, … | yes | 1 |  |
| `STARTVALUE_1` | CONNECTIONS: the group's first number; STARTVALUE_2, … | yes | 1 |  |
| `STEPVALUE_1` | CONNECTIONS: the group's step; STEPVALUE_2, … | yes | 1 |  |
| `OVERWRITE` | CONNECTIONS: 0 overwrites all designations, 1 all but manual ones, 2 none | yes | 0 | 0, 1, 2 |
| `AVOIDIDENTICALDESIGNATIONS` | CONNECTIONS: no designation twice in 0 the project, 1 the selection, 2 anywhere allowed, 3 a counter's reset range | yes | 0 | 0, 1, 2, 3 |
| `VISIBILITY` | CONNECTIONS: 0 all visible, 1 unchanged, 2 once per page and range | yes | 1 | 0, 1, 2 |
| `MARKASMANUAL` | CONNECTIONS: 1 marks the designations as set by hand | yes | 0 | 0, 1 |

## `SaveWorkspace`

Save workspace: Save the window layout as a workspace

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Workspacename` | The workspace; CleanWorkspace: the last used without | yes |  |  |
| `Silent` | Accepted: no dialog is shown anyway | yes | 0 |  |

## `SetFluidCircuit`

Set circuit number: Give the selected fluid devices tagged after ISO 1219-2 one circuit number

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Circuit` | The circuit number | no |  |  |

## `SetPageProperty`

Set page property: Set a property of every selected page

Channels: menus, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PropertyId` | The property's key, e.g. function_text | yes |  |  |
| `PropertyIdentName` | A user-defined property's identifying name (instead of PropertyId) | yes |  |  |
| `PropertyIndex` | The index of a multi-valued property | yes | 0 |  |
| `PropertyValue` | The new value, as the property grid takes it | no |  |  |

## `SetPartsDataSource`

Set parts data source: Switch the parts database to a file or an SQL Server database

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `DataSourceType` | 0 a parts database file, 1 an SQL Server, 3 a cloud parts database | yes | 0 | 0, 1, 3 |
| `DataBaseFileName` | The parts database file (type 0) | yes |  |  |
| `SqlServer` | The server: host, host,port, host\instance or host\instance,port | yes |  |  |
| `SqlCatalog` | The database | yes |  |  |
| `SqlUserName` | The user of a server login | yes |  |  |
| `SqlPassword` | The password of a server login, kept for the session | yes |  |  |
| `SqlLogin` | 0 the operating system's login, 1 a server login | yes | 0 | 0, 1 |
| `SqlFullName` | A connection string; server login only, instead of the single parameters | yes |  |  |
| `ContainerName` | The cloud parts database's name (type 3) | yes |  |  |
| `ContainerId` | The cloud parts database's id (type 3) | yes |  |  |

## `SetPlaceholderValue`

Set placeholder value: Select a value set of a placeholder object, or plan placeholder values at a segment

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ObjectId` | The placeholder object's or segment's identifier, or the segment's full designation | no |  |  |
| `Placeholder` | For a segment: the placeholder object of its macro, by name | yes |  |  |
| `ValueSet` | The value set to select | yes |  |  |
| `Variable` | For a segment without a value set: the variable to set | yes |  |  |
| `Value` | The variable's value | yes |  |  |

## `SetProjectLanguage`

Set project language: Set the project's display, monolingual and source languages

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `DISPLAY` | The display languages, separated by ; | yes |  |  |
| `VARIABLE` | The language of monolingual texts: a code, or nn_nn for display language nn | yes |  |  |
| `SOURCE` | The source language | yes |  |  |

## `SetProjectProperty`

Set project property: Set a property of the current project

Channels: menus, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PropertyId` | The property's key, e.g. function_text | yes |  |  |
| `PropertyIdentName` | A user-defined property's identifying name (instead of PropertyId) | yes |  |  |
| `PropertyIndex` | The index of a multi-valued property | yes | 0 |  |
| `PropertyValue` | The new value, as the property grid takes it | no |  |  |

## `SetProjectSetting`

Set project setting: Set a setting of the current or a named open project

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The project; empty for the current one | yes |  |  |
| `set` | The setting's path without the project prefix, e.g. numbering.online.new_mode | no |  |  |
| `Index` | The value's index in an indexed setting | yes | 0 |  |
| `value` | The new value, as text | no |  |  |

## `SetProperty`

Set component property: Set a property of every object selected in the graphical editor

Channels: menus, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PropertyId` | The property's key, e.g. function_text | yes |  |  |
| `PropertyIdentName` | A user-defined property's identifying name (instead of PropertyId) | yes |  |  |
| `PropertyIndex` | The index of a multi-valued property | yes | 0 |  |
| `PropertyValue` | The new value, as the property grid takes it | no |  |  |

## `SetReportForm`

Set report form: Set whether the project's reports of a type update with a form of their own; result is how many reports

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `REPORTTYPE` | The report type's key, such as parts_list | no |  |  |
| `USEFORM` | 1 the reports update with their own form, 0 with the output settings' | yes | 1 | 0, 1 |
| `FORM` | Their own form; as it is without | yes |  |  |

## `SetSetting`

Define setting: Set a user, workstation or company setting

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `set` | The setting's path, e.g. user.gui.language | no |  |  |
| `Index` | The value's index in an indexed setting | yes | 0 |  |
| `value` | The new value, as text | no |  |  |

## `SetSubordinateTemplates`

Set subordinate segment templates: Give a segment template the segment templates below it

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Name` | The segment template by name | no |  |  |
| `Templates` | The names of its subordinate templates in their order, separated by semicolons | yes |  |  |

## `StartInteraction`

Start interaction: Start an interactive command by its name with preset values

Channels: menus, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Name` | The interaction's action id: insert.macro, FormatText, …; /PARAM:value may follow. Its parameters are also taken from the call | no |  |  |

## `SwitchProjectType`

Switch project type: Make the project a schematic or a macro project

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `PROJECTTYPE` | 1 a schematic project, 2 a macro project; the other type without | yes |  |  |

## `Topology`

Topology: Route the project's topology connections, or create topology functions

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | RouteConnections or CreateFunctions | yes | RouteConnections | RouteConnections, CreateFunctions |
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |

## `UniteNetPoints`

Unite net definition points: Leave each net one net definition point holding all of its net-based connections; result is how many went

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `Quiet` | Accepted: no message is shown anyway | yes | 0 | 0, 1 |

## `UnregisterAddon`

Unregister add-on: Unregister an add-on: its plug-ins and scripts are unloaded

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `path` | The add-on folder | yes |  |  |
| `installFile` | The add-on's descriptor file | yes |  |  |

## `UnregisterScript`

Unregister script: Unload a script: its actions go and it is no longer loaded at start

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ScriptFile` | The script file, with its full path | no |  |  |

## `UpdateDetailEngineering`

Update detailed planning: Transfer changed pre-planning data to the linked functions of every segment

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `PLACEMACROS` | 1: place the planning objects' macros again | yes | 0 |  |
| `DEVICETAGS` | 1: write structure identifiers and DTs into functions | yes | 0 |  |
| `PLACEHOLDERS` | 1: update placeholder value sets | yes | 0 |  |
| `PIPING` | 1: write pipe class and substance to pipings | yes | 0 |  |
| `PARTS` | 1: synchronise the segments' parts to their main functions | yes | 0 |  |

## `UpdateMacros`

Update macros: Update placed macros from their files; result is how many

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ProjectName` | The project, as edit finds it, whose placed macros are all updated; without, those selected in the editor, or all of the open project when none is | yes |  |  |
| `AutoAssignLastUsedRecord` | 1 gives placeholders the value set last selected on them again, 0 does not; as the project's update settings say without | yes |  | , 0, 1 |

## `UpdateModelViews`

Update model views: Update the unfrozen model views of the selected pages or the project from their layout spaces; result is how many changed

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `COMPLETEPROJECT` | 1 the views of every page; 0 (default) those of the selected pages | yes | 0 | 0, 1 |

## `UpdateSegmentsFilling`

Update fill capacities: Compute the fill capacity of every manual routing path

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |

## `UpdatesOpen`

Updates and add-ons: Download new versions, tools and add-ons, and see what this version works with (UI-002)

Channels: menus, command line, scripts, ribbon customization.

## `UpgradeProjects`

Upgrade projects: Bring projects to the current database schema, each backed up first

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | One project file | yes |  |  |
| `Folder` | Every project below this folder | yes |  |  |
| `NoBackup` | 1 makes no backup first | yes | 0 | 0, 1 |
| `UpgradeWriteProtectedProjects` | 1 also upgrades completed projects and those whose project file is read-only | yes | 0 | 0, 1 |
| `UpdateConnections` | 1 updates the connections of each project upgraded | yes | 0 | 0, 1 |

## `app.backstage`

File: Project and program commands: new, open, close, delete, settings, help

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+D.

## `app.exit`

Exit: Close Seized Schematic

Channels: menus, command line, scripts, ribbon customization.

## `backup`

Back up: Back up a project into an archive

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | PROJECT or MASTERDATA | no |  | PROJECT, MASTERDATA |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `ARCHIVENAME` | The backup's file name, without a path | yes |  |  |
| `DESTINATIONPATH` | The backup directory | yes |  |  |
| `COMMENT` | The backup's description | yes |  |  |
| `AUTOCOPYREFDATA` | 1 copies referenced files into the project first | yes | 0 | 0, 1 |
| `BACKUPMETHOD` | BACKUP, SOURCEOUT (filed off) or ARCHIVE | yes | BACKUP | BACKUP, SOURCEOUT, ARCHIVE |

## `changelayer`

Change layer: Change the properties of layers

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `LAYER` | The layer by name; LAYER1, LAYER2, … with the same numbers on what follows | no |  |  |
| `VISIBLE` | 1 shows the layer | yes | 1 | 0, 1 |
| `PRINTED` | 1 prints the layer | yes | 1 | 0, 1 |
| `TEXTHEIGHT` | The layer's font size (mm) | yes |  |  |
| `COLORID` | The layer's colour number | yes |  |  |

## `check`

Check: Check the project, pages, layout spaces or parts through a check scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | PROJECT, PAGES, INSTALLATIONSPACE, ONLYCOMPLETED or PARTS | no |  |  |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `VERIFICATIONSCHEME` | The check scheme; the one in use without | yes |  |  |
| `PAGENAME` | PAGES: a page; PAGENAME1, … for several | yes |  |  |
| `USEPAGEFILTER` | PAGES: the pages the page filter lets through | yes | 0 | 0, 1 |
| `INSTALLATIONSPACENAME` | INSTALLATIONSPACE: a layout space; INSTALLATIONSPACENAME1, … for several; every one without | yes |  |  |
| `STRUCTURE` | INSTALLATIONSPACE: a structure identifier of the layout space of the same number | yes |  |  |

## `compress`

Compress: Compress the project through a scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `CONFIGSCHEME` | The compression scheme; the one used last without | yes |  |  |

## `config.abort_on_error`

Abort on error: Stop the rest of a command chain when a command before failed

Channels: menus, command line, scripts, ribbon customization.

## `config.clear_values`

Clear values: Remove the parameter values of a structure (ECU-063)

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Root` | The project or component, by absolute name | no |  |  |

## `config.compare_reference`

Compare with reference solution: List in the message log what the model lacks (+), has besides (-) and has different (!) from a reference solution (ECT-009)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `File` | The reference solution's model exchange file | no |  |  |
| `Assemblies` | The libraries and projects to compare, comma-separated; none: every one in the file | yes |  |  |

## `config.copy_files`

Copy files: Copy files or folders to a target (ECU-064)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Sources` | The files or folders, comma-separated | no |  |  |
| `Destination` | The target file or folder | no |  |  |
| `Overwrite` | Replace an existing target without asking (true or false) | yes | false |  |

## `config.create_instance`

Create instance: Create a component of a class under a parent (ECU-065)

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Class` | The class, by absolute name | no |  |  |
| `Parent` | The parent component or project, by absolute name | no |  |  |
| `Name` | The new component's name; a taken one is numbered | no |  |  |
| `InstantiateExtensions` | Fill its extension points | yes | false |  |
| `Placeholder` | The parent's placeholder it goes into | yes |  |  |

## `config.create_project_from_changes`

Create project from project changes: Create a new project from a project-change file (ECU-068)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `File` | The project-change file holding one project | no |  |  |
| `Name` | The new project's name | no |  |  |

## `config.edit_resource`

Edit resource: Open a component's resource in the editor of its file type (ECM-010, ECM-046)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Component` | The component whose resource is edited, by absolute name | no |  |  |

## `config.export_model`

Export model data: Export libraries and projects to a model exchange file (ECU-066)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `FileName` | The model exchange file to write | no |  |  |
| `Assemblies` | The libraries and projects to export, comma-separated; none: every one | yes |  |  |
| `Exclude` | The units to leave out, by absolute name, comma-separated | yes |  |  |

## `config.export_model_variables`

Export model variables: Write every variable of the model to a model variables file (ECA-033)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `FileName` | The model variables file (.mdv) | no |  |  |

## `config.export_problem_report`

Export problem report: Pack the model and a problem description for support (ECU-070)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Description` | How to reproduce the problem | yes |  |  |
| `Priority` | low, medium or high | yes | low |  |
| `IncludeModel` | true: the model file goes into the archive | yes | true |  |
| `IncludeResources` | true: the files of the global resource path go into it | yes | true |  |
| `IncludePlugins` | true: the plug-ins go into it | yes | true |  |
| `IncludeQueries` | true: the recorded database queries go into it | yes | true |  |
| `SendViaEmail` | true: a mail draft to support is opened | yes | false |  |
| `Folder` | Where the archive is written; none: the model's folder | yes |  |  |

## `config.export_project_changes`

Export project changes: Export a project's components and values to a project-change file (ECU-067)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, by name | no |  |  |
| `FileName` | The project-change file to write | no |  |  |
| `WithExtensions` | Include the components on extension points (true or false) | yes | true |  |

## `config.generate`

Generate schematic: Generate the schematic of a configurator project as a new project

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, by name | no |  |  |
| `Folder` | The folder of the new project | no |  |  |
| `Name` | The new project's name | no |  |  |

## `config.generate_and_open`

Generate and open component: A schematic of only a component's page, opened (ECU-057)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Component` | The page or fragment component, by absolute name | no |  |  |

## `config.generate_and_open_pages`

Generate and open pages: The listed pages generated into the schematic, replacing them, opened (ECU-058)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Components` | Page and fragment components, by absolute name, comma-separated | no |  |  |

## `config.generate_code`

Generate schematic code: Generate the pages of a page or fragment component (ECU-050)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Component` | The page or fragment component, by absolute name | no |  |  |

## `config.generate_from_typical`

Generate project from typical definition: The legacy typical-definition file is refused (ECU-052)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `File` | The typical-definition file | no |  |  |

## `config.generate_instructions`

Generate instruction file and macros: The schematic's pages and fragments with their macros into a folder (ECU-056)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The project, or one of its components | no |  |  |
| `Target` | The folder; the temporary EcExport folder when empty | yes |  |  |

## `config.generate_layout3d`

Generate layout spaces: Generate the project's layout spaces into its schematic and export them (ECM-055)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, by name | no |  |  |

## `config.generate_macro_archive`

Generate macro and parts archive: A one-page schematic as a macro packed with its part description (ECU-055)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The project, or one of its components | no |  |  |
| `Target` | The folder, below the project's output folder or absolute | yes | archives |  |

## `config.generate_pages`

Generate schematic pages: Generate only the listed pages and fragments' pages (ECU-051)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Components` | Page and fragment components, by absolute name, comma-separated | no |  |  |

## `config.generate_parts_archive`

Generate parts archive: Pack the part description and image into an archive (ECU-054)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The project, or one of its components | no |  |  |
| `Target` | The folder, below the project's output folder or absolute | yes | archives |  |
| `PartXml` | The part description file (the schematic's parameter when empty) | yes |  |  |
| `Picture` | The part image (the schematic's parameter when empty) | yes |  |  |
| `CompanyCode` | The company code (the schematic's parameter when empty) | yes |  |  |

## `config.generate_project`

Generate electrical project: Generate a project's schematic into its output folder (ECU-051)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, or one of its components, by name | no |  |  |

## `config.generate_structure`

Generate schematic structure: Arrange a project's schematic, pages and fragments (ECU-053)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, or one of its components, by name | no |  |  |

## `config.import_csv`

Import CSV file: Import a CSV file through a stylesheet, a schema or a built-in scheme (ECU-071)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Scheme` | A stylesheet (.xsl), a schema file, or KeyValue[:map parameter], Parameter, Typed | no |  |  |
| `Template` | An IMX template with an <importFragment/> the import fills | yes |  |  |
| `File` | The CSV file | no |  |  |
| `Delimiter` | The separator | yes | ; |  |
| `Into` | Import below this project or component, by absolute name | yes |  |  |
| `Project` | Create or overwrite this project instead of the file's | yes |  |  |
| `Header` | For a built-in scheme: the number of header rows, or the text of the cell ending the header | yes |  |  |

## `config.import_excel`

Import Excel file: Import a workbook through a schema, a stylesheet or a built-in scheme (ECU-073)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Scheme` | A stylesheet (.xsl), a schema file, or KeyValue[:map parameter], Parameter, Typed | no |  |  |
| `Template` | An IMX template with an <importFragment/> the import fills | yes |  |  |
| `File` | The workbook (.xls, .xlsx, .xlsm) | no |  |  |
| `Into` | Import below this project or component, by absolute name | yes |  |  |
| `Project` | Create or overwrite this project instead of the file's | yes |  |  |
| `Header` | For a built-in scheme: the number of header rows, or the text of the cell ending the header | yes |  |  |

## `config.import_imx`

Import IMX file: Create or change configurator projects from an IMX file (ECU-074)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `File` | The IMX file | no |  |  |
| `Project` | Create or overwrite this project instead of the file's | yes |  |  |
| `Into` | Import below this project or component, by absolute name | yes |  |  |

## `config.import_imx_with_template`

Import IMX with template: Import an IMX fragment into a template's insertion point (ECU-074)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Template` | The IMX template with an <importFragment/> | no |  |  |
| `File` | The IMX fragment filling it | no |  |  |
| `Project` | Create or overwrite this project instead of the file's | yes |  |  |
| `Into` | Import below this project or component, by absolute name | yes |  |  |

## `config.import_json`

Import JSON file: Load a JSON file into a map parameter of a component (ECU-082)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `File` | The JSON file | no |  |  |
| `Component` | The component, by absolute name | no |  |  |
| `Parameter` | The map parameter (the settings' when empty) | yes |  |  |

## `config.import_libraries`

Import libraries: Add libraries to a project's imports and save the model (ECT-028)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Root` | The project, or a component in it, by absolute name | no |  |  |
| `Libraries` | The libraries to import, comma-separated | no |  |  |

## `config.import_model`

Import model file: Import a model exchange file forcefully, overwriting what it holds (ECU-069)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `File` | The model exchange file to import | no |  |  |
| `Into` | The project or library to import, by name; none: everything in the file | yes |  |  |

## `config.import_model_variables`

Import model variables: Overwrite every variable of the model from a model variables file and save (ECA-033)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `FileName` | The model variables file (.mdv) | no |  |  |

## `config.import_project_changes`

Import project changes: Import every project of a project-change file (ECU-068)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `File` | The project-change file to import | no |  |  |
| `UpdateExisting` | Update projects that exist already (true or false) | yes | false |  |

## `config.import_xml`

Import XML file: Import an XML file through a stylesheet (ECU-072)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Scheme` | The stylesheet (.xsl) | no |  |  |
| `Template` | An IMX template with an <importFragment/> the import fills | yes |  |  |
| `File` | The XML file | no |  |  |
| `Into` | Import below this project or component, by absolute name | yes |  |  |
| `Project` | Create or overwrite this project instead of the file's | yes |  |  |

## `config.io_overwrite`

Overwrite IO: Assign every address and connection anew, over formulas too (ECC-018)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, by name | no |  |  |

## `config.io_regenerate`

Regenerate IO: Reset, then update the addresses and connections (ECC-018)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, by name | no |  |  |

## `config.io_reset`

Reset IO: Remove the addresses and connections not given by formulas (ECC-018)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, by name | no |  |  |

## `config.io_update`

Update IO: Assign the missing addresses and connections, keeping the others (ECC-018)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, by name | no |  |  |

## `config.model_variables`

Model variables: Edit, export and import the model's variables (ECA-033)

Channels: menus, command line, scripts, ribbon customization.

## `config.new_project`

New configurator project: Create a project with libraries and instances (ECU-077)

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Name` | The project's name | no |  |  |
| `Libraries` | The libraries it imports, comma-separated | yes |  |  |
| `Components` | Classes to instantiate on its root, comma-separated | yes |  |  |

## `config.open`

Open configuration object: Select an object by name; a class opens in the component editor (ECM-029)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Name` | The object, by absolute name or relative to the selection; #Page:<id> appended opens that form page | no |  |  |

## `config.open_component`

Open component in configurator: Open the component the selected generated object or its page came from (ECM-046)

Channels: menus, command line, scripts, ribbon customization.

## `config.open_popup`

Open form pop-up: Open a message, file selection or content-area pop-up of a component's form UI

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Component` | The project component, by absolute name | no |  |  |
| `Popup` | The pop-up's id in the component's form UI | no |  |  |

## `config.open_resource`

Open project file: Open a file created in the project (ECU-078)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The project, by absolute name | yes |  |  |
| `Path` | The file, relative to the model's folder | no |  |  |

## `config.open_schematic`

Open electrical project: Open a project's generated schematic (ECU-059, ECU-060)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, or one of its components, by name | no |  |  |

## `config.progress`

Report progress: Report how far the running action is, for the form progress bars

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Percent` | How far the action is, 0 to 100 | no |  |  |

## `config.remove_extensions`

Remove extensions: Remove the components on the extension points below a component (ECU-076)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Root` | The project or component, by absolute name | no |  |  |

## `config.remove_libraries`

Remove libraries: Remove libraries from a project's imports (ECU-075)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Root` | The project, or a component in it, by absolute name | no |  |  |
| `Libraries` | The libraries, comma-separated | no |  |  |

## `config.remove_libraries_and_extensions`

Remove libraries and extensions: Remove what extension points inserted from libraries, then the libraries (ECU-075)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Root` | The project, or a component in it, by absolute name | no |  |  |
| `Libraries` | The libraries, comma-separated | no |  |  |

## `config.run_external_script`

Run script file: Run a script file's @start function and return when it is done (ECU-048)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `ScriptFile` | The script file | no |  |  |

## `config.save`

Save model: Save the configurator model (ECU-079)

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Object` | The object whose changes are saved, by absolute name; none: all | yes |  |  |

## `config.send_mail`

Send mail: Send an HTML mail with attachments through the mail relay (ECU-080)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `From` | The sender's address | no |  |  |
| `To` | Recipients, comma-separated | yes |  |  |
| `Cc` | Copy recipients, comma-separated | yes |  |  |
| `Bcc` | Blind copy recipients, comma-separated | yes |  |  |
| `Subject` | The subject | yes |  |  |
| `HtmlContent` | The HTML content | yes |  |  |
| `Username` | A user name for the relay | yes |  |  |
| `Password` | A password for the relay; prefer the relay's own authentication | yes |  |  |
| `Attachments` | Absolute file paths, comma-separated; a missing file sends nothing | yes |  |  |

## `config.set_value`

Set parameter value: Set a parameter of a configurator project component

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Component` | The project component, by absolute name | no |  |  |
| `Parameter` | The parameter's name | no |  |  |
| `Value` | The value, written as a literal of the parameter's type | no |  |  |

## `config.start_cache`

Start formula cache: Keep formula results for faster recalculation (ECU-083)

Channels: menus, command line, scripts.

## `config.stop_cache`

Stop formula cache: Drop the kept formula results, so formulas see changed data (ECU-083)

Channels: menus, command line, scripts.

## `config.update_extensions`

Update extension points: Fill the extension points below a component (ECU-076)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Root` | The project or component, by absolute name | no |  |  |
| `AllLevels` | Also update the extension points of the components placed (true or false) | yes | false |  |

## `config.update_pages`

Update schematic pages: Generate the listed pages again, leaving the others (ECU-061, ECM-048)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Components` | Page and fragment components, by absolute name, comma-separated | no |  |  |

## `config.update_variants`

Update variants: Apply the disablers to a project with the explicit variant update (ECU-084)

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The project, by name | no |  |  |

## `config.write_json`

Write JSON into a parameter: Write a job's JSON into a Map or List parameter (ECU-081)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Json` | The JSON, as text (a job's `trigger.json`) | no |  |  |
| `Component` | The component, by absolute name; none: the model's one top-level component | yes |  |  |
| `Parameter` | The parameter; none: the one the model variable names | yes |  |  |

## `config.write_tutorial`

Write the tutorial files: Write the configurator's tutorial into a folder: models, import files, job definitions and finished libraries (ECT-009)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Folder` | A new or empty folder | no |  |  |

## `config.zip`

Zip files: Pack a file or folder into a ZIP (ECU-085)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Context` | The component whose project folder a relative target lies in | yes |  |  |
| `Source` | The file or folder; a trailing slash zips a folder's contents only | no |  |  |
| `Target` | The archive's name, without .zip | no |  |  |

## `configurator.navigate`

Navigate to configuration object: Open the configurator at a configuration object given by its id (API-054)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Id` | The configuration object's id, as the model shows it | no |  |  |

## `configurator.new_component`

New component: Create a mechatronic component in the selected library or unit and open its editor

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+E Alt+M.

## `configurator.new_parameter`

New parameter: Create a parameter in the selected library or unit

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+E Alt+P.

## `configurator.new_unit`

New unit: Create a unit in the selected library or unit

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+E Alt+U.

## `configurator.show_analysis`

Analysis: Show the configurator's analysis

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+Shift+Q A.

## `configurator.show_libraries`

Library catalog: Show the configurator's library catalog

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+Shift+Q B.

## `configurator.show_log`

Message log: Show the configurator's messages and errors

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+Shift+Q L.

## `configurator.show_projects`

Project catalog: Show the configurator's project catalog

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+Shift+Q P.

## `configurator.show_properties`

Configurator properties: Show the values and variables of what is selected in the configurator

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+Shift+Q V.

## `configurator.show_search`

Configurator search: Show the configurator's search

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+Shift+Q S.

## `configurator.show_team_work`

Team work: Show the configurator's import, export and comparison

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+Shift+Q T.

## `configurator.workbench`

Configurator: Open the configurator workbench with its model

Channels: menus, command line, scripts, ribbon customization.

## `customizing.get_parts_data`

Get parts data: Read the filtered parts into the parts mapping file and the map parameter (ECU-049)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Component` | The component, by absolute name | no |  |  |

## `customizing.sync_parts_xml_to_db`

Synchronize parts data to the database: Write the parts mapping file into the parts data source (ECU-049)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Component` | The component, by absolute name | no |  |  |

## `data.align_connection_designations`

Align and format…: Put the connection definition points of the selection back where the numbering scheme places them

Channels: menus, command line, scripts, ribbon customization.

## `data.cables`

Cables: Open the cable navigator

Channels: menus, command line, scripts, ribbon customization.

## `data.cloud`

Data management…: Connect to the data management server and show its folders

Channels: menus, command line, scripts, ribbon customization.

## `data.cloud_delete_local`

Delete local cloud data…: Delete the local copies of cloud parts databases and cloud master data

Channels: menus, command line, scripts, ribbon customization.

## `data.cloud_master_data`

Synchronize cloud master data…: Compare the master data of the directory scheme in force with its cloud scheme and transfer items

Channels: menus, command line, scripts, ribbon customization.

## `data.compare_projects`

Compare projects…: Compare the project's properties with a reference project

Channels: menus, command line, scripts, ribbon customization.

## `data.comparison_results`

Comparison results: The differences of the last property comparison

Channels: menus, command line, scripts, ribbon customization.

## `data.configure_hose_lines`

Configure hose lines: Configure the selected hose lines, or all, after DIN 20066: identification and type code

Channels: menus, command line, scripts, ribbon customization.

## `data.connection_tables`

Connection colours and cross-sections: Edit the project's table of connection colours and its cross-sections

Channels: menus, command line, scripts, ribbon customization.

## `data.connections_navigator`

Connections: Open the connections navigator

Channels: menus, command line, scripts, ribbon customization.

## `data.correct_main_functions`

Correct main functions…: Leave every device one main function

Channels: menus, command line, scripts, ribbon customization.

## `data.dashboard`

Cloud dashboard…: Sign in to the online services, open those of the organization and see what is new

Channels: menus, command line, scripts, ribbon customization.

## `data.delete_connection_designations`

Delete connection designations…: Delete the connection designations, or the empty definition points, of the selection

Channels: menus, command line, scripts, ribbon customization.

## `data.designate_connections`

Designate connections…: Number the connections of the selection, with a preview

Channels: menus, command line, scripts, ribbon customization.

## `data.device_selection`

Device selection…: Choose parts for the selected devices by their functions

Channels: menus, command line, scripts, ribbon customization.

## `data.devices`

Devices: Open the device navigator

Channels: menus, command line, scripts, ribbon customization.

## `data.exchange_devices`

Exchange DTs: Give each of two devices the other's DT

Channels: menus, command line, scripts, ribbon customization.

## `data.external_edit`

Edit externally…: Export the selected project data for editing in another program, and read it back

Channels: menus, command line, scripts, ribbon customization.

## `data.external_import`

Import externally edited data…: Read a file exported for external editing back into the project

Channels: menus, command line, scripts, ribbon customization.

## `data.function_list_properties`

Function list properties: Add the properties of the VDI 3814 function list and of the BACnet object list to the segments of the project

Channels: menus, command line, scripts.

## `data.harness_navigator`

Wire harnesses: Open the wire harness navigator: wire harnesses and cable units with their parts and components

Channels: menus, command line, scripts, ribbon customization.

## `data.interconnect_devices`

Interconnect devices: Generate unplaced connections between the connection points of two devices

Channels: menus, command line, scripts, ribbon customization.

## `data.interruption_points`

Interruption points: Open the interruption points navigator

Channels: menus, command line, scripts, ribbon customization.

## `data.layout_spaces_navigator`

Layout spaces: Open the layout space navigator: the project's 3D layout spaces

Channels: menus, command line, scripts, ribbon customization.

## `data.macro_navigator`

Macros: Open the macro navigator

Channels: menus, command line, scripts, ribbon customization.

## `data.mounting_layout_3d_navigator`

3D mounting layout: Open the 3D mounting layout navigator: the project's devices, placed onto a mounting surface one after another

Channels: menus, command line, scripts.

## `data.online_service`

Open online service: Open a service of the organization in the program or in the browser

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `service` | The service | no |  |  |

## `data.panel_layout_navigator`

2D panel layout: Open the 2D panel layout navigator: the parts of the devices, placed and unplaced

Channels: menus, command line, scripts, ribbon customization.

## `data.parts`

Parts: Open the bill of materials

Channels: menus, command line, scripts, ribbon customization.

## `data.parts_sync`

Synchronize parts…: Compare the project's parts with the parts database and synchronize them

Channels: menus, command line, scripts, ribbon customization.

## `data.pipings_navigator`

Pipings: Open the pipings navigator: substances, pipings, states and their definition points

Channels: menus, command line, scripts, ribbon customization.

## `data.place_definition_points`

Place definition points…: Place connection definition points on the connections of the selection, as the numbering scheme says

Channels: menus, command line, scripts, ribbon customization.

## `data.placeholder_navigator`

Placeholder objects: Open the placeholder objects navigator

Channels: menus, command line, scripts, ribbon customization.

## `data.plc`

PLC: Open the PLC navigator

Channels: menus, command line, scripts, ribbon customization.

## `data.plc_address`

Address…: Address the selected PLC connection points

Channels: menus, command line, scripts, ribbon customization.

## `data.plc_assignment_list`

Assignment list…: Edit every PLC address of the project by CPU

Channels: menus, command line, scripts, ribbon customization.

## `data.plc_copy_network_names`

Copy physical network names: Give the slaves of each logical network the physical network name of its master

Channels: menus, command line, scripts, ribbon customization.

## `data.plc_export`

Export PLC data…: Export a configuration project's PLC data for a PLC configuration program

Channels: menus, command line, scripts, ribbon customization.

## `data.plc_fill_data_types`

Fill empty data types: Give active I/O points without a data type the one of their kind

Channels: menus, command line, scripts, ribbon customization.

## `data.plc_generate_schematic`

Generate PLC schematic…: Place the macros of the selected PLC devices on generated pages until their functions are placed

Channels: menus, command line, scripts, ribbon customization.

## `data.plc_import`

Import PLC data…: Import a PLC configuration file into a configuration project

Channels: menus, command line, scripts, ribbon customization.

## `data.plc_reuse`

Use existing PLC points…: Let the selected PLC boxes and points take over unplaced ones

Channels: menus, command line, scripts, ribbon customization.

## `data.plc_schemes`

PLC-specific settings…: Edit the schemes of identifiers, data types and address formats

Channels: menus, command line, scripts, ribbon customization.

## `data.plc_start_addresses`

Start addresses…: Compute the start addresses of the selected PLC cards from their data lengths

Channels: menus, command line, scripts, ribbon customization.

## `data.plc_use_addresses`

Use addresses…: Give the selected PLC points addresses from the assignment list

Channels: menus, command line, scripts, ribbon customization.

## `data.plugs`

Plugs: Open the plugs navigator

Channels: menus, command line, scripts, ribbon customization.

## `data.potentials`

Potentials: Open the potentials navigator

Channels: menus, command line, scripts, ribbon customization.

## `data.preplanning_navigator`

Pre-planning: Open the pre-planning navigator: the segment tree of the project

Channels: menus, command line, scripts, ribbon customization.

## `data.project_option_section`

Section…: Make a project option section of the selected pages or objects

Channels: menus, command line, scripts, ribbon customization.

## `data.project_options`

Project options: Groups, options and sections: switch machine variants on and off

Channels: menus, command line, scripts, ribbon customization.

## `data.project_options_navigator`

Project options navigator: Open the project options navigator

Channels: menus, command line, scripts, ribbon customization.

## `data.reference_generate`

Generate reference project…: A write-protected copy of the project to compare it with later

Channels: menus, command line, scripts, ribbon customization.

## `data.revision_add_markers`

Add revision markers: Mark the stored comparison results in the project again

Channels: menus, command line, scripts, ribbon customization.

## `data.revision_complete_pages`

Complete pages…: Give the selected changed pages the revision index and clear their draft mark

Channels: menus, command line, scripts, ribbon customization.

## `data.revision_complete_project`

Complete project…: Complete the changed pages and write-protect the project

Channels: menus, command line, scripts, ribbon customization.

## `data.revision_complete_section`

Complete working section…: Complete the pages of your working section; the other sections stay editable

Channels: menus, command line, scripts.

## `data.revision_delete_markers`

Delete revision markers…: Delete revision markers or revision data of the selected pages or the project

Channels: menus, command line, scripts, ribbon customization.

## `data.revision_delete_permanently`

Delete permanently: Delete the selected deletion markers with what they store; Delete puts them back

Channels: menus, command line, scripts, ribbon customization.

## `data.revision_deleted_pages`

Deleted pages…: The pages deleted in the revision project, with their revision data

Channels: menus, command line, scripts, ribbon customization.

## `data.revision_edit`

Edit revision data…: Revisions and their pages: names, comments, descriptions and reasons; merge or delete the latest

Channels: menus, command line, scripts, ribbon customization.

## `data.revision_generate`

Generate revision…: Start change tracking: a new revision; changed pages are marked as drafts

Channels: menus, command line, scripts, ribbon customization.

## `data.revision_remove_protection`

Remove write protection…: Make a completed project editable again

Channels: menus, command line, scripts, ribbon customization.

## `data.segment_definitions`

Segment definitions…: Create, edit, delete, import and export the project's segment definitions

Channels: menus, command line, scripts, ribbon customization.

## `data.segment_template_navigator`

Segment templates: Open the segment template navigator: segment templates, pipe classes and substances

Channels: menus, command line, scripts, ribbon customization.

## `data.structure_identifiers`

Structure identifiers…: Manage the structure identifiers of the project: order, names, descriptions

Channels: menus, command line, scripts, ribbon customization.

## `data.sync_device`

Synchronize device: Give the selected function's device properties to every function of its device

Channels: menus, command line, scripts, ribbon customization.

## `data.sync_function_texts`

Synchronize function texts…: Transfer one function text onto every function of the selected device

Channels: menus, command line, scripts, ribbon customization.

## `data.sync_representations`

Synchronize representations…: Pass the values of one representation type to the others

Channels: menus, command line, scripts, ribbon customization.

## `data.terminal_strips`

Terminal strips: Open the terminal strip navigator

Channels: menus, command line, scripts, ribbon customization.

## `data.topology_navigator`

Topology: Open the topology navigator: routing paths, routing points and targets

Channels: menus, command line, scripts, ribbon customization.

## `data.update_connections`

Update connections: Update out-of-date connections; with Shift (or regenerate: true) regenerate all of them

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `regenerate` | true regenerates every connection | yes | false | true, false |

## `data.user_properties`

User-defined properties…: Create and configure the project's own properties

Channels: menus, command line, scripts, ribbon customization.

## `devicelist`

Device list: Import, export or delete the device list

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | IMPORT, EXPORT or DELETE | no |  | IMPORT, EXPORT, DELETE |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `IMPORTFILE` | IMPORT: the file | yes |  |  |
| `EXPORTFILE` | EXPORT: the file | yes |  |  |
| `FORMAT` | XML, CSV or TXT | yes | XML | XML, CSV, TXT |

## `draw.arc`

Arc about centre: Draw arcs: centre, radius, start and end direction

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+G.

## `draw.arc3`

Arc through three points: Draw arcs: both ends, then pull the arc out

Channels: menus, command line, scripts, ribbon customization.

## `draw.cancel`

Cancel action: End the running command

Channels: menus, command line, scripts, ribbon customization.

## `draw.circle`

Circle: Draw circles: centre, then a point on the circle

Channels: menus, command line, scripts, ribbon customization. Shortcut: K.

## `draw.circle3`

Circle through three points: Draw circles through three points

Channels: menus, command line, scripts, ribbon customization.

## `draw.complete`

Complete polyline: Make the points picked so far a polyline or polygon

Channels: menus, command line, scripts, ribbon customization.

## `draw.dim_aligned`

Aligned dimension: Dimension parallel to the line between two points

Channels: menus, command line, scripts, ribbon customization.

## `draw.dim_angular`

Angular dimension: Dimension the angle from a vertex, counter-clockwise

Channels: menus, command line, scripts, ribbon customization.

## `draw.dim_baseline`

Baseline dimension: Dimension from a common start, each line a step further out

Channels: menus, command line, scripts, ribbon customization.

## `draw.dim_continued`

Continued dimension: Dimension a chain, each section from the previous point

Channels: menus, command line, scripts, ribbon customization.

## `draw.dim_incremental`

Incremental dimension: Dimension from a common start, all on one line

Channels: menus, command line, scripts, ribbon customization.

## `draw.dim_linear`

Linear dimension: Dimension horizontally or vertically between two points

Channels: menus, command line, scripts, ribbon customization.

## `draw.dim_radius`

Radius dimension: Dimension the radius of a circle or an arc

Channels: menus, command line, scripts, ribbon customization.

## `draw.dxf`

DXF/DWG: Insert a DXF or DWG drawing into the page, placed with the mouse

Channels: menus, command line, scripts, ribbon customization.

## `draw.ellipse`

Ellipse: Draw ellipses: centre, then pull out the size

Channels: menus, command line, scripts, ribbon customization. Shortcut: E.

## `draw.ellipse3`

Ellipse through three points: Draw ellipses: both ends of the major axis, then the minor half-axis

Channels: menus, command line, scripts, ribbon customization.

## `draw.hyperlink`

Hyperlink: Insert a text that opens a file, a web page or a new mail

Channels: menus, command line, scripts, ribbon customization.

## `draw.image`

Image: Insert a raster image, referenced or copied into the project

Channels: menus, command line, scripts, ribbon customization.

## `draw.line`

Line: Draw lines: start point, end point; repeats until cancelled

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+F2.

## `draw.path_function_text`

Path function text: Insert a text that the components of its schematic path take as their function text

Channels: menus, command line, scripts, ribbon customization.

## `draw.point`

Point: Draw points, one with each click

Channels: menus, command line, scripts, ribbon customization.

## `draw.polygon`

Polygon: Draw a polygon point by point; Space closes it

Channels: menus, command line, scripts, ribbon customization.

## `draw.polyline`

Polyline: Draw a polyline point by point; Space completes it

Channels: menus, command line, scripts, ribbon customization. Shortcut: L.

## `draw.qr`

QR code: Insert a QR code of a text, an address or page and project properties

Channels: menus, command line, scripts, ribbon customization.

## `draw.rectangle`

Rectangle: Draw a rectangle from two opposite corners

Channels: menus, command line, scripts, ribbon customization. Shortcut: R.

## `draw.rectangle_center`

Rectangle through centre: Draw a rectangle from its centre and a corner

Channels: menus, command line, scripts, ribbon customization.

## `draw.sector`

Sector: Draw sectors: centre, radius, start and end direction

Channels: menus, command line, scripts, ribbon customization.

## `draw.special_text`

Special text: Insert a text that shows a page or project property and follows its changes

Channels: menus, command line, scripts, ribbon customization.

## `draw.spline`

Spline: Draw splines: start, end, then the two control points

Channels: menus, command line, scripts, ribbon customization.

## `draw.text`

Text: Insert a free text: enter it and its format, then place it

Channels: menus, command line, scripts, ribbon customization. Shortcut: T.

## `edit`

Edit: Open a project, a page, the page of a device, a position on a page or a layout space

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project: an open one by file or name, else the file opened | yes |  |  |
| `PAGENAME` | The page to open, by full name | yes |  |  |
| `DEVICENAME` | Open the page of this device tag | yes |  |  |
| `X` | With PAGENAME: the cursor's X position (mm) | yes |  |  |
| `Y` | With PAGENAME: the cursor's Y position (mm) | yes |  |  |
| `INSTALLATIONSPACE` | The layout space to open, by name | yes |  |  |
| `STRUCTURE` | INSTALLATIONSPACE: a structure identifier telling layout spaces of one name apart | yes |  |  |
| `DEVICENAME3D` | The 3D item to select: its device tag, label or grouping sign | yes |  |  |
| `IGNOREWHENOPEN` | 1: no error when the project is open already | yes | 0 | 0, 1 |

## `edit.align_grid`

Align on grid: Move the significant points of the selected elements onto the grid

Channels: menus, command line, scripts, ribbon customization.

## `edit.align_horizontally`

Align horizontally: Put the selected texts on one horizontal line

Channels: menus, command line, scripts, ribbon customization.

## `edit.align_vertically`

Align vertically: Put the selected texts on one vertical line

Channels: menus, command line, scripts, ribbon customization.

## `edit.assign_format`

Assign format: Give the copied format to the selected elements of the same type

Channels: menus, command line, scripts, ribbon customization.

## `edit.assign_main_function`

Assign main function: Make the selected functions their devices' main functions

Channels: menus, command line, scripts, ribbon customization.

## `edit.assign_to_form_area`

Assign objects to area: Move the selected placeholder texts into the selected dynamic area

Channels: menus, command line, scripts, ribbon customization.

## `edit.background`

Background: Put the selected elements beneath the others

Channels: menus, command line, scripts, ribbon customization.

## `edit.block`

Block: Merge the selected graphics and language-neutral texts into a block

Channels: menus, command line, scripts, ribbon customization.

## `edit.block_properties`

Block properties: Name the selected block, see what it holds, or break it up

Channels: menus, command line, scripts, ribbon customization.

## `edit.break_up`

Break up block: Turn the selected blocks back into their elements

Channels: menus, command line, scripts, ribbon customization.

## `edit.cable`

Edit cable…: Show the selected cable's data and connections; collect further connections into it

Channels: menus, command line, scripts, ribbon customization.

## `edit.chamfer`

Chamfer: Bevel corners; the width stays for the next corners

Channels: menus, command line, scripts, ribbon customization.

## `edit.change_length`

Change length: Move one end of a line or arc; the input box takes the difference

Channels: menus, command line, scripts, ribbon customization.

## `edit.convert_to_graphic`

Convert to graphic: Turn the selected components into plain graphics, without logic

Channels: menus, command line, scripts, ribbon customization.

## `edit.copper_rail`

Copper rail…: The selected bent busbar's copper bundle, flags and bending radii

Channels: menus, command line, scripts, ribbon customization.

## `edit.copy`

Copy: Copy the selected elements, pages or harness objects

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+C.

## `edit.copy_format`

Copy format: Take the format of the selected element

Channels: menus, command line, scripts, ribbon customization.

## `edit.cut`

Cut: Cut the selected elements, pages or harness objects

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+X.

## `edit.cut_off`

Cut off: Remove the clicked section of an element, up to its crossings, corners and ends

Channels: menus, command line, scripts, ribbon customization.

## `edit.delete`

Delete: Delete the selected elements; undo restores them

Channels: menus, command line, scripts, ribbon customization. Shortcut: Delete.

## `edit.delete_placement`

Delete placement: Return the selected components to unplaced functions, keeping their data

Channels: menus, command line, scripts, ribbon customization.

## `edit.device_protection_off`

Deactivate device protection: Remove the protection of the selected devices

Channels: menus, command line, scripts, ribbon customization.

## `edit.device_protection_on`

Activate device protection: Protect every function of the selected devices

Channels: menus, command line, scripts, ribbon customization.

## `edit.direct_editing`

Direct editing: Double-clicking a text edits it in place instead of opening its properties

Channels: menus, command line, scripts, ribbon customization.

## `edit.disconnect_multi_level`

Disconnect multi-level terminals: Make the selected terminals simple terminals again

Channels: menus, command line, scripts, ribbon customization.

## `edit.dock_text`

Dock text: Dock a text to a main text: it then moves with it and takes its angle

Channels: menus, command line, scripts, ribbon customization.

## `edit.duplicate`

Duplicate: Copy the selected elements several times at equal spacing

Channels: menus, command line, scripts, ribbon customization. Shortcut: D.

## `edit.edit_in_table`

Edit in table: Edit the selected functions in a table

Channels: menus, command line, scripts, ribbon customization.

## `edit.exchange_macro_variant`

Exchange macro variant…: Replace the placed macro of the selection by another variant of it, keeping its DTs

Channels: menus, command line, scripts, ribbon customization.

## `edit.exchange_source_target`

Exchange source and target: Turn the connections under the selected connection definition points, or those of the selected pages, round with their end-dependent data

Channels: menus, command line, scripts, ribbon customization.

## `edit.fillet`

Fillet: Round corners with an arc; the radius stays for the next corners

Channels: menus, command line, scripts, ribbon customization.

## `edit.find`

Find…: Find texts, device tags and properties

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+F.

## `edit.fit_texts`

Fit texts in alignment boxes: Shrink the selected texts, or all texts of the selected pages, to fit their alignment boxes

Channels: menus, command line, scripts, ribbon customization.

## `edit.flip_horizontal`

Flip horizontally: Mirror the selected elements across a vertical axis through their middle

Channels: menus, command line, scripts, ribbon customization.

## `edit.flip_vertical`

Flip vertically: Mirror the selected elements across a horizontal axis through their middle

Channels: menus, command line, scripts, ribbon customization.

## `edit.foreground`

Foreground: Put the selected elements on top of the others

Channels: menus, command line, scripts, ribbon customization.

## `edit.generate_drilling_patterns`

Generate drilling patterns from macro project: Generate a drilling pattern from every drilling pattern frame of the macro project

Channels: menus, command line, scripts, ribbon customization.

## `edit.global_editing`

Global editing: A DT changed in the properties dialog changes every function of the device

Channels: menus, command line, scripts, ribbon customization.

## `edit.go_to_all_representations`

Go to (all representation types): List the selected function's device in every representation type

Channels: menus, command line, scripts, ribbon customization.

## `edit.go_to_counterpiece`

Go to (counterpiece): Go to the main function of an auxiliary function, or to a main function's pair partner

Channels: menus, command line, scripts, ribbon customization.

## `edit.go_to_cross_referenced`

Go to (cross-referenced): List the cross-referenced functions of the selected function's device

Channels: menus, command line, scripts, ribbon customization.

## `edit.go_to_part_assemblies`

Go to (part assemblies): List where the parts of the selected function's device appear in reports

Channels: menus, command line, scripts, ribbon customization.

## `edit.grid`

Grid: Divide the selected rectangles into rows and columns of lines

Channels: menus, command line, scripts, ribbon customization.

## `edit.group`

Group: Group the selected elements

Channels: menus, command line, scripts, ribbon customization.

## `edit.group_device`

Group as device: Group a multi-line and a pair cross-reference main function into one device (macro projects)

Channels: menus, command line, scripts, ribbon customization.

## `edit.grouping`

Grouping: Pick groups as a whole; off, every element is on its own

Channels: menus, command line, scripts, ribbon customization.

## `edit.history`

Undo history…: Show the list of undoable changes

Channels: menus, command line, scripts, ribbon customization.

## `edit.insert_into_results`

Insert into search results: Add the selected objects to the result list

Channels: menus, command line, scripts, ribbon customization.

## `edit.legend_items`

Edit legend item…: Order and number the legend items of the selected mounting panel

Channels: menus, command line, scripts, ribbon customization.

## `edit.linked_segment`

Properties (pre-planning): Open the properties of the segment the selected component is linked to

Channels: menus, command line, scripts, ribbon customization.

## `edit.macro_box_assign`

Assign objects to macro box: The other selected objects become the content of the one selected macro box

Channels: menus, command line, scripts, ribbon customization.

## `edit.macro_box_discard`

Discard manual assignment: The selected macro boxes hold what lies inside them again

Channels: menus, command line, scripts, ribbon customization.

## `edit.macro_box_save`

Create macro…: Save the selected macro box and its content as its macro again, with the box's name, variant and handle

Channels: menus, command line, scripts, ribbon customization.

## `edit.macro_box_select`

Select associated objects: Add the content of the selected macro boxes to the selection

Channels: menus, command line, scripts, ribbon customization.

## `edit.mark_form_conditional`

Mark conditional area: Select this area of the form with its placeholder texts

Channels: menus, command line, scripts, ribbon customization.

## `edit.mark_form_data`

Mark data area: Select this area of the form with its placeholder texts

Channels: menus, command line, scripts, ribbon customization.

## `edit.mark_form_data_footer`

Mark data footer area: Select this area of the form with its placeholder texts

Channels: menus, command line, scripts, ribbon customization.

## `edit.mark_form_data_header`

Mark data header area: Select this area of the form with its placeholder texts

Channels: menus, command line, scripts, ribbon customization.

## `edit.mark_form_footer`

Mark footer: Select this area of the form with its placeholder texts

Channels: menus, command line, scripts, ribbon customization.

## `edit.mark_form_header`

Mark header: Select this area of the form with its placeholder texts

Channels: menus, command line, scripts, ribbon customization.

## `edit.mirror`

Mirror: Mirror the selected elements about an axis through two points; Ctrl copies

Channels: menus, command line, scripts, ribbon customization.

## `edit.model_view_center`

Center contents: Put the selected model view's content in the middle of its frame

Channels: menus, command line, scripts, ribbon customization.

## `edit.model_view_move`

Move contents: Place the selected model view's content in its frame with a click

Channels: menus, command line, scripts, ribbon customization.

## `edit.model_view_open_space`

Open layout space: Open the layout space the selected model view shows

Channels: menus, command line, scripts.

## `edit.model_view_properties`

Model view properties…: Show and change the properties of the selected model view

Channels: menus, command line, scripts, ribbon customization.

## `edit.model_view_reset_texts`

Reset moved property text: Put the moved property texts of the selected items of a model view back

Channels: menus, command line, scripts, ribbon customization.

## `edit.model_view_update`

Update model view: Draw the selected model view anew from its layout space

Channels: menus, command line, scripts, ribbon customization.

## `edit.model_view_visibility`

Show/hide 3D objects…: Choose which 3D objects the selected model view shows

Channels: menus, command line, scripts, ribbon customization.

## `edit.move`

Move: Move the selected elements: base point, target; Ctrl copies

Channels: menus, command line, scripts, ribbon customization. Shortcut: V.

## `edit.move_outline_origin`

Move outline origin: Pick where the origin of the outline goes

Channels: menus, command line, scripts, ribbon customization.

## `edit.multi_level_terminal`

Generate multi-level terminal: Make the selected terminals of a strip one multi-level terminal; the first becomes its main terminal

Channels: menus, command line, scripts, ribbon customization.

## `edit.multi_level_terminals`

Generate multi-level terminals…: Make as many multi-level terminals of a number of levels as the selected terminals allow

Channels: menus, command line, scripts, ribbon customization.

## `edit.next_result`

Next entry: Go to the next search result on a page

Channels: menus, command line, scripts, ribbon customization.

## `edit.number_pins`

Number pins…: Give the pins of the selected plugs new designations in a sequence

Channels: menus, command line, scripts, ribbon customization.

## `edit.number_terminals`

Number terminals…: Give the terminals of the selected strips, or of all, new designations in a sequence

Channels: menus, command line, scripts, ribbon customization.

## `edit.open_hyperlink`

Open hyperlink: Open what the selected hyperlink or QR code leads to

Channels: menus, command line, scripts, ribbon customization.

## `edit.optimize_distributed`

Optimize distributed terminals…: Collect distributed terminals into terminal functions and give them designations

Channels: menus, command line, scripts, ribbon customization.

## `edit.overwrite_bundle_points`

Overwrite bundle connection points: Replace the designations of the bundle connection points the selected cable passes by its connections' colours or numbers

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `With` | What replaces the designations; empty: the colours, or the numbers when no connection has a colour | yes |  | , Colours, Numbers |

## `edit.paste`

Paste: Insert the copied elements at the cursor, the copied pages or harness objects

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+V.

## `edit.piping_route`

Edit piping route: Highlight the piping of the selected piping definition point; clicks on lines take them out of it or back in

Channels: menus, command line, scripts, ribbon customization.

## `edit.placeholder_assign_macro`

Assign all the objects of the macro: Macro projects: everything of the defining macro box or page macro the placeholder object lies in joins it

Channels: menus, command line, scripts, ribbon customization.

## `edit.placeholder_assign_objects`

Assign objects to placeholder object: The other selected objects join the one selected placeholder object's

Channels: menus, command line, scripts, ribbon customization.

## `edit.placeholder_assign_set`

Assign value set…: Fill the bound properties of the selected placeholder objects from one of their value sets

Channels: menus, command line, scripts, ribbon customization.

## `edit.placeholder_select`

Select placeholder objects' objects: Add the associated objects of the selected placeholder objects to the selection

Channels: menus, command line, scripts, ribbon customization.

## `edit.plug`

Edit plug…: Edit the plug of the selected pin as a table: order and designations

Channels: menus, command line, scripts, ribbon customization.

## `edit.previous_result`

Previous entry: Go to the previous search result on a page

Channels: menus, command line, scripts, ribbon customization.

## `edit.properties`

Object properties: Open the properties of the selected objects

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+D.

## `edit.properties_global`

Properties (global): Open the selected component's properties; a changed DT changes the whole device

Channels: menus, command line, scripts, ribbon customization.

## `edit.protection`

Protection…: Change protection and device protection of the selected functions or pages

Channels: menus, command line, scripts, ribbon customization.

## `edit.redo`

Redo: Redo the last undone change

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Y.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `steps` | How many steps | yes | 1 |  |

## `edit.replace_path_texts`

Place column and row texts again: Replace every column and row text by one per path, at the edges of the paths

Channels: menus, command line, scripts, ribbon customization.

## `edit.reset_property_arrangement`

Reset property arrangement: Return the selected components' property texts to their default arrangement

Channels: menus, command line, scripts, ribbon customization.

## `edit.rotate`

Rotate: Rotate the selected elements about a pivot; Ctrl copies

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+R.

## `edit.save_macro`

Save as macro…: Save the selected elements as a variant of a window or symbol macro

Channels: menus, command line, scripts, ribbon customization.

## `edit.scale`

Scale: Scale the selected elements about an origin by a factor

Channels: menus, command line, scripts, ribbon customization.

## `edit.select_area`

Highlight area: Select by keyboard: Enter sets a corner, arrows open the area, Tab switches corners, Enter ends

Channels: menus, command line, scripts, ribbon customization.

## `edit.select_form_area_objects`

Select associated objects: Select the placeholder texts of the selected dynamic area

Channels: menus, command line, scripts, ribbon customization.

## `edit.select_same_type`

Select same type: Select the objects of the type of the one pointed at or selected: on the page, or within the selection

Channels: menus, command line, scripts, ribbon customization.

## `edit.show_results`

Search results: Show or hide the search results

Channels: menus, command line, scripts, ribbon customization.

## `edit.space_horizontally`

Space horizontally: Space the selected texts evenly between the leftmost and the rightmost

Channels: menus, command line, scripts, ribbon customization.

## `edit.space_vertically`

Space vertically: Space the selected texts evenly between the lowest and the highest

Channels: menus, command line, scripts, ribbon customization.

## `edit.stretch`

Stretch: Move the element points inside a window; elements wholly inside move

Channels: menus, command line, scripts, ribbon customization.

## `edit.swap_representation`

Swap representation: Swap the selected components between their single-line and multi-line symbols, keeping DT and function data

Channels: menus, command line, scripts, ribbon customization.

## `edit.terminal_strip`

Edit terminal strip…: Edit the strip of the selected terminal as a table: order, designations, jumpers

Channels: menus, command line, scripts, ribbon customization.

## `edit.undo`

Undo: Undo the last change

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Z.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `steps` | How many steps | yes | 1 |  |

## `edit.undock_text`

Undock text: Undock the selected texts: each returns to where it was before

Channels: menus, command line, scripts, ribbon customization.

## `edit.ungroup`

Ungroup: Dissolve the selected groups by one level

Channels: menus, command line, scripts, ribbon customization.

## `edit.update_all_macros`

Update all macros: Update every placed macro of the project from its file; subordinate and defining boxes are left out

Channels: menus, command line, scripts, ribbon customization.

## `edit.update_copper_lengths`

Update part placements (copper): Recompute every bent busbar's unfolded length from the bending tables

Channels: menus, command line, scripts, ribbon customization.

## `edit.update_macro`

Update macro: Replace the placed macro of the selection by its file's current content, keeping its DTs

Channels: menus, command line, scripts, ribbon customization.

## `edit.update_main_elements`

Update main elements: Give the main functions of the selected part placements' devices the parts of their placements

Channels: menus, command line, scripts, ribbon customization.

## `export`

Export: Export pages or the project to PDF, image or DXF/DWG files without a dialog

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | PDFPROJECTSCHEME, PDFPAGESSCHEME, GRAPHICPROJECT, GRAPHICPAGE, DXFPROJECT, DXFPAGE or PXFPROJECT | no |  |  |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `PAGENAME` | A page by full name; PAGENAME1, PAGENAME2, … for several | yes |  |  |
| `USEPAGEFILTER` | 1: the pages the page filter lets through, when no page is named | yes | 0 | 0, 1 |
| `EXPORTSCHEME` | The export scheme; Default without | yes |  |  |
| `PAGEFILTERNAME` | With USEPAGEFILTER the page filter; the one in use without | yes |  |  |
| `EXPORTFILE` | PDF types: the PDF file | yes |  |  |
| `DESTINATIONPATH` | Graphic and DXF types and PXFPROJECT: the folder | yes |  |  |
| `TARGET` | DXF types: Disk uses DESTINATIONPATH | yes | FromSettings |  |
| `LANGUAGE` | PDF types: the languages, comma-separated | yes |  |  |
| `FORMAT` | Graphic types: BMP, GIF, JPG, PNG or TIF | yes |  |  |
| `COLORDEPTH` | Graphic types: bits per pixel | yes |  |  |
| `IMAGEWIDTH` | Graphic types: the width in pixels | yes |  |  |
| `IMAGECOMPRESSION` | Graphic types: the TIFF compression | yes |  |  |
| `BLACKWHITE` | 1 black and white; PDF types also 2 grayscale, 3 white inverted | yes |  |  |
| `USEZOOM` | PDF types: jumps show a zoomed section | yes |  |  |
| `ZOOMLEVEL` | PDF types: the section's height, 1 to 3500 mm | yes |  |  |
| `USESIMPLELINK` | PDF types: one link per component | yes |  |  |
| `USEPRINTMARGINS` | PDF types: the print margins | yes |  |  |

## `export3D`

Export 3D data: Export layout spaces as 3D files

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | STEP, VRML, IFC, GLTF or DESIGNSPACE (JT is not available) | no |  |  |
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `INSTALLATIONSPACENAME` | A layout space; INSTALLATIONSPACENAME1, 2… for more; every one when none | yes |  |  |
| `STRUCTURE` | The structure identifier telling same-named layout spaces apart; STRUCTURE1, 2… | yes |  |  |
| `DESTINATIONPATH` | The folder, created when missing | yes |  |  |
| `EXPORTSCHEME` | The export scheme; Default when empty | yes |  |  |
| `SEPARATEFILES` | STEP: one file per layout space (always); the scheme decides on one per enclosure | yes | 1 |  |

## `exportProductionWiring`

Wire fabrication: Export the routed wires for wire fabrication: the generic wires parts list or a machine's file

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `MACHINETYPE` | generic, rittal_wt, steinhauer_pwa, cadcabel, metzner_triathlon or komax_zeta | no |  |  |
| `MACHINENAME` | The machine scheme; the shipped one when empty | yes |  |  |
| `TARGETDIRECTORY` | Overrides the scheme's folder | yes |  |  |
| `FILENAME` | Overrides the scheme's file name | yes |  |  |
| `MULTIPLECONNECTIONS` | 1 exports wires already exported again; 0 (default) only new ones | yes | 0 | 0, 1 |
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `USESELECTION` | 1 exports the connections of the selection; 0 (default) the whole project | yes | 0 | 0, 1 |
| `LANGUAGE` | The language of routing directions the scheme does not name, such as de_DE or en | yes | de_DE |  |

## `exportToGraphics`

Export to graphics: Export pages or the project as image files through an image export scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | GRAPHICPROJECT or GRAPHICPAGE | no |  | GRAPHICPROJECT, GRAPHICPAGE |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `PAGENAME` | A page by full name; PAGENAME1, PAGENAME2, … for several | yes |  |  |
| `USEPAGEFILTER` | 1: the pages the page filter lets through, when no page is named | yes | 0 | 0, 1 |
| `EXPORTSCHEME` | The export scheme; Default without | yes |  |  |
| `PAGEFILTERNAME` | With USEPAGEFILTER the page filter; the one in use without | yes |  |  |
| `DESTINATIONPATH` | The folder | yes |  |  |
| `FORMAT` | BMP, GIF, JPG, PNG or TIF; the scheme's without | yes |  |  |
| `COLORDEPTH` | Bits per pixel; the scheme's without | yes |  |  |
| `IMAGEWIDTH` | The width in pixels; the scheme's without | yes |  |  |
| `IMAGECOMPRESSION` | The TIFF compression; the scheme's without | yes |  |  |
| `BLACKWHITE` | 1 black and white | yes |  |  |

## `file.export_3d`

3D data…: Export layout spaces as STEP, VRML, IFC or glTF

Channels: menus, command line, scripts, ribbon customization.

## `file.export_3d_pdf`

3D models as PDF…: Export layout spaces as PDF, with the pages that show them if wanted

Channels: menus, command line, scripts, ribbon customization.

## `file.export_design_space`

Design space…: Export layout spaces as one STEP file per part with an XML placement list

Channels: menus, command line, scripts, ribbon customization.

## `file.export_production_package`

Production package…: Export layout spaces, pages and routed connections for an assembly guidance application

Channels: menus, command line, scripts, ribbon customization.

## `file.export_production_planning`

Production planning…: Export the enclosure machining of the selected layout spaces as AutomationML

Channels: menus, command line, scripts, ribbon customization.

## `file.publish_viewer`

Publish to web viewer: Publish the open project's pages to the web viewer; its archive goes to data management

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Folder` | The data management folder the project's archive goes into, by name | yes |  |  |

## `generate`

Generate: Generate connections or cables

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | CONNECTIONS or CABLES | no |  | CONNECTIONS, CABLES |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `REBUILDALLCONNECTIONS` | CONNECTIONS: 1 regenerates every connection, else they are updated | yes | 0 | 0, 1 |
| `CREATIONSCHEME` | CABLES: the generation scheme; the last used without | yes |  |  |
| `NUMBERINGSCHEME` | CABLES: the numbering scheme; the last used without | yes |  |  |
| `AUTOSELECTSCHEME` | CABLES: select cable parts through this scheme | yes |  |  |
| `REGENERATECONNS` | CABLES: 1 regenerates the connections first | yes | 1 | 0, 1 |
| `KEEPOLDNAMES` | CABLES: 1 keeps the cables' names | yes | 1 | 0, 1 |
| `STARTVALUE` | CABLES: the first counter | yes | 1 |  |
| `STEPVALUE` | CABLES: the counter's step | yes | 1 |  |
| `ONLYAUTOCABLES` | CABLES: part selection only for generated cables | yes | 1 | 0, 1 |

## `generatemacros`

Generate macros: Write the macro files of a macro project's prepared boxes and page macros

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The macro project, as edit finds it | yes |  |  |
| `PAGENAME1` | Only the macros of these pages; PAGENAME2, … | yes |  |  |
| `OVERWRITE` | 1 overwrites existing variants | yes | 0 | 0, 1 |
| `WINDOWMACRODIR` | The folder of window and symbol macros; the macros folder without | yes |  |  |
| `PAGEMACRODIR` | The folder of page macros; the macros folder without | yes |  |  |
| `FILTERSCHEME` | Only the macro boxes this macro filter lets through | yes |  |  |

## `generator.add_macro`

Add a macro to a Macro Typical: Add a macro file's variant to a Macro Typical of a generator library's editing version (BLD-009)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Store` | The generator library store file | no |  |  |
| `Library` | The library, by name | no |  |  |
| `Typical` | The Macro Typical, by name | no |  |  |
| `File` | The macro file to add | no |  |  |
| `Variant` | The macro's variant letter | yes | A |  |

## `generator.export_library`

Export a generator library: Write a generator library to a library file, without versions, with all of them or with one (BLD-006)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Store` | The generator library store file | no |  |  |
| `Library` | The library, by name | no |  |  |
| `File` | The library file to write | no |  |  |
| `Versions` | none: the editing state; all: every version; a number: that version | yes | none |  |

## `generator.generate`

Generate from a generator library: Generate a configurator of a generator library into the open project, as one step (BLD-023, BLD-024)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Store` | The generator library store file | no |  |  |
| `Library` | The library, by name | no |  |  |
| `Version` | The version number; empty: the editing version for Designers, else the latest published | yes |  |  |
| `Configurator` | The configurator, by name | no |  |  |
| `Answers` | JSON: per element true or false, its variables' values, or an array of them per instance | yes | {} |  |

## `generator.import_library`

Import a generator library: Create the library a library file holds, with its versions (BLD-006)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Store` | The generator library store file | no |  |  |
| `File` | The library file to import | no |  |  |

## `generator.library_report`

Write a generator library's diagnostic report: Write the diagnostic report of a generator library that does not open (BLD-007)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Store` | The generator library store file | no |  |  |
| `Library` | The library, by name | no |  |  |
| `File` | The report file to write | no |  |  |

## `generator.set_layout_macro`

Set a Layout Space Typical's macro: Add or replace the 3D layout macro of a Layout Space Typical: one enclosure or mounting panel and at least one mounting rail (BLD-014)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Store` | The generator library store file | no |  |  |
| `Library` | The library, by name | no |  |  |
| `Typical` | The Layout Space Typical, by name | no |  |  |
| `File` | The 3D layout macro file | no |  |  |
| `Variant` | The macro's variant letter | yes | A |  |

## `generator.set_script`

Set a Script Typical's script: Set the script of a Script Typical: its start function takes the project's name (BLD-015)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Store` | The generator library store file | no |  |  |
| `Library` | The library, by name | no |  |  |
| `Typical` | The Script Typical, by name | no |  |  |
| `File` | The script file | no |  |  |

## `generator.sync_macros`

Synchronize a generator library's macros: Take over the macros' changes from the macro folder into a generator library, listing references that no longer exist (BLD-007)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Store` | The generator library store file | no |  |  |
| `Library` | The library, by name | no |  |  |

## `harness.add_bookmark`

Add to bookmarks: Bookmark the parts of the selected placed objects

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+B.

## `harness.add_gap`

Add gap: Draw a stretch of a nailboard shorter than it is

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+L (in the harness windows).

## `harness.add_to_cable_unit`

Add to cable unit: Put the selected objects and what belongs to them into a cable unit

Channels: menus, command line, scripts, ribbon customization.

## `harness.add_window2d`

Add 2D window: Add a 2D window to the open library part

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+F2 (in the harness windows).

## `harness.aim_free`

In free space: Whether points are taken in free space

Channels: menus, command line, scripts, ribbon customization. Shortcut: J (in the harness windows).

## `harness.aim_key_point`

On key points: Whether points are taken on pins, mounting points and other key points

Channels: menus, command line, scripts, ribbon customization. Shortcut: K (in the harness windows).

## `harness.aim_plane`

On a plane: Points are taken in the auxiliary plane clicked next

Channels: menus, command line, scripts, ribbon customization. Shortcut: P (in the harness windows).

## `harness.aim_surface`

On surfaces: Whether points are taken on the surfaces of parts

Channels: menus, command line, scripts, ribbon customization. Shortcut: L (in the harness windows).

## `harness.align_auxiliary`

Align auxiliary objects: Bring a handle, a mounting point or a coordinate system of a part onto another's

Channels: menus, command line, scripts, ribbon customization.

## `harness.align_edges`

Place edge on edge: Bring an edge of an object onto an edge of another

Channels: menus, command line, scripts, ribbon customization.

## `harness.align_points`

Place point on point: Bring a key point, pin or control point onto another

Channels: menus, command line, scripts, ribbon customization.

## `harness.align_surfaces`

Place surface on surface: Bring a surface of an object against a surface of another

Channels: menus, command line, scripts, ribbon customization.

## `harness.annotation`

Annotation: Write a note in the 3D document, with a line to what it is about or without one

Channels: menus, command line, scripts, ribbon customization.

## `harness.attach`

Attach part: Attach the part chosen in the part navigator to what is clicked: seals and plugs to pins, ties and labels to paths

Channels: menus, command line, scripts, ribbon customization.

## `harness.attach_accessory`

Attach as accessory: Attach the part chosen in the part navigator to what is clicked for the lists and reports only

Channels: menus, command line, scripts, ribbon customization.

## `harness.attach_graphical`

Attach graphically: Attach the wire terminal or accessory chosen in the part navigator with its geometry

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+T (in the 3D view of a harness document).

## `harness.auxiliary_line`

Auxiliary line: Draw an auxiliary line between two clicks

Channels: menus, command line, scripts, ribbon customization.

## `harness.auxiliary_plane`

Auxiliary plane: Draw an auxiliary plane from corner to corner

Channels: menus, command line, scripts, ribbon customization.

## `harness.auxiliary_point`

Auxiliary point: Put an auxiliary point where is clicked

Channels: menus, command line, scripts, ribbon customization.

## `harness.auxiliary_system`

Auxiliary coordinate system: Put an auxiliary coordinate system where is clicked

Channels: menus, command line, scripts, ribbon customization.

## `harness.backward`

Send backward: Move the selected elements behind the next one

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Minus (in the harness windows).

## `harness.bend_segment`

Bend path segment: Turn the rest of a path about one of its points on the workdesk's radial grid

Channels: menus, command line, scripts, ribbon customization.

## `harness.cable_drawing_create`

Create cable drawing: Derive a cable drawing from the cable units of the open workspace or workdesk

Channels: menus, command line, scripts, ribbon customization.

## `harness.control_point`

Place control point: Add a control point to a path where the next click aims

Channels: menus, command line, scripts, ribbon customization. Shortcut: . (in the harness windows).

## `harness.copy_shape`

Copy shape: Take the shape of the selected path, for Paste shape

Channels: menus, command line, scripts, ribbon customization.

## `harness.display_configurations`

Display configurations…: How nailboards and cable drawings show each kind of object

Channels: menus, command line, scripts, ribbon customization.

## `harness.draw_bundle`

Bundle: Draw a bundle through points of the open 3D document

Channels: menus, command line, scripts, ribbon customization. Shortcut: B (in the 3D view).

## `harness.draw_twist`

Twist: Draw a twist through points of the open 3D document

Channels: menus, command line, scripts, ribbon customization.

## `harness.draw_wire`

Wire: Draw a wire between two pins of the open 3D document

Channels: menus, command line, scripts, ribbon customization. Shortcut: W (in the 3D view).

## `harness.drawing_window`

Nailboard window: Show the window of the open nailboard or cable drawing again

Channels: menus, command line, scripts, ribbon customization.

## `harness.export_html`

Export to HTML file: Write 3D documents with their views and work instructions as one page for a browser

Channels: menus, command line, scripts, ribbon customization.

## `harness.forward`

Bring forward: Move the selected elements in front of the next one

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Plus (in the harness windows).

## `harness.free_drawing`

Free drawing: Neither show the grid nor draw points to it

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+F (in the harness windows).

## `harness.free_grid`

Free grid: Show the grid without drawing points to it

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+V (in the harness windows).

## `harness.group`

Create group: Group the selected objects of a library part or a harness drawing

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+G (in the harness windows).

## `harness.hide`

Hide: Hide the selected objects of the open harness document, drawing or library part

Channels: menus, command line, scripts, ribbon customization. Shortcut: H (in the harness windows).

## `harness.hide_others`

Hide all but selected: Hide every object of the open harness document, drawing or library part but the selected ones

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+H (in the harness windows).

## `harness.highlight`

Highlight permanently: Highlight the selected objects of the open harness 3D document

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+P (in the 3D view of a harness document).

## `harness.hub`

Integration hub: Show the schematic data of the harness project and place it

Channels: menus, command line, scripts, ribbon customization.

## `harness.import_drawing`

Import drawing: Lay a DXF or DWG drawing behind the open 3D document

Channels: menus, command line, scripts, ribbon customization.

## `harness.import_image`

Import image: Lay a picture behind the open 3D document

Channels: menus, command line, scripts, ribbon customization.

## `harness.instructions`

Work instructions: Write the steps of a work instruction, each with its view of the 3D document

Channels: menus, command line, scripts, ribbon customization.

## `harness.interactive_visibility`

Interactive visibility: Show hidden objects see-through and hide or show them with a click

Channels: menus, command line, scripts, ribbon customization. Shortcut: A (in the harness windows).

## `harness.invisible_grid`

Invisible grid: Draw points to the grid without showing it

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+C (in the harness windows).

## `harness.isolate`

Isolation mode: Draw only the selected objects, or all again

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+I (in the harness windows).

## `harness.key_points`

Key points: Draw points to the key points of other objects, without the grid

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+K (in the harness windows).

## `harness.library_new`

New harness library: Create a harness component library and its connection file, and open it

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Folder` | The folder the library file is created in | no |  |  |
| `Name` | The library's name | no |  |  |
| `Password` | A password the library opens with | yes |  |  |

## `harness.library_new_part`

New part: Create a part in the category chosen in the harness library

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+N (in the harness library window).

## `harness.library_open`

Open harness library: Open a harness component library through its connection file, closing the open one

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Library` | The connection file, or a parts database file, of the library | no |  |  |
| `Password` | The library's password | yes |  |  |

## `harness.library_reload`

Reload categories: Show what others changed in the harness library and file parts without a category

Channels: menus, command line, scripts, ribbon customization. Shortcut: F5 (in the harness library window).

## `harness.library_window`

Harness library: Show the harness library editor's library window

Channels: menus, command line, scripts, ribbon customization.

## `harness.lock_x`

Lock axis X: Hold the next points to axis X, or let go again

Channels: menus, command line, scripts, ribbon customization. Shortcut: X (while something is placed in a harness window).

## `harness.lock_xy`

Lock XY plane: Hold the next points to the XY plane, or let go again

Channels: menus, command line, scripts, ribbon customization. Shortcut: Shift+Z (while something is placed in a harness window).

## `harness.lock_xz`

Lock XZ plane: Hold the next points to the XZ plane, or let go again

Channels: menus, command line, scripts, ribbon customization. Shortcut: Shift+Y (while something is placed in a harness window).

## `harness.lock_y`

Lock axis Y: Hold the next points to axis Y, or let go again

Channels: menus, command line, scripts, ribbon customization. Shortcut: Y (while something is placed in a harness window).

## `harness.lock_yz`

Lock YZ plane: Hold the next points to the YZ plane, or let go again

Channels: menus, command line, scripts, ribbon customization. Shortcut: Shift+X (while something is placed in a harness window).

## `harness.lock_z`

Lock axis Z: Hold the next points to axis Z, or let go again

Channels: menus, command line, scripts, ribbon customization. Shortcut: Z (while something is placed in a harness window).

## `harness.manual_route`

Manual route: Route the selected path through the segments clicked next

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+M (in the 3D view of a harness document).

## `harness.measure`

Measure distance: Measure between points of the open harness 3D document or drawing

Channels: menus, command line, scripts, ribbon customization.

## `harness.merge_bundles`

Merge bundles: Make one bundle of the two that meet at the point clicked

Channels: menus, command line, scripts, ribbon customization.

## `harness.merge_points`

Merge control points: Bring two bundles, cable trays, a bundle and a clip, a leading part or a component together at a point

Channels: menus, command line, scripts, ribbon customization.

## `harness.move`

Move: Move the selection

Channels: menus, command line, scripts, ribbon customization. Shortcut: M (in the harness windows).

## `harness.move_segment`

Move wire harness segment: Turn a segment of a nailboard, or of a path on a workdesk, about its base point

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+M (in the harness windows).

## `harness.nailboard_create`

Create nailboard: Derive a nailboard from the harnesses of the open workspace or workdesk

Channels: menus, command line, scripts, ribbon customization.

## `harness.next_mounting_point`

Next mounting point: Put the part in hand on the next mounting point

Channels: menus, command line, scripts, ribbon customization. Shortcut: ArrowRight (while something is placed in a harness window).

## `harness.part_navigator`

Part navigator: Find library parts and place them in the open 3D document

Channels: menus, command line, scripts, ribbon customization. Shortcut: P (in the 3D view of a harness document).

## `harness.paste_shape`

Paste shape: Give the selected path the shape that was copied

Channels: menus, command line, scripts, ribbon customization.

## `harness.place_cable`

Cable: Place a cable with its content through points of the open 3D document

Channels: menus, command line, scripts, ribbon customization.

## `harness.place_cable_duct`

Cable duct: Place a cable duct of a library part in the open 3D document

Channels: menus, command line, scripts, ribbon customization.

## `harness.place_cable_tray`

Cable tray: Place a cable tray through points of the open 3D document

Channels: menus, command line, scripts, ribbon customization.

## `harness.place_connector`

Place connector: Find connectors and place them in the open 3D document

Channels: menus, command line, scripts, ribbon customization. Shortcut: C (in the 3D view of a harness document).

## `harness.place_loop`

Loop: Store extra length in a loop where a path is clicked

Channels: menus, command line, scripts, ribbon customization.

## `harness.place_protection`

Surface protection: Place the surface protection chosen in the part navigator through points of the open 3D document

Channels: menus, command line, scripts, ribbon customization.

## `harness.previous_mounting_point`

Previous mounting point: Put the part in hand on the previous mounting point

Channels: menus, command line, scripts, ribbon customization. Shortcut: ArrowLeft (while something is placed in a harness window).

## `harness.project_from_schematic`

New harness project from schematic: Create a harness project with the schematic's harness data in its hub

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Location` | The folder the project folder is created in | no |  |  |
| `Name` | The project's name and folder | no |  |  |
| `From` | The schematic project or harness exchange file | no |  |  |

## `harness.project_new`

New harness project: Create a harness project with its variants, each with a workspace and a workdesk

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Location` | The folder the project folder is created in | no |  |  |
| `Name` | The project's name and folder | no |  |  |
| `Variants` | The variants' names, separated by ; | yes | Variant 1 |  |
| `Library` | The connection file of the default library | yes |  |  |

## `harness.project_structure`

Project structure: Show the harness project's structure tab

Channels: menus, command line, scripts, ribbon customization.

## `harness.project_wizard`

New harness project…: Open the wizard creating a harness project

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+N (in the harness project structure).

## `harness.prototype_cable`

Prototype cable: Place a rapid prototype, for which no library is needed

Channels: menus, command line, scripts, ribbon customization.

## `harness.prototype_capacitor`

Prototype capacitor: Place a rapid prototype, for which no library is needed

Channels: menus, command line, scripts, ribbon customization.

## `harness.prototype_connectable`

Prototype connectable object: Place a rapid prototype, for which no library is needed

Channels: menus, command line, scripts, ribbon customization.

## `harness.prototype_fuse`

Prototype fuse: Place a rapid prototype, for which no library is needed

Channels: menus, command line, scripts, ribbon customization.

## `harness.prototype_light`

Prototype light: Place a rapid prototype, for which no library is needed

Channels: menus, command line, scripts, ribbon customization.

## `harness.prototype_resistor`

Prototype resistor: Place a rapid prototype, for which no library is needed

Channels: menus, command line, scripts, ribbon customization.

## `harness.prototype_ribbon_cable`

Prototype ribbon cable: Place a rapid prototype, for which no library is needed

Channels: menus, command line, scripts, ribbon customization.

## `harness.prototype_splice`

Prototype splice: Place a rapid prototype, for which no library is needed

Channels: menus, command line, scripts, ribbon customization.

## `harness.prototype_wire`

Prototype wire: Place a rapid prototype, for which no library is needed

Channels: menus, command line, scripts, ribbon customization.

## `harness.reconnect`

Reconnect: Move the end of a wire or ribbon cable from one pin to another

Channels: menus, command line, scripts, ribbon customization.

## `harness.remove_highlight`

Remove permanent highlight: Take the highlight off the selected objects of the open harness document or drawing

Channels: menus, command line, scripts, ribbon customization. Shortcut: Shift+P (in the harness windows).

## `harness.remove_highlights`

Remove all permanent highlights: Take the highlight off every object of the open harness document or drawing

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Shift+P (in the harness windows).

## `harness.remove_last_point`

Remove last control point: Take back the last point of the path being drawn

Channels: menus, command line, scripts, ribbon customization. Shortcut: Backspace (while something is placed in a harness window).

## `harness.remove_special`

Remove special component: Take a splice, fuse, light, capacitor or resistor off its path, to where is clicked next

Channels: menus, command line, scripts, ribbon customization.

## `harness.remove_window2d`

Remove 2D window: Remove the 2D window shown from its library part

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Shift+F2 (in the harness windows).

## `harness.rename_document`

Rename document: Rename the variant or document chosen in the harness project structure

Channels: menus, command line, scripts, ribbon customization. Shortcut: F2 (in the harness project structure).

## `harness.replace`

Replace: Put the part chosen in the part navigator in the place of the selected objects

Channels: menus, command line, scripts, ribbon customization.

## `harness.report_create`

Create report: Create a report over the harnesses of the open workspace or workdesk

Channels: menus, command line, scripts, ribbon customization.

## `harness.report_new`

New report: Create a report over every harness of the first variant, without a dialog

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Name` | The report's name | no |  |  |
| `Type` | The report type | yes | wire_list |  |
| `Template` | A report template file to start from | yes |  |  |

## `harness.resolve_all_tasks`

Resolve all tasks: Resolve every listed task that needs no decision

Channels: menus, command line, scripts, ribbon customization.

## `harness.resolve_selected_tasks`

Resolve selected tasks: Resolve the ticked tasks

Channels: menus, command line, scripts, ribbon customization.

## `harness.restore_backup`

Restore harness backup: Bring a harness project back from its backup, as a new project or over an old one

Channels: menus, command line, scripts, ribbon customization.

## `harness.reverse_alignment`

Reverse reference direction: Align the other way round

Channels: menus, command line, scripts, ribbon customization. Shortcut: N (while something is placed in a harness window).

## `harness.rotate`

Rotate: Turn the selection

Channels: menus, command line, scripts, ribbon customization. Shortcut: R (in the harness windows).

## `harness.save`

Save: Save the open part of the harness library; projects are stored as they are changed

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+S.

## `harness.save_all`

Save all: Save every changed part of the harness library; projects are stored as they are changed

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Shift+S.

## `harness.scale`

Scale: Scale the selection; in a 3D document an imported model

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Alt+S (in the harness windows).

## `harness.segment_base`

Set base point: Move the segment about its other end

Channels: menus, command line, scripts, ribbon customization. Shortcut: A (while something is placed in a harness window).

## `harness.select_all`

Select all: Select every object drawn in the open harness document, drawing or library part

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+A (in the harness windows).

## `harness.show`

Show: Show the selected objects of the open harness document, drawing or library part

Channels: menus, command line, scripts, ribbon customization. Shortcut: S (in the harness windows).

## `harness.show_all`

Show all: Show every object of the open harness document, drawing or library part

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+H (in the harness windows).

## `harness.show_auxiliary`

Show auxiliary objects: Show or hide auxiliary objects, annotations and the coordinate systems of parts

Channels: menus, command line, scripts, ribbon customization. Shortcut: V (in the 3D view of a harness document).

## `harness.split`

Split: Split a bundle or a cable tray where it is clicked

Channels: menus, command line, scripts, ribbon customization.

## `harness.switch_system`

Switch coordinate system: Hold the part in hand by its next coordinate system

Channels: menus, command line, scripts, ribbon customization. Shortcut: G (while something is placed in a harness window).

## `harness.task_processing`

Perform task processing: Check the open harness document and list the tasks

Channels: menus, command line, scripts, ribbon customization.

## `harness.tasks`

Tasks: Open the tasks list, which says what is wrong or missing in the open harness document

Channels: menus, command line, scripts, ribbon customization.

## `harness.to_back`

Send to back: Move the selected elements behind all others

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Alt+Minus (in the harness windows).

## `harness.to_front`

Bring to front: Move the selected elements in front of all others

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Alt+Plus (in the harness windows).

## `harness.toggle_cutting`

Cutting planes on or off: Turn the open 3D document's cutting planes on or off

Channels: menus, command line, scripts, ribbon customization. Shortcut: Shift+C (in the 3D view).

## `harness.translation_editor`

Translation editor: Edit the translation file of harness reports and drawings

Channels: menus, command line, scripts, ribbon customization.

## `harness.turn_placed`

Rotate while placing: Turn the part in hand by the angle of the part navigator

Channels: menus, command line, scripts, ribbon customization. Shortcut: T (while something is placed in a harness window).

## `harness.ungroup`

Delete group: Dissolve the selected group of a library part or a harness drawing

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Shift+G (in the harness windows).

## `harness.update_parts`

Update parts from library: Take the parts that are newer in the library into the project, with what uses them

Channels: menus, command line, scripts, ribbon customization.

## `harness.visible_grid`

Visible grid: Show the grid and draw points to it

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+B (in the harness windows).

## `harness.wire_harness_create`

Create wire harness: Create a wire harness in the open 3D document

Channels: menus, command line, scripts, ribbon customization.

## `harness.wire_harness_propagate`

Propagate wire harness: Give everything connected to the selected object its wire harness

Channels: menus, command line, scripts, ribbon customization.

## `harness.zoom_area`

Zoom to area: Zoom to the frame drawn next

Channels: menus, command line, scripts, ribbon customization. Shortcut: Z (in the harness windows).

## `help.about`

About Seized Schematic: Version information

Channels: menus, command line, scripts, ribbon customization.

## `help.context`

Context help: Open the manual at the topic of the active dialog or panel

Channels: menus, command line, scripts, ribbon customization. Shortcut: F1.

## `help.last_action`

Last action: Show the last action run, with its parameters, as a command line

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Shift+F12.

## `help.manual`

User manual: Open the user manual

Channels: menus, command line, scripts, ribbon customization.

## `import`

Import: Import a project exchange file, CAD drawings into macros or a page, or the comments of a reviewed PDF

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | PXFPROJECT, DXFDWGFILES, DXFPAGE, DWGPAGE or PDFCOMMENTS | no |  |  |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `IMPORTFILE` | The file to import | yes |  |  |
| `SOURCEPATH` | DXFDWGFILES: every drawing in this folder, in place of IMPORTFILE | yes |  |  |
| `DESTINATIONPATH` | DXFDWGFILES: the folder of the macros; the macros folder without | yes |  |  |
| `OVERWRITE` | DXFDWGFILES: 1 replaces macros | yes | 0 | 0, 1 |
| `SYNCHRONIZEPARTS` | PXFPROJECT: 1 also brings the parts into parts management | yes | 0 | 0, 1 |
| `IMPORTSCHEME` | DXF/DWG: the import scheme; Default without | yes |  |  |
| `PAGENAME` | DXF/DWG: the page; the open one without | yes |  |  |
| `XSCALE` | DXF/DWG: the X scale | yes | 1 |  |
| `YSCALE` | DXF/DWG: the Y scale | yes | 1 |  |
| `XOFFSET` | DXF/DWG: the X offset (mm) | yes | 0 |  |
| `YOFFSET` | DXF/DWG: the Y offset (mm) | yes | 0 |  |

## `import3d`

Import 3D data: Import a STEP file or a design space

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | STEP or DESIGNSPACE (JT is not available) | yes | STEP |  |
| `PROJECTNAME` | The project; the open one when empty | yes |  |  |
| `IMPORTFILE` | The file to import | no |  |  |
| `SCHEME` | DESIGNSPACE: the import scheme; Default when empty | yes |  |  |

## `insert.angle`

Angle: Insert angles: the lines of a connection turn the corner

Channels: menus, command line, scripts, ribbon customization. Shortcut: F3.

## `insert.break_point`

Interrupt connection: Cut the autoconnect line clicked with an invisible break point

Channels: menus, command line, scripts, ribbon customization.

## `insert.bundle_connection_point`

Bundle connection point…: Place bundle connection points, which gather connections into a thick bundle line and split it again; Ctrl and moving the mouse turns them

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Symbol` | 11 straight, 12 angle, 13 T-node, 14 double junction, 15 distributor T-node | yes | 12 | 11, 12, 13, 14, 15 |

## `insert.cable`

Cable: Draw a cable definition line across connections: they take its DT on the update

Channels: menus, command line, scripts, ribbon customization.

## `insert.cable_planning_object`

Cable planning object: Draw a cable planning object from one segment box to another on a pre-planning page

Channels: menus, command line, scripts.

## `insert.comment_polygon`

Comment (polygon): Draw a polygon comment point by point; Space completes it

Channels: menus, command line, scripts, ribbon customization.

## `insert.comment_rectangle`

Comment (rectangle): Draw a rectangle comment from two corners

Channels: menus, command line, scripts, ribbon customization.

## `insert.comment_text`

Comment: Insert text comments on the page, one a click

Channels: menus, command line, scripts, ribbon customization.

## `insert.connected_functions`

Connected functions: Place the unplaced functions connected to the selected function beside it

Channels: menus, command line, scripts, ribbon customization.

## `insert.connection_definition_point`

Connection definition point: Give connections their data: click a line, or drag across lines for one point on each

Channels: menus, command line, scripts, ribbon customization.

## `insert.container`

Container: Insert containers; Backspace chooses another container symbol

Channels: menus, command line, scripts, ribbon customization.

## `insert.container_box`

Container box: Draw a container of any size on a P&I diagram page

Channels: menus, command line, scripts, ribbon customization.

## `insert.container_connection_point`

Container connection point: Insert the connection points of containers: inside a container they belong to it

Channels: menus, command line, scripts, ribbon customization.

## `insert.copper_busbar`

Busbar (bending): Place a bent copper busbar from a busbar part and a form on a mounting surface

Channels: menus, command line, scripts, ribbon customization.

## `insert.copper_unfold`

Copper unfold: Draw the frame of a copper unfold: busbars laid flat with their bending lines

Channels: menus, command line, scripts, ribbon customization.

## `insert.cut_out_legends`

Place cut-out legends: Place the cut-out legend of each drilling view of the page, one after the other

Channels: menus, command line, scripts, ribbon customization.

## `insert.device_box`

Device box: Draw a device box: its DT goes to what lies inside it

Channels: menus, command line, scripts, ribbon customization.

## `insert.device_box_polygon`

Device box (polygon): Draw a device box point by point; Space completes it

Channels: menus, command line, scripts, ribbon customization.

## `insert.diagonal_connection`

Diagonal connection: Connect two points over the diagonal: a start point, then an end point

Channels: menus, command line, scripts, ribbon customization.

## `insert.direction_arrow`

Direction arrow: Insert arrows that show which way a piping flows, in place of the automatic ones of the line

Channels: menus, command line, scripts, ribbon customization.

## `insert.distributed_terminal`

Distributed terminal: Place distributed terminals: several placed terminals showing one terminal function

Channels: menus, command line, scripts, ribbon customization.

## `insert.double_junction`

Double junction: Insert double junctions: two joined T-nodes

Channels: menus, command line, scripts, ribbon customization.

## `insert.drilling_pattern_frame`

Drilling pattern frame: Draw a drilling pattern frame around an item's drawing (macro projects)

Channels: menus, command line, scripts, ribbon customization.

## `insert.drilling_pattern_frame_polygon`

Drilling pattern frame (polygon): Draw a drilling pattern frame point by point; Space completes it (macro projects)

Channels: menus, command line, scripts, ribbon customization.

## `insert.drilling_view`

2D drilling view: Draw the frame of a 2D drilling view: holes, cut-outs and outlines of a layout space's items

Channels: menus, command line, scripts, ribbon customization.

## `insert.form_area_conditional`

Conditional area: Draw this dynamic area of the form by two corners

Channels: menus, command line, scripts, ribbon customization.

## `insert.form_area_data`

Data area: Draw this dynamic area of the form by two corners

Channels: menus, command line, scripts, ribbon customization.

## `insert.form_area_data_footer`

Data footer area: Draw this dynamic area of the form by two corners

Channels: menus, command line, scripts, ribbon customization.

## `insert.form_area_data_header`

Data header area: Draw this dynamic area of the form by two corners

Channels: menus, command line, scripts, ribbon customization.

## `insert.form_area_footer`

Footer: Draw this dynamic area of the form by two corners

Channels: menus, command line, scripts, ribbon customization.

## `insert.form_area_header`

Header: Draw this dynamic area of the form by two corners

Channels: menus, command line, scripts, ribbon customization.

## `insert.form_next_form`

Insertion point of next form…: Place where the report of a next form goes

Channels: menus, command line, scripts, ribbon customization.

## `insert.form_placeholder`

Placeholder text…: Place texts the report fills with a property of a data element

Channels: menus, command line, scripts, ribbon customization.

## `insert.form_special_text`

Special text…: Place texts showing a property of the project or the page

Channels: menus, command line, scripts, ribbon customization.

## `insert.frame_column_text`

Column text: Place where the designation of the next column stands

Channels: menus, command line, scripts, ribbon customization.

## `insert.frame_field`

Title block field…: Place texts of the title block showing a page or project property, the page name or the sheet

Channels: menus, command line, scripts, ribbon customization.

## `insert.frame_row_text`

Row text: Place where the designation of the next row stands

Channels: menus, command line, scripts, ribbon customization.

## `insert.grafcet_action`

GRAFCET action: Place GRAFCET actions against the right edge of steps or of the action before them

Channels: menus, command line, scripts.

## `insert.grafcet_connected_action`

GRAFCET action with connection: Place GRAFCET actions with the line connecting them to their step

Channels: menus, command line, scripts.

## `insert.grafcet_convergence`

GRAFCET convergence: Lead branches together into one step or transition, or one branch back to an earlier one

Channels: menus, command line, scripts.

## `insert.grafcet_divergence`

GRAFCET divergence: Branch a sequence: a step into transitions of which one is taken, a transition into steps that all become active

Channels: menus, command line, scripts.

## `insert.grafcet_step`

GRAFCET step: Place GRAFCET steps; a click below a transition hangs the step under it

Channels: menus, command line, scripts.

## `insert.grafcet_step_with_transition`

GRAFCET step with transition: Place a GRAFCET step with its transition below it

Channels: menus, command line, scripts.

## `insert.grafcet_transition`

GRAFCET transition: Place GRAFCET transitions below steps

Channels: menus, command line, scripts.

## `insert.insert_center`

Insert center: Browse, find and insert symbols

Channels: menus, command line, scripts, ribbon customization. Shortcut: Insert.

## `insert.interruption_point`

Interruption point: Continue a connection on another page: points of one name pair up and show where their partner lies

Channels: menus, command line, scripts, ribbon customization.

## `insert.jumper`

Jumper: Insert jumpers: one point distributed to its neighbours

Channels: menus, command line, scripts, ribbon customization. Shortcut: Shift+F8.

## `insert.junction_gap`

Gap: Interrupt one of two pipings that cross without a junction; Ctrl and mouse movement choose which

Channels: menus, command line, scripts, ribbon customization.

## `insert.locked_area`

Locked area: Draw a locked area on a panel layout page: no part is placed in it

Channels: menus, command line, scripts, ribbon customization.

## `insert.macro`

Macro…: Insert a window or symbol macro from a file, placed with the mouse

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `filename` | The macro file, one of the macros folder without a path; asked for without | yes |  |  |
| `variant` | The variant, 0 for A | yes |  |  |
| `RepresentationType` | Without variant: the variant of this type, Multi-line, Single-line, … | yes |  |  |

## `insert.macro_box`

Macro box: Draw a macro box: it delimits a macro and holds its name, variant and description (macro projects)

Channels: menus, command line, scripts, ribbon customization.

## `insert.macro_box_polygon`

Macro box (polygon): Draw a macro box point by point; Space completes it (macro projects)

Channels: menus, command line, scripts, ribbon customization.

## `insert.model_view`

Model view: Draw the frame of a model view: a view of a layout space's 3D items

Channels: menus, command line, scripts, ribbon customization.

## `insert.mounting_panel`

Mounting panel (2D): Draw a free mounting panel on a panel layout page; its DT follows

Channels: menus, command line, scripts, ribbon customization.

## `insert.nc_drill`

Generate drill hole…: Add drill holes of the machine's diameters to the NC record shown

Channels: menus, command line, scripts, ribbon customization.

## `insert.nc_fin`

Generate fin…: Add bridges left in the cut to the NC record shown

Channels: menus, command line, scripts, ribbon customization.

## `insert.nc_record`

Generate NC record…: Generate a machine's milling program for the NC outline from a start point

Channels: menus, command line, scripts, ribbon customization.

## `insert.net_definition_point`

Net definition point: Place a net definition point on a connection line: the net's data and its daisy chains

Channels: menus, command line, scripts, ribbon customization.

## `insert.outline_comb_front`

Wiring comb front: Place outline definition points of this kind

Channels: menus, command line, scripts, ribbon customization.

## `insert.outline_comb_rear`

Wiring comb rear: Place outline definition points of this kind

Channels: menus, command line, scripts, ribbon customization.

## `insert.outline_field_size`

Field size: Place outline definition points of this kind

Channels: menus, command line, scripts, ribbon customization.

## `insert.outline_guide_rail`

Guide rail: Place outline definition points of this kind

Channels: menus, command line, scripts, ribbon customization.

## `insert.outline_guide_rail_aligned`

Guide rail with alignment: Place outline definition points of this kind

Channels: menus, command line, scripts, ribbon customization.

## `insert.outline_mounting_surface`

Mounting surface: Place outline definition points of this kind

Channels: menus, command line, scripts, ribbon customization.

## `insert.outline_mounting_surface_nc`

Mounting surface NC: Place outline definition points of this kind

Channels: menus, command line, scripts, ribbon customization.

## `insert.partial_routing_path_down`

Partial routing path downwards: Continue the network on another level: place the path down on a routing point

Channels: menus, command line, scripts, ribbon customization.

## `insert.partial_routing_path_up`

Partial routing path upwards: Continue the network on another level: place the path up on a routing point

Channels: menus, command line, scripts, ribbon customization.

## `insert.phase_busbar`

Phase busbar: Draw a phase busbar across connections: they become phase busbar connections, left out of wiring

Channels: menus, command line, scripts, ribbon customization.

## `insert.pin`

Pin: Place pins: one beside a pin joins its plug, else it starts a plug -X?

Channels: menus, command line, scripts, ribbon customization.

## `insert.piping_definition_point`

Piping definition point: Give a piping its name, pipe class, substance, state and diameter: click a line, or drag across lines for one point on each

Channels: menus, command line, scripts, ribbon customization.

## `insert.piping_interruption`

Interrupt piping: Hide a piping between two points of its line; the connection stays

Channels: menus, command line, scripts, ribbon customization.

## `insert.piping_junction`

Piping junction: Insert junctions of pipings: the piping runs straight through and a branch starts

Channels: menus, command line, scripts, ribbon customization.

## `insert.piping_junction_angular`

Piping junction (angular): Insert junctions of pipings: the piping turns the corner and a branch starts

Channels: menus, command line, scripts, ribbon customization.

## `insert.piping_planning_object`

Piping planning object: Draw a piping planning object from one segment box to another on a pre-planning page

Channels: menus, command line, scripts.

## `insert.place_functional`

Place functional: Place the device navigator's function as property texts in a table row of an operational sequence sheet, with its symbol graphic when the project settings say so

Channels: menus, command line, scripts.

## `insert.place_functional_macro`

Place functional with macro graphic…: Place the device navigator's function as property texts with the graphic of its part's macro, or of a macro file; Tab: next variant, Shift+Tab: next representation type

Channels: menus, command line, scripts.

## `insert.placeholder`

Placeholder object: Make a placeholder object binding properties of the selected objects to variables with value sets

Channels: menus, command line, scripts, ribbon customization.

## `insert.planning_object_box`

Planning object box: Draw a planning object as a box on a pre-planning page: it goes below the box around it

Channels: menus, command line, scripts, ribbon customization.

## `insert.planning_object_polygon`

Planning object box (polygon): Draw a planning object point by point on a pre-planning page; Space completes it

Channels: menus, command line, scripts.

## `insert.plc_box`

PLC box: Draw a PLC box: a PLC card whose DT goes to the PLC points inside it

Channels: menus, command line, scripts, ribbon customization.

## `insert.plc_box_polygon`

PLC box (polygon): Draw a PLC box point by point; Space completes it

Channels: menus, command line, scripts, ribbon customization.

## `insert.plc_bus_port`

Bus port: Place PLC connection points: inside a PLC box they take its DT

Channels: menus, command line, scripts, ribbon customization.

## `insert.plc_point_ai`

Analog input: Place PLC connection points: inside a PLC box they take its DT

Channels: menus, command line, scripts, ribbon customization.

## `insert.plc_point_ao`

Analog output: Place PLC connection points: inside a PLC box they take its DT

Channels: menus, command line, scripts, ribbon customization.

## `insert.plc_point_cps`

Card power supply: Place PLC connection points: inside a PLC box they take its DT

Channels: menus, command line, scripts, ribbon customization.

## `insert.plc_point_di`

Digital input: Place PLC connection points: inside a PLC box they take its DT

Channels: menus, command line, scripts, ribbon customization.

## `insert.plc_point_do`

Digital output: Place PLC connection points: inside a PLC box they take its DT

Channels: menus, command line, scripts, ribbon customization.

## `insert.plc_point_ps`

Power supply: Place PLC connection points: inside a PLC box they take its DT

Channels: menus, command line, scripts, ribbon customization.

## `insert.plug_definition`

Plug definition: Place a plug definition: the plug's data, shown on a page

Channels: menus, command line, scripts, ribbon customization.

## `insert.potential_connection_point`

Potential connection point: Feed a potential or signal into the line that ends here

Channels: menus, command line, scripts, ribbon customization.

## `insert.potential_definition_point`

Potential definition point: Name a potential or signal on a line: click a line, or drag across lines for one point on each

Channels: menus, command line, scripts, ribbon customization.

## `insert.routing_path`

Routing path: Draw a routing path from a routing point or topology function to another; Space completes it

Channels: menus, command line, scripts, ribbon customization.

## `insert.routing_point`

Routing point: Place routing points on a topology page, one per click

Channels: menus, command line, scripts, ribbon customization.

## `insert.sequence_and`

AND condition: Place the sign for signals that are needed together; Tab: box or bar

Channels: menus, command line, scripts.

## `insert.sequence_arrow`

Arrow: Place an arrow in a functional diagram; Tab turns it and gives it a shaft

Channels: menus, command line, scripts.

## `insert.sequence_or`

OR condition: Place the sign for signals of which one is enough; Tab: box or dot

Channels: menus, command line, scripts.

## `insert.sequence_signal`

Signal point: Place a signal point where a signal of a functional diagram starts; Tab: open or filled

Channels: menus, command line, scripts.

## `insert.shield`

Shield: Draw a shield across connections: they take its name and its cable's DT

Channels: menus, command line, scripts, ribbon customization.

## `insert.structure_box`

Structure box: Draw a structure box: its identifiers go to what lies inside it

Channels: menus, command line, scripts, ribbon customization.

## `insert.structure_box_polygon`

Structure box (polygon): Draw a structure box point by point; Space completes it

Channels: menus, command line, scripts, ribbon customization.

## `insert.structure_routing_point`

Structure routing point: Place structure routing points, which stand for an identification structure, on a topology page

Channels: menus, command line, scripts, ribbon customization.

## `insert.structure_segment_box`

Structure segment box: Draw a structure segment as a box on a pre-planning page: it goes below the box around it

Channels: menus, command line, scripts, ribbon customization.

## `insert.structure_segment_polygon`

Structure segment box (polygon): Draw a structure segment point by point on a pre-planning page; Space completes it

Channels: menus, command line, scripts.

## `insert.symbol`

Symbol…: Insert a symbol

Channels: menus, command line, scripts, ribbon customization.

## `insert.symbol_point`

Connection point: Place connection points of the symbol being edited; Tab turns them

Channels: menus, command line, scripts, ribbon customization.

## `insert.symbol_property`

Place property…: Place a property the components of the symbol being edited show, such as the DT

Channels: menus, command line, scripts, ribbon customization.

## `insert.t_node`

T-node: Insert T-nodes: a connection branches with the order of its targets

Channels: menus, command line, scripts, ribbon customization. Shortcut: F7.

## `insert.terminal`

Terminal: Place terminals: one beside a terminal joins its strip, else it starts a strip -X?

Channels: menus, command line, scripts, ribbon customization.

## `insert.terminal_strip_definition`

Terminal strip definition: Place a terminal strip definition: the strip's data, shown on a page

Channels: menus, command line, scripts, ribbon customization.

## `insert.topology_function`

Topology function: Place the functions selected in the device navigator as topology functions, one per click

Channels: menus, command line, scripts, ribbon customization.

## `insert.window_legends`

Generate window legends: Place the legend of each mounting panel of the page, one after the other

Channels: menus, command line, scripts, ribbon customization.

## `jobserver.mark_file_for_download`

Mark file for download: Offer a file of the job's output folder (or a URL) for download (ECS-047)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Path` | The file, in or relative to the job's output folder, or an http(s) URL | no |  |  |

## `jobserver.put_result`

Put result: Set a key of the result data the job's status returns

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Key` | The key | no |  |  |
| `Data` | The value: JSON, or text | no |  |  |

## `jobserver.set_progress_message`

Set progress message: Set the message the job's status returns

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Message` | The message | no |  |  |

## `label`

Labeling: Export labeling and manufacturing data through a labeling scheme

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `CONFIGSCHEME` | The labeling scheme; the last used without | yes |  |  |
| `LANGUAGE` | The output language | yes |  |  |
| `DESTINATIONFILE` | The output file; the scheme's without | yes |  |  |
| `RECREPEAT` | Copies of each label | yes | 1 |  |
| `TASKREPEAT` | Copies of the whole output | yes | 1 |  |
| `SHOWOUTPUT` | 1 opens the file afterwards | yes | 0 | 0, 1 |
| `USESELECTION` | 1 for the selected pages only | yes | 0 | 0, 1 |
| `FILTERSCHEME` | The filter on the records; all without | yes |  |  |
| `SORTSCHEME` | The properties the records are sorted by, separated by ; | yes |  |  |

## `layout_space.import_design_space`

Import design space…: Import a STEP file from a mechanical CAD system as a protected enclosure in a new layout space

Channels: menus, command line, scripts, ribbon customization.

## `layout_space.import_step`

Import 3D data…: Import a STEP file into a new layout space of this macro project

Channels: menus, command line, scripts, ribbon customization.

## `layout_space.new`

New layout space: Create a layout space with the next free number and open it in the 3D view

Channels: menus, command line, scripts.

## `layout_space.unite`

Unite: Merge the selected items of a layout space into one item; only undo straight afterwards separates them

Channels: menus, command line, scripts.

## `macros.delete_variant`

Delete a macro variant: Delete one variant from a macro file; its other variants and placed macros stay

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `File` | The macro file; relative ones below the macro folder | no |  |  |
| `Variant` | The variant's letter | no |  |  |

## `macros.from_dxf`

Macros from DXF/DWG…: Convert DXF or DWG drawings into window macros, one per file

Channels: menus, command line, scripts, ribbon customization.

## `macros.from_step`

Macros from STEP…: Make 3D macros of STEP files, one per file, without opening them in a layout space

Channels: menus, command line, scripts, ribbon customization.

## `macros.generate`

Generate macros automatically…: Write a macro file for every prepared macro box and page macro name of the macro project

Channels: menus, command line, scripts, ribbon customization.

## `macros.prepare`

Prepare for automatic generation…: Activate the macro boxes' handles and group the boxes with their content

Channels: menus, command line, scripts, ribbon customization.

## `master.backup_master_data`

Back up master data…: Back up chosen master data of one type into a backup file

Channels: menus, command line, scripts, ribbon customization.

## `master.check_form`

Check form: Check the form being edited and list what is wrong

Channels: menus, command line, scripts, ribbon customization.

## `master.check_outline`

Check outline: Check that the outline is closed, without duplicates, illegal elements and nesting

Channels: menus, command line, scripts, ribbon customization.

## `master.check_symbols`

Check symbols: Repair connection point numbers and overlaps, and report what differs

Channels: menus, command line, scripts, ribbon customization.

## `master.clean_up_outline`

Clean up outline: Remove what an outline must not have (splines, ellipses) and dissolve blocks

Channels: menus, command line, scripts, ribbon customization.

## `master.close_form_editor`

Close form editor: Save the open forms, close them and return to the project

Channels: menus, command line, scripts, ribbon customization.

## `master.close_outline_editor`

Close outline editor: Save the open outlines, close them and return to the project

Channels: menus, command line, scripts, ribbon customization.

## `master.close_plot_frame_editor`

Close plot frame editor: Save the open plot frames, close them and return to the project

Channels: menus, command line, scripts, ribbon customization.

## `master.close_symbol_editor`

Close symbol editor: Close the open symbols and return to the project

Channels: menus, command line, scripts, ribbon customization.

## `master.complete_project`

Complete project: Copy the master data the project references but does not store from the master data folders

Channels: menus, command line, scripts, ribbon customization.

## `master.copy_form`

Copy form…: Copy a form under a new name and open the copy

Channels: menus, command line, scripts, ribbon customization.

## `master.copy_outline`

Copy outline…: Copy an outline under a new name and open the copy

Channels: menus, command line, scripts, ribbon customization.

## `master.copy_plot_frame`

Copy plot frame…: Copy a plot frame under a new name and open the copy

Channels: menus, command line, scripts, ribbon customization.

## `master.copy_symbols`

Copy symbols…: Copy symbols into their own or another library, with or without their variants

Channels: menus, command line, scripts, ribbon customization.

## `master.delete_variant`

Delete variant: Delete the variant shown on the selected page

Channels: menus, command line, scripts, ribbon customization.

## `master.export_symbols`

Export symbols…: Write symbols into a folder, one exchange file each with all variants

Channels: menus, command line, scripts, ribbon customization.

## `master.form_properties`

Form properties…: Form type, handling, rows and columns of the form being edited

Channels: menus, command line, scripts, ribbon customization.

## `master.forms`

Open form…: Open forms of the forms folder in the form editor

Channels: menus, command line, scripts, ribbon customization.

## `master.function_definitions`

Function definitions: Browse the function definitions and add your own

Channels: menus, command line, scripts, ribbon customization.

## `master.import_nc_file`

Generate drilling patterns/outlines…: Read a Perforex/Secarex file as a user outline or a drilling pattern

Channels: menus, command line, scripts, ribbon customization.

## `master.import_symbol`

Import symbol…: Add a symbol exchange file to a library

Channels: menus, command line, scripts, ribbon customization.

## `master.import_symbol_library`

Import symbol library…: Read a symbol library exchange file into a new library

Channels: menus, command line, scripts, ribbon customization.

## `master.install_examples`

Install examples: Install the delivered macros, sample basic projects and sample parts that are missing

Channels: menus, command line, scripts, ribbon customization.

## `master.new_form`

New form…: Create a form of a report type and open it

Channels: menus, command line, scripts, ribbon customization.

## `master.new_outline`

New outline…: Create an outline of a type that stays and open it

Channels: menus, command line, scripts, ribbon customization.

## `master.new_plot_frame`

New plot frame…: Create a plot frame from the standard one and open it

Channels: menus, command line, scripts, ribbon customization.

## `master.new_symbol`

New symbol…: Create a symbol in a library

Channels: menus, command line, scripts, ribbon customization.

## `master.new_symbol_library`

New symbol library…: Create a symbol library in the symbols folder

Channels: menus, command line, scripts, ribbon customization.

## `master.new_variant`

New variant…: Add a variant of the symbol made from one it has, turned or flipped

Channels: menus, command line, scripts, ribbon customization.

## `master.next_symbol`

Next symbol: Show the same variant of the next open symbol

Channels: menus, command line, scripts, ribbon customization.

## `master.number_symbol_points`

Number connection points…: Number the connection points of the selected variant 1, 2, … by position

Channels: menus, command line, scripts, ribbon customization.

## `master.outline_properties`

Outline properties…: The file, type and description of the outline being edited

Channels: menus, command line, scripts, ribbon customization.

## `master.outlines`

Open outline…: Open extrusion outlines, NC outlines and copper forms of the macros folder

Channels: menus, command line, scripts, ribbon customization.

## `master.parts`

Parts management: Open parts management

Channels: menus, command line, scripts, ribbon customization.

## `master.plot_frame_properties`

Plot frame properties…: Sheet size, columns, rows and reporting direction of the plot frame being edited

Channels: menus, command line, scripts, ribbon customization.

## `master.plot_frames`

Open plot frame…: Open plot frames of the plot frames folder in the plot frame editor

Channels: menus, command line, scripts, ribbon customization.

## `master.previous_symbol`

Previous symbol: Show the same variant of the previous open symbol

Channels: menus, command line, scripts, ribbon customization.

## `master.print_forms`

Print forms…: Print forms of the forms folder

Channels: menus, command line, scripts, ribbon customization.

## `master.print_plot_frames`

Print plot frames…: Print plot frames of the plot frames folder

Channels: menus, command line, scripts, ribbon customization.

## `master.print_symbol_library`

Print symbol library…: Print a symbol library's symbols laid out on overview pages

Channels: menus, command line, scripts, ribbon customization.

## `master.restore_master_data`

Restore master data…: Restore master data of one type from a backup file

Channels: menus, command line, scripts, ribbon customization.

## `master.save_forms`

Save forms: Check the open forms and write them into the forms folder

Channels: menus, command line, scripts, ribbon customization.

## `master.save_outlines`

Save outlines: Write the open outlines into their files

Channels: menus, command line, scripts, ribbon customization.

## `master.save_plot_frames`

Save plot frames: Write the open plot frames into the plot frames folder

Channels: menus, command line, scripts, ribbon customization.

## `master.save_symbols`

Save symbols: Write the open symbols into their library

Channels: menus, command line, scripts, ribbon customization.

## `master.scale_symbol_library`

Copy and scale library…: Copy a symbol library onto another grid, its texts kept or scaled

Channels: menus, command line, scripts, ribbon customization.

## `master.symbol_arrangements`

Arrangements…: Named sets of placed properties of the variant shown: show, add, delete, default

Channels: menus, command line, scripts, ribbon customization.

## `master.symbol_contact_image`

Contact image…: The contact image the components of the variant shown show: in their path, on them, or none

Channels: menus, command line, scripts, ribbon customization.

## `master.symbol_libraries`

Symbol libraries…: Choose the project's symbol libraries, their preceding signs and default variants

Channels: menus, command line, scripts, ribbon customization.

## `master.symbol_library_properties`

Library properties…: Description, version and the facts of a symbol library; export it

Channels: menus, command line, scripts, ribbon customization.

## `master.symbol_properties`

Symbol properties…: Name, description, function definition and logic of the symbol being edited

Channels: menus, command line, scripts, ribbon customization.

## `master.symbols`

Open symbol…: Open symbols of a library in the symbol editor

Channels: menus, command line, scripts, ribbon customization.

## `master.synchronize_project`

Synchronize project…: Compare the project's master data with the master data folders and transfer items either way

Channels: menus, command line, scripts, ribbon customization.

## `master.synchronize_system`

Synchronize system master data…: Compare the master data folders with the master data shipped with the program and take over shipped items

Channels: menus, command line, scripts, ribbon customization.

## `master.tags`

Tag management…: Tags of symbols: create, rename, copy, merge, delete, import and export

Channels: menus, command line, scripts, ribbon customization.

## `master.update_macro_collection`

Update macro collection: Read the macros folder again for the insert center's window and symbol macros

Channels: menus, command line, scripts, ribbon customization.

## `master.update_project`

Update project: Replace the project's master data by newer items of the master data folders

Channels: menus, command line, scripts, ribbon customization.

## `master.update_symbol_libraries`

Update symbol libraries…: Compare the project's symbol libraries with their files and take over changed graphics

Channels: menus, command line, scripts, ribbon customization.

## `masterdata`

Master data: Update the project's master data from the master data folders

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | UPDATEPROJECT | no |  | UPDATEPROJECT |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |

## `mcp.export_audit`

Export agent audit log: Write the log of every agent call to a CSV file (MCP-010)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `File` | The CSV file to write | no |  |  |

## `mcp.stop_all`

Stop all agents: End every agent session and refuse every call waiting for an answer (MCP-010)

Channels: menus, command line, scripts.

## `page.copy_from_project`

Copy pages from project…: Copy pages from another project into this one

Channels: menus, command line, scripts, ribbon customization.

## `page.count_per_property`

Number of pages / Page names per property: Pages compared by the project's counting property learn how many they are, their names and their own counter

Channels: menus, command line, scripts, ribbon customization.

## `page.delete`

Delete page: Delete the selected page

Channels: menus, command line, scripts, ribbon customization.

## `page.insert_macro`

Insert page macro…: Insert the pages of page macros, each placed in the structure like copied pages

Channels: menus, command line, scripts, ribbon customization.

## `page.new`

New page…: Create a page; without a name the New page dialog opens

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `type` | The page type | yes | schematic | schematic, single_line, overview, graphics, panel_layout, fluid, pid, title_page, report, external, topology, fluid_overview, pre_planning |
| `name` | The page name | yes |  |  |
| `description` | The page description | yes |  |  |
| `function` | Its function designation | yes |  |  |
| `location` | Its location designation | yes |  |  |

## `page.next`

Next page: Open the next page in output order

Channels: menus, command line, scripts, ribbon customization. Shortcut: PageDown.

## `page.number`

Number pages…: Renumber the selected pages

Channels: menus, command line, scripts, ribbon customization.

## `page.open`

Open page: Open the selected pages in the graphical editor

Channels: menus, command line, scripts, ribbon customization.

## `page.open_in_window`

Open in new window: Open the selected pages in the main working window, else in a new undocked editor

Channels: menus, command line, scripts, ribbon customization.

## `page.previous`

Previous page: Open the previous page in output order

Channels: menus, command line, scripts, ribbon customization. Shortcut: PageUp.

## `page.properties`

Page properties…: Edit the properties of the selected pages

Channels: menus, command line, scripts, ribbon customization.

## `page.rename`

Rename page: Rename the selected page in the navigator; in the list, edit the cell under the cursor; in the editor, edit the selected text in place

Channels: menus, command line, scripts, ribbon customization. Shortcut: F2.

## `page.save_macro`

Save as page macro…: Save the selected pages, or consecutive pages from the open one, as a page macro

Channels: menus, command line, scripts, ribbon customization.

## `page.update_paths`

Update path designations: Number the paths of every page by the project's path numbering settings

Channels: menus, command line, scripts, ribbon customization.

## `parts.catalog`

Parts catalog portal…: Search manufacturers' parts and import them, place their macros or request missing ones

Channels: menus, command line, scripts, ribbon customization.

## `parts.cloud_sync`

Synchronize cloud parts…: Compare the local copy of the cloud parts database with the cloud and ask what to transfer

Channels: menus, command line, scripts, ribbon customization.

## `parts.cloud_upload`

Upload parts data…: Upload parts or a parts database file into a cloud parts database or the parts library

Channels: menus, command line, scripts, ribbon customization.

## `parts.library_delete_local`

Delete local library data: Remove the downloaded library collection; the parts source is chosen anew

Channels: menus, command line, scripts, ribbon customization.

## `parts.library_update`

Update from library: Replace the local data of the library collection in use with its current releases

Channels: menus, command line, scripts, ribbon customization.

## `parts.upload_to_library`

Upload parts to the library: Upload parts of the parts database as library drafts (Designers)

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Parts` | Part variants as number:variant, separated by semicolons; empty for every part | yes |  |  |

## `partslist`

Parts list: Export or import the bill of materials, exchange parts with parts management, delete stored part properties

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `REFERENCEDDATA` | Export from parts management: 1 also writes the records and files the parts refer to | yes | 0 | 0, 1 |
| `TYPE` | IMPORT, EXPORT, IMPORTTOSYSTEM, EXPORTFROMSYSTEM or DELETESTOREDPROPERTIES | no |  |  |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `IMPORTFILE` | IMPORT, IMPORTTOSYSTEM: the file | yes |  |  |
| `EXPORTFILE` | EXPORT, EXPORTFROMSYSTEM: the file | yes |  |  |
| `FORMAT` | EXPORT: CSV or XLSX | yes | CSV |  |
| `FIELDASSIGNMENTSCHEME` | IMPORTTOSYSTEM: the field assignment | yes |  |  |
| `MODE` | 0 adds new parts, 1 updates existing ones, 2 both | yes | 0 | 0, 1, 2 |
| `ADDITIONAL_LANGUAGE` | Import into parts management: 1 adds the file's languages to the texts, else it replaces them | yes | 0 | 0, 1 |
| `CONFIGSCHEME` | DELETESTOREDPROPERTIES: the scheme of the properties to delete | yes |  |  |

## `partsmanagementapi`

Parts management: Import parts into parts management or export its records, by name, number or filter

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `REFERENCEDDATA` | Export from parts management: 1 also writes the records and files the parts refer to | yes | 0 | 0, 1 |
| `TYPE` | IMPORT, EXPORT, EXPORTPARTS, EXPORTMANUFACTURERS, EXPORTCONSTRUCTIONS, EXPORTCONNECTIONPATTERNS, EXPORTACCESSORYLISTS or EXPORTACCESSORYPLACEMENTS | no |  |  |
| `IMPORTFILE` | IMPORT: the file | yes |  |  |
| `EXPORTFILE` | The export types: the file | yes |  |  |
| `ADDITIONAL_LANGUAGE` | Import into parts management: 1 adds the file's languages to the texts, else it replaces them | yes | 0 | 0, 1 |
| `FILTERSCHEME` | Parts: the filter; all without | yes |  |  |
| `MANUFACTURER` | An address; MANUFACTURER1, … | yes |  |  |
| `CONSTRUCTION` | A drilling pattern; CONSTRUCTION1, … | yes |  |  |
| `CONNECTIONPOINTPATTERN` | A connection point pattern; CONNECTIONPOINTPATTERN1, … | yes |  |  |
| `ACCESSORYLIST` | An accessory list; ACCESSORYLIST1, … | yes |  |  |
| `ACCESSORYPLACEMENT` | An accessory placement; ACCESSORYPLACEMENT1, … | yes |  |  |
| `MODE` | IMPORT: 0 adds new parts, 1 updates existing ones, 2 both | yes | 0 | 0, 1, 2 |
| `PARTNUMBER` | A part number; PARTNUMBER1, PARTNUMBER2, … for several | yes |  |  |
| `PROPERTYID1` | EXPORTPARTS: a part property; with PROPERTYVALUE1, PROPERTYID2, … filters | yes |  |  |
| `PROPERTYVALUE1` | EXPORTPARTS: the value PROPERTYID1 must have | yes |  |  |

## `plcservice`

PLC service: Exchange PLC data, generate the PLC schematic or export an assignment list

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | GENERATEPLCSCHEMATIC, EXPORTASSIGNMENTLIST, EXPORTADDRESSOVERVIEW, BUSDATAEXPORT or BUSDATAIMPORT | no |  |  |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `CONFIGFILE` | A saved generation configuration | yes |  |  |
| `SINGLELINEPAGES` | 1: single-line pages | yes | 0 | 0, 1 |
| `MULTILINEPAGES` | 1: multi-line pages | yes | 0 | 0, 1 |
| `OVERVIEWS` | 1: I/O overviews | yes | 0 | 0, 1 |
| `RACKOVERVIEWS` | 1: rack overviews | yes | 0 | 0, 1 |
| `PLCSTATION` | EXPORTASSIGNMENTLIST, EXPORTADDRESSOVERVIEW: the CPU's station ID | yes |  |  |
| `PLCCPU` | EXPORTASSIGNMENTLIST, EXPORTADDRESSOVERVIEW: the CPU, by its full name or its own; addresses without a CPU when empty | yes |  |  |
| `CONVERTERID` | BUSDATAEXPORT: aml (default), twincat3, nexeed, logicad3, iqworks, plcnext, studio5000, tia, tiaselection or step7classic; all write AutomationML | yes |  |  |
| `CONFIGURATIONPROJECT` | The configuration project | yes |  |  |
| `DESTINATIONFILE` | BUSDATAEXPORT: the file, or the directory for step7classic; EXPORTADDRESSOVERVIEW: the file, .csv or text | yes |  |  |
| `OVERWRITE` | 1 replaces an existing file | yes | 0 | 0, 1 |
| `FORMAT` | The AutomationML version, 1.0 to 1.4; the program's latest when empty | yes |  |  |
| `EXPORTPORTSPECIFICINTERCONNECTION` | 0 or 1 | yes | 1 | 0, 1 |
| `EXPORTACCESSORIES` | 0 or 1 | yes | 1 | 0, 1 |
| `EXPORTDRIVES` | 0 or 1 | yes | 0 | 0, 1 |
| `EXPORTDEVICESPECIFICCONFIGURATIONVALUES` | 0 or 1 | yes | 0 | 0, 1 |
| `LANGUAGE` | The main language; the project's first when empty | yes |  |  |
| `SOURCEFILE` | BUSDATAIMPORT: the file | yes |  |  |
| `IMPORTMATCH` | 0 by ids (default), 1 by device tags, 2 none (all new) | yes | 0 | 0, 1, 2 |
| `ASSIGNMENTLISTFILE` | The assignment list's file | yes |  |  |

## `plugin.manage`

Plug-ins…: The loaded plug-ins: load, unload and run their menu items

Channels: menus, command line, scripts, ribbon customization.

## `preparemacros`

Prepare macros: Prepare a macro project's boxes for automatic generation

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `PROJECTNAME` | The macro project, as edit finds it | yes |  |  |
| `PAGENAME1` | Only the boxes of these pages; PAGENAME2, … | yes |  |  |
| `GroupMacroBoxes` | 1 groups each box with its content | yes | 1 | 0, 1 |
| `GroupPageMacros` | 1 groups the content of each page macro's pages | yes | 0 | 0, 1 |
| `SetHandleActive` | 1 activates the boxes' handles | yes | 0 | 0, 1 |

## `print`

Print: Print pages or the project without the dialog

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | PROJECT prints the project, PAGES the pages | yes | PROJECT | PROJECT, PAGES |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `PAGENAME` | The page to print, by full name | yes |  |  |
| `PRINTERNAME` | The printer; the system's default without | yes |  |  |
| `NUMBER` | Copies | yes | 1 |  |
| `PRINTCOLLATE` | 1 collates the copies | yes | 1 | 0, 1 |
| `PRINTREVERSE` | 1 prints in reverse order | yes | 0 | 0, 1 |
| `DESTINATIONFILE` | Print into this file instead | yes |  |  |
| `USEPAGEFILTER` | 1 prints the pages the page filter lets through | yes | 0 | 0, 1 |
| `PRINTCHANGEDPAGES` | 1 prints only the changed pages | yes | 0 | 0, 1 |

## `production.create_order`

Create a production order: Create a production order from the open project on the connected server (BLD-029)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Name` | The order's name | no |  |  |
| `Workplace` | The workplace it is assigned to | yes |  |  |

## `production.open_link`

Open an order link: Open the production order a link names, in its work step at its enclosure (BLD-031)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Link` | The order link | no |  |  |

## `project.backup`

Back up project…: Back up the project to a single file, with a description

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `target` | The backup file; without it the Back up dialog opens | yes |  |  |
| `description` | The backup's description | yes |  |  |
| `referenced` | 1 also backs up referenced external files | yes | 0 | 0, 1 |

## `project.change_standard`

Change of standard…: Make a converted copy of the project for another standard: properties, rotation, plot frames, forms, symbols, structure and numbering

Channels: menus, command line, scripts.

## `project.close`

Close project: Close the current project

Channels: menus, command line, scripts, ribbon customization.

## `project.close_all`

Close all projects: Close every open project

Channels: menus, command line, scripts, ribbon customization.

## `project.copy`

Copy project…: Copy the project, entirely or in part

Channels: menus, command line, scripts, ribbon customization.

## `project.delete`

Delete project…: Close the current project and move it to the trash

Channels: menus, command line, scripts, ribbon customization.

## `project.export_dxf`

Export DXF/DWG…: Export pages as DXF or DWG files; without a folder the dialog opens

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `dir` | The output folder | yes |  |  |
| `entire` | 1 for the whole project, else the selected pages | yes | 0 | 0, 1 |

## `project.export_images`

Export image files…: Export pages as image files; without a folder the dialog opens

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `dir` | The output folder | yes |  |  |
| `entire` | 1 for the whole project, else the selected pages | yes | 0 | 0, 1 |

## `project.export_pdf`

Export PDF…: Export pages to PDF; without a file the PDF dialog opens

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `file` | The output file | yes |  |  |
| `entire` | 1 for the whole project, else the selected pages | yes | 0 | 0, 1 |

## `project.export_xml`

Export project…: Write the project to a project exchange file

Channels: menus, command line, scripts.

## `project.import_dxf`

Import DXF/DWG…: Import DXF or DWG drawings as new graphics pages

Channels: menus, command line, scripts, ribbon customization.

## `project.import_xml`

Import project…: Make a project from a project exchange file

Channels: menus, command line, scripts.

## `project.info_complete`

Output project information (complete): Show the project's information in the browser

Channels: menus, command line, scripts.

## `project.info_condensed`

Output project information (condensed): Show the project's information in the browser

Channels: menus, command line, scripts.

## `project.management`

Project management…: Manage the projects in the project folders

Channels: menus, command line, scripts, ribbon customization.

## `project.management_database`

Project management database…: Choose or create the file or SQL Server database project management keeps its lists in

Channels: menus, command line, scripts, ribbon customization.

## `project.new`

New project…: Create a new project; without a name the New project page opens

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+N.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `name` | The new project's name | yes |  |  |
| `dir` | Its folder | yes | the projects folder |  |
| `basic` | The basic project it is created from; it opens for shared editing | yes |  |  |

## `project.open`

Open project…: Open a project; without a path the Open page opens

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+O.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `path` | The project file | yes |  |  |
| `mode` | How it opens | yes | default | default, exclusive, readonly |

## `project.print`

Print…: Print pages

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+P.

## `project.read_customer_data`

Read customer data…: Copy an address of the parts database into the project's creator, customer or end customer

Channels: menus, command line, scripts.

## `project.reorganize`

Reorganize project…: Remove the space deleted data left behind and shrink the project database

Channels: menus, command line, scripts, ribbon customization.

## `project.restore`

Restore project…: Restore projects from backups

Channels: menus, command line, scripts, ribbon customization.

## `project.save_basic`

Create basic project…: Save the project as a basic project, a template for new projects

Channels: menus, command line, scripts, ribbon customization.

## `project.show_users`

Show users…: List who has the project open, with contact details and open mode

Channels: menus, command line, scripts, ribbon customization.

## `project.store_files`

Store referenced files…: Copy files the project refers to (documents, hyperlinked files, images) into the project folder

Channels: menus, command line, scripts, ribbon customization.

## `project.subprojects`

Store / file off subprojects…: File off working sections as subprojects and store them back

Channels: menus, command line, scripts.

## `project.sync_data`

Synchronize project data…: Take settings and schemes from another project into this one

Channels: menus, command line, scripts, ribbon customization.

## `project.working_sections`

Define working sections…: Choose the working sections you edit, or define them for everyone

Channels: menus, command line, scripts.

## `project.working_sections_admin`

Define working sections as project administrator…: Choose the working sections you edit, or define them for everyone

Channels: menus, command line, scripts.

## `projectmanagement`

Project management: Load a directory into project management, or reorganize a project

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | LOADDIRECTORY, READPROJECTINFO, REORGANIZE, CREATESNAPSHOTCOPY, EXPORTPROPERTYPLACEMENTSSCHEMAS, IMPORTPROPERTYPLACEMENTSSCHEMAS or CORRECTPROJECTITEMS | no |  |  |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `FILENAME` | The snapshot's project file, the project list or the file of the property arrangements | yes |  |  |
| `SCHEME` | CORRECTPROJECTITEMS: the representation type whose function becomes main first | yes | Multi-line | Multi-line, Single-line, Overview |
| `OVERWRITE` | IMPORTPROPERTYPLACEMENTSSCHEMAS: 1 replaces arrangements of the same name | yes | 0 | 0, 1 |
| `EXTENDEDMODE` | REORGANIZE: 1 also removes orphaned objects | yes | 0 | 0, 1 |
| `PROJECTSDIRECTORY` | LOADDIRECTORY: the directory; the projects directory without | yes |  |  |
| `SCANSUBDIRECTORIES` | LOADDIRECTORY: subdirectories too | yes | 1 | 0, 1 |

## `remote.stop`

Stop remote access: Take no calls from other programs until Seized Schematic is started again (UI-052)

Channels: menus, command line, scripts.

## `reports`

Reports: Generate or update reports

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | PROJECT, UPDATEPROJECT, PAGES, UPDATEMODELVIEWPAGES, CREATEMODELVIEWS, CREATECOPPERUNFOLDS or CREATEDRILLINGVIEWS | no |  |  |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `PAGENAME` | PAGES, UPDATEMODELVIEWPAGES: a page by full name; PAGENAME1, PAGENAME2, … for several | yes |  |  |
| `USEPAGEFILTER` | PAGES, UPDATEMODELVIEWPAGES: the pages the page filter lets through | yes | 0 | 0, 1 |
| `TEMPLATE1` | CREATE types: the template of the views; TEMPLATE2, … for more; every one of the kind without | yes |  |  |
| `REPLACEEXISTING` | CREATE types: 1 changes the views the project has instead of adding pages | yes | 0 | 0, 1 |

## `restore`

Restore: Restore a project or master data from a backup

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | PROJECT or MASTERDATA | no |  | PROJECT, MASTERDATA |
| `ARCHIVENAME` | The backup, with its path | no |  |  |
| `PROJECTNAME` | PROJECT: the project to restore as; the backup's without | yes |  |  |
| `DESTINATIONPATH` | MASTERDATA: where to restore; the category's folder without | yes |  |  |

## `route`

Route connections: Route 3D connections through cable ducts or freely

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `MODE` | DUCT (default) routes through the routing path network; FREE routes without ducts | yes | DUCT | DUCT, FREE |
| `CONNECTIONS` | Connection ids separated by semicolons; every routable connection when empty | yes |  |  |

## `routing3d.bundle`

Bundle routing connections: Number the bundles the routed connections are made up in

Channels: menus, command line, scripts.

## `routing3d.check_bundles`

Check bundles: Compare the wires through ties and protections with the diameters they take

Channels: menus, command line, scripts.

## `routing3d.delete_automatic`

Delete automatic routing paths: Remove the automatic routing paths of the open layout space

Channels: menus, command line, scripts.

## `routing3d.delete_routes`

Delete route: Remove the routes of every connection routed in a layout space

Channels: menus, command line, scripts.

## `routing3d.direction_automatic`

Routing direction: automatic: Set where the wires of the selected 3D placements look for the routing path network

Channels: menus, command line, scripts.

## `routing3d.direction_down`

Routing direction: down: Set where the wires of the selected 3D placements look for the routing path network

Channels: menus, command line, scripts.

## `routing3d.direction_left`

Routing direction: left: Set where the wires of the selected 3D placements look for the routing path network

Channels: menus, command line, scripts.

## `routing3d.direction_right`

Routing direction: right: Set where the wires of the selected 3D placements look for the routing path network

Channels: menus, command line, scripts.

## `routing3d.direction_up`

Routing direction: up: Set where the wires of the selected 3D placements look for the routing path network

Channels: menus, command line, scripts.

## `routing3d.fill`

Update fill capacity: Work out again how full the wire ducts and routing paths are, and show it

Channels: menus, command line, scripts.

## `routing3d.filter`

Connection filter: Choose which connections may use the selected wire ducts, routing paths and aids

Channels: menus, command line, scripts.

## `routing3d.free_route`

Free routing: Route the selected or framed connections along curves of their own, pipes with elbows

Channels: menus, command line, scripts.

## `routing3d.generate`

Generate routing path network: Join the wire ducts and routing paths of the chosen layout spaces, else of the open one, into their routing path networks

Channels: menus, command line, scripts.

## `routing3d.optimize_nets`

Optimize nets: Connect the points of nets along the shortest daisy chains

Channels: menus, command line, scripts.

## `routing3d.phase_busbars`

Generate phase busbar connections: Replace the connections between framed devices by a phase busbar

Channels: menus, command line, scripts.

## `routing3d.route`

Route: Route every connection whose ends are placed in a layout space through its routing path network

Channels: menus, command line, scripts.

## `routing3d.undo_net_optimization`

Undo net optimization: Go back from the daisy chains to the connections of the schematic

Channels: menus, command line, scripts.

## `routing3d.wiring_manager`

Wiring manager: List, filter, route and delete the routes of the connections placed in layout spaces

Channels: menus, command line, scripts.

## `script.load`

Load script…: Load a script: its actions, menu items and event handlers stay until it is unloaded

Channels: menus, command line, scripts, ribbon customization.

## `script.run`

Run script…: Run the @start function of a script file

Channels: menus, command line, scripts, ribbon customization.

## `script.scripts`

Scripts…: The loaded scripts: run their menu items or unload them

Channels: menus, command line, scripts, ribbon customization.

## `search`

Search: Search the project; the hits go into the search results, their number into result

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | DEVICETAG, ALLPROPERTIES, TEXTS, PAGEDATA or PROJECTDATA | no |  |  |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `SEARCHITEM` | What to find | no |  |  |
| `CASESENSITIVE` | 1 matches the case | yes | 0 | 0, 1 |
| `WHOLETEXT` | 1 matches whole texts only | yes | 0 | 0, 1 |
| `LOGICPAGES` | 1 searches logic pages | yes | 1 | 0, 1 |
| `GRAPHICPAGES` | 1 searches graphic pages | yes | 1 | 0, 1 |
| `EVALUATIONPAGES` | 1 searches report pages | yes | 1 | 0, 1 |
| `NOTPLACEDFUNCTIONS` | 1 searches unplaced functions | yes | 1 | 0, 1 |
| `FILTERSCHEME` | Only functions this function filter lets through | yes |  |  |

## `selectionset`

Selection set: The current project, the selected projects, pages or layout spaces, under the parameter TYPE names

Channels: menus, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | What to return | no |  | PROJECT, PROJECTS, PAGES, LAYOUTSPACES |

## `settings.bending_tables`

Bending tables…: Edit the bending tables: length corrections per material thickness, bending radius and angle

Channels: menus, command line, scripts, ribbon customization.

## `settings.change_standard_assignments`

Stored change-of-standard assignments…: The master data assignments and symbol schemes the change of standard reuses; deleted rows are gone for every project

Channels: menus, command line, scripts.

## `settings.keys`

Keyboard shortcuts…: Assign keyboard shortcuts to commands

Channels: menus, command line, scripts, ribbon customization.

## `settings.macro_update`

Update macros / Exchange macro variant…: The settings scheme of updating macros and exchanging their variants

Channels: menus, command line, scripts, ribbon customization.

## `settings.open`

Settings…: Open the settings dialog

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Comma.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `search` | Text the settings tree is filtered by | yes |  |  |

## `settings.reset`

Reset settings: Reset settings to defaults

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `prefix` | The settings whose path starts with it | no |  |  |

## `settings.rights_management`

Rights management…: Operating mode, users and permission groups with their rights; administrators only

Channels: menus, command line, scripts.

## `settings.set`

Set setting: Change a setting

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `path` | The setting's path, e.g. user.gui.language | no |  |  |
| `value` | Its new value, as text | no |  |  |

## `subprojects`

Subprojects: File off a working section as a subproject, or store a subproject back

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | FILEOFF or STORE | no |  | FILEOFF, STORE |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `SPNR` | STORE: the subproject number | yes |  |  |
| `SCHEME` | FILEOFF: the working section's page filter scheme | yes |  |  |
| `DESTINATIONPATH` | FILEOFF: the folder; the project's without | yes |  |  |
| `EXPANDONLY` | FILEOFF: 1 lets the subproject only be extended | yes | 0 | 0, 1 |
| `STOREANYWAY` | STORE: 1 stores although the section was changed in the original or the subproject holds more than it | yes | 0 | 0, 1 |

## `synchronize`

Synchronize: Synchronize representation types, or parts between the project and the parts database

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | MULTILINE, SINGLELINE, OVERVIEW, SYSTEMPARTSTOPROJECT, PARTSTOSYSTEM, UPDATEPROJECTPARTS (newer database parts) or COMPLETEPROJECTPARTS (used parts the project lacks) | no |  |  |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `STOREMODE` | SYSTEMPARTSTOPROJECT: 0 adds the parts the project lacks | yes | 0 |  |

## `textdiscipline.generate_code`

Generate text code: Write a text discipline's files of a project into its output folder (ECM-038)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, by name | no |  |  |
| `Discipline` | The text discipline, by name | no |  |  |

## `textdiscipline.generate_structure`

Generate text structure: Arrange a text discipline's components of a project (ECM-018)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, by name | no |  |  |
| `Discipline` | The text discipline, by name | no |  |  |

## `textdiscipline.open_internal`

Open generated text: Open the generated text in the workbench (ECU-087)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, by name | no |  |  |
| `Discipline` | The text discipline, by name | no |  |  |

## `textdiscipline.open_os`

Open generated text with the system: Open the generated text in the system's editor (ECU-087)

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Project` | The configurator project, by name | no |  |  |
| `Discipline` | The text discipline, by name | no |  |  |

## `tools.assistant`

Assistant…: Ask the organization's AI assistant about the project and the data on the server, and have it change the project

Channels: menus, command line, scripts, ribbon customization.

## `tools.automation_run`

Automated processing…: Run the actions of an automated processing scheme on the project or the selected pages

Channels: menus, command line, scripts, ribbon customization.

## `tools.automation_settings`

Settings: Automated processing…: Create and edit automated processing schemes

Channels: menus, command line, scripts, ribbon customization.

## `tools.cables_to_manual`

Automatic to manual: Keep the selected generated cables, or all, through later generation runs

Channels: menus, command line, scripts, ribbon customization.

## `tools.check`

Check project: Run the project check

Channels: menus, command line, scripts, ribbon customization.

## `tools.clean_up`

Clean up project…: Correct terminal and plug data by a clean-up scheme

Channels: menus, command line, scripts, ribbon customization.

## `tools.comments_import`

Import PDF comments…: Import the comments reviewers added to a PDF export of the project

Channels: menus, command line, scripts, ribbon customization.

## `tools.comments_navigator`

Comments navigator: Open the comments navigator

Channels: menus, command line, scripts, ribbon customization.

## `tools.compress`

Compress project…: Remove data the project no longer uses, by a compression scheme

Channels: menus, command line, scripts, ribbon customization.

## `tools.connection_numbering`

Connection numbering…: Schemes of filter, placement, format groups and display for numbering connections

Channels: menus, command line, scripts, ribbon customization.

## `tools.copper_unfolds`

Copper unfolds…: List, update, freeze and number the project's copper unfolds, and generate pages of them

Channels: menus, command line, scripts, ribbon customization.

## `tools.delete_automatic_cables`

Delete automatically generated cables: Remove generated cable definition lines and points of the selection's pages (Shift: of the project)

Channels: menus, command line, scripts, ribbon customization.

## `tools.designation_sets`

Connection point designations…: Per function definition the designation sets new functions are offered, the first their default

Channels: menus, command line, scripts, ribbon customization.

## `tools.dictionary`

Dictionary…: Create, open and edit the dictionary used for translation

Channels: menus, command line, scripts, ribbon customization.

## `tools.drilling_views`

2D drilling views…: List, update, freeze and number the project's 2D drilling views, and generate pages of them

Channels: menus, command line, scripts, ribbon customization.

## `tools.enclosure_weight`

Calculate total enclosure weight: Calculate every enclosure's total weight from its parts, lengths and routed connections

Channels: menus, command line, scripts, ribbon customization.

## `tools.generate_cables`

Generate cables…: Give the cable connections of the selection, or of the project, cables, then number them

Channels: menus, command line, scripts, ribbon customization.

## `tools.identifier_subclasses`

Identifier subclasses…: Schemes of identifier subclasses with their task, product examples and comment

Channels: menus, command line, scripts, ribbon customization.

## `tools.identifiers`

Identifiers…: Per function definition the identifiers new devices take, the first the default

Channels: menus, command line, scripts, ribbon customization.

## `tools.labeling`

Labeling…: Export manufacturing data and labels through a scheme

Channels: menus, command line, scripts, ribbon customization.

## `tools.machining_export`

Machining export…: Export the drill holes and cut-outs of the selected items as NC-DXF or drilling templates

Channels: menus, command line, scripts, ribbon customization.

## `tools.messages`

Messages: Open message management

Channels: menus, command line, scripts, ribbon customization.

## `tools.model_views`

Model views…: List, update, freeze and number the project's model views, and generate pages of them

Channels: menus, command line, scripts, ribbon customization.

## `tools.network`

Network settings…: Set the proxy, test the connections the program uses, and choose TLS version, log and sign-in browser

Channels: menus, command line, scripts, ribbon customization.

## `tools.number_cables`

Number cables…: Number the DTs of the selected cables, or of all, by a scheme

Channels: menus, command line, scripts, ribbon customization.

## `tools.number_plc`

Number using PLC data…: Number the terminals, pins and devices connected to the selected PLC connection points from their PLC data

Channels: menus, command line, scripts, ribbon customization.

## `tools.numbering`

Number devices…: Renumber the devices of the selected components or pages, or of the project, per identifier

Channels: menus, command line, scripts, ribbon customization.

## `tools.numbering_formats`

Numbering formats…: Per device group whether new devices are numbered and their DT format

Channels: menus, command line, scripts, ribbon customization.

## `tools.parts_database`

Parts database…: Choose, create or set up the central parts database

Channels: menus, command line, scripts, ribbon customization.

## `tools.power_dissipation`

Calculate total power dissipation: Calculate each placement's power dissipation and the total of the air-conditioning fields chosen

Channels: menus, command line, scripts, ribbon customization.

## `tools.power_distribution_check`

Check power dissipation distribution: Report air-conditioning fields whose upper or lower half carries at least 25 % more power dissipation

Channels: menus, command line, scripts, ribbon customization.

## `tools.production_client`

Production client: Switch to the production client for the workshop (BLD-051)

Channels: menus, command line, scripts, ribbon customization.

## `tools.project_generator`

Project generator: Open the project generator: authoring libraries (Designers) or generating from them (BLD-001)

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `Area` | generation, or authoring (Designers only) | yes | generation |  |

## `tools.project_reports`

Generate project reports: Generate the reports of all active templates and update all other reports

Channels: menus, command line, scripts, ribbon customization.

## `tools.property_arrangements`

Property arrangements…: Manage the project's saved property arrangements

Channels: menus, command line, scripts, ribbon customization.

## `tools.remove_translation`

Remove translation…: Delete the project's texts in chosen languages

Channels: menus, command line, scripts, ribbon customization.

## `tools.reports`

Reports…: Generate reports

Channels: menus, command line, scripts, ribbon customization.

## `tools.seat_administration`

Seat server administration…: Set up a seat server: bundles of modules, who may use and borrow them, the usage log and the standby server

Channels: menus, command line, scripts, ribbon customization.

## `tools.seat_monitor`

Seat monitor…: Show who uses which modules of a seat server now

Channels: menus, command line, scripts, ribbon customization.

## `tools.seats`

Seats…: Connect to a seat server, choose a bundle of modules, borrow a seat for work without a connection, and ask for modules

Channels: menus, command line, scripts, ribbon customization.

## `tools.sql_server`

SQL Server database…: Test the connection to an SQL Server database, create one, or use it for the parts

Channels: menus, command line, scripts, ribbon customization.

## `tools.translate`

Translate…: Translate project texts

Channels: menus, command line, scripts, ribbon customization.

## `tools.translation_settings`

Translation settings…: The project's translation languages, translated page types and extent

Channels: menus, command line, scripts, ribbon customization.

## `tools.translation_test`

Test translation…: Check what the dictionary translates a text to

Channels: menus, command line, scripts, ribbon customization.

## `tools.verify_project`

Verify project…: Verify the project against a comparison project: settings, properties, structures, layers and checks

Channels: menus, command line, scripts.

## `tools.wire_fabrication`

Wire fabrication…: Export the routed wires of the selection or the project for a wire processing machine

Channels: menus, command line, scripts, ribbon customization.

## `tools.wire_removal_list`

Removal list…: List the exported wires whose connections were deleted or changed since

Channels: menus, command line, scripts, ribbon customization.

## `topology.change_route`

Change route…: Move connections routed through the selected path to another path

Channels: menus, command line, scripts, ribbon customization.

## `topology.route`

Route: Route the selected connections, or the project's, through the topology network

Channels: menus, command line, scripts, ribbon customization.

## `translate`

Translate: Translate the project or pages, remove languages, exchange the dictionary

Channels: menus, command line, scripts.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `TYPE` | TRANSLATEPROJECT, TRANSLATEPAGES, REMOVELANGUAGE, EXPORTMISSINGTRANSLATIONS, IMPORTTOTRANSDB or EXPORTFROMTRANSDB | no |  |  |
| `PROJECTNAME` | The project, as edit finds it | yes |  |  |
| `LANGUAGE` | The languages, comma-separated; the source language is never removed | yes |  |  |
| `IMPORTFILE` | IMPORTTOTRANSDB: the dictionary file | yes |  |  |
| `EXPORTFILE` | EXPORTMISSINGTRANSLATIONS, EXPORTFROMTRANSDB: the file | yes |  |  |
| `PAGENAME` | TRANSLATEPAGES: a page; PAGENAME1, … for several | yes |  |  |
| `USEPAGEFILTER` | TRANSLATEPAGES: the pages the page filter lets through | yes | 0 | 0, 1 |

## `view.airflow_3d`

Airflow directions: Show where the placements of the open layout space draw in and blow out air

Channels: menus, command line, scripts, ribbon customization.

## `view.airflow_area_3d`

Areas reserved for airflow: Show the areas to keep free for the airflow

Channels: menus, command line, scripts, ribbon customization.

## `view.back`

Back: Show the previous view or page

Channels: menus, command line, scripts, ribbon customization.

## `view.base_point`

Base point shift: Show and enter coordinates relative to a point you pick; again to switch it off

Channels: menus, command line, scripts, ribbon customization. Shortcut: O.

## `view.cable_connection_points`

Cable connection points: Mark the cable connection points with an arrow

Channels: menus, command line, scripts, ribbon customization.

## `view.connection_directions_3d`

Connection point directions: Show the direction wires leave each connection point in as a red arrow

Channels: menus, command line, scripts.

## `view.connection_points_3d`

Connection point designations: Show the connection points of 3D placements as red cuboids with their designations, the placements see-through

Channels: menus, command line, scripts.

## `view.cooled_area_3d`

Air-conditioned areas: Show how far the climate control units' cold air reaches

Channels: menus, command line, scripts, ribbon customization.

## `view.coordinate_input`

Coordinate input…: Move the cursor to coordinates you enter; a running command picks the point there

Channels: menus, command line, scripts, ribbon customization. Shortcut: P.

## `view.customize_ribbon`

Customize ribbon…: Edit the quick access toolbar and the ribbon tabs

Channels: menus, command line, scripts, ribbon customization.

## `view.drilling_view_3d`

Drilling view: Show the drilling patterns' holes and the cut-outs through transparent placements

Channels: menus, command line, scripts.

## `view.edit_background`

Edit background: Make elements on background layers selectable and editable; again to stop

Channels: menus, command line, scripts, ribbon customization.

## `view.empty_texts`

Empty texts: Show or hide texts without content

Channels: menus, command line, scripts, ribbon customization.

## `view.external_targets`

External targets: Mark the external connection points with an arrow

Channels: menus, command line, scripts, ribbon customization.

## `view.fill_3d`

Fill capacity: Show how full the wire ducts and routing paths are

Channels: menus, command line, scripts.

## `view.form_paths`

Form rows and columns: Draw the division of form pages into rows and columns

Channels: menus, command line, scripts, ribbon customization.

## `view.forward`

Forward: Show the next view or page again

Channels: menus, command line, scripts, ribbon customization.

## `view.further_navigators`

Further navigators: Open the additional navigators of the project groups, or close them when all are open

Channels: menus, command line, scripts, ribbon customization.

## `view.grid`

Grid: Show or hide the grid

Channels: menus, command line, scripts, ribbon customization.

## `view.hide_placeholders`

Hide placeholder texts: Hide the placeholder texts on form pages, for editing the graphics

Channels: menus, command line, scripts, ribbon customization.

## `view.increment`

Select increment…: Set how far the keyboard cursor moves: grid steps or drawing units, X and Y

Channels: menus, command line, scripts, ribbon customization. Shortcut: S.

## `view.insertion_points`

Insertion points: Show or hide the insertion points of texts

Channels: menus, command line, scripts, ribbon customization. Shortcut: I.

## `view.invisible`

Invisible elements: Show or hide invisible elements

Channels: menus, command line, scripts, ribbon customization. Shortcut: U.

## `view.layers`

Layer management: Show or hide the layer management panel

Channels: menus, command line, scripts, ribbon customization.

## `view.layout_space_views`

Layout space views: Show or hide the ten saved views of the open layout space

Channels: menus, command line, scripts, ribbon customization.

## `view.minimize_ribbon`

Minimize the ribbon: Show only the tab headers; a tab's commands open on click

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+F1.

## `view.mounting_aids`

Mounting aids: Show or hide placement areas, handles, mounting surfaces, points, lines, grids and base points in the 3D view

Channels: menus, command line, scripts.

## `view.navigator`

Page navigator: Show or hide the page navigator

Channels: menus, command line, scripts, ribbon customization.

## `view.net_tracking`

Net tracking: Click a connection line: its net is highlighted on every page

Channels: menus, command line, scripts, ribbon customization.

## `view.next_nc_record`

Next NC record: Show the NC record of the next machine

Channels: menus, command line, scripts, ribbon customization.

## `view.next_panel`

Next panel: Move focus to the next docked panel

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+F12.

## `view.potential_tracking`

Potential tracking: Click a connection: its potential is highlighted on every page

Channels: menus, command line, scripts, ribbon customization.

## `view.power_density_3d`

Power dissipation density: Colour the placements of the open layout space by power dissipation per footprint

Channels: menus, command line, scripts, ribbon customization.

## `view.preview`

Graphical preview: Show or hide page thumbnails

Channels: menus, command line, scripts, ribbon customization.

## `view.previous_nc_record`

Previous NC record: Show the NC record of the previous machine

Channels: menus, command line, scripts, ribbon customization.

## `view.properties`

Properties: Show or hide the properties panel

Channels: menus, command line, scripts, ribbon customization.

## `view.properties_as_numbers`

Properties as numbers: Show placed properties on symbol pages and placeholder texts on form pages as numbers, printed so too

Channels: menus, command line, scripts, ribbon customization.

## `view.relative_input`

Relative coordinate input…: Move the cursor by a distance, or an angle and length, from the last point

Channels: menus, command line, scripts, ribbon customization. Shortcut: Shift+R.

## `view.reset_layout`

Reset window layout: Restore the default panel arrangement

Channels: menus, command line, scripts, ribbon customization.

## `view.rotated_placements`

Rotated placements: Show the rotated placements of placed properties on symbol pages instead of the normal ones

Channels: menus, command line, scripts, ribbon customization.

## `view.routing_network_3d`

Routing path network: Show the routing paths of the open layout space

Channels: menus, command line, scripts.

## `view.routing_paths_3d`

Routing path view: Show what wires may run through: wire ducts, routing paths and aids; all else is see-through

Channels: menus, command line, scripts.

## `view.signal_tracking`

Signal tracking: Click a connection: its signal is highlighted on every page

Channels: menus, command line, scripts, ribbon customization.

## `view.synchronize_selection`

Synchronize selection: Select the selected objects in every navigator listing them, and their pages

Channels: menus, command line, scripts, ribbon customization.

## `view.system_messages`

System messages…: Show the messages about internal problems of this session

Channels: menus, command line, scripts, ribbon customization.

## `view.view3d`

3D view: Show or hide the 3D view

Channels: menus, command line, scripts, ribbon customization.

## `view.web_viewer`

Show in web viewer: Show the open project as published last, with its red-linings, and set their status

Channels: menus, command line, scripts, ribbon customization.

## `view.workspaces`

Workspaces…: Save, select and manage window layouts

Channels: menus, command line, scripts, ribbon customization.

| Parameter | Description | Optional | Default | Values |
|---|---|---|---|---|
| `apply` | A workspace to switch to instead of the dialog | yes |  |  |

## `view.zoom_in`

Zoom in: Magnify the view by 10 percent

Channels: menus, command line, scripts, ribbon customization.

## `view.zoom_out`

Zoom out: Reduce the view by 10 percent

Channels: menus, command line, scripts, ribbon customization.

## `view.zoom_page`

Entire page: Fit the whole page in the window

Channels: menus, command line, scripts, ribbon customization. Shortcut: Alt+3.

## `view.zoom_window`

Zoom window: Show an area as large as it fits: pick two corners (the running command waits)

Channels: menus, command line, scripts, ribbon customization. Shortcut: Z.

## `view3d.activate_surface`

Activate directly: Show one mounting surface with what stands on it and place there only

Channels: menus, command line, scripts.

## `view3d.adjust_x_axis`

Adjust X axis: Turn a mounting surface's X axis along an edge

Channels: menus, command line, scripts.

## `view3d.adjust_y_axis`

Adjust Y axis: Turn a mounting surface's Y axis along an edge

Channels: menus, command line, scripts.

## `view3d.adopt_length`

Adopt length: Place a rail or duct as long as another one, beside it

Channels: menus, command line, scripts.

## `view3d.aid_size`

Change size of range or cut-out: Move a corner of a routing range or wiring cut-out along an axis

Channels: menus, command line, scripts.

## `view3d.align_curve`

Align curve run tangentially: Make an end of a curve leave parallel to an edge

Channels: menus, command line, scripts.

## `view3d.align_horizontal`

Align horizontally: Put the middles of the selected items on one horizontal line of their surface

Channels: menus, command line, scripts.

## `view3d.align_on_grid`

Align on grid: Move the selected items to the nearest crossing of the 3D grid

Channels: menus, command line, scripts.

## `view3d.align_vertical`

Align vertically: Put the middles of the selected items on one vertical line of their surface

Channels: menus, command line, scripts.

## `view3d.area_size`

Change size of locked area: Move the sides of a locked area or a restricted cut-out area

Channels: menus, command line, scripts.

## `view3d.auxiliary_line`

Auxiliary line: Draw a line whose ends and crossings are snap points

Channels: menus, command line, scripts.

## `view3d.base_point`

Base point: Define a named base point of an item

Channels: menus, command line, scripts.

## `view3d.bend_angle`

Change elbow angle: Give an elbow of a piping run an angle other than 90°

Channels: menus, command line, scripts.

## `view3d.bend_radius`

Change bend radius: Give an elbow of a piping run a radius of its own

Channels: menus, command line, scripts.

## `view3d.bottom`

Bottom: Look at the 3D view from this viewpoint

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+7 (in the 3D view).

## `view3d.busbars`

Busbar system: Place a busbar system on a mounting surface

Channels: menus, command line, scripts.

## `view3d.c_rail`

C rail: Place a C rail by two points of a mounting surface

Channels: menus, command line, scripts.

## `view3d.change_length`

Change length: Lengthen or shorten a rail or duct at one end

Channels: menus, command line, scripts.

## `view3d.change_route`

Change route: Move connections from one routing path to another: source path, target path, connections

Channels: menus, command line, scripts.

## `view3d.clamp`

Clamp: Place a clamp that holds wires on a mounting surface

Channels: menus, command line, scripts.

## `view3d.connection_point`

Define connection point: Define a connection point of an item by a face and a point

Channels: menus, command line, scripts.

## `view3d.connection_point_direction`

Change connection point direction: Make the wires of a connection point, or of all points of an item, leave at right angles to a picked face

Channels: menus, command line, scripts.

## `view3d.control_point`

New control point: Add a control point to a curve

Channels: menus, command line, scripts.

## `view3d.copper_angle`

Change busbar angle: Turn the legs of a bent busbar about one of its bends

Channels: menus, command line, scripts.

## `view3d.copper_cut_outs`

Update multiple cut-outs: Work out again which cut-outs busbars take over, and give those of a busbar to others

Channels: menus, command line, scripts.

## `view3d.copper_length`

Change busbar length: Pick an end of a bent busbar and where it goes, or type how much longer it gets

Channels: menus, command line, scripts.

## `view3d.copper_new_position`

New busbar bending position: Bend a busbar at the place picked: over a wide side flat, over a narrow side edgewise

Channels: menus, command line, scripts.

## `view3d.copper_positions`

Change busbar bending positions: Move a bend or a leg of a busbar along its arrows; both ends stay where they are

Channels: menus, command line, scripts.

## `view3d.curve`

Curve: Draw a curve by its control points; the space bar ends it

Channels: menus, command line, scripts.

## `view3d.curve_run`

Change curve run: Move a control point of a curve along an axis

Channels: menus, command line, scripts.

## `view3d.cutout`

Cut-out: Place cut-outs on a mounting surface

Channels: menus, command line, scripts.

## `view3d.cutout_pattern`

From drilling pattern: Place the cut-outs of a drilling pattern on a mounting surface

Channels: menus, command line, scripts.

## `view3d.delete`

Delete: Delete the selected 3D items with all mounted on them, auxiliary lines and mounting aids

Channels: menus, command line, scripts. Shortcut: Delete (in the 3D view).

## `view3d.delete_bend`

Delete bending position: Take an elbow out of a piping run

Channels: menus, command line, scripts.

## `view3d.duplicate`

Duplicate: Copy the selected items: base point, target; several copies keep the distance

Channels: menus, command line, scripts. Shortcut: D (in the 3D view).

## `view3d.enclosure`

Enclosure: Place an enclosure with its mounting panel in the layout space

Channels: menus, command line, scripts.

## `view3d.entry_point`

Entry point into routing path network: Choose where the connections of the selected devices enter the network

Channels: menus, command line, scripts.

## `view3d.exchange_surfaces`

Exchange mounting surface: Exchange what stands on two mounting surfaces

Channels: menus, command line, scripts.

## `view3d.field_size`

Field size: Move the sides of the area of a mounting surface that is machined

Channels: menus, command line, scripts.

## `view3d.fit`

Fit: Make the selected rails and ducts end at a point

Channels: menus, command line, scripts.

## `view3d.front`

Front: Look at the 3D view from this viewpoint

Channels: menus, command line, scripts, ribbon customization.

## `view3d.group`

Group: Make the selected items one group, which is selected and moved together

Channels: menus, command line, scripts.

## `view3d.handle`

Handle: Define a point an item is placed by

Channels: menus, command line, scripts.

## `view3d.home`

Home view: Go to the home view of the 3D view

Channels: menus, command line, scripts, ribbon customization. Shortcut: Home (in the 3D view).

## `view3d.insert_macro`

Insert 3D macro: Choose a 3D macro and insert it onto mounting surfaces with the mouse

Channels: menus, command line, scripts.

## `view3d.interpret`

Automatic interpretation…: Give the selected or framed items the definitions and logic of a similar enclosure or 3D macro

Channels: menus, command line, scripts.

## `view3d.left`

Left: Look at the 3D view from this viewpoint

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+3 (in the 3D view).

## `view3d.line_up_bottom`

Line up to the bottom: Close the gaps between the selected items towards the bottom one

Channels: menus, command line, scripts.

## `view3d.line_up_end`

Line up against a rail end: Close up the selected items at one end of their rail

Channels: menus, command line, scripts.

## `view3d.line_up_left`

Line up to the left: Close the gaps between the selected items towards the left one

Channels: menus, command line, scripts.

## `view3d.line_up_right`

Line up to the right: Close the gaps between the selected items towards the right one

Channels: menus, command line, scripts.

## `view3d.line_up_top`

Line up to the top: Close the gaps between the selected items towards the top one

Channels: menus, command line, scripts.

## `view3d.locked_area`

Locked area: Draw an area of a mounting surface in which nothing may be placed

Channels: menus, command line, scripts.

## `view3d.measure`

Measure: Measure the distance between two points or edges

Channels: menus, command line, scripts.

## `view3d.mounting_grid`

Mounting grid: Define a grid of mounting points on a mounting surface

Channels: menus, command line, scripts.

## `view3d.mounting_line`

Mounting line: Define a line items are placed along

Channels: menus, command line, scripts.

## `view3d.mounting_point`

Mounting point: Define a point handles of other items go to

Channels: menus, command line, scripts.

## `view3d.mounting_rail`

Mounting rail: Place a mounting rail by two points of a mounting surface

Channels: menus, command line, scripts.

## `view3d.mounting_surface`

Mounting surface: Define a mounting surface on a face and those in the same plane

Channels: menus, command line, scripts.

## `view3d.move`

Move: Move the selected items: base point, target

Channels: menus, command line, scripts. Shortcut: V (in the 3D view).

## `view3d.move_bend`

Change bending positions: Move a segment of a piping run with the elbows at its ends

Channels: menus, command line, scripts.

## `view3d.ne`

NE isometric: Look at the 3D view from this viewpoint

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+6 (in the 3D view).

## `view3d.new_bend`

New bending position: Pull a new bend out of a segment of a piping run

Channels: menus, command line, scripts.

## `view3d.next_handle`

Next handle: Hold what is being placed by its next handle

Channels: menus, command line, scripts. Shortcut: A (in the 3D view).

## `view3d.nw`

NW isometric: Look at the 3D view from this viewpoint

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+4 (in the 3D view).

## `view3d.only_copper`

Only copper: Show only the copper busbars with what is mounted on them

Channels: menus, command line, scripts.

## `view3d.only_doors`

Only doors: Show only the doors with what is mounted on them

Channels: menus, command line, scripts.

## `view3d.only_mounting_panels`

Only mounting panels: Show only the mounting panels with what is mounted on them

Channels: menus, command line, scripts.

## `view3d.optimize_nets`

Optimize nets manually: Connect the placements of a net in the order they are clicked

Channels: menus, command line, scripts.

## `view3d.panel`

Free mounting panel: Place a mounting panel without an enclosure in the layout space

Channels: menus, command line, scripts.

## `view3d.parallel_line`

Parallel auxiliary line: Draw an auxiliary line parallel to an edge or another line through a point

Channels: menus, command line, scripts.

## `view3d.place_centred`

Place centred: Place a rail or duct as long as another one, half way between that one and a second

Channels: menus, command line, scripts.

## `view3d.place_devices`

Place devices: Place the devices selected in the 3D mounting layout navigator with the mouse

Channels: menus, command line, scripts.

## `view3d.placement_area`

Define placement area: Define the face an item stands on when it is placed

Channels: menus, command line, scripts.

## `view3d.protection`

Protection: Place a protection around the wires between two points of routing paths and curves

Channels: menus, command line, scripts.

## `view3d.rear`

Rear: Look at the 3D view from this viewpoint

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+1 (in the 3D view).

## `view3d.restricted_area`

Restricted cut-out area: Draw an area of a mounting surface in which nothing may be cut out

Channels: menus, command line, scripts.

## `view3d.right`

Right: Look at the 3D view from this viewpoint

Channels: menus, command line, scripts, ribbon customization.

## `view3d.rotate`

Rotate around axis: Turn the selected items about an edge or a line

Channels: menus, command line, scripts.

## `view3d.rotate_90`

Rotate by 90°: Turn the selected items, or the devices or the point in hand, by a right angle

Channels: menus, command line, scripts. Shortcut: Ctrl+R (in the 3D view).

## `view3d.rotate_mode`

Rotate viewing angle: Rotate the 3D view by dragging with the left mouse button

Channels: menus, command line, scripts, ribbon customization.

## `view3d.routing_connection`

Routing connection: Connect two connection points with a routing connection

Channels: menus, command line, scripts.

## `view3d.routing_path`

Draw routing path: Draw routing paths from point to point, on from the end of the last one until Esc

Channels: menus, command line, scripts.

## `view3d.routing_path_properties`

Routing path properties: Give a routing path its cross-section and its length

Channels: menus, command line, scripts.

## `view3d.routing_range`

Routing range: Draw a cuboid in which wires run freely by two corners of a mounting surface

Channels: menus, command line, scripts.

## `view3d.save_macro`

Save as 3D macro: Save the selected items, or the whole layout space, as a variant of a 3D macro

Channels: menus, command line, scripts.

## `view3d.saved_view_1`

Use saved view 1: Use the saved view on this tile of the open layout space or harness document

Channels: menus, command line, scripts.

## `view3d.saved_view_10`

Use saved view 10: Use the saved view on this tile of the open layout space or harness document

Channels: menus, command line, scripts.

## `view3d.saved_view_2`

Use saved view 2: Use the saved view on this tile of the open layout space or harness document

Channels: menus, command line, scripts.

## `view3d.saved_view_3`

Use saved view 3: Use the saved view on this tile of the open layout space or harness document

Channels: menus, command line, scripts.

## `view3d.saved_view_4`

Use saved view 4: Use the saved view on this tile of the open layout space or harness document

Channels: menus, command line, scripts.

## `view3d.saved_view_5`

Use saved view 5: Use the saved view on this tile of the open layout space or harness document

Channels: menus, command line, scripts.

## `view3d.saved_view_6`

Use saved view 6: Use the saved view on this tile of the open layout space or harness document

Channels: menus, command line, scripts.

## `view3d.saved_view_7`

Use saved view 7: Use the saved view on this tile of the open layout space or harness document

Channels: menus, command line, scripts.

## `view3d.saved_view_8`

Use saved view 8: Use the saved view on this tile of the open layout space or harness document

Channels: menus, command line, scripts.

## `view3d.saved_view_9`

Use saved view 9: Use the saved view on this tile of the open layout space or harness document

Channels: menus, command line, scripts.

## `view3d.se`

SE isometric: Look at the 3D view from this viewpoint

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+5 (in the 3D view).

## `view3d.set_home`

Set as home view: Make the current viewpoint of the 3D view the home view

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+Home (in the 3D view).

## `view3d.show_all`

Show all: Show the whole layout space again: no single surface or kind of item, and nothing hidden

Channels: menus, command line, scripts.

## `view3d.simplified`

Simplified representation: Draw terminal strips as blocks and 3D macros, rails and wire ducts as cuboids in the chosen layout spaces, else in the open one, or all in full again

Channels: menus, command line, scripts.

## `view3d.space_horizontal`

Space evenly across: Make the gaps between the selected items equal from left to right

Channels: menus, command line, scripts.

## `view3d.space_vertical`

Space evenly upwards: Make the gaps between the selected items equal from bottom to top

Channels: menus, command line, scripts.

## `view3d.surface_size`

Change size of mounting surface: Move the sides of a mounting surface

Channels: menus, command line, scripts.

## `view3d.sw`

SW isometric: Look at the 3D view from this viewpoint

Channels: menus, command line, scripts, ribbon customization.

## `view3d.tie`

Tie: Place a tie around the wires of a routing path or curve

Channels: menus, command line, scripts.

## `view3d.top`

Top: Look at the 3D view from this viewpoint

Channels: menus, command line, scripts, ribbon customization.

## `view3d.track_network`

Track routing path network: Show everything wires can reach from a wire duct, routing path or curve

Channels: menus, command line, scripts.

## `view3d.turn_ccw`

Rotate 90° counter-clockwise: Turn the 3D view on the screen

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+2 (in the 3D view).

## `view3d.turn_cw`

Rotate 90° clockwise: Turn the 3D view on the screen

Channels: menus, command line, scripts, ribbon customization. Shortcut: Ctrl+8 (in the 3D view).

## `view3d.ungroup`

Ungroup: Take the group of the selected item apart

Channels: menus, command line, scripts.

## `view3d.user_rail`

User-defined rail: Place a user-defined rail by two points of a mounting surface

Channels: menus, command line, scripts.

## `view3d.wire_duct`

Wire duct: Place a wire duct by two points of a mounting surface

Channels: menus, command line, scripts.

## `view3d.wiring_comb`

Wiring comb: Place a wiring comb by two points of a mounting surface

Channels: menus, command line, scripts.

## `view3d.wiring_cutout`

Wiring cut-out: Draw an opening wires run through by two corners of a mounting surface

Channels: menus, command line, scripts.

## `view3d.zoom_in`

Zoom in: Zoom the 3D view about the coordinate origin

Channels: menus, command line, scripts, ribbon customization.

## `view3d.zoom_out`

Zoom out: Zoom the 3D view about the coordinate origin

Channels: menus, command line, scripts, ribbon customization.

