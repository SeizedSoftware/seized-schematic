# Seiten und Ausgabe

Die Dokumentation eines Projekts besteht aus Seiten: Schaltpläne, Schaltschrankaufbauten, Übersichten, Auswertungen und externe Dokumente. Dieses Kapitel behandelt den Seiten-Navigator, die Befehle für Seiten, Kommentare, das Drucken und den Austausch mit PDF-, Bild- und DXF/DWG-Dateien.

## Grundlagen

<a id="page-types"></a>
### Seitenarten

Die Seitenart entscheidet, was eine Seite enthalten kann und wie sie sich verhält.

| Seitenart | Verwendung |
|---|---|
| **Schaltplan mehrpolig** | Schaltpläne mit einer Linie je Ader |
| **Schaltplan einpolig** | Schaltpläne mit einer Linie je Kabel oder Stromkreis |
| **Übersicht** | Betriebsmittel in der Übersicht, zum Beispiel SPS-Karten mit allen Kanälen |
| **Fluidschaltplan** | Hydraulik, Pneumatik, Kühlung und Schmierung |
| **Funktionsübersicht (Fluid)** | Funktionsablaufpläne und GRAFCET |
| **R&I-Fließschema** | Rohrleitungs- und Instrumentenfließbilder |
| **Vorplanung** | Anlagenstruktur, bevor die Einzelheiten feststehen |
| **Topologie** | Verlegewege in der Anlage |
| **Montageaufbau** | Montageplatten und Türen im Maßstab |
| **Grafik** | freie Zeichnungen ohne elektrische Logik |
| **Titelblatt / Deckblatt** | die erste Seite der Dokumentation |
| **Externes Dokument** | eine Datei, die als Seite des Projekts erscheint |
| **Auswertung** | vom Programm erzeugt, siehe [Auswertungen](reports.md) |

Auf Schaltplanseiten verbindet das Programm die Bauteile von selbst. Auf Grafikseiten nicht.

<a id="page-names"></a>
### Seitennamen

