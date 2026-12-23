# Editing schematics

This chapter covers work on many objects at once: searching and replacing, editing in tables, properties of your own, protection, and correcting devices whose functions disagree.

## Basics

<a id="one-many"></a>
### One object or many

There are four ways to change several objects:

| Way | Use it when |
|---|---|
| the [Properties panel](application.md#properties-panel) or **Properties** | all selected objects get the same value |
| {cmd:edit.edit_in_table} | each object gets its own value |
| **Replace…** in the search results | a part of a text changes everywhere |
| {cmd:data.external_edit} | you want to use a spreadsheet, see [external editing](projects.md#exchange) |

<a id="where-selected"></a>
### What you can select

A command works on the selection, wherever you made it: on the page, in a [navigator](glossary.md#navigator) or in the search results. {cmd:view.synchronize_selection} selects the same objects in the navigators as on the page.

## Proceed as follows

<a id="find"></a>
<!-- help: Find; #search_results -->
### Find and replace

1. Choose {cmd:edit.find} and enter the text in **Find what**. `*` stands for any text, `?` for one character.
2. Under **Search in** choose [device tags](glossary.md#device-tag), all properties, texts, page data or project data.
3. Click **Find**. The search results list each hit with its page.
4. Double-click a hit to go to it. {cmd:edit.next_result} and {cmd:edit.previous_result} go through the list.
5. To replace, select the hits, choose **Replace…** and enter the new text.

The list stays until the next search. {cmd:edit.insert_into_results} adds the selected objects, so you can collect a list to work through.

<a id="table"></a>
<!-- help: #table_edit; Table editing scheme -->
### Edit in a table

1. Select the objects, also in a navigator, and choose {cmd:edit.edit_in_table}.
2. Change the cells. Every change is effective at once.
3. To use a spreadsheet, choose **Copy**, change the rows there, and paste them back with Ctrl+V.

**Scheme** chooses the columns. **Configure…** makes a [scheme](glossary.md#scheme) of your own; the delivered one cannot be changed. **Distribute the DT over columns** gives identifier, counter and structure a column each. **Add indexed property** makes a column of one index of a property that has many, for example supplementary field 150.

<a id="block-edit"></a>
<!-- help: Properties; Object selection -->
### Change a property of several objects

Select the objects and choose {cmd:edit.properties}. Values that differ show as `<<...>>`. What you type over them applies to all; what you leave stays as it is. If the selection holds different kinds of objects, choose the kind first. Bus ports and PLC connection points count as two kinds: **Object selection** asks which of them you want to edit.

<a id="global"></a>
### Change a device from anywhere

{cmd:edit.properties_global} opens the properties of the selected function. A new device tag then renames the whole device, also when the function is only a contact. With {cmd:edit.global_editing} on, every properties dialog works like this. You can also change data on a report page: the change goes to the device.

<a id="main-functions"></a>
<!-- help: Correct main functions; Synchronize representations -->
### Correct devices

* A device needs one [main function](glossary.md#main-function). {cmd:data.correct_main_functions} leaves one per device and turns the others into auxiliary functions. {cmd:edit.assign_main_function} makes the selected function the main one.
* The same function can appear in several representation types. When their data differ, {cmd:data.sync_representations} passes the values of one to the others.
* {cmd:edit.swap_representation} exchanges single-line and multi-line symbols.
* {cmd:edit.convert_to_graphic} turns components into plain drawings without data.

<a id="user-properties"></a>
<!-- help: #user_properties -->
### Create properties of your own

1. Choose {cmd:data.user_properties} and click **New**.
2. Enter the **Identifying name**, for example `Company.Inspection.Date`. The dots make a tree.
3. Enter the **Displayed name** and choose the **Field type** and the **Assignment**: which kinds of objects have the property.
4. Click **Create**.

The property now appears in the properties dialogs, tables, filters and reports. **Check usage** counts where it is used. Mark a property as **Do not use anymore** before you remove it. **Export…** and **Import…** carry the definitions to other projects.

<a id="protect"></a>
### Protect data against changes

* {cmd:edit.device_protection_on} locks the functions of the selected devices. {cmd:edit.device_protection_off} unlocks them.
* {cmd:edit.protection} sets protection for single functions, pages and other objects.

See [protection](projects.md#protect) for write protection of a whole project.

## Reference

<a id="placeholders"></a>
### Search patterns

| Pattern | Finds |
|---|---|
| `K1` | every text that contains K1 |
| `K?` | K and one more character |
| `K*1` | K, any text, 1 |
| `K#` | K and a digit |
| `[KQ]1` | K1 and Q1 |
| `[?]` | a question mark itself |
| **Find whole texts only** | only texts that match from start to end |
| **Match case** | tells `k1` and `K1` apart |
