# Vorplanung und R&I-Fließbilder

Die Vorplanung beschreibt eine Anlage, bevor es ihre Einzelheiten gibt: Bereiche, Maschinen, Messstellen und Antriebe. Die ausführlichen Schaltpläne werden später daraus erzeugt.

## Grundlagen

<a id="segments"></a>
### Segmente und Planungsobjekte

* Ein Struktursegment ordnet die Anlage, zum Beispiel ein Gebäude, eine Linie, ein Förderer.
* Ein Planungsobjekt ist etwas, das Sie bauen werden, zum Beispiel ein Antrieb. Es kann Artikel, Texte und ein [Makro](glossary.md#macro) für den Schaltplan tragen.
* Ein PCT-Kreis enthält die Mess- und Regelfunktionen einer Aufgabe, zum Beispiel `T 101` für eine Temperatur.

Eine Segmentdefinition sagt, welche Arten von Segmenten es im Projekt gibt, welche Daten sie haben und was darunter liegen darf.

<a id="flow"></a>
### Vom Plan zum Schaltplan

1. Bauen Sie den Baum der Segmente auf, von Hand, aus Vorlagen oder aus einer Liste.
2. Zeichnen Sie ein R&I-Fließbild oder eine Vorplanungsseite mit Kästen. Das ist nicht zwingend.
3. Weisen Sie Makros zu und erzeugen Sie daraus Seiten.
4. Spätere Änderungen gehen in beide Richtungen.

## Vorgehensweise

<a id="navigator"></a>
### Die Anlagenstruktur aufbauen

1. Öffnen Sie {cmd:data.preplanning_navigator}.
2. Wählen Sie im Kontextmenü **Neues Segment…** und dann seine Definition.
3. Geben Sie Bezeichnung und Daten ein. **EMSR-Stellen nummerieren** gibt den PCT-Kreisen ihre Nummern.
4. **Neues Gerät (Planungsobjekt)…** legt ein Planungsobjekt aus einem Artikel an.

**Verknüpfung einfügen** zeigt ein Segment an einer zweiten Stelle des Baums, ohne es zu verdoppeln. Ein Segment wird durch Ziehen verschoben, mit gedrückter Strg-Taste kopiert, mit gedrückten Tasten Strg+Umschalt verknüpft.

**Baumansicht…** legt fest, was der Baum unter den Segmenten zeigt: SPS-Adressen, Funktionsschablonen, verknüpfte Funktionen, Seiten, Dokumente.

<a id="segment-data"></a>
### Die Daten eines Segments eingeben

Doppelklicken Sie auf ein Segment. Der Dialog hat die Registerkarten, die seine Definition zeigt. **OK** speichert alles als einen Schritt.

* Die erste Registerkarte enthält Bezeichnung, Beschreibung und Kennzeichen. Die Spalte **Vollständig** zeigt ein Kennzeichen mit denen der übergeordneten Segmente. **Neuen Zähler ermitteln** nummeriert den Produktaspekt.
* Eine **Segmentvorlage** füllt die leeren Felder. Eine Beschriftung in der Warnfarbe kennzeichnet einen Wert, der von der Vorlage abweicht.
* **SPS** listet die geplanten Eingänge und Ausgänge auf. Die symbolische Adresse setzt sich aus den übergeordneten Segmenten und der Zeile zusammen. **Zur Verwendung auswählen…** übernimmt eine Adresse, die das Projekt schon hat. **Zurückgeben** nimmt Zeilen heraus und behält ihre Adressen in der Zuordnungsliste. Zeilen, die noch kein SPS-Anschluss übernommen hat, stehen als **geplant** in der [Zuordnungsliste](plc.md#assignment-list), werden mit ihr exportiert und übernehmen ihre Adressen aus einer importierten Liste.
* **Dokumente / Seiten** enthält Dateien und Projektseiten.
* **Makro** nennt das Makro für den Schaltplan und die Werte seiner [Platzhalterobjekte](macros.md). Ein Wertesatz füllt alle Werte eines Platzhalterobjekts. **Eigenschaftsverweis…** nimmt einen Wert stattdessen vom Segment.
* **Artikel** und **Funktionsschablonen** beschreiben das Gerät. **Suchen…** kopiert die Schablonen eines Artikels, ohne den Artikel zu wählen.

<a id="definitions"></a>
### Die Arten von Segmenten festlegen

{cmd:data.segment_definitions} ändert die Arten von Segmenten des Projekts. Die mitgelieferten Definitionen lassen sich ändern, aber nicht löschen.

1. Geben Sie den identifizierenden Namen mit vorangestelltem Firmenkürzel ein, zum Beispiel `ACME.Pumpe`, wählen Sie die Basisdefinition und klicken Sie auf **Neu**. **Kopieren** übernimmt die Einstellungen der ausgewählten Definition.
2. Unter **Konfiguration** stehen der angezeigte Name, das Symbol, das Anzeigeformat und die Stellen, an denen solche Segmente eingefügt werden können.
3. Unter **Segmenteigenschaften** wählen Sie die Eigenschaften, die die Segmente zeigen, ihre Reihenfolge und ihre Standardwerte.
4. Unter **Nummerierung / Verfügbarkeit** legen Sie fest, wie Bezeichnungen gezählt werden und welche Daten die Segmente haben.
5. **OK** speichert alle Änderungen als einen Schritt, **Abbrechen** verwirft sie.

Eine verwendete Definition kann nicht gelöscht werden. Mit **Nicht mehr verwenden** wird sie für neue Segmente nicht mehr angeboten. **Exportieren…** und **Importieren…** übertragen Definitionen in andere Projekte.

<a id="templates"></a>
### Vorlagen verwenden

{cmd:data.segment_template_navigator} enthält Vorlagen: Segmente mit Werten, Artikeln, SPS-Adressen, Funktionsschablonen und Segmenten darunter. Unter **Sonstige Vorlagen** stehen Rohrklassen und Stoffe.

* Eine Vorlage legen Sie mit **Neue Segmentvorlage** im Kontextmenü einer Segmentdefinition an, oder Sie ziehen ein Segment aus dem Vorplanungsnavigator in den Baum.
* Das Fenster einer Vorlage hat die Reiter eines Segments ihrer Definition. Der erste Reiter enthält Name und Beschreibung und unter **Untergeordnete Segmentvorlagen** die Vorlagen darunter. Deren Reihenfolge ist die der daraus erzeugten Segmente.
* Für ein Segment aus einer Vorlage ziehen Sie sie in den Vorplanungsnavigator oder auf eine Vorplanungs- oder R&I-Seite. Untergeordnete Vorlagen erzeugen Segmente darunter.
* Einem vorhandenen Segment weisen Sie eine Vorlage zu, indem Sie sie mit gedrückten Tasten Strg und Umschalt darauf ablegen oder im Fenster des Segments auswählen. Nur leere Felder werden gefüllt. Werte, die von der Vorlage abweichen, sind hervorgehoben.
* **Auf Segmentvorlage zurücksetzen** stellt an einem Segment die Werte der Vorlage wieder her. **Segmente aktualisieren** bringt Änderungen einer Vorlage zu den damit erzeugten Segmenten. Von Hand Eingegebenes bleibt.
* Ziehen Sie eine unbenutzte Vorlage auf eine andere Definition derselben Art, um sie zu ändern. Mit Strg wird sie kopiert.
* Markieren Sie mehrere Vorlagen und wählen Sie **Eigenschaften**, um ihre gemeinsamen untergeordneten Vorlagen zu ändern.
* Eine Rohrklasse mit Artikeln bietet an den Segmenten, Verbindungen und Betriebsmitteln der Rohrklasse nur diese Artikel an.

<a id="import"></a>
### Eine Liste importieren

**Vorplanungsdaten importieren…** liest eine Tabelle, zum Beispiel eine Messstellenliste.

1. Wählen Sie die Datei. Bei einer Arbeitsmappe wählen Sie auch die **Tabelle**: ein Blatt, einen benannten Bereich oder die Zeilen, die ein Filter zeigt. Bei einer Textdatei wählen Sie das **Trennzeichen**.
2. Wählen Sie das **Zielsegment**. Die Liste kommt darunter.
3. Wählen Sie eine **Feldzuordnung**, oder legen Sie mit **Bearbeiten…** eine an. Jede Zeile bringt eine Spalte der Liste in eine Eigenschaft. Spalten derselben Ebene füllen ein Segment. Kennzeichnen Sie je Ebene mindestens eine Eigenschaft als **Identifizierend**. Ein grüner Punkt zeigt, dass die Liste die Spalte enthält. Ein **Filter** übernimmt nur Zeilen mit diesem Wert.
4. Klicken Sie auf **Synchronisieren…** und prüfen Sie die Tabelle: neue, geänderte, gleiche und gelöschte Zeilen. Graue Zellen weichen vom Projekt ab. Zeigen Sie auf eine, um den Wert im Projekt zu sehen.
5. Klicken Sie auf **OK**. Jede Zeile wird mit ihrer Aktion ausgeführt, auch eine, die ein Filter verbirgt.

Lesen Sie dieselbe Liste später noch einmal ein, ändert sich nur, was abweicht. Um bekannte Segmente zu aktualisieren, wo immer sie liegen, geben Sie einer Spalte mit der **Objekt-ID** die Ebene 0. Die Ebenen darunter werden über ihre Bezeichnung gefunden.

<a id="pid"></a>
### Ein R&I-Fließbild zeichnen

1. Legen Sie eine Seite der Art **R&I-Fließschema** an.
2. Platzieren Sie Symbole aus der mitgelieferten Bibliothek `PID_Symbol`, oder wählen Sie bei einem Segment im [Navigator](glossary.md#navigator) **Platzieren**.
3. Linien dazwischen sind Rohrleitungen. {cmd:insert.piping_definition_point} gibt einer Rohrleitung Namen, Rohrklasse, Stoff und Zustand.
4. {cmd:data.pipings_navigator} listet die Rohrleitungen auf. {cmd:edit.piping_route} zeigt, welche Linien zu einer gehören, und ändert das.
5. Die Bibliothek `PCT_Symbol` enthält die Symbole der PCT-Kreise, `PCT_Symbol_50` dieselben in halber Größe. Eines zu platzieren erzeugt einen Kreis oder zeichnet den Kreis, den Sie aus dem Navigator platzieren. Der Reiter **Symboldaten** des Kreises ändert seinen Typ später, und das Symbol folgt.

Die Projekteinstellung **Zusätzliche Darstellungsarten** legt fest, welche Seiten aufeinander verweisen, wenn ein Betriebsmittel auf beiden gezeichnet ist, zum Beispiel ein R&I-Fließschema und ein Stromlaufplan.

<a id="pipings"></a>
### Rohrleitungen definieren

Eine Rohrleitung ist der Weg eines Stoffs durch das Fließbild. Ihre Daten kommen von Rohrleitungsdefinitionspunkten auf ihren Linien.

1. Wählen Sie {cmd:insert.piping_definition_point} und klicken Sie eine Linie an. Ziehen Sie über mehrere Linien, um auf jeder einen Punkt zu platzieren. Die Eigenschaften enthalten Name, Rohrklasse, Stoff, dessen Zustand und den Durchmesser. **Platzieren** im Navigator setzt einen weiteren Punkt derselben Rohrleitung.
2. Der Fluss läuft von der Quelle zum Ziel der Rohrleitung. Eine Pumpe bestimmt ihn, sonst das Rohrleitungsplanungsobjekt, sonst der Punkt, der auf der Seite zuerst liegt. **Quelle und Ziel tauschen** kehrt ihn um.
3. {cmd:edit.piping_route} hebt die Linien der Rohrleitung des gewählten Punkts hervor. Klicken Sie eine Linie an, um sie aus der Rohrleitung zu nehmen oder wieder hinein. Mit gedrückter Umschalttaste geht es über eine Komponente hinaus. Die Leertaste beendet.
4. {cmd:insert.piping_junction} und {cmd:insert.piping_junction_angular} verzweigen eine Rohrleitung. Mit **Separater Stoff am Abzweig** führt der Zweig eigene Daten.
5. {cmd:insert.junction_gap} unterbricht eine von zwei Linien, die sich kreuzen. {cmd:insert.piping_interruption} blendet eine Linie zwischen zwei Punkten aus. Beides ändert nur die Zeichnung.
6. {cmd:insert.direction_arrow} platziert einen Pfeil auf einer Linie. Für Pfeile an allen Rohrleitungen schalten Sie in den Projekteinstellungen **Richtungspfeile automatisch anzeigen** ein. Ein selbst platzierter Pfeil tritt an die Stelle des automatischen auf seiner Linie.
7. {cmd:insert.container} und {cmd:insert.container_box} zeichnen Behälter. {cmd:insert.container_connection_point} fügt ihre Anschlüsse hinzu. Ein Anschluss innerhalb eines Behälters gehört zu ihm, auch nachdem Sie eines von beiden verschoben haben.

Während Sie ein Symbol über einer Linie platzieren, dreht es sich passend zur Linie und zum Fluss. Die Tabulatortaste geht zur nächsten passenden Variante.

Die Projekteinstellung **Rohrleitungsorientierte Verbindungslogik** gibt allen Verbindungen einer Rohrleitung deren Flussrichtung. Schalten Sie sie nur für alte Projekte aus. Das Programm bietet dann an, die Verbindungen neu zu generieren.

<a id="boxes"></a>
### Mit Kästen zeichnen

Auf einer Seite der Art **Vorplanung** zeichnen Sie {cmd:insert.structure_segment_box} und {cmd:insert.planning_object_box}. Ein Kasten in einem anderen liegt im Baum darunter. {cmd:insert.cable_planning_object} und {cmd:insert.piping_planning_object} verbinden Kästen.

* {cmd:insert.structure_segment_polygon} und {cmd:insert.planning_object_polygon} zeichnen einen Kasten Punkt für Punkt. Die Leertaste schließt ihn ab.
* Ein Segment kann auf mehreren Seiten gezeichnet sein. Seine erste Platzierung ist die Hauptplatzierung, die weiteren tragen zwei kleine Quadrate, und alle verweisen aufeinander.
* Ein kopierter Kasten ist ein neues Segment mit der nächsten freien Nummer. Es kommt unter das Segment, in dessen Kasten Sie es einfügen. Schieben Sie einen Kasten in einen anderen, wandert sein Segment im Baum mit.
* Löschen Sie die letzte Platzierung eines Segments, fragt ein Fenster, ob auch das Segment gelöscht wird. **Darstellung konfigurieren** fügt seiner Liste Spalten hinzu.

<a id="select-structure"></a>
### Die Segmente eines Makros einsortieren

Fenstermakros und Seitenmakros nehmen die Segmente mit, die darin gezeichnet sind. Fügen Sie eines auf einer R&I-Seite ein, öffnet sich **Struktur auswählen**. Auf der einen Seite stehen die Segmente des Makros, auf der anderen die des Projekts.

1. Wählen Sie Segmente des Makros und das Segment des Projekts, unter das sie gehören. Wählen Sie **Einfügen**.
2. Gibt es ein Segment im Projekt schon, wählen Sie beide und **Zuweisen**. Das Segment des Projekts übernimmt die Zeichnung.
3. **Rückgängig** nimmt ein Segment zurück. **OK** geht, sobald jedes Segment einen Platz hat.

Sollen die Segmente ohne Frage eingefügt werden, wählen Sie in den Eigenschaften der Seite ein Struktursegment.

<a id="detailed"></a>
### Den Schaltplan erzeugen und aktualisieren

1. Geben Sie einem Planungsobjekt in seinen Eigenschaften Funktionsschablonen, SPS-Adressen oder ein Makro.
2. Platzieren Sie es. Ziehen Sie es aus dem Navigator auf eine Seite oder wählen Sie im Kontextmenü **Platzieren**. Die Funktionen seiner Schablonen hängen am Cursor, eine je Klick. **Platzieren als** wählt die Darstellungsart, gleich welche Art die Seite hat. Eine einzeln gezogene Schablone oder SPS-Adresse platziert nur ihre Funktion.
3. Für Seiten aus Makros ziehen Sie Planungsobjekte in den Seitennavigator oder wählen **Neue Seite aus Makro erzeugen**. Auf eine Seite gezogen, beginnen die Makros dort, solange Platz ist. Hat ein Makro mehrere Darstellungsarten oder Varianten, fragt ein Fenster, welche platziert werden.
4. Gibt es das Betriebsmittel schon, wählen Sie **Zuweisen** und klicken es an. Das Segment hängt am Cursor, und das Betriebsmittel, das ein Klick treffen würde, ist hervorgehoben. Auch ein 3D-Objekt in einem Bauraum kann zugewiesen werden. **Trennen** entfernt die Verknüpfung wieder.
5. Nach Änderungen in der Vorplanung wählen Sie **Detailplanung aktualisieren…**. Der Befehl wirkt auf die gewählten Segmente und alles darunter. Wählen Sie, was aktualisiert wird: Makros, [Kennzeichen](glossary.md#device-tag) und symbolische Adressen, Werte von Platzhalterobjekten, Daten der Rohrleitungen oder Artikel. Artikel werden erst nach Ihrer Bestätigung ersetzt.

{cmd:edit.linked_segment} öffnet das Segment, mit dem ein gewähltes Betriebsmittel verknüpft ist.

Die Projekteinstellungen unter **Vorplanung** legen fest, ob sich mehrere Makros eine Seite teilen, ob sie nebeneinander oder untereinander stehen und ob erzeugte Seiten und Funktionen geschützt sind.

## Referenz

<a id="planning-settings"></a>
### Tabellen in den Projekteinstellungen

* **Messgrößen** und **Verarbeitungsfunktionen** listen die Kennzeichen, die für PCT-Kreise und ihre Funktionen angeboten werden, jeweils mit Beschreibung.
* **Tiefe** enthält Regeln für die Vorplanungstiefe. Eine Regel nennt eine Segmentdefinition und bis zu zehn **Pflichteigenschaften**. Der Prüflauf meldet die Segmente, denen eine davon fehlt.

<a id="planning-reports"></a>
### Auswertungen aus der Vorplanung

Die [Auswertungen](reports.md) der Vorplanung listen Segmente, Planungsobjekte, PCT-Kreise und Rohrleitungen mit ihren Artikeln auf. Artikelstücklisten zählen auch die Artikel eines Planungsobjekts, bis ein damit verknüpftes Betriebsmittel des Schaltplans denselben Artikel hat. Schalten Sie die Kategorie **Vorplanungsartikel** aus, um sie wegzulassen.

* **Hook-up**: das Formular zeichnet das Auswertungsmakro des ersten Hook-up-Artikels jedes Planungsobjekts. In einem eigenen Formular wählen Sie für einen Grafikplatzhalter **Makro des Artikels**.
* *Function list VDI 3814* zählt die SPS-Adressen jedes Planungsobjekts und zeigt die Softwarefunktionen, die Sie eintragen. *BACnet object list* listet die Objekte mit ihren Adressen auf. {cmd:data.function_list_properties} fügt die Eigenschaften für beide zu Ihrem Projekt hinzu. Ihre Werte tragen Sie in den Eigenschaften des Segments ein.
* Automationsschema: das Beispielprojekt *Building automation* hat eine R&I-Seite, die unter jedem Planungsobjekt zeigt, wie viele Adressen jeder Art es hat. Die Registerkarte **Darstellung** in den Eigenschaften eines platzierten Segments legt fest, welche seiner Eigenschaften am Kasten stehen.

<a id="planning-checks"></a>
### Prüfungen der Vorplanung

Der [Prüflauf](projects.md) vergleicht die Vorplanung mit sich selbst, mit ihren Schablonen und mit den Seiten. Er meldet Segmente ohne Definition, Segmente unter einer geänderten Schablone, abweichende Makrodaten und Rohrleitungen, die anders beginnen, enden oder ihre Rohrklasse wechseln als geplant. Was geplant und noch nicht platziert ist, wird gemeldet, wenn Sie die Prüfung 23014 in einem Prüfschema einschalten.