Der vollständige Seitenname besteht aus der Struktur der Seite und ihrem Namen, zum Beispiel `=M1+CAB/2`. Er ist im Projekt eindeutig. Ein Name wie `2.1` macht die Seite zu einer Unterseite von Seite 2. Die Reihenfolge der [Strukturkennzeichen](projects.md#identifiers) und die Seitennamen ergeben die Ausgabereihenfolge.

<a id="exchange-formats"></a>
### Welches Format wofür

| Format | Ausgabe | Eingabe | Verwendung |
|---|---|---|---|
| PDF | ja | nur Kommentare | Dokumentation mit Sprüngen, für Prüfung und Archiv |
| Bilddateien | ja | auf Seiten | Handbücher und Webseiten |
| DXF | ja | ja | Austausch mit CAD-Programmen |
| DWG | mit Konverter | mit Konverter | Austausch mit AutoCAD |

DWG braucht den ODA File Converter, ein kostenloses Programm, das Sie selbst installieren. Tragen Sie es in den Einstellungen unter Schnittstellen als **DWG-Konverter** ein. Ohne ihn verwenden Sie DXF.

## Vorgehensweise

<a id="navigator"></a>
### Seiten finden und öffnen

{cmd:view.navigator} zeigt die Seiten als **Baum** oder als **Liste**. Ein Doppelklick öffnet eine Seite. {cmd:page.next} und {cmd:page.previous} gehen in der Ausgabereihenfolge durch die Seiten.

* Der **Filter** oben schränkt die gezeigten Seiten ein, siehe [Filter](application.md#filter).
* **Seitentypen** gliedert den Baum nach der Art.
* Mit Strg und Umschalt wählen Sie mehrere Seiten. Die Befehle im Kontextmenü wirken auf alle.
* Ziehen Sie Seiten auf eine andere Struktur oder ein anderes Projekt, um sie zu verschieben; mit Strg werden sie kopiert.
* In der Liste bearbeitet F2 die Zelle unter dem Cursor.

{cmd:view.preview} öffnet die **Grafische Vorschau** mit kleinen Bildern der Seiten.

<a id="new-page"></a>
### Eine Seite anlegen

1. Wählen Sie {cmd:page.new}.
2. Geben Sie die Struktur und den Seitennamen ein. Das Programm schlägt den nächsten freien Namen vor.
3. Wählen Sie **Seitentyp** und geben Sie **Beschreibung** ein.
4. Klicken Sie auf **OK**. **Anwenden** legt die Seite an und lässt den Dialog für die nächste offen.

Für eine Seite der Art **Externes Dokument** wählen Sie die Datei mit **Durchsuchen…**. Haken Sie **In den Dokumentordner des Projekts kopieren** an, damit Sicherungen sie enthalten.

<a id="page-properties"></a>
### Seiteneigenschaften ändern

{cmd:page.properties} bearbeitet die Eigenschaften der gewählten Seiten: Name, Beschreibung, Art, **Normblatt**, Maßstab, Raster und Ihre eigenen Eigenschaften. Bei mehreren Seiten bleiben leere Felder unverändert.

Eine Seite ohne eigenen Normblatt-Eintrag nimmt den aus den Projekteinstellungen.

<a id="number-pages"></a>
### Seiten neu nummerieren

1. Wählen Sie die Seiten und dann {cmd:page.number}.
2. Geben Sie **Startwert** und **Schrittweite** ein.
3. Wählen Sie, wie die Namen entstehen:
   * **Strukturorientiert** beginnt in jeder Struktur neu.
   * **Abstand beibehalten** behält Lücken zwischen den Nummern.
   * **Text beibehalten** behält Buchstaben im Namen.
   * **Unterseiten beibehalten** lässt Unterseiten bei ihrer Seite.
4. Prüfen Sie die Vorschau. Ziele mit `*` würden vorhandene Seiten überschreiben.

{cmd:page.update_paths} nummeriert die Spalten aller Seiten neu, nachdem sich die Pfadeinstellungen geändert haben.

<a id="copy-pages"></a>
### Seiten kopieren und verschieben

Kopieren Sie Seiten im [Navigator](glossary.md#navigator) mit {cmd:edit.copy} und {cmd:edit.paste}. {cmd:page.copy_from_project} holt Seiten aus einem anderen Projekt: Wählen Sie das **Quellprojekt**, klicken Sie auf **Laden**, haken Sie die Seiten an und kopieren Sie sie.

Bevor Seiten eingefügt werden, zeigt ein Dialog Quelle und Ziel jeder Seite:

* Tippen Sie ein anderes Ziel, oder ändern Sie mit **Nummerieren…** und **Strukturen bearbeiten…** alle zusammen.
* **Automatischer Seitenname** setzt die Seiten hinter die letzte Seite ihrer Zielstruktur.
* **Überschreiben** ersetzt Seiten mit demselben Namen.
* **BMK der Kopien** entscheidet, ob die Betriebsmittel ihre Kennzeichen behalten oder neue Nummern bekommen.

<a id="delete-pages"></a>
### Seiten löschen

Wählen Sie die Seiten und dann {cmd:page.delete}. Das Programm fragt vorher. Rückgängig holt die Seiten zurück.

<a id="print"></a>
### Drucken

1. Wählen Sie {cmd:project.print}.
2. Wählen Sie den **Drucker** und welche **Seiten** gedruckt werden: **Aktuelle Seite**, **Markiert**, **Gesamtes Projekt** oder **Nur geänderte Seiten**.
3. Unter **Einstellungen** wählen Sie das **Papierformat** und den Maßstab. **Maßstäblich 1:1 drucken** behält die Größe der Zeichnung, **Auf Seite skalieren** füllt das Papier.
4. Prüfen Sie rechts die Vorschau und klicken Sie auf **Drucken**.

**Druckumfang** druckt auch Dokumente, auf die Seiten verweisen. **Angehängte Dokumente auswählen…** wählt unter ihnen aus.

<a id="export-pdf"></a>
### Ein PDF ausgeben

1. Wählen Sie {cmd:project.export_pdf}. Ausgegeben werden die gewählten Seiten; **Auf gesamtes Projekt anwenden** gibt alle aus.
2. Geben Sie die **PDF-Datei** ein oder wählen Sie sie mit **Durchsuchen…**.
3. Wählen Sie bei **Ausgabe**: **Farbe**, **Graustufen** oder **Schwarz-Weiß**.
4. Klicken Sie auf **OK**.

[Querverweise](glossary.md#cross-reference), [Unterbrechungsstellen](glossary.md#interruption-point) und [Kennzeichen](glossary.md#device-tag) werden im PDF zu Sprüngen. Weitere Optionen stehen unter **Allgemein**:

| Option | Wirkung |
|---|---|
| **Ausgabesprachen** | ein PDF mit allen Sprachen oder eine nach der anderen |
| **Archivierungsformat PDF/A-1b** | für die Langzeitarchivierung |
| **Schreibgeschützt** | lässt sich lesen und drucken, nicht ändern; nicht zusammen mit PDF/A |
| **Für schnelle Webanzeige optimieren** | ein Browser zeigt die erste Seite, während der Rest noch lädt |
| **Dateinamen erzeugen** | eine Datei oder Dateien, benannt nach den Seiten oder nach Eigenschaften; was denselben Namen bekommt, kommt in eine Datei |
| **Unterverzeichnisse erzeugen** | bei mehreren Dateien: Ordner aus dem Seitenbaum oder aus Eigenschaften, wobei ein **Verzeichnistrenner** im Format einen weiteren Ordner beginnt |
| **Lesezeichen** | nach [Strukturkennzeichen](glossary.md#structure-identifier) oder nach Seitenart |
| **Extern verknüpfte Dokumente ins Ausgabeverzeichnis kopieren** | Verweise funktionieren auch beim Empfänger |

**3D-Modelle ausgeben** hängt die [Bauräume](glossary.md#layout-space) an, die Modellansichten auf den Seiten zeigen, jeden auf einer eigenen Seite am Ende. Jeder PDF-Betrachter zeigt dort ein Bild. In einem Betrachter mit 3D-Unterstützung, etwa Adobe Acrobat, startet ein Klick darauf das Modell, und Sie können es drehen. {cmd:file.export_3d_pdf} geht stattdessen von den Bauräumen aus: von den im Navigator gewählten oder dem offenen. **Seiten mit Modellansichten ausgeben** stellt die Seiten voran, die sie zeigen.

**Betriebsmittelbaum und Betriebsmittelseiten** fügt einen Baum der Betriebsmittel und eine Seite je Betriebsmittel mit seinen Daten hinzu. Ein [Schema](glossary.md#scheme) speichert alle Optionen unter einem Namen.

<a id="export-images"></a>
### Bilder ausgeben

{cmd:project.export_images} schreibt ein Bild je Seite. Wählen Sie **Zielverzeichnis**, **Dateityp**, **Farbtiefe** und **Breite in Pixeln**.

<a id="export-dxf"></a>
### DXF oder DWG ausgeben

1. Wählen Sie {cmd:project.export_dxf}.
2. Wählen Sie ein **Schema** und das **Ausgabeverzeichnis** und klicken Sie auf **OK**.

**Schema bearbeiten…** öffnet die Tabellen, die festlegen, wie Ebenen, Farben, Schriften und Linienarten in der Datei heißen. Bauteile können als Blöcke mit ihren Eigenschaften als Attribute geschrieben werden; welche, wählt das Register **Attribute**. Dateinamen entstehen aus einer Nummer, den Seitennamen oder einem Format.

<a id="import-dxf"></a>
### DXF oder DWG einlesen

* {cmd:project.import_dxf} macht aus jeder Zeichnung eine Grafikseite. **Seiten zuweisen** zeigt, welche Seite aus welcher Datei wird.
* {cmd:draw.dxf} fügt eine Zeichnung in die offene Seite ein.
* {cmd:macros.from_dxf} macht aus jeder Datei ein [Makro](macros.md), zum Beispiel aus Zeichnungen eines Herstellers.

**Skalierung** passt die Zeichnung an die Seite an, nimmt eingegebene Faktoren oder behält ihre Größe.

<a id="comments"></a>
### Mit Kommentaren prüfen

1. {cmd:insert.comment_text}, {cmd:insert.comment_rectangle} und {cmd:insert.comment_polygon} setzen einen Kommentar auf die Seite. Geben Sie den Text im Dialog ein.
2. {cmd:tools.comments_navigator} listet alle Kommentare mit Autor, Datum und Status auf. Ein Doppelklick führt zur Stelle. Der **Filter** über der Liste schränkt sie ein, etwa auf offene Kommentare.
3. Antworten Sie in den Eigenschaften des Kommentars. Das Register **Historie** zeigt jede Änderung.

Für eine Prüfung durch jemanden ohne das Programm:

1. Geben Sie das Projekt als PDF aus und verschicken Sie es.
2. Der Prüfer ergänzt Kommentare in einem PDF-Programm.
3. {cmd:tools.comments_import} liest die Datei ein. Jeder Kommentar erscheint an seiner Stelle auf der Seite. Eine PDF aus einem anderen Programm sagt nicht, welche Projektseiten sie zeigt: Der Dialog lässt Sie die Seiten dann zuordnen.

## Referenz

<a id="page-count"></a>
### Seitenzahlen und Zähler

{cmd:page.count_per_property} zählt Seiten, die in einer Eigenschaft übereinstimmen, die in den Projekteinstellungen gewählt ist. [Normblätter](glossary.md#plot-frame) können dann zum Beispiel „Blatt 2 von 5“ je Funktion zeigen.
