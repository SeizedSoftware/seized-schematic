# Zeichnen und Bemaßen

Der grafische Editor zeichnet Linien, Formen, Texte, Bilder und Bemaßungen auf jeder Seitenart. Diese Elemente haben keine elektrische Bedeutung. Schaltungen bestehen aus [Symbolen](devices.md).

## Grundlagen

<a id="commands"></a>
### Wie Zeichenbefehle arbeiten

Ein Befehl bleibt aktiv, bis Sie Escape drücken. So zeichnen Sie mehrere Elemente nacheinander. Die Statusleiste sagt, worauf der Befehl wartet. Manche Befehle enden mit der Leertaste, zum Beispiel ein Linienzug.

Ist **Konstruktionsmodus** in der Statusleiste eingeschaltet, fragt ein Bearbeitungsbefehl wie {cmd:edit.move} zuerst nach dem Element, dann nach Basispunkt und Ziel. Ist er ausgeschaltet, wählen Sie die Elemente vorher.

<a id="precision"></a>
### Genaue Positionen

| Hilfe | Wirkung |
|---|---|
| **Am Raster fangen** | Punkte springen auf das Raster der Seite. Das Raster in der Statusleiste bietet Ihre Größen an und nimmt eine andere als Eingabe; **Diese Rastergröße merken** fügt sie hinzu |
| **Objektfang** | Punkte springen auf Enden, Mitten, Mittelpunkte und Kreuzungen von Elementen |
| **Schnellfang** | platzierte Symbole rasten auf Verbindungslinien ein; gedrücktes Q bewirkt das für den Moment |
| X oder Y nach dem ersten Punkt | hält den nächsten Punkt auf gleicher Höhe oder genau darüber |
| `<` | schaltet den orthogonalen Modus um: waagerecht, senkrecht, aus |
| {cmd:view.base_point} | zeigt und erwartet Koordinaten bezogen auf einen gewählten Punkt |

Wenn Sie während eines Befehls eine Zahl tippen, öffnet sich neben dem Cursor die **Eingabefeld**. Die Eingabetaste setzt den Punkt dort.

## Vorgehensweise

<a id="shapes"></a>
### Linien und Formen zeichnen

1. Wählen Sie einen Befehl, zum Beispiel {cmd:draw.line}, {cmd:draw.polyline}, {cmd:draw.rectangle}, {cmd:draw.circle}, {cmd:draw.arc}, {cmd:draw.ellipse} oder {cmd:draw.spline}.
2. Setzen Sie die Punkte, nach denen die Statusleiste fragt.
3. Ein Doppelklick auf das Element ändert Farbe, Linienart, Linienstärke, Füllung und Ebene.

