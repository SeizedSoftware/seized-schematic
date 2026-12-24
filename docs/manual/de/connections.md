# Verbindungen, Potenziale und Nummerierung

Verbindungen entstehen von selbst, wenn sich Anschlüsse gegenüberliegen. Dieses Kapitel erklärt, wie Sie sie führen und verzweigen, wie sie Daten wie Farbe und Nummer bekommen und wie [Potenziale](glossary.md#potential) und [Unterbrechungsstellen](glossary.md#interruption-point) arbeiten.

## Grundlagen

<a id="autoconnect"></a>
### Wie Verbindungen entstehen

Liegen sich zwei Anschlüsse waagerecht oder senkrecht gegenüber und ist nichts dazwischen, zeichnet das Programm eine Linie und legt eine Verbindung an. Verschieben Sie ein Bauteil, wandern seine Verbindungen mit, und neue erscheinen.

Verbindungen sind Daten, nicht nur Linien. {cmd:data.update_connections} berechnet sie für geänderte Seiten. Das geschieht auch von selbst beim Seitenwechsel und vor Auswertungen.

<a id="where-data"></a>
### Woher eine Verbindung ihre Daten hat

Eine Verbindung hat kein eigenes Symbol, das Daten trägt. Sie nimmt Farbe, Querschnitt und Nummer in dieser Reihenfolge von:

1. einem [Verbindungsdefinitionspunkt](#definition-point) auf ihrer Linie,
2. dem Potenzial, zu dem sie gehört,
3. der Vorgabe der Projekteinstellungen.

<a id="potential-signal"></a>
### Potenziale und Signale

* Ein Potenzial ist alles, was auf derselben Spannung liegt, zum Beispiel `L1` oder `24V`. Es geht durch Verbindungen und Klemmen hindurch und durch Funktionen, deren Logik es weitergibt.
* Ein Signal ist ein Teil eines Potenzials. Es endet an Funktionen mit Signaltrennung, einem Merkmal der [Funktionsdefinition](libraries.md#function-definitions).
* Ein Netz sind alle Anschlüsse, die durch Verbindungen und Klemmen zusammenhängen.

## Vorgehensweise

<a id="connection-symbols"></a>
### Verbindungen führen und verzweigen

| Symbol | Verwendung |
|---|---|
| {cmd:insert.angle} | führt die Linie um eine Ecke |
| {cmd:insert.t_node} | verzweigt die Linie zu einem dritten Ziel |
| {cmd:insert.double_junction} | verbindet zwei T-Stücke zu einer Kreuzung |
| {cmd:insert.jumper} | verteilt einen Anschluss auf seine Nachbarn |
| {cmd:insert.diagonal_connection} | verbindet zwei Punkte direkt über die Diagonale |
| {cmd:insert.break_point} | trennt eine Linie, die nicht verbinden soll |

Strg und eine Mausbewegung dreht das Symbol vor dem Platzieren. Ein Doppelklick öffnet die Wahl der Ziele: Beim T-Stück legen Sie fest, welches Betriebsmittel zuerst verdrahtet wird, denn eine Linie bedeutet meist einen Draht von Klemme zu Klemme. **Als Punkt zeichnen** zeigt stattdessen einen Punkt.

<a id="definition-point"></a>
### Einer Verbindung Daten geben

1. Wählen Sie {cmd:insert.connection_definition_point}.
2. Klicken Sie auf eine Linie, oder ziehen Sie über mehrere, um auf jede einen Punkt zu setzen.
3. Geben Sie Farbe, Querschnitt, Länge oder **Verbindungsbezeichnung** ein. Strg+N vergibt die nächste freie Bezeichnung.

{cmd:data.connection_tables} bearbeitet die Farben und Querschnitte, die das Projekt anbietet.

<a id="potential"></a>
### Ein Potenzial festlegen

1. Wählen Sie {cmd:insert.potential_definition_point} und klicken Sie auf die Linie, an der das Potenzial beginnt, oder platzieren Sie an ihrem Ende einen {cmd:insert.potential_connection_point}.
2. Geben Sie **Potenzialname** und **Potenzialtyp** ein, zum Beispiel L, N oder PE. Hier eingegebene Farbe und Querschnitt gelten für alle seine Verbindungen.

{cmd:data.potentials} listet alle Potenziale mit ihren Definitionspunkten auf. {cmd:view.potential_tracking} hebt nach einem Klick auf eine Verbindung ein Potenzial auf allen Seiten hervor, {cmd:view.signal_tracking} ein Signal.

<a id="interruption"></a>
### Eine Verbindung auf einer anderen Seite fortsetzen

1. Platzieren Sie {cmd:insert.interruption_point} am Ende der Linie und geben Sie ihr einen Namen, zum Beispiel `L1`.
2. Platzieren Sie auf der anderen Seite eine zweite mit demselben Namen.

Beide zeigen, wo ihr Partner ist. Strg und Klick springt dorthin. Mehrere Stellen mit einem Namen bilden eine Kette in der Reihenfolge der Seiten. Mit **Sternquelle** speist eine Stelle alle anderen.

{cmd:data.interruption_points} listet die Stellen auf. **Sortieren…** ändert die Reihenfolge einer Kette. In den Eigenschaften einer Stelle gibt **Neues BKZ suchen** den nächsten freien Namen.

<a id="smart-connect"></a>
### Einen Schaltungsteil auf eine andere Seite verschieben

1. Schalten Sie **Smart Connect** in den Benutzereinstellungen ein.
2. Schneiden Sie den Teil aus. Jede Linie, die aus ihm herausführte, endet nun in einer nummerierten Unterbrechungsstelle.
3. Fügen Sie den Teil auf der anderen Seite mit **Nicht verändern** ein. Er bekommt Stellen mit denselben Namen, alle Verbindungen bleiben also bestehen.

Die Projekteinstellungen haben unter **Smart Connect** je Gewerk eine Seite; der Seitentyp wählt sie aus. Sie legen fest, wie die Stellen gezählt werden und welches **Schema der Unterbrechungsstellen-Symbole** sie verwenden. **Schemata der Unterbrechungsstellen-Symbole…** bearbeitet die Schemata: Symbol, Variante, Eigenschaftenanordnung und Abstand je Richtung des Anschlusses, auf der Quellseite und auf der Zielseite.

<a id="navigator"></a>
### Im Verbindungs-Navigator arbeiten

{cmd:data.connections_navigator} listet jede Verbindung mit Quelle, Ziel und Daten auf.

* **Neu…** legt eine Verbindung zwischen zwei Anschlüssen an, ohne sie zu zeichnen, zum Beispiel für Drähte im Schrank. **Platzieren** setzt sie später auf eine Seite.
* {cmd:insert.connected_functions} platziert alles, womit die ausgewählte Funktion verbunden ist, auf ihrer Seite, samt den Drähten dazwischen.
* {cmd:data.interconnect_devices} legt viele [unplatzierte](glossary.md#unplaced) Verbindungen zwischen zwei Betriebsmitteln an, mit oder ohne Kabel.
* {cmd:edit.exchange_source_target} dreht Verbindungen um. Auswertungen und Verdrahtungsautomaten lesen die Richtung.

<a id="number-connections"></a>
### Verbindungen nummerieren

1. {cmd:tools.connection_numbering}: Wählen Sie ein [Schema](glossary.md#scheme) oder legen Sie eines an. Es sagt, welche Verbindungen eine Nummer bekommen, wo sie steht und wie sie aufgebaut ist, zum Beispiel aus dem Potenzial oder aus Seite und Spalte.
2. {cmd:data.place_definition_points} platziert die Punkte, die die Nummern zeigen.
3. {cmd:data.designate_connections} vergibt die Nummern. Mit **Vorschau des Ergebnisses** prüfen Sie vorher alte und neue Nummern.
4. {cmd:data.align_connection_designations} setzt die Texte zurück an die Stellen, die das Schema nennt.

{cmd:data.delete_connection_designations} entfernt Nummern, leere Punkte oder beides. Wenn Sie die Bezeichnung einer Verbindung ändern, deren Potenzial weitere hat, fragt das Programm, ob diese sie auch bekommen.

<a id="nets"></a>
### Festlegen, in welcher Reihenfolge ein Netz verdrahtet wird

{cmd:insert.net_definition_point} gibt dem Netz auf einer Linie einen Namen und seine **Daisy-Chains**: die Reihenfolge, in der die Anschlüsse verdrahtet werden. Verwenden Sie ihn, wenn die Zeichnung mit T-Stücken das nicht klar genug sagt.

1. Zeichnen Sie die Verzweigungen des Netzes mit **Als Punkt zeichnen**, damit sie keine Ziele nennen.
2. Platzieren Sie den Netzdefinitionspunkt auf einer Linie des Netzes. Die vorhandenen Verbindungen werden als Ketten übernommen.
3. Markieren Sie auf der Registerkarte **Netzverbindungen** den ersten Anschluss und klicken Sie **Daisy-Chain erstellen**. Klicken Sie die anderen Anschlüsse in der Reihenfolge des Drahts an. **Daisy-Chain beenden** schließt sie ab. Ein Netz, dessen Ketten alle gelöscht sind, hat keine Verbindungen.
4. **Verbindung bearbeiten…** gibt einer Verbindung der Kette eigene Daten, zum Beispiel eine andere Farbe.

**Zielreihenfolge ändern** legt fest, welcher Draht eines Anschlusses zuerst kommt, wenn mehrere von ihm abgehen. Ein Hinweis erscheint, solange die Ketten das Netz in mehreren Teilen lassen. {cmd:view.net_tracking} hebt das Netz auf jeder Seite hervor.

## Referenz

<a id="connection-points"></a>
### Wenn sich zwei Anschlüsse nicht verbinden

* Sie liegen nicht genau in einer Linie. Schalten Sie **Am Raster fangen** ein und verschieben Sie einen davon.
* Ein Symbol oder eine Trennstelle liegt dazwischen.
* Die Seite ist eine Grafikseite.
* Die [Funktionsdefinition](glossary.md#function-definition) erlaubt dort keine Verbindung, zum Beispiel bei einer Grafik ohne Logik. Siehe **Logik…** in den [Eigenschaften](devices.md#component-properties).
