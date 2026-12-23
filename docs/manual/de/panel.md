# Schaltschrankaufbau in 2D und 3D

Dieses Kapitel behandelt den Einbau der Betriebsmittel eines Schaltplans: auf 2D-Seiten im Maßstab oder in einem 3D-Bauraum. Daraus entstehen Zeichnungen mit Maßen, Drahtlängen, Bohrdaten und die Wärmeberechnung.

## Grundlagen

<a id="two-ways"></a>
### 2D oder 3D

| | 2D-Seite | 3D-Bauraum |
|---|---|---|
| Braucht | Breite und Höhe der Artikel | auch die Tiefe oder ein 3D-Modell |
| Ergibt | eine Zeichnung im Maßstab mit Legende | auch Ansichten von allen Seiten, verlegte Drähte, Kollisionen, Bearbeitung |

Beide verwenden die Betriebsmittel und Artikel des Schaltplans. Ein Artikel, der in dem einen platziert ist, gilt im anderen noch als [unplatziert](glossary.md#unplaced).

<a id="layout-space"></a>
### Bauräume, Montageflächen und Griffpunkte

Ein [Bauraum](glossary.md#layout-space) ist ein 3D-Raum für einen Schrank oder eine Platte. Schrank, Montageplatte, Schiene und Tür haben Montageflächen. Ein Gerät braucht eine Fläche, auf der es steht. Beim Platzieren liegt es mit der Rückseite auf der Fläche und hängt an seinem Griffpunkt, meist der linken unteren Ecke.

<a id="view-3d"></a>
### Bewegen in der 3D-Ansicht

{cmd:view.view3d} öffnet die Ansicht.

* Halten Sie die mittlere Maustaste und bewegen Sie die Maus, um zu verschieben. Mit der Umschalttaste dreht sich die Ansicht. Eine Einstellung vertauscht beides.
* Das Mausrad zoomt.
* Der Würfel in der Ecke dreht die Ansicht: Klicken Sie auf eine Seite, eine Kante oder eine Ecke. {cmd:view3d.home} kehrt zum Anfang zurück.

## Vorgehensweise

<a id="panel-2d"></a>
### Eine Platte in 2D aufbauen

1. Legen Sie eine Seite der Art **Montageaufbau** an und setzen Sie ihren Maßstab, zum Beispiel 1:5.
2. Zeichnen Sie eine {cmd:insert.mounting_panel} und Schienen und Kanäle aus der Artikeldatenbank.
3. {cmd:data.panel_layout_navigator} listet die Artikel der Betriebsmittel mit der noch unplatzierten Menge auf.
4. Wählen Sie Artikel, dann **Auf Tragschiene platzieren** oder **Auf Montageplatte platzieren**, und klicken Sie. Mehrere Artikel stehen nebeneinander.

* {cmd:insert.locked_area} hält eine Fläche frei.
* Das Programm weigert sich, Artikel übereinander zu platzieren. Sie können eine solche Lage für einzelne Artikel annehmen.
* Eine Schiene ist jede Linie, jeder Linienzug, jedes Polygon, Rechteck oder jeder Spline, den Sie gezeichnet haben. Artikel stehen darauf nebeneinander und drehen sich mit.
* Ein Artikel wird mit seinem [Makro](glossary.md#macro) gezeichnet, wenn er eines hat, sonst als Rechteck. **Einstellungen…** im Navigator öffnet die **Einstellungen Schaltschrankaufbau**: den **Drehwinkel**, den Griff und woher Größe und Aussehen kommen.
* **Artikelabmessungen aktualisieren** übernimmt geänderte Größen aus der Artikeldatenbank.
* **Hauptelemente aktualisieren** gibt den Hauptfunktionen die Artikel der gewählten Platzierungen, für Platten, die vor dem Schaltplan gezeichnet wurden.

Der Navigator zeigt einen **Baum** oder eine **Liste**. Ein Haken bedeutet, dass ein Artikel platziert ist. Der Baum ist **Kennzeichenbasiert** oder, mit einer Ebene für die Makros der Artikel, **Makrobasiert**. Halten Sie Strg oder Umschalt, um mehrere Zeilen zu wählen. Ein Doppelklick führt zum Artikel auf seiner Seite. Ein Rechtsklick auf einen Spaltentitel wählt die Spalten der Liste. **Artikelvorschau** zeigt den zuletzt gewählten Artikel.

<a id="legend"></a>
### Eine Schaltschranklegende anlegen

Eine Legende nummeriert die Artikel auf einer Platte und listet sie auf. {cmd:insert.window_legends} hängt die Legende jeder Platte der Seite nacheinander an den Mauszeiger: Klicken Sie, wohin sie soll. Die Auswertungsart für Schaltschranklegenden setzt sie auf eine eigene Seite. {cmd:edit.legend_items} ändert Reihenfolge und Nummern; für einen Bauraum hat dessen [Navigator](glossary.md#navigator) denselben Befehl.

<a id="panel-3d"></a>
### Einen Schrank in 3D aufbauen

1. Öffnen Sie {cmd:data.layout_spaces_navigator} und legen Sie einen Bauraum an.
2. Platzieren Sie ein **Gehäuse** oder eine **Freie Montageplatte**, dann Schienen und Kanäle. Geben Sie Positionen und Längen als Zahlen ein.
3. {cmd:data.mounting_layout_3d_navigator} listet die Betriebsmittel auf. Wählen Sie einige und die Montagefläche und klicken Sie auf **Platzieren**. Sie werden nacheinander im eingegebenen **Abstand** platziert.
4. Teile, die kollidieren würden, werden abgelehnt und farbig gezeigt.

Das Kontextmenü des Bauraum-Navigators verbirgt, kopiert, dreht, gruppiert und fluchtet Teile und misst Abstände.

<a id="models-3d"></a>
### 3D-Modelle verwenden

* {cmd:layout_space.import_step} liest eine STEP-Datei in ein Makroprojekt. Vereinen Sie ihre Teile, erzeugen Sie Montageflächen und speichern Sie sie als 3D-Makro. Nennen Sie das [Makro](glossary.md#macro) am Artikel. **Detaillierungsgrad** bestimmt, wie fein Rundungen gezeichnet werden. **Einzelne Elemente** macht jedes Objekt der Datei zu einem eigenen Objekt.
* {cmd:layout_space.import_design_space} liest ein Gehäuse aus einem mechanischen CAD-System in einen neuen Bauraum. **Importieren** liest die Datei und listet dann ihre Objekte auf: Geben Sie jedem seine **Funktionsdefinition**, und schließen Sie mit **Importieren** ab. Die Zuordnungen lassen sich als **Schema** aufheben.
* Eine große Datei braucht eine Weile. **Abbrechen** oder das Schließen des Dialogs beendet den Import und lässt das Projekt, wie es war.
* Ein Artikel ohne Modell erscheint als Quader in seiner Größe.

<a id="route-wires"></a>
### Die Drähte in 3D verlegen

1. Platzieren Sie Kanäle, und Verlegewege dort, wo Drähte außerhalb von Kanälen laufen.
2. {cmd:routing3d.generate} verbindet sie zu einem Netz.
3. {cmd:routing3d.route} führt jede Verbindung vom Anfang zum Ende und berechnet ihre Länge. Ein Draht tritt gegenüber seinem Anschlusspunkt in den Kanal ein.
4. {cmd:routing3d.wiring_manager} listet die Verbindungen mit Länge und Status auf. Er sagt, warum eine Verbindung nicht verlegt werden konnte. **Export** schreibt die Daten für Ablängautomaten.

Die Längen folgen den Wegen und den Anschlüssen der Artikel. Hat ein Artikel kein Anschlussbild, endet der Draht an seinem Rand.

<a id="model-views"></a>
### Zeichnungen aus dem 3D-Aufbau machen

1. Fügen Sie auf einer Seite eine Modellansicht ein und ziehen Sie ihren Rahmen auf.
2. Wählen Sie Bauraum, Blickrichtung, Maßstab und Bemaßung.
3. {cmd:tools.model_views} listet alle Ansichten auf. **Aktualisieren** zeichnet veraltete neu.

<a id="busbars"></a>
### Kupferschienen biegen

1. {cmd:insert.copper_busbar} platziert eine Schiene aus einem Artikel und einer Form.
2. {cmd:edit.copper_rail} ändert Länge, Winkel und Biegungen und stapelt mehrere Schienen zu einem Paket.
3. {cmd:settings.bending_tables} enthält, wie viel Länge eine Biegung verbraucht, je Dicke und Radius. Daraus ergibt sich die gestreckte Länge.

<a id="thermal"></a>
### Wärme und Gewicht berechnen

* {cmd:tools.power_dissipation} addiert die Verlustleistung der platzierten Artikel je Klimatisierungsfeld. Geben Sie vorher dem Schrank oder einzelnen Geräten die Nummer ihres Felds.
* {cmd:tools.power_distribution_check} meldet Felder, in denen eine Hälfte viel mehr Wärme bekommt als die andere.
* {cmd:view.power_density_3d} färbt die Geräte nach der Wärme je Fläche.
* {cmd:tools.enclosure_weight} addiert das Gewicht.

Die Werte kommen von den Artikeln. Ein Artikel ohne Wert zählt nicht mit.

<a id="machining"></a>
### Daten an die Fertigung geben

* {cmd:tools.machining_export} schreibt Bohrungen und Ausbrüche von Platten und Türen als DXF oder für eine Maschine. Ein Maschinenschema ordnet den Durchmessern Bohrer zu.
* {cmd:file.export_3d} schreibt Bauräume als STEP, VRML, IFC oder glTF. Die Einstellungen eines Formats lassen sich als **Schema** aufheben. **Auf gesamtes Projekt anwenden** nimmt alle Bauräume.
* {cmd:file.export_design_space} schreibt eine STEP-Datei je Artikel und eine XML-Liste, wo die Artikel stehen, für ein mechanisches CAD-System.
* {cmd:file.export_production_planning} schreibt die Bearbeitung von Gehäusen als AutomationML.
* {cmd:view.drilling_view_3d} zeigt alle Bohrungen durch die Geräte hindurch.

## Referenz

<a id="view-commands"></a>
### Was die 3D-Ansicht zeigen kann

| Befehl | Zeigt |
|---|---|
| {cmd:view.mounting_aids} | Montageflächen, Punkte und Griffpunkte |
| {cmd:view.connection_points_3d} | Anschlüsse mit ihrer Richtung |
| {cmd:view.routing_network_3d} | die Wege, die Drähte nehmen können |
| {cmd:view.drilling_view_3d} | Bohrungen und Ausbrüche |
