# Terminals, plugs and cables

This chapter covers terminal strips, plugs and their pins, and cables: drawing them, numbering them, and choosing parts.

## Basics

<a id="strips"></a>
### Terminals and strips

All terminals with the same [device tag](glossary.md#device-tag) form a strip. A terminal has a designation, such as 1 or PE, and an internal and an external side. The order in the strip comes from the order in the editor, not from the position in the schematic.

The strip's own data, such as its text and its parts, sit on a terminal strip definition. {cmd:insert.terminal_strip_definition} places one.

<a id="cables"></a>
### Cables

A cable exists by its definition line: every connection the line crosses is a conductor of the cable. Without a type, the cable has as many conductors as you draw. With a part from the parts database, the conductors get their colours or numbers from the part.

## Proceed as follows

<a id="place-terminals"></a>
### Place terminals

{cmd:insert.terminal} places terminals. One placed next to a terminal joins its strip and takes the next designation. {cmd:insert.distributed_terminal} shows the same terminal at several places, for example at each load that is wired to it.

<a id="edit-strip"></a>
<!-- help: panel:Terminal strips; Edit terminal strip; Generate multi-level terminals; #strip_accessory_chooser -->
### Edit a terminal strip

1. {cmd:data.terminal_strips} lists the strips. Select one and choose {cmd:edit.terminal_strip}.
2. The table shows each terminal with its targets, cables and jumpers. Move rows to change the order.
3. Add end plates, markers and other accessories, as far as the parts name them.
4. Click **OK**.

* Saddle jumpers appear by themselves between neighbouring terminals of one [potential](glossary.md#potential). You can add manual ones.
* {cmd:edit.multi_level_terminal} makes one multi-level terminal of the selected ones, {cmd:edit.multi_level_terminals} many at once. {cmd:edit.disconnect_multi_level} separates them.

<a id="number-terminals"></a>
<!-- help: Number terminals; Optimize distributed terminals -->
### Number terminals and pins

1. Select strips and choose {cmd:edit.number_terminals}, or plugs and {cmd:edit.number_pins}.
2. Choose the **Sequence** and the **Extent**, enter the **Start value** and the **Increment**.
3. Decide what happens to PE, N and shield terminals, and click **OK**.

{cmd:edit.optimize_distributed} gathers distributed terminals into as few real terminals as their number of targets allows.

<a id="terminal-devices"></a>
<!-- help: New terminals (devices); #new_terminals_chooser -->
### Create terminals from a part

In the terminal strips navigator, **New terminals (devices)…** creates [unplaced](glossary.md#unplaced) terminals of a part. The **Numbering pattern** gives their designations, for example `1-10,PE`.

<a id="plugs"></a>
<!-- help: panel:Plugs; Edit plug -->
### Work with plugs

1. {cmd:insert.pin} places pins. One placed next to a pin joins its plug.
2. {cmd:insert.plug_definition} holds the data of the plug, such as its part.
3. {cmd:data.plugs} lists the plugs. {cmd:edit.plug} changes the order and the designations of the pins.

A pin belongs to the male end, the female end, or both. Reports can show the ends separately.

<a id="draw-cable"></a>
<!-- help: panel:Cables; Edit cable; #cable_type_chooser -->
### Draw and edit a cable

1. Choose {cmd:insert.cable} and draw the line across the connections.
2. Enter the cable's tag. **Type: part selection…** takes a cable from the parts database.
3. {cmd:edit.cable} shows the part's conductors beside the connections. Move connections to the conductors they use, and collect connections from other pages into the cable.

{cmd:insert.shield} draws the shield around conductors. {cmd:data.cables} lists all cables.

<a id="generate-cables"></a>
<!-- help: Generate cables; Number cables; Automatic cable selection; Add up cable lengths -->
### Generate, number and select cables

* {cmd:tools.generate_cables} makes cables from connections that a definition point marks as cable connections, grouped by where they go.
* {cmd:tools.number_cables} numbers cables by a format, for example with source and target. Check the preview, then **Apply**.
* **Automatic cable selection** chooses a part for each cable from a preselection, by voltage, number of conductors and cross-section. It keeps the spare conductors you ask for.
* **Add up cable lengths** gives each cable type its total length, for ordering.
* {cmd:tools.delete_automatic_cables} removes generated cables. {cmd:tools.cables_to_manual} protects them from the next run.

## Reference

<a id="terminal-kinds"></a>
### Elements of terminals and cables

| Element | Purpose |
|---|---|
| {cmd:insert.phase_busbar} | marks connections made by a busbar, which need no wire |
| **Main terminal** | the terminal that carries the part, if several belong to one device |
| **Switching jumper (internal)** | a jumper that can be opened |
| **Hide jumper destinations** | leaves the targets of a jumper out of the diagram |
| {cmd:edit.overwrite_bundle_points} | writes the conductor colours or numbers at the ends of a single-line cable |
