# Checks and reports

Reports turn project data into pages: parts lists, terminal diagrams, cable overviews. Checks find gaps and contradictions before anybody builds the machine. This chapter also covers lists for label printers and other programs.

## Basics

<a id="report-idea"></a>
### Reports are made from data

You never draw a report. The program collects the data and fills a [form](libraries.md#form-structure). When the project changes, update the report. What you write on a report page by hand is lost on the next update; change the data instead.

<a id="report-kinds"></a>
### Pages, embedded reports and templates

* A report can be output on its own pages, or placed on a page you draw, for example a small parts list beside a panel layout.
* A report template remembers type, filter, sorting and target. {cmd:tools.project_reports} makes all reports of the active templates and updates the others.

<a id="check-idea"></a>
### Checks and messages

Each check has a number, such as 005001. A check scheme says whether it is an **Error**, a **Warning** or a **Note**, or switched off. All checks are listed under {table:messages}.

* An offline check runs when you start it.
* An online check runs while you work.
* A check with prevention refuses the wrong entry.

## Proceed as follows

<a id="create-report"></a>
<!-- help: Reports -->
### Create reports

1. Choose {cmd:tools.reports}, then **New…**.
2. Choose the **Report type**, and the structure and page where it starts.
3. If needed, set a **Filter**, the **Sorting** and the **Form**.
4. Click **Generate**. **Place on page** embeds the report in an open page instead. **Save as template** keeps the entries.

The dialog lists all reports with their pages. **Update** and **Delete** work on the selected one. **Freeze** keeps a report as it is, for example a released revision.

{cmd:tools.project_reports} updates everything at once.

<a id="report-settings"></a>
### Choose forms for the reports

In the **Reports** dialog, **Output to pages…** sets the form for each report type, the page names and whether pages are sorted into the structure of the devices. The form is copied into the project. **Report settings…** has the options that apply to all reports.

**Generate report project…** writes the reports of the templates into a project of their own. **Overwrite a report project…** does so into an existing one, after you confirm it: everything in that project is replaced.

<a id="check"></a>
<!-- help: Run check; panel:Messages; #message_filter -->
### Check a project

1. Choose {cmd:tools.check}.
2. Choose the **Check scheme**. **…** edits the [schemes](glossary.md#scheme): category, type of check and filter for each message.
3. Tick **Apply to entire project** or leave it for the selected pages. Click **Check**.
4. {cmd:tools.messages} lists the results. Double-click a message to go to its place. **Help** in the context menu opens the explanation of the message.
5. Correct the cause and check again. If a message is acceptable, tick **Completed**.

**Filter…** limits the list to errors, warnings or notes. **Selection** shows only messages of the selected objects.

<a id="labeling"></a>
<!-- help: Manufacturing data export / Labeling -->
### Write lists for label printers and machines

{cmd:tools.labeling} writes project data to a file: text, CSV, Excel or XML.

1. Choose **New…** and the **Report type**, for example terminals or cables.
2. On the tab **Label** choose the properties of each entry and their format. **Header** and **Footer** are optional.
3. Set the file name and the language on the tabs for file and settings.
4. Click **Export**.

One label can stand for each piece: a setting repeats entries, for example twice per connection for both wire ends.

## Reference

<a id="report-types"></a>
### Frequent report types

| Report type | Shows |
|---|---|
| **Parts list** | one line per device and part |
| **Summarized parts list** | one line per part, with the total quantity |
| **Terminal diagram** | the targets of each terminal, inside and outside |
| **Cable diagram** | the conductors of each cable with source and target |
| **Cable overview** | one line per cable |
| **Connection list** | all connections with colour, cross-section and length |
| **Device tag list** | all devices |
| **PLC diagram** | the channels of a card with what they are wired to |
| **Table of contents** | all pages |
| **Title page / cover sheet** | the first page |

<a id="report-page"></a>
### Working on a report page

A double-click on a value changes the data of the device itself. Ctrl and click jumps to the device in the schematic.
