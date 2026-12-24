# Connections, potentials and numbering

Connections arise on their own when connection points face each other. This chapter explains how to lead and branch them, how to give them data such as colour and number, and how [potentials](glossary.md#potential) and [interruption points](glossary.md#interruption-point) work.

## Basics

<a id="autoconnect"></a>
### How connections arise

When two connection points face each other horizontally or vertically with nothing in between, the program draws a line and makes a connection. If you move a component, its connections move along, and new ones appear.

Connections are data, not just lines. {cmd:data.update_connections} calculates them for changed pages. This also happens by itself when you change pages and before reports.

<a id="where-data"></a>
### Where a connection's data come from

A connection has no symbol of its own to carry data. It takes colour, cross-section and number from, in this order:

1. a [connection definition point](#definition-point) on its line,
2. the potential it belongs to,
3. the default of the project settings.

<a id="potential-signal"></a>
### Potentials and signals

* A potential is everything at the same voltage, for example `L1` or `24V`. It passes through connections and terminals, and through functions whose logic passes it on.
* A signal is a part of a potential. It ends at functions with signal isolation, an attribute of the [function definition](libraries.md#function-definitions).
* A net is all connection points joined by connections and terminals.

## Proceed as follows

<a id="connection-symbols"></a>
<!-- help: Angle; T-node; Double junction; Jumper -->
### Lead and branch connections

| Symbol | Use |
|---|---|
| {cmd:insert.angle} | leads the line around a corner |
| {cmd:insert.t_node} | branches the line to a third target |
| {cmd:insert.double_junction} | joins two T-nodes for a crossing |
| {cmd:insert.jumper} | distributes one point to its neighbours |
| {cmd:insert.diagonal_connection} | connects two points directly over the diagonal |
| {cmd:insert.break_point} | cuts a line that should not connect |

Ctrl and moving the mouse turns the symbol before you place it. A double-click opens its choice of targets: with a T-node you decide which device is wired first, because one line usually means one wire from terminal to terminal. **Draw as point** shows a dot instead.

<a id="definition-point"></a>
<!-- help: Connection definition point; Connection colours and cross-sections -->
### Give a connection its data

1. Choose {cmd:insert.connection_definition_point}.
2. Click a line, or drag across several lines to place one on each.
3. Enter colour, cross-section, length or **Connection designation**. Ctrl+N gives the next free designation.

{cmd:data.connection_tables} edits the colours and cross-sections the project offers.

<a id="potential"></a>
<!-- help: Potential definition point; Delete potential; panel:Potentials -->
### Define a potential

1. Choose {cmd:insert.potential_definition_point} and click the line where the potential starts, or place a {cmd:insert.potential_connection_point} at its end.
2. Enter the **Potential name** and the **Potential type**, for example L, N or PE. Colour and cross-section entered here go to all its connections.

{cmd:data.potentials} lists all potentials with their definition points. {cmd:view.potential_tracking} highlights a potential on all pages after a click on a connection, {cmd:view.signal_tracking} a signal.

<a id="interruption"></a>
<!-- help: Interruption point; Sort interruption points; Delete interruption points; panel:Interruption points -->
### Continue a connection on another page

1. Place {cmd:insert.interruption_point} at the end of the line and give it a name, for example `L1`.
2. Place a second one with the same name on the other page.

Both show where their partner is. Ctrl and click jumps there. Several points of one name form a chain in page order. With **Star source** one point feeds all others.

{cmd:data.interruption_points} lists the points. **Sort…** changes the order of a chain. In a point's properties, **Find new DT** gives the next free name.

<a id="smart-connect"></a>
<!-- help: Interruption point symbol schemes -->
### Move a part of a circuit to another page

1. Switch on **Smart connect** in the user settings.
2. Cut the part. Each line that led out of it now ends in a numbered interruption point.
3. Paste the part on the other page with **Do not modify**. It gets points of the same names, so all connections remain.

The project settings under **Smart connect** have a page for each trade, chosen by the type of the page. They say how the points are counted and which **Interruption point symbol scheme** they use. **Interruption point symbol schemes…** edits the schemes: the symbol, variant, property arrangement and distance for each direction of the connection point, on the source page and on the target page.

<a id="navigator"></a>
<!-- help: panel:Connections; New connection; Delete connections; Interconnect devices; #interconnect_part_chooser -->
### Work in the connections navigator

{cmd:data.connections_navigator} lists every connection with source, target and data.

* **New…** creates a connection between two connection points without drawing it, for example for wires inside a cabinet. **Place** puts it on a page later.
* {cmd:insert.connected_functions} places everything the selected function is connected to on its page, with the wires between them.
* {cmd:data.interconnect_devices} creates many [unplaced](glossary.md#unplaced) connections between two devices, with or without a cable.
* {cmd:edit.exchange_source_target} turns connections round. Reports and wiring machines read the direction.

<a id="number-connections"></a>
<!-- help: Connection numbering; Place connection definition points; Designate connections; Preview of connection numbering; Align and format connection designations; Delete connection designations; Carry over connection designation -->
### Number connections

1. {cmd:tools.connection_numbering}: choose or make a [scheme](glossary.md#scheme). It says which connections get a number, where it stands, and how it is built, for example from the potential or from page and column.
2. {cmd:data.place_definition_points} places the points that show the numbers.
3. {cmd:data.designate_connections} gives the numbers. With **Preview of result** you check old and new numbers first.
4. {cmd:data.align_connection_designations} moves the texts back to the places the scheme names.

{cmd:data.delete_connection_designations} removes numbers, empty points, or both. When you change the designation of a connection whose potential has others, the program asks whether they get it too.

<a id="nets"></a>
<!-- help: Net definition point; Change target order -->
### Say in which order a net is wired

{cmd:insert.net_definition_point} gives the net on a line a name and its **Daisy chains**: the order in which the connection points are wired. Use it when the drawing with T-nodes does not say it clearly enough.

1. Draw the net's junctions with **Draw as point**, so that they name no targets.
2. Place the net definition point on a line of the net. The connections the net has are taken over as chains.
3. On the tab **Net connections** select the first connection point and click **Create daisy chain**. Click the other points in the order of the wire. **End daisy chain** finishes it. A net whose chains are all deleted has no connections.
4. **Edit connection…** gives one connection of a chain its own data, for example another colour.

**Change target order** says which wire of a point comes first when several leave it. A note tells you while the chains leave the net in several parts. {cmd:view.net_tracking} highlights the net on every page.

## Reference

<a id="connection-points"></a>
### When two points do not connect

* They are not exactly in line. Turn on **Snap to grid** and move one of them.
* A symbol, or a break point, lies between them.
* The page is a graphics page.
* The [function definition](glossary.md#function-definition) allows no connection there, for example at a graphic without logic. See **Logic…** in the [properties](devices.md#component-properties).
