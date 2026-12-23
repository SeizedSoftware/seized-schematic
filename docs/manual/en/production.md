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

A production order is a copy of the data the workshop needs: rails and ducts, components and connections. Each item has a state such as **Open** or **Done**. The order is stored on the [server](collaboration.md), so several people can work on it.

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
### Create a production order

1. Finish the [panel layout](panel.md) and route the wires.
2. Connect to the [server](collaboration.md#connect).
3. Run the command `production.create_order` with a name from a script or the command line. The window has no button for it yet.

<a id="work-order"></a>
<!-- help: panel:Production; Edit connection; Annotations; #production_3d_window -->
### Work through an order

1. {cmd:tools.production_client} changes the window to the workshop view.
2. Choose your workplace and sign in, or enter the access code for the **Administration**. Choose the order and a work step: **Rails and ducts**, **Components** or **Connections**.
3. The list shows the open items and the 3D view shows where the selected item is. Click **Install** when an item is in place; the next open one follows.
4. Mark a wrong item as **Faulty** and write a comment. **Annotations** shows all comments and instructions.

* The search finds an item by its [device tag](glossary.md#device-tag) or by scanning its bar code.
* The 3D view can be a window of its own, for example on a second screen.
* **Leave production** returns to the normal window.

<a id="check-order"></a>
### Check and follow an order

After the work, a second person checks the connections and marks them as **Checked** or **Faulty**. **Monitoring** shows the progress of all orders. It is part of the **Administration**, which needs an access code.

## Reference

<a id="item-states"></a>
### States of an item

| State | Meaning |
|---|---|
| **Open** | still to do |
| **Partially installed** | begun, for example one end of a wire |
| **Done** | installed |
| **To be checked** | installed, waiting for the check |
| **Checked** | found correct |
| **Faulty** | found wrong |
| **Must be uninstalled** | no longer in the project after a change |
| **Removed** | taken out |
