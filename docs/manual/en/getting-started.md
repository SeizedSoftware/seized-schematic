# Your first project

This chapter builds a small motor starter: main switch, motor protection, contactor, motor, and a control circuit with stop and start pushbuttons. You end with a parts list, a terminal diagram, a check and a PDF. It takes about an hour. Each section builds on the one before.

## Basics

<a id="idea"></a>
### How the program thinks

* A project has pages. On a page you place symbols from a library.
* A symbol stands for a function of a device. Symbols with the same [device tag](glossary.md#device-tag) are one device: the coil `-K1` and its contacts `-K1`, also on different pages.
* You do not draw wires. When two connection points face each other in a straight line, the program connects them. Angles and T-nodes lead a connection around a corner or branch it.
* Reports such as the parts list are made from this data, so they follow what you draw.

<a id="grid"></a>
### Positions in this chapter

A position such as 20,18 means 20 grid steps from the left and 18 from the top. The status bar shows it as RX and RY while you move the mouse. Positions need not be exact, but symbols that shall connect must be exactly below each other.

Ctrl with the mouse wheel zooms. Undo takes back every step, one at a time.

## Proceed as follows

<a id="first-project"></a>
### 1. Create the project and the first page

1. On the start screen choose {cmd:project.new}.
2. Enter `Pilot` as **Project name** and click **Create**.
3. Choose {cmd:page.new}.
4. Enter `M1` as **Function designation** and `CAB` as **Location designation**. The page name 1 is offered. Leave the page type at **Schematic multi-line**.
5. Enter `Main circuit` as **Description** and click **OK**.

The page opens with a frame and a grid of 4 mm. The tabs Insert, Edit and View appear on the ribbon.

<a id="first-main-circuit"></a>
### 2. Draw the main circuit

{cmd:insert.symbol} opens the **Symbol selection**. Double-click a symbol to take it, then click its position on the page. The **Properties (components)** dialog opens after each click. **OK** keeps the symbol. The symbol stays in your hand for the next position; Escape ends the command.

Place these symbols from the library IEC_Symbol:

| Symbol | Position | Device tag |
|---|---|---|
| Terminal | 20,12 and 21,12 and 22,12 | `-X1` |
| Main switch, three-pole | 20,18 | `-Q1` |
| Motor overload switch, three-pole | 20,26 | `-Q2` |
| Power NO contact | 20,34 and 21,34 and 22,34 | `-K1` |
| Terminal | 20,42 and 21,42 and 22,42 | `-X2` |
| Three-phase motor with PE | 21,50 | `-M1` |

* The program offers a free device tag for each symbol. The terminals continue their strip by themselves.
* For the contacts, replace the offered tag with `-K1` and enter the **Connection point designation**: `1` and `2` for the first contact, `3` and `4` for the second, `5` and `6` for the third. Each designation goes on its own line; Ctrl+Enter starts a new line.

The connections appear as soon as the symbols stand below each other.

<a id="first-cable"></a>
### 3. Add the motor cable

1. Choose {cmd:insert.cable}.
2. Click at 19,47 and then at 23,47, so that the line crosses all three connections.
3. The tag `-W1` is offered. Click **OK**, then press Escape.

<a id="first-control-circuit"></a>
### 4. Draw the control circuit

1. Choose {cmd:page.new}. The structure and the page name 2 are offered. Enter `Control circuit` as **Description** and click **OK**.
2. Place these symbols:

| Symbol | Position | Device tag | Connection points |
|---|---|---|---|
| Fuse | 30,12 | `-F1` | `1` `2` |
| Pushbutton, NC contact | 30,18 | `-S1` | `11` `12` |
| Pushbutton, NO contact | 30,26 | `-S2` | `13` `14` |
| Coil | 30,36 | `-K1` | `A1` `A2` |
| NO contact | 35,26 | `-K1` | `13` `14` |

For the coil the program offers `-K2`. Enter `-K1`, so that it becomes the same device as the three contacts on page 1. A list of its contacts appears below the coil, and each contact shows where the coil is.

<a id="first-latch"></a>
### 5. Connect the holding contact

The contact at 35,26 bridges the start pushbutton. It needs two branches and two corners.

1. {cmd:insert.t_node}: place it at 30,23 and at 30,31.
2. {cmd:insert.angle}: place it at 35,23 and at 35,31.

Before you click, hold Ctrl and move the mouse to go through the directions of the symbol. Dashed lines show what will connect. If no direction of the angle shows a line to the T-node, the node branches to the wrong side: undo it and take its next direction.

<a id="first-parts"></a>
### 6. Create parts and assign them

You need a parts database. If your company already has one, open that and skip steps 1 to 4.

1. Choose {cmd:tools.parts_database}, then **New…**, enter the file name `Pilot parts` and confirm.
2. Open {cmd:master.parts}, right-click **Parts** and choose **New**.
3. Enter part number and description, for example `CON-9A-230` and `Contactor 9 A, coil 230 V AC`. Type `Part number` or `Description` in **Find** if you do not see the field.
4. Do the same for the main switch, the motor protection switch and the motor. Close the window.
5. Double-click the coil `-K1`. On the tab **Parts** click **…**, choose the part and confirm both dialogs.
6. Do the same for `-Q1`, `-Q2` and `-M1`.

<a id="first-reports"></a>
### 7. Generate the reports

1. Choose {cmd:tools.reports} and click **New…**.
2. The **Report type** is **Parts list**. Click **Generate**.
3. Click **New…** again, choose **Terminal diagram** and click **Generate**. Then **Close**.

Both reports are now pages of the project. Double-click them in the page navigator. When the circuit changes later, {cmd:tools.project_reports} or **Update** brings them up to date.

<a id="first-check"></a>
### 8. Check the project

1. Choose {cmd:tools.check}, tick **Apply to entire project** and click **Check**.
2. {cmd:tools.messages} lists the results. Double-click a message to go to its place.

This project gives warnings of two kinds. Message 005001 names connection points without a connection: the supply terminals, the fuse, the coil's A2 and the motor's PE, because the example ends there. Message 011001 names devices without a part.

<a id="first-pdf"></a>
### 9. Export a PDF

1. Choose {cmd:project.export_pdf}.
2. Tick **Apply to entire project** and click **OK**.

The file `Pilot.pdf` with four pages is in the folder `documents` of the project's data folder, unless you choose another one.

## Reference

<a id="next-steps"></a>
### Where to go from here

* [Symbols and devices](devices.md): properties, numbering, [cross-references](glossary.md#cross-reference).
* [Terminals, plugs and cables](cables.md): number terminals, choose cable types.
* [Macros and variants](macros.md): save this motor starter and use it again.
* [Panel layout in 2D and 3D](panel.md): build the cabinet from these devices.
* [Project generator and production](production.md): generate such projects from rules.