Der Wert **Von Ebene** nimmt das Format der [Ebene](#layers) des Elements. Der Dialog für die Farbe bietet eine Palette an oder nimmt eine beliebige Farbe.

<a id="coordinates"></a>
### Koordinaten eingeben

* {cmd:view.coordinate_input} nimmt X und Y im gewählten Koordinatensystem.
* {cmd:view.relative_input} nimmt einen Abstand oder einen Winkel und eine Länge vom letzten Punkt aus.
* {cmd:view.increment} legt fest, wie weit die Pfeiltasten den Cursor bewegen.

<a id="texts"></a>
### Texte einfügen

1. Wählen Sie {cmd:draw.text}, geben Sie Text und Format ein, klicken Sie auf **OK** und platzieren Sie ihn.
2. Ein Doppelklick auf einen Text ändert ihn. Mit {cmd:edit.direct_editing} bearbeiten Sie ihn an Ort und Stelle.

* {cmd:draw.special_text} zeigt eine Eigenschaft der Seite oder des Projekts und folgt ihren Änderungen.
* {cmd:draw.path_function_text} übernehmen die Bauteile in seiner Spalte eines Schaltplans als Funktionstext.
* Eine **Ausrichtungsrahmen** begrenzt Breite und Höhe des Texts. {cmd:edit.fit_texts} verkleinert Texte, die dafür zu lang sind.
* {cmd:edit.dock_text} bindet einen Text an einen anderen, sodass sich beide zusammen bewegen.

Texte können [mehrere Sprachen](translation.md) haben.

<a id="images"></a>
### Bilder, Hyperlinks und QR-Codes einfügen

* {cmd:draw.image}: Wählen Sie die Datei und ziehen Sie dann den Rahmen auf. **Ins Projekt kopieren** speichert das Bild im Projekt. **Quellverzeichnis beibehalten** verweist nur auf die Datei.
* {cmd:draw.hyperlink} ist ein Text, der eine Datei, eine Webseite oder eine neue Mail öffnet. Strg und Klick öffnet ihn.
* {cmd:draw.qr} macht aus einem Text einen QR-Code. **Eigenschaft einfügen** fügt Daten der Seite oder des Projekts ein, sodass jede Seite ihren eigenen Code bekommt.

<a id="dimensions"></a>
### Eine Zeichnung bemaßen

1. Wählen Sie die Art, zum Beispiel {cmd:draw.dim_linear}, {cmd:draw.dim_aligned}, {cmd:draw.dim_continued}, {cmd:draw.dim_baseline}, {cmd:draw.dim_incremental}, {cmd:draw.dim_angular} oder {cmd:draw.dim_radius}.
2. Setzen Sie die Punkte. Strg nimmt die Mitte zwischen zwei Punkten.
3. Setzen Sie die Lage der Maßlinie.

Der Wert gehört immer zu den gemessenen Punkten. Wenn Sie ein Element zusammen mit den Punkten seiner Bemaßung strecken, folgt der Wert. Der Maßstab der Seite ändert die Größe des Texts, nicht den Wert.

<a id="edit"></a>
### Elemente ändern

| Befehl | Wirkung |
|---|---|
| {cmd:edit.move} | verschiebt; Strg kopiert. Kopierte Betriebsmittel werden nummeriert wie beim [Einfügen eines Makros](macros.md#insert-macro) |
| {cmd:edit.duplicate} | mehrere Kopien in gleichen Abständen |
| {cmd:edit.rotate}, {cmd:edit.mirror}, {cmd:edit.scale} | drehen, spiegeln oder skalieren um einen gewählten Punkt |
| {cmd:edit.stretch} | verschiebt die Punkte in einem Fenster, der Rest bleibt |
| {cmd:edit.cut_off} | entfernt einen Abschnitt zwischen Kreuzungen |
| {cmd:edit.change_length} | macht eine Linie oder einen Bogen länger oder kürzer |
| {cmd:edit.fillet}, {cmd:edit.chamfer} | runden Ecken ab oder fasen sie |
| {cmd:edit.grid} | teilt Rechtecke in Zeilen und Spalten |
| {cmd:edit.copy_format}, {cmd:edit.assign_format} | übertragen Farbe, Linien- und Textformat |
| {cmd:edit.align_horizontally}, {cmd:edit.space_vertically} | ordnen Texte an |

Klicken wählt ein Element, das Aufziehen eines Fensters mehrere. Ein von rechts nach links gezogenes Fenster nimmt auch, was es nur berührt. {cmd:edit.select_same_type} wählt alle Elemente einer Art.

<a id="clipboard"></a>
### Kopieren und einfügen

{cmd:edit.copy}, {cmd:edit.cut} und {cmd:edit.paste} arbeiten mit Seiten, Elementen und Texten, auch zwischen Projekten. Während Sie die Kopie platzieren, hält X oder Y sie auf einer Linie mit dem Original.

Eine Benutzereinstellung behält mehrere Zwischenablagen, getrennt für Elemente und Seiten. Dann bekommt jede Kopie eine Beschreibung, und beim Einfügen wählen Sie eine aus. **Vorschau** zeigt die Seite oder die Elemente, die Sie kopiert haben.

<a id="groups"></a>
### Elemente gruppieren und Blöcke bilden

* {cmd:edit.group} lässt Elemente wie eines reagieren. {cmd:edit.ungroup} trennt sie. Ist {cmd:edit.grouping} ausgeschaltet, wählen Sie einzelne Elemente einer Gruppe.
* {cmd:edit.block} verschmilzt Grafik und Texte zu einem Element mit einem Namen. {cmd:edit.block_properties} zeigt den Inhalt, {cmd:edit.break_up} löst ihn wieder auf.
* {cmd:edit.foreground} und {cmd:edit.background} entscheiden, was was verdeckt.

<a id="layers"></a>
### Mit Ebenen arbeiten

Jedes Element liegt auf einer Ebene. {cmd:view.layers} öffnet die Tabelle aller Ebenen. Sie legt Linienart, Stärke, Farbe und Schriftgröße fest, die Elemente mit **Von Ebene** übernehmen, und die Schalter **Sichtbar**, **Drucken**, **Gesperrt** und **Hintergrund**.

* Eine neue Ebene kopiert die gewählte. Die Ebenen des Programms können nicht gelöscht werden.
* **Objekte suchen** listet auf, was auf einer Ebene liegt.
* **Ebenenzuordnung ändern…** verschiebt Objekte von einer Ebene auf eine andere, auf einer Seite, in einem Bauraum oder im ganzen Projekt.
* **Exportieren…** und **Importieren…** übertragen die Ebenen in andere Projekte.

Elemente auf Hintergrundebenen lassen sich nur ändern, wenn {cmd:view.edit_background} eingeschaltet ist.

## Referenz

<a id="display"></a>
### Was die Seite zeigt

| Befehl | Zeigt oder verbirgt |
|---|---|
| {cmd:view.grid} | das Raster |
| {cmd:view.invisible} | unsichtbar gesetzte Elemente |
| {cmd:view.empty_texts} | Texte ohne Inhalt |
| {cmd:view.insertion_points} | die Einfügepunkte von Texten |
| {cmd:view.external_targets} | externe Anschlüsse |
| {cmd:view.cable_connection_points} | Anschlüsse für Kabel |

Diese Markierungen werden nie gedruckt oder ausgegeben.
