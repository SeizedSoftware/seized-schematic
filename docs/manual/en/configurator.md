# The configurator

The configurator describes a product as a model with parameters and rules, for example a conveyor with a length, a speed and options. Entering values then produces a complete schematic. This chapter gives an overview for users and for authors of models.

## Basics

<a id="config-model"></a>
### Libraries, classes and components

* A model is a file (`.sscm`). It holds libraries and projects.
* A library holds classes. A class is a building block, such as a motor starter. It has parameters, rules, and [macros](glossary.md#macro) for the pages it makes.
* A project holds components. A component is one use of a class, with values for its parameters.

A parameter can have a fixed value or a formula. When a value changes, everything that depends on it is calculated again. A disabler switches off a component that is not needed.

<a id="config-roles"></a>
### Users and authors

Users open a form, enter values and generate. They need no knowledge of the model. Authors build classes, formulas and forms.

## Proceed as follows

<a id="configure"></a>
<!-- help: panel:Form; #config_form_content; #config_form_dialog; #config_form_message; #config_form_tip -->
### Configure a product

1. Choose {cmd:configurator.workbench} and open the model.
2. In the project catalog open a form page of the project.
3. Enter the values. Fields that depend on others change with them.
4. Click **Save**.
5. Use the buttons of the form, or those below the project catalog, to generate.

<a id="config-generate"></a>
### Generate the schematic

Select the project in the project catalog. The buttons below the tree then work on it:

* **Generate electrical project** makes a schematic project from the components, in the folder for output: a page for each page component, with the macros placed and their values filled in. **Open electrical project** opens it.
* **Generate schematic** does the same into a folder and under a name that you enter.
* **Generate structure** shows beforehand which pages will be made. The structure stands below the project catalog; a click on a component in it goes to the component in the project.
* **Update IO** assigns the missing PLC addresses. **Overwrite IO** assigns all of them anew.

Forms can hold buttons that generate single pages or 3D layout spaces.

A schematic is generated again after every change of the values. Pages that you drew yourself stay. If the template has changed since, generate the whole project once.

**Open component in configurator** goes from a generated object, or from its page, back to the component that made it. The settings under Configurator, Schematic generation say what generated pages keep: macro boxes, placeholder objects, and the texts that say where fragments go.

<a id="workbench"></a>
<!-- help: panel:Library catalog; panel:Project catalog; panel:Component; panel:Configurator properties; panel:Configurator project; Insert components; #formula_editor -->
### Build a model

1. In the library catalog create a library, a unit and a class.
2. Open the class. Add parameters with their type, their default and their allowed values.
3. Assign macros as resources and connect their placeholders to parameters.
4. Create a project in the project catalog and drag classes onto it to make components.
5. Select a component and enter values in the properties to test it.

In a formula field, Ctrl+Space lists what can stand there, and the bracket at the cursor and its partner are marked. F2 or the button beside the field opens the formula editor, with search and replace, undo and a line for what is wrong with the formula.

A formula that works in a project can become the class's own. **Move to library** in the properties writes it into the component's class. **Move to installed component** writes it into the class that brought the component. In the class editor, **Move to this component** makes a parameter of the class out of a value of an installed component, which then reads that parameter.

The context menu of an object holds what can be done with it: open it, delete it, make a component from a class, or open a project in the project perspective, in this window or in one of its own. Ctrl+click marks several objects, Alt+click opens the class of a component. **Duplicate** copies a class; the copy knows its original. In a project that is still empty, **Add** asks for a level and then lists its components, of which several can be inserted at once. **Show view** in the library catalog opens the other views. **Pin** in an editor keeps a page in view beside the one you choose next.

A resource can be edited from its component. **Edit resource** opens a macro as a project of its own; closing that project saves the macro into the component. If the macro has new variables, a list shows them, and **Transfer** makes parameters of them. Which program opens which type of file is a setting, **Editors of resources**.

An action puts commands on a context menu. Enter a name in the library catalog and click **New action**, then choose the class it is for, where it is offered and the commands it runs in order.

<a id="config-forms"></a>
<!-- help: panel:Form UI source -->
### Build forms

A form is an XML document inside a class. The form source panel edits it, as text or as a tree. It offers the elements allowed at the cursor and lists errors.

**Add the feeder sample** in the library catalog adds a small example model. The form "Elements" of its class Feeder holds the usual elements, which you can copy into your own forms. To write forms in another XML editor, give it the schema file formui.xsd from the program's folder.

<a id="config-3d"></a>
### Describe a control panel in 3D

Components of a layout space stand for the cabinet, its mounting panel, rails, ducts, busbars and devices.

* Give a component a part number. Its size, its 3D macro and its drilling pattern then come from the parts database. The parts database of the model is set in **Model variables…**; without one the configurator uses the open one.
* A coordinate counts from the lower left corner of the surface. Instead of it, a component can be placed by a point of another one, for example a cut-out in the door in front of a switch on a rail.
* A door has two surfaces, `Outside` and `Inside`.

<a id="config-plc"></a>
### Generate a PLC program

A PLC discipline writes the program from templates. In its properties choose a **Symbol table** if the target tool needs one: it lists the connected sensors and actuators with their addresses. **PLC tool command** in the settings starts a program that takes over the files after each generation.

<a id="config-analysis"></a>
<!-- help: panel:Configurator search; panel:Analysis; panel:Message log -->
### Find errors in a model

* The search finds text in formulas, objects by type, **Failed formula results** and **Unused objects**. **Check model** looks for mistakes in the whole model, also for resource files that are missing. A search runs beside the window and can be cancelled.
* **Maintain copy sources** and **Maintain absolute type names** repair what copies and formulas refer to after classes were deleted and made again.
* In the analysis, **Relations** shows what a selected object uses and what uses it. **Formula inspector** calculates a parameter step by step and shows the values it read. A result that names components opens them.
* The message log lists what was done in the workbench, with warnings and errors. New messages are bold. The log is kept when the program is closed.

<a id="config-exchange"></a>
<!-- help: panel:Team work; Model variables; #config_export_wizard; #config_import_wizard -->
### Work on a model together

The team work panel connects your model with a common model, a file on a shared drive that the settings name.

* **Publish** writes your state to the common model, with a comment.
* **Fetch and apply changes** takes over what others published. If both sides changed the same thing, you choose for each conflict which one counts.
* **Discard local changes** returns to the common state.

A model can also be kept on the server the program is connected to. **Switch back-end** in the library catalog lists the server's models and makes new ones. **Save** sends your changes there and takes over what others saved in the meantime. Without a connection your changes stay on your computer until you save again.

While one person publishes, the others wait. **Publish** says who it is.

**Export model data…** writes libraries and projects to a file. What a library or project needs goes along. Untick a unit to leave it out; whoever imports the file keeps their own. **Import model data…** reads such a file and asks how:

* **Add** brings in what is new and changes nothing you have.
* **Overwrite** makes your model what the file holds, and deletes what the file does not have.
* **Add/overwrite (merge)** compares both with a common state, and shows the conflicts for you to decide.

**Model variables…** opens values outside the classes, for example a price list for one customer.

<a id="config-sources"></a>
<!-- help: #config_office_warning -->
### Use data and pictures from files and databases

A data source lets formulas read tables. Enter a name in the library catalog and click **New data source**. The program reads CSV files, SQLite files, databases of an office suite, PostgreSQL and SQL Server. Oracle, Java DB and other databases need their maker's Java driver, and Java on your computer.

* **Show rows** shows what the data source answers.
* The password is stored encrypted. It opens only on computers with the same key, so other people enter it again.
* **Internalize** puts the file into the model, so that the model works without it. **Edit resource** opens the file. After you changed a file from the model, click **Take over the edited file**.

**New image** makes a picture available to forms. An image register says which picture belongs to which component; click **New image register** and fill in its table. **Extend image register** adds pictures from another library without changing the register.

To import a whole folder of pictures or data files, use **Create model from resources** in the properties of a library.

<a id="config-import"></a>
### Read values from other programs

**Import** below the project catalog reads a file into the selected project or, with **Create new project**, into a new one, for example an order from the ERP system. It takes Excel, CSV, XML and IMX files. The scheme says how the file is built, for example one parameter per row.

## Reference

<a id="config-commands"></a>
<!-- help: Command browser -->
### Commands in forms and scripts

The command browser lists all commands a button in a form can run, with their parameters. {table:commands} lists them too; their names begin with `config.`.

<a id="config-web"></a>
### In the browser

The same forms can run in a web browser without the program installed. Your administrator sets up the server. Tables, trees and images in a form are shown by the desktop program only.

A form can also show a web page. Some sites forbid that: use the link below the page. On Linux the desktop program needs WebKitGTK for it and a session with X11, otherwise it shows only the link.
