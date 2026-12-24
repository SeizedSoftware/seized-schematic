# Automation

Everything the program does is a command with a name and parameters. You can chain commands, run them from the command line, write scripts, and have a server run them.

## Basics

<a id="commands"></a>
### Commands and parameters

Every button runs a command. {table:commands} lists them all. {cmd:help.last_action} shows the last one with its parameters, ready to copy.

On the command line a command follows the project, and each parameter starts with a slash:

```
seized-schematic project.ssch export /TYPE:PDFPROJECTSCHEME /EXPORTFILE:out.pdf
```

`seized-schematic-cli` does the same without a window, for servers and scheduled tasks.

<a id="which-tool"></a>
### Which tool for which job

| Tool | Use |
|---|---|
| [Automated processing](#processing) | the same commands one after the other, without programming |
| [Scripts](#scripts) | conditions, loops, your own commands and menu items |
| [Plug-ins](#plugins) | large extensions, compiled |
| [Job server](#jobs) | work that others request, on another computer |
| [Remote access](#remote) | your own programs that run commands here |
| [AI agents](agents.md) | tasks in plain language |

## Proceed as follows

<a id="processing"></a>
<!-- help: Settings: Automated processing; Run: Automated processing -->
### Run several commands in one go

1. Choose {cmd:tools.automation_settings} and enter a **Name**.
2. Choose commands under **Available actions** and add them. **Settings…** sets their parameters. Put them in order.
3. **Save** the [scheme](glossary.md#scheme).
4. {cmd:tools.automation_run} runs it on the open project, or on several projects one after the other.

An example for a release: update the reports, run the check, export the PDF, back up the project.

<a id="scripts"></a>
<!-- help: Scripts -->
### Write and run scripts

A script is a text file in the language Rhai with the ending `.rhai`. This one exports the project to a PDF:

```
/// @start
fn main(file) {
    execute("project.export_pdf", #{ file: file, entire: "1" });
}
```

* {cmd:script.run} runs a script once.
* {cmd:script.load} keeps it loaded, also after a restart. Its functions marked with `@action` become commands, those with `@menu` menu items, those with `@event` run at start or exit.
* {cmd:script.scripts} lists the loaded scripts.

The file `docs/scripting.md` in the program's source describes all functions.

<a id="plugins"></a>
<!-- help: Plug-ins -->
### Use plug-ins

{cmd:plugin.manage} loads and unloads plug-ins. A plug-in is a WebAssembly file (`.wasm`). It reaches the project only through the functions the program offers it.

<a id="part-request"></a>
<!-- help: #part_request -->
### Choose parts for a script

A script or another program can ask you to choose parts. The dialog shows the parts database: select one part, or several where the script allows it, and click **OK**. The script receives your choice. **Cancel** tells it that nothing was chosen.

<a id="lists"></a>
<!-- help: #list_import; #list_import_fields; #list_import_sync; #list_import_part -->
### Import device and wiring lists

**Import device data** in {cmd:data.mounting_layout_3d_navigator} creates or changes devices from a table, for example a list from another department. **Import connection data** does the same for connections.

1. Choose what the data source is: an Excel workbook, a text file or, for devices, an IFC file of a building model. **Choose the data source** opens the file. For a workbook choose the sheet under **Table**.
2. If the list has a title above its column names, enter in which row the names are and how many rows stand above the data.
3. **Edit…** opens the field assignment. Each row assigns a column of the list to a property. **New** takes up the next column without a property. Schemes keep an assignment for the next list.
4. **Synchronize…** compares the list with the project. **Status** shows which rows are new, changed or additional, that is, only in the project. Darker cells differ: point at one to see the value in the project. Choose an action for each row and click **OK**.

A highlighted part number is not in the parts database. **Assign parts** looks for the missing parts by order number and type number, and for wires by colour and cross-section. The button next to a part number lets you choose the part yourself.

The terminals of a strip have one device tag. Assign the terminal designation too, and the level for terminals with several levels. In a wiring list enter what the list calls the internal and the external side of a terminal. A wire that names a cable becomes a conductor of this cable.

<a id="jobs"></a>
<!-- help: panel:Job server; #job_server_job; #job_server_log -->
### Have a server do the work

A job server takes jobs, for example "generate this project with these values", and hands them to workers. A worker is a computer with Seized Schematic.

1. The server is set up by your administrator. Enter its address in the settings.
2. {cmd:JobWorkerStart} makes this computer a worker. While it runs, its settings are locked. {cmd:JobWorkerStop} ends it.
3. {cmd:JobServerOpen} shows the server's workers, jobs and logs in a panel. {cmd:JobServerBrowser} opens the same in the browser, for people without the program.

The panel asks for your **Token**, which your administrator gives you. It is forgotten when the program is closed.

* **Workers** lists the computers and the kinds of job each can do. Yellow means that a job is described differently on two workers: point at the marked value to see the expected one. Red means that the description cannot be used.
* **Jobs** is the queue, newest first. **Highest**, **Next highest** and **Lowest** move a waiting job. **Stop** ends a running job and queues it again, **Cancel** ends it for good. Click a job's name for its message, its files and a note of your own.
* **Logs** is what the server did. Tick the kinds of message you want to see. **Log** beside a job shows only that job.

<a id="remote"></a>
### Let another program control this one

Remote access lets your own programs, an ERP system for example, run commands in the open project.

1. Open the settings, page **Remote access**, and switch on **Allow remote access**.
2. Programs you start on this computer may now edit the project. **Profile of your own programs** sets what they may do. The profiles are those of the [agents](agents.md#agent-rights).
3. For any other program type a name and click **Create token**. The token is shown once. Copy it into the program, with the address from the status bar.

Each call is one step in the undo list. **Stop remote access** in the status bar ends it until you start the program again.

Leave **Interface** at `127.0.0.1`. With another address other computers reach the program, and the tokens cross the network unencrypted.

## Reference

<a id="script-tags"></a>
### Marks in scripts

| Mark | Meaning |
|---|---|
| `@start` | the function that {cmd:script.run} calls |
| `@action Name` | the function becomes a command |
| `@menu Text` | the function becomes a menu item |
| `@event startup`, `@event shutdown` | runs when the program starts or closes |
| `@register`, `@unregister` | runs when the script is loaded or unloaded |
