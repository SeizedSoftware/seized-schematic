# Project generator and production

The project generator builds a schematic from questions and answers. Production guidance shows the workshop what to install and wire, step by step. Both belong to the same way: from the standard to the finished cabinet.

## Basics

<a id="generator-idea"></a>
### What the project generator does

A designer builds a library once:

* A typical holds [macros](glossary.md#macro) and the rules that say when and where each is placed.
* A configurator holds typicals and the questions a user answers.
* A version is a fixed state of the library. Only published versions are offered to users.

A user chooses a configurator, answers the questions and generates. The [configurator](configurator.md) is the larger tool for products with many dependent parameters. The project generator suits standard cabinets with options.

<a id="production-idea"></a>
### What production guidance does

A production order is a copy of the data the workshop needs: rails and ducts, components and connections. Each item has a state such as **To do** or **Done**. The order is stored on the [server](collaboration.md), so several people can work on it.

## Proceed as follows

<a id="generate"></a>
<!-- help: Project generator -->
### Generate a schematic

1. Choose {cmd:tools.project_generator} and then **Generation**.
2. Choose the version of a library.
3. Choose the project: the open one, another one, or a new one from a template with **Create and continue**.
4. Choose the configurator and answer the questions. **Mandatory only** hides those that need no answer. With **Instances** an element comes several times, each with its own answers.
5. Click **Generate**. The pages are created in one step, so one undo removes them.

**Export answers…** saves the answers as a spreadsheet or an XML file. **Import answers…** reads such a file, for example after you filled it in somewhere else.

<a id="generate-in-browser"></a>
### Generate a project in the browser

With a role for the service Configurator you can generate without the program. Open the server's page in a browser, sign in and click **Configurator**.

1. Choose a version of a library that a designer shared.
2. Choose a project in data management, or give a new one a name, a folder and a template. For this you also need the role Designer for data management. Templates are the basic projects (`.sschb`) stored there.
3. Choose the configurator and answer the questions, as in the program. The answers stay as long as the browser tab is open. The buttons for the export keep them in a file for another day.
4. Click **Generate**. When the project is ready, a link shows it in data management. In a project that was there before, the new pages are added.

A configurator that makes a layout space or runs a script is marked: it works only in the program.

<a id="author"></a>
### Maintain a generator library

**Authoring** needs the role of a designer. In an organization on a server, that is the role for the service Configurator: with the role User you generate from published libraries.

1. Choose a kind of object on the left, for example **Libraries**, **Macro Typicals** or **Configurators**.
2. Enter a name and click **Create**. **Rename**, **Duplicate** and **Delete** work on the selected object.
3. **Publish** fixes the state of the library as a new version for its users.
4. **Share** puts the library with all its versions and the files it uses on your organization's [server](collaboration.md). Sharing it again replaces it there. **Import shared** takes the libraries that you do not have yet from there, with their files. A file of the same name in your macro folder stays as it is, and a message names it when it differs.

Every change is stored at once. The version that users see stays as it was until you publish again.

<a id="author-typical"></a>
<!-- help: #generator_macro_choice; #generator_add_elements; #generator_rail; #generator_delete; #generator_show -->
### Write a typical

1. Create a typical under **Macro Typicals**. Give it a variable for everything that a user must decide, with **New variable**.
2. Select a variable to change its type, its **Selection values**, its **Default value** and the condition under which it is asked, **Visible when**.
3. Click **Add macro…** and choose a macro from the macro folder. Select it in the list to see its rules.
4. Set the **Status** and the **Position** of the macro, and what its own variables get: a fixed value, a variable of the typical or a formula. **Generate variable** makes a variable of the typical from one of the macro.
5. Create a configurator. **Add elements…** puts typicals into it.

* A Typical Group holds other typicals, so that several of them come together. **Import variables into the group** has the questionnaire ask their variables for the group.
* A Layout Space Typical holds one 3D macro of a cabinet. Give each mounting rail the function definitions of the devices that go on it.
* A Script Typical runs a script after the pages were generated.
* **Usage of the variables** and **Usage of the macro** show where something is needed before you change it. A variable with a new name is renamed in every formula that reads it.
* A click with Ctrl selects several rows. **Move** puts them at another position.

<a id="formula-editor"></a>
<!-- help: #generator_formula -->
### Write a formula

A text that starts with `=` is a formula, for example `='Feeder ' + Motor`. The **Formula editor** shows long ones on several lines. Ctrl+Space lists the variables you can use. An error shows below the field while you type.

<a id="create-order"></a>
<!-- help: #production_order_dialog -->
### Create and manage production orders

Finish the [panel layout](panel.md), route the wires and [connect to the server](collaboration.md#connect).

1. Choose {cmd:tools.production_client} and open the **Administration** with its access code.
2. Choose **Manage orders** and then **New order…**. An order comes from the open project, a project backup or a spreadsheet. **Save the template…** writes an empty spreadsheet with the right columns.
3. Give a name. A series makes several equal orders; their workplaces are given out one after the other.
4. Mark orders in the list to rename, assign or delete them together.

* **Update…** compares an order with a newer state of its project. **Review** lists what changes before anything does. Finished work, comments, tags and locks stay.
* **Instructions…** adds what the workshop must read, for the whole order, a work step or one item. They can come from a file.
* **Copy link** gives an address that opens the order at its work step.

<a id="production-package"></a>
<!-- help: #production_package -->
### Export a package for another application

{cmd:file.export_production_package} writes one archive with the layout spaces, their 3D graphics, the pages and the routed wires. An application for assembly guidance reads it. Without **Entire project** the archive holds what is selected in the navigators.

<a id="work-order"></a>
<!-- help: panel:Production; #production_reset; #production_schematic -->
### Work through an order

1. {cmd:tools.production_client} changes the window to the workshop view.
2. Choose your workplace and sign in, or enter the access code for the **Administration**. Choose the order and a work step: **Rails and ducts**, **Components** or **Connections**.
3. The list shows the items and the 3D view shows where the selected one is. Click **Install** when an item is in place; the next open one follows.
4. Mark a wrong item as **Faulty** and write a comment.

* The search finds an item by its [device tag](glossary.md#device-tag) or by scanning its bar code.
* **Mark several** lets a click mark items, and an action then goes to all of them.
* The 3D view shows the shapes of the parts, the wires and the drill holes. Select a wire to see its way; **Go to source** and **Go to target** show its ends.
* **Show schematic page** shows a picture of the page where the item is drawn. Hold Ctrl and turn the wheel to zoom, drag to move; **Whole page** fits it again. Only orders made from the open project have these pictures.
* **Group** joins terminals side by side with the same part. They are then worked on together.
* **Parts portal** opens the page of a part on the web, once the administrator has given the address.
* The 3D view can fill the window or be a window of its own, for example on a second screen.
* **Leave production** returns to the normal window.

<a id="print-labels"></a>
<!-- help: #production_print_labels -->
### Print labels and send wires to a machine

**Print labels** prints a label for each marked item, or for every item of the work step. Under **My settings** you choose what a wire label shows, and the size of labels for a normal printer.

A workplace can have a label printer or a machine that cuts wires. The administrator sets both up with the workplace. **Send the marked wires** gives the wires to the machine. **Read the machine's file…** reads in which holder each finished wire lies.

<a id="order-items"></a>
<!-- help: #production_edit_window; #production_properties_window -->
### Look up and change the properties of an item

**Properties** shows everything the order knows about an item. **Changes** lists who changed what, with the value before and after.

**Edit properties** corrects the marked items. Which properties can be changed, and to which values, is set by the administrator for each work step. An order from a spreadsheet can also get new items. A locked item changes only after **Unlock**.

<a id="order-annotations"></a>
<!-- help: #production_annotations -->
### Comment and read instructions

**Annotations** shows the comments and the instructions of the order.

* Comments can be sent by mail with their files. The administrator sets up the mail server.
* A comment can carry files. **Attach the 3D view** adds a picture of what the 3D view shows.
* Some instructions must be confirmed. The confirmation is stored with name and time.

<a id="check-order"></a>
### Check and follow an order

After the work, a second person checks the connections and marks them as **Checked** or **Faulty**. During the check nothing else changes in the order.

**Monitoring** shows the progress of the orders of a time range, for each order also by work step. **Report…** saves the numbers as a table. Monitoring is part of the **Administration**, which needs an access code.

<a id="production-user-settings"></a>
<!-- help: #production_user_settings -->
### Set up your own view

**My settings** changes the view for you on this computer: light or dark, the **Accent** colour, compact buttons, the **Status icons**, the columns, the property list and the buttons of each work step, and the 3D view. Changes show at once.

Shortcut keys are off at first. When they are on, I installs the selected item, F11 shows the 3D view alone, D shows its dimensions and Esc closes the topmost dialog.

<a id="production-admin-settings"></a>
### Set the rules for the workshop

The settings in the **Administration** hold for every workplace:

* **Workflow**: the order of the work, the messages, the check, and after how many minutes without input a person is signed out.
* **Editing elements**: which properties can be changed in each work step, their permitted values, and which are locked.
* **Column schemes**, **Property lists** and **Button schemes**: what people can choose from. Drag a column to move it.
* **Parts portal**: the web address of a part, with `{part}` where the part number goes.
* **Mail server**: the server that sends comments. The password goes only over an encrypted connection. Enter it again when you change the address or the port.
* **Tags**: the marks people can put on items, each with a colour or a graphic.

Some of them change only while nobody works on an order.

## Reference

<a id="item-states"></a>
### States of an item

| State | Meaning |
|---|---|
| **To do** | not begun |
| **Partially installed** | begun, for example one end of a wire |
| **Done** | installed |
| **To be checked** | installed, waiting for the check |
| **Checked** | found correct |
| **Faulty** | found wrong |
| **Must be uninstalled** | no longer in the project after a change |
| **Removed** | taken out |
