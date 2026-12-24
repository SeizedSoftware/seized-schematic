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
* **Generate structure** shows beforehand which pages will be made.
* **Update IO** assigns the missing PLC addresses. **Overwrite IO** assigns all of them anew.

Forms can hold buttons that generate single pages or 3D layout spaces.

<a id="workbench"></a>
<!-- help: panel:Library catalog; panel:Project catalog; panel:Component; panel:Configurator properties; panel:Configurator project; Insert components -->
### Build a model

1. In the library catalog create a library, a unit and a class.
2. Open the class. Add parameters with their type, their default and their allowed values.
3. Assign macros as resources and connect their placeholders to parameters.
4. Create a project in the project catalog and drag classes onto it to make components.
5. Select a component and enter values in the properties to test it.

In a formula field, Ctrl+Space lists what can stand there.

The context menu of an object holds what can be done with it: open it, delete it, make a component from a class, or open a project in the project perspective, in this window or in one of its own. Ctrl+click marks several objects. **Show view** in the library catalog opens the other views. **Pin** in an editor keeps a page in view beside the one you choose next.

An action puts commands on a context menu. Enter a name in the library catalog and click **New action**, then choose the class it is for, where it is offered and the commands it runs in order.

<a id="config-forms"></a>
<!-- help: panel:Form UI source -->
### Build forms

A form is an XML document inside a class. The form source panel edits it, as text or as a tree. It offers the elements allowed at the cursor and lists errors.

<a id="config-analysis"></a>
<!-- help: panel:Configurator search; panel:Analysis; panel:Message log -->
### Find errors in a model

* The search finds text in formulas, objects by type, **Failed formula results** and **Unused objects**. **Check model** looks for mistakes in the whole model.
* In the analysis, **Relations** shows what a selected object uses and what uses it. **Formula inspector** calculates a parameter step by step and shows the values it read.
* The message log lists what was done in the workbench, with warnings and errors. New messages are bold.

<a id="config-exchange"></a>
<!-- help: panel:Team work; Model variables -->
### Work on a model together

The team work panel connects your model with a common model, a file on a shared drive that the settings name.

* **Publish** writes your state to the common model, with a comment.
* **Fetch and apply changes** takes over what others published. If both sides changed the same thing, you choose for each conflict which one counts.
* **Discard local changes** returns to the common state.

A model can also be kept on the server the program is connected to. **Switch back-end** in the library catalog lists the server's models and makes new ones. **Save** sends your changes there and takes over what others saved in the meantime. Without a connection your changes stay on your computer until you save again.

The team work panel also exports libraries and projects to a file and imports them. **Model variables…** opens values outside the classes, for example a price list for one customer.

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
