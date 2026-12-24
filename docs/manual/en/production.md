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
2. Choose the library and its version, the project and the configurator.
3. Answer the questions. **Mandatory only** hides those that need no answer.
4. Click **Generate**. The pages are created in one step, so one undo removes them.

<a id="author"></a>
### Maintain a generator library

**Authoring** needs the role of a designer.

1. Choose a kind of object on the left, for example **Libraries**, **Macro Typicals** or **Configurators**.
2. Enter a name and click **Create**. **Rename**, **Duplicate** and **Delete** work on the selected object.
3. **Publish** fixes the state of the library as a new version for its users.
4. **Share** puts the library with its versions into a folder on the [server](collaboration.md). **Import shared** takes one from there.

The window shows the macros, variables and elements of a typical. It cannot edit them yet. A script or the command line adds macros, with the command `generator.add_macro`; a typical with its rules comes with a library file, with `generator.import_library`.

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

<a id="work-order"></a>
<!-- help: panel:Production; #production_reset -->
### Work through an order

1. {cmd:tools.production_client} changes the window to the workshop view.
2. Choose your workplace and sign in, or enter the access code for the **Administration**. Choose the order and a work step: **Rails and ducts**, **Components** or **Connections**.
3. The list shows the items and the 3D view shows where the selected one is. Click **Install** when an item is in place; the next open one follows.
4. Mark a wrong item as **Faulty** and write a comment.

* The search finds an item by its [device tag](glossary.md#device-tag) or by scanning its bar code.
* **Mark several** lets a click mark items, and an action then goes to all of them.
* The 3D view can fill the window or be a window of its own, for example on a second screen.
* **Leave production** returns to the normal window.

<a id="order-items"></a>
<!-- help: #production_edit_window; #production_properties_window -->
### Look up and change the properties of an item

**Properties** shows everything the order knows about an item. **Changes** lists who changed what, with the value before and after.

**Edit properties** corrects the marked items. Which properties can be changed, and to which values, is set by the administrator for each work step. An order from a spreadsheet can also get new items. A locked item changes only after **Unlock**.

<a id="order-annotations"></a>
<!-- help: #production_annotations -->
### Comment and read instructions

**Annotations** shows the comments and the instructions of the order.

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
