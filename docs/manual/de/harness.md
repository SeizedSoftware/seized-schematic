# Kabelbäume

Ein Kabelbaum ist ein Bündel aus Drähten mit Steckern, das auf einem Brett gefertigt und dann in eine Maschine eingebaut wird. Dieses Kapitel behandelt die Kabelbaumbibliothek, den Entwurf in 3D, die Nagelbrettzeichnung für die Fertigung und die Verbindung zum Schaltplan.

## Grundlagen

<a id="harness-project"></a>
### Bibliothek, Projekt und Dokumente

* Eine Kabelbaumbibliothek enthält die Teile für Kabelbäume: Drähte, Stecker, Kontakte, Dichtungen, Schutzschläuche, mit 2D- und 3D-Ansichten.
* Ein Kabelbaumprojekt hat Varianten. Jede Variante hat 3D-Dokumente, Nagelbretter, Kabelzeichnungen und Auswertungen.
* Es gibt zwei Arten von 3D-Dokumenten. In einem Arbeitsraum arbeiten Sie an der wirklichen Lage in der Maschine. Auf einem Arbeitstisch liegt der Kabelbaum flach, ohne Maschine darum.

Kabelbaumprojekte und Bibliotheken sind eigene Dateien neben dem Schaltplanprojekt.

<a id="harness-steps"></a>
### Der Weg eines Kabelbaums

1. Übernehmen Sie Stecker und Drähte aus dem Schaltplan.
2. Platzieren Sie die Stecker in 3D und zeichnen Sie Bündel dazwischen.
3. Führen Sie die Drähte durch die Bündel. Längen und Durchmesser ergeben sich.
4. Leiten Sie das Nagelbrett und die Auswertungen ab.

## Vorgehensweise

<a id="harness-definitions"></a>
### Kabelbäume im Schaltplan festlegen

{cmd:data.harness_navigator} listet die Kabelbäume und Kabeleinheiten des Schaltplanprojekts auf. **Neu** legt eine Definition an. **Platzieren** in ihrem Kontextmenü zeichnet sie als Kasten um ihre Betriebsmittel auf einer Seite. Tragen Sie in den Eigenschaften von Steckern, Drähten und Kabeln den Namen ihres Kabelbaums ein.

**Exportieren…** schreibt die Daten eines Kabelbaums für ein Kabelbaumprogramm. **Importieren…** liest Änderungen zurück und zeigt sie vorher zur Bestätigung, mit einer Spalte je Eigenschaft. **Nur relevante Spalten** blendet Spalten ohne Änderung aus. Ein Export nimmt die markierten Kabelbäume, oder mit **Auf gesamtes Projekt anwenden** alles.

<a id="new-harness"></a>
### Ein Kabelbaumprojekt anlegen

* {cmd:harness.project_wizard} fragt nach Name, Ordner und Anzahl der Varianten.
* {cmd:harness.project_from_schematic} legt eines mit den Daten des offenen Schaltplans an.
* {cmd:harness.project_structure} zeigt Varianten und Dokumente. Das Kontextmenü fügt sie hinzu, kopiert und revidiert sie. Projektdateien wie Datenblätter lassen sich dort ebenfalls anhängen. Ein Zeichen markiert jede veraltete Zeichnung und jede veraltete Auswertung: **Aktualisieren** dort oder an einem Knoten darüber füllt sie neu.

Am Knoten des Projekts listet das Strukturfenster dessen **Elektrische Optionen** auf, am Knoten einer Variante **Elektrische Konfigurationen**: Jede ist ein Name mit den Optionen, die sie hat. Ändern Sie sie in der Tabelle. Ein neuer Name geht an alles, was den alten verwendet, und eine gelöschte Option verschwindet aus ihren Konfigurationen und Objekten. Sie können auch Zeilen aus einer Tabellenkalkulation einfügen.

**Als Vorlage speichern** am Projekt bewahrt seine Optionen, Konfigurationen, die aktive Bibliothek und die Beschreibung für neue Projekte auf. **Datei**, **Neu** listet diese Vorlagen unter **Kabelbaumprojekte** auf: Doppelklicken Sie eine und geben Sie dem neuen Projekt Name und Speicherort. **Als Vorlage speichern** an einem Arbeitsbereich oder Arbeitstisch bewahrt dessen Einstellungen auf, und **Aus Vorlage hinzufügen** legt damit einen neuen an.

{cmd:harness.restore_backup} holt ein Projekt unter neuem Namen zurück, oder mit **Vorhandenes Projekt überschreiben** über das alte. Um ein Projekt zu entfernen, klicken Sie es unter **Datei**, **Öffnen** mit der rechten Maustaste an und wählen Sie **Projekt aus Verlauf löschen…**. Seine Dateien bleiben, wenn Sie nicht **Projektdateien löschen** ankreuzen, und seine Sicherungen bleiben, wenn Sie nicht auch **Sicherungsdateien des Projekts löschen** ankreuzen.

Für Maschinenverkabelung wählen Sie im Assistenten **Kabelkonfektion (Maschinenverkabelung in Kabelräumen)**. Ein solches Projekt hat Kabelräume statt Arbeitsräumen und Arbeitstischen:

1. Importieren Sie die Maschine als 3D-Modell.
2. Holen Sie Teile, Kabel, Kabeleinheiten und Kabelbäume mit {cmd:harness.hub} oder über **Importieren** im Dokumentbereich. In einem Kabelraum werden Einheiten und Kabelbäume nicht von Hand angelegt.
3. Verlegen Sie die Kabel und sehen Sie in der Aufgabenliste nach Biegeradien, fehlenden Anbauteilen und Widersprüchen.

<a id="hub"></a>
### Schaltplandaten übernehmen

1. Öffnen Sie {cmd:harness.hub} und klicken Sie auf **Projekt importieren**. Wählen Sie ein Schaltplanprojekt oder eine Austauschdatei und dann die Kabelbäume und Kabeleinheiten, die gezeigt werden. Bei einem Projekt bringt der Reiter **Bauräume** dessen Schränke, Tragschienen und Kanäle mit.
2. Klicken Sie bei einem Eintrag auf **Platzieren** und dann auf seine Position in der 3D-Ansicht. **Alle platzieren** platziert die Auswahl, ein Kabel mit seinen Steckern. Drähte und Kabel, deren Enden platziert sind, folgen von selbst.
3. Nach Änderungen im Schaltplan klicken Sie auf **Aktualisieren**. Gelbe Einträge weichen vom Dokument ab, und jeder bietet an, was ihn berichtigt: **Ersetzen**, **Neu verbinden**, **Neu positionieren**, **Löschen**, **Verschachtelung zurücksetzen** oder **Kabelbaum zuweisen**.

Platzierte Einträge sind grau. Das Kontextmenü schließt einen Eintrag aus, markiert ihn zum Löschen im Schaltplan oder wählt sein Objekt im Dokument aus. **Platziereinstellung** bestimmt, wie er beim nächsten Mal platziert wird: als Bibliotheksartikel, als Rapid-Prototyp oder als Zubehör mit oder ohne Grafik. Das Kontextmenü der Überschrift blendet Spalten aus.

**Filtereditor** baut Filter aus Bedingungen und behält sie beim Dokument oder für das ganze Projekt. **Quellen verwalten** ändert, was gezeigt wird, und **Trennen** macht Platz für eine andere Quelle.

**Export in den Schaltplan** schreibt die ausgewählten Artikel, Drähte und Kabel mit ihren Längen in eine Austauschdatei. Synchronisieren Sie im Schaltplan die Kabelbäume mit dieser Datei.

Unter **Schaltplaneigenschaften** zeigt das Dokumentfenster die Werte, die der Schaltplan einem ausgewählten Objekt gibt. Sie können in Beschriftungen und Eigenschafts-Tags stehen.

<a id="harness-lists"></a>
### Listen aus Textdateien übernehmen

**Importieren** im Dokumentbereich liest Bündel, verbindbare Objekte, nur deren Namen oder Drähte aus einer CSV- oder Textdatei in UTF-8.

1. Wählen Sie die Datei, und eine Vorlage, wenn Sie eine gespeichert haben.
2. Kreuzen Sie die Zeichen an, die die Spalten trennen. Die ersten Zeilen erscheinen darunter so, wie sie gelesen werden. Zeilen lassen sich nach ihrem ersten Zeichen auslassen, Spalten und Zeilen begrenzen.
3. Geben Sie an, welche Spalte was enthält. Spalten, die wie die Felder heißen, werden von selbst gefunden, und ein Feld kann ohne Spalte bleiben. Bündel haben zwei Tabellen, daher kommen diese beiden Schritte zweimal.
4. Stellen Sie die Optionen ein. **Vorhandene aktualisieren** mit **Geänderte Objekte aktualisieren** verschiebt oder verbindet neu, was das Dokument schon hat, nach Name und Artikelnummer. **Als Vorlage speichern** bewahrt die Einstellungen für die nächste Datei auf.
5. Klicken Sie auf **Import starten**. Das Ergebnis führt auf, was angelegt, geändert und ausgelassen wurde.

Eine Datei mit Bündeln hat einen Abschnitt `[ControlPoints]` mit Name, X, Y und Z und einen Abschnitt `[Bundles]` mit Name, Farbe und Punkten. Bündel, die denselben Punkt nennen, treffen sich dort. Ein Teil, das der Bibliothek fehlt, wird eine Aufgabe, oder mit **Rapid-Prototype-Teile verwenden** ein Prototyp.

<a id="harness-3d"></a>
### Den Kabelbaum in 3D entwerfen

1. Öffnen Sie einen Arbeitsraum oder einen Arbeitstisch.
2. {cmd:harness.part_navigator}: Suchen Sie ein Teil und klicken Sie auf seine Position. Ein Doppelklick auf das Teil setzt es auf das vorher ausgewählte Objekt, wenn dieses einen Befestigungspunkt dafür hat. Die Pfeiltasten gehen durch mehrere Befestigungspunkte, die Eingabetaste nimmt einen. Solange die Ansicht auf Ihren Klick wartet, bleiben nur die Optionen zum Platzieren offen. Schalten Sie **Per Klick platzieren** aus, um die Liste wieder zu sehen.
3. {cmd:harness.draw_bundle}: Zeichnen Sie das Bündel von Stecker zu Stecker. {cmd:harness.draw_wire} zeichnet einen Draht zwischen zwei Kontakten.
4. {cmd:harness.wire_harness_create} macht aus den verbundenen Objekten einen Kabelbaum.

Der Navigator listet die Teile der Bibliothek, die in seiner Symbolleiste gewählt ist. Der Kategoriebaum grenzt die Liste ein. Unter **Abfrage** geben Sie die Anzahl der Pins an, blenden Arten von Pins und Teilen aus und fügen Bedingungen hinzu, die alle gelten müssen. **Abfrage starten** führt sie aus, **Aktive Abfrage beenden** zeigt wieder alle Teile. Rechts stehen Bild, Eigenschaften und Dokumente des Teils. Dieselbe Liste öffnet sich überall, wo ein Bibliotheksteil gefragt ist.

Über der Ansicht stehen die Griffe und das, worauf Ihre Klicks zielen.

* Klicken Sie auf ein Objekt, um es auszuwählen. Strg+Klick nimmt eines hinzu. Alt+Klick listet alle Objekte an dieser Stelle auf. Ziehen Sie einen Rahmen nach rechts, um auszuwählen, was darin liegt, oder nach links, um auch zu nehmen, was er berührt.
* **Verschieben**, **Drehen** und **Skalieren** zeigen Griffe an der Auswahl. Ziehen Sie an einem davon. Der Umriss zeigt, wohin die Objekte gehen, mit allem, was auf ihnen montiert ist.
* Klicken Sie auf die Punkte eines ausgewählten Pfads und ziehen Sie sie. Lassen Sie das Ende eines Drahts auf einem Pin los, um es dort anzuschließen. {cmd:harness.control_point} fügt einen Punkt hinzu.
* Beim Zeichnen und Platzieren geht der nächste Punkt dorthin, wo die Markierung steht. **Auf Flächen**, **Im freien Raum** und **Auf Schlüsselpunkten** bestimmen, was er nehmen darf. X, Y und Z halten ihn auf einer Achse, mit Umschalt in einer Ebene.
* Beim Platzieren eines Teils dreht R das Teil, und G hält es an seinem nächsten Punkt.
* Die rechte Taste beendet, was Sie zeichnen. Sonst öffnet sie die Befehle des Objekts unter ihr.

Der Dokumentbereich neben der Ansicht hat den Baum und die **Eigenschaften** der Auswahl. Geben Sie dort eine Position oder einen Winkel ein, und das Objekt geht dorthin, wenn es nicht **Verankert** ist. **Alternative Teile** mit **Ersetzen** setzt ein anderes Teil derselben Art an seine Stelle. **Lieferant** ist, bei wem dieses eine Objekt bestellt wird. **Verlegung** sagt, wodurch ein Draht geführt werden darf. Darunter stehen die Dokumente und Eigenschaften des Bibliotheksteils. **Schnellaktionen** über dem Baum zeigt die Schaltflächen der Zeilen oder blendet sie aus.

Die Startschaltfläche unter dem Navigationswürfel geht zur Startansicht. Mit Umschalt behält sie die Ansicht, wie sie ist, dafür.

Um ein Kabel zu platzieren, wählen Sie **Kabel platzieren** und sein Teil und zeichnen es dann. Endet es im Freien, folgen seine Ebenen: Mäntel, verseilte Gruppen und Drähte.

1. Das Fenster nennt die Ebene und das Ende, das an der Reihe ist. Klicken Sie Punkte für seinen Weg an und dann den Pin, zu dem es geht.
2. Die rechte Taste beendet es an seinem letzten Punkt. Ohne Punkt bleibt es dort, wo die Ebene um es herum endet.
3. Drähte an einem gruppierten Pin ordnen Sie dessen Pins in dem Fenster zu, das sich am Ende öffnet.

Bei einem Kabel, das an jedem Ende einen Stecker trägt, wählen Sie unter **Zuerst platzieren** den ersten. Wählen Sie den anderen unter **Jetzt platzieren**, um ihn mit dem nächsten Klick ohne Punkte dazwischen zu setzen. **Kabelende lösen** im Kontextmenü des Kabels löst ein Ende von seinem Stecker.

Ein Flachbandkabel geht nur an gruppierte Flachbandpins. Durch einen mit der Eigenschaft **Durchgang** läuft es hindurch. Unter **Organisatoren** lässt sich jeder seiner Punkte falten oder gibt einen Abzweig mit den Drähten ab, die Sie wählen.

Die **Baumansicht** des Dokumentfensters listet jedes Objekt unter dem auf, wozu es gehört. Ein Steckverbinder enthält seine Pins, ein Pin die Drähte daran, ein Draht seine beiden Enden. Die Tasten + und - öffnen und schließen die gewählte Zeile, * und / alle. Beim Zeichnen eines Drahts klicken Sie einen Pin im Baum an, um ihn zu benutzen. Das Kontextmenü einer Zeile enthält ihre Befehle, zum Beispiel **Draht aktivieren** oder **Schirm anschließen**.

Das Dokumentfenster neben der Ansicht zeigt die Eigenschaften der Auswahl. Es hat Abschnitte für Kabelbinder und Etiketten, Schutzschläuche, Optionen, Maße und Aufgaben. Dichtungen, Blindstopfen und Kontakte setzen Sie mit **Anbauteile automatisch platzieren** für alle Pins auf einmal.

* Ein Kontakt bringt die Crimpapplikatoren seines Teils mit. Wählen Sie einen davon unter **Anbauteile**; Berichte und Drahtlisten zeigen ihn.
* Ein Etikett zeigt seinen Text und den Wert jeder Variablen unter **Kabelbinder, Etiketten und Zubehör**.
* Die Enden eines leitfähigen Schirms haben **Verbinden** und **Trennen** unter **Schirmenden**, sobald sein Kabel an einem Steckverbinder hängt.

<a id="harness-align"></a>
### Ausrichten, wiederholen und beschriften

* {cmd:harness.align_surfaces}, {cmd:harness.align_edges} und {cmd:harness.align_points}: Klicken Sie die Fläche, die Kante oder den Punkt des Objekts an, das sich bewegt, dann das Ziel. {cmd:harness.align_auxiliary} macht dies mit Griffen, Befestigungspunkten und Koordinatensystemen. Die Vorschau zeigt das Ergebnis. N dreht das Objekt auf die andere Seite, und unter **Gesperrte Achsen** wählen Sie, was sich nicht ändern darf. Die Leertaste startet den letzten dieser Befehle erneut.
* {cmd:harness.copy_shape} übernimmt den Verlauf des ausgewählten Pfads und {cmd:harness.paste_shape} gibt ihn einem anderen. Klicken Sie den Pfad mit Strg nahe einem Ende an, um an diesem Ende zu beginnen.
* **Muster erstellen** unter **Muster** im Dokumentfenster wiederholt die ausgewählten Teile in Reihen und Spalten. Die Ansicht zeigt die Kopien, bevor Sie sie erstellen, und der Ring dreht sie. **Pflichtzubehör** und **Optionales Zubehör** kommen mit, wenn sie angehakt sind. Ein Muster wird als Ganzes verschoben, ersetzt und gelöscht.
* {cmd:harness.auxiliary_point}, {cmd:harness.auxiliary_line}, {cmd:harness.auxiliary_plane} und {cmd:harness.auxiliary_system} zeichnen Sie mit Klicken; sie helfen beim Platzieren. Ein Teil, das Sie darauf setzen, folgt ihnen.
* {cmd:harness.annotation}: Klicken Sie an, worum es geht, und dann dorthin, wo der Text stehen soll. Für eine Anmerkung ohne Linie klicken Sie zuerst ins Freie.

An einem einfach gefalteten Punkt eines Flachbandkabels zeigen zwei Arme, wie das Kabel ankommt und abgeht, mit dem Winkel dazwischen. Ziehen Sie an einem, dreht sich diese Seite des Kabels, mit Strg in Schritten.

<a id="harness-look"></a>
### Suchen, messen und hineinsehen

* **Suchen und Ansicht** im Dokumentbereich durchsucht das Dokument. Wählen Sie eine Art von Objekten und was verglichen wird, und geben Sie den Wert ein. Ein Klick auf einen Spaltenkopf sortiert die Ergebnisse. Ein Klick wählt das Objekt aus, ein Doppelklick zoomt darauf, und die rechte Maustaste öffnet seine Befehle.
* {cmd:harness.measure}: Wählen Sie **Linearer Abstand** oder **Fortgesetzter Abstand** und klicken Sie die Punkte an. Die rechte Maustaste beendet eine Kette, und das Fenster zeigt die Summe. Entf nimmt die Messung weg, der nächste Befehl ebenso. Auf der Seite einer Zeichnung gehen die Punkte auf die Kontrollpunkte in ihrer Nähe.
* **Schnittebenen** schneiden die Modelle auf, die es erlauben. Geben Sie einer neuen Ebene einen Namen und klicken Sie auf **Fläche wählen** und eine Fläche des Modells, oder geben Sie ihre Richtung ein. Der Schieber bewegt die Ebene.
* **Ansichten** merken sich, wie Sie das Dokument sehen. **Ansicht hinzufügen** behält die jetzige. Die rechte Maustaste auf einer Ansicht ersetzt, benutzt oder löscht sie.
* {cmd:harness.show_auxiliary} zeigt oder verbirgt, was beim Platzieren hilft: Hilfsobjekte, Anmerkungen und die Koordinatensysteme, Griffe und Montagepunkte der Teile.

Der Teile-Navigator nennt unter **Platzierungsverlauf**, was Sie seit dem Öffnen des Dokuments platziert haben, und unter **Lesezeichen** die Teile, die Sie oft brauchen. Ein Doppelklick platziert das Teil, wie es seine Art verlangt: Ein Draht oder ein Kabel wird gezeichnet, eine Dichtung oder ein Etikett angebracht. Lesezeichen gehören Ihnen und gelten in jedem Projekt, mit welcher Bibliothek es auch arbeitet. **Lesezeichen setzen** nimmt sie aus der geöffneten Bibliothek, mit Strg mehrere auf einmal.

<a id="harness-attach"></a>
### Teile anbringen und Schutz verlegen

Wählen Sie zuerst das Teil im Teilenavigator.

1. {cmd:harness.attach}: Klicken Sie in der Ansicht oder im Baum an, woran das Teil kommt. Eine Einzeladerabdichtung kommt an einen Pin mit Draht, ein Blindstopfen an einen Pin ohne. Eine Aderendhülse oder ein Kontakt kommt an ein Drahtende oder einen Pin, ein Kabelbinder oder Etikett auf einen Pfad. Jedes andere Teil wird Zubehör des angeklickten Objekts.
2. Bei einem gruppierten Pin werden Sie nach dem Pin gefragt.
3. Klicken Sie die nächste Stelle an, oder beenden Sie mit Esc.

Ein vorher ausgewähltes Objekt nimmt das Teil sofort. {cmd:harness.attach_graphical} gibt einem Kontakt oder Zubehör seine Geometrie. {cmd:harness.attach_accessory} bringt jedes Teil nur für Listen und Berichte an.

Kabelbinder und Etiketten behalten ihren Abstand entlang des Pfads, wenn sich der Pfad ändert. **Kabelbinder wiederholen** verteilt sie gleichmäßig, auf einem Oberflächenschutz über das, was dieser umhüllt.

{cmd:harness.place_protection} verlegt ein Band, einen Schlauch oder ein Geflecht über die Bündel zwischen den angeklickten Punkten. Punkte im Freien ergeben ein eigenes Bündel. Mit **Verlängern und verkürzen** unter **Oberflächenschutz** umhüllt jeder Klick ein benachbartes Bündel oder legt es wieder frei.

<a id="harness-trays"></a>
### Kabelrinnen und Kabelkanäle platzieren

1. {cmd:harness.place_cable_tray} oder {cmd:harness.place_cable_duct}, dann Breite und Höhe einstellen. Für einen Kabelkanal wählen Sie ein Teil, oder Sie lassen das Teil leer und erhalten einen Prototyp.
2. Klicken Sie die Punkte an. Auf einer Fläche begonnen, zeigt die offene Seite von dieser Fläche weg.
3. **Winkel** hält das nächste Segment in einem Winkel. **Vertikal** lässt eine Rinne steigen; zurück in **Horizontal** bringt der erste Punkt sie wieder in die Waagerechte.

Eine Rinne, die auf einer anderen beginnt oder endet, wird mit ihr verbunden. Ziehen Sie das gemeinsame Ende, folgen alle. In einen Kanal mit Stegen gehen Drähte am nächsten Schlitz, in einen geschlossenen an den Enden. Halten Sie den Mauszeiger über eine Rinne oder einen Kanal, um die Länge des Segments zu sehen.

<a id="harness-points"></a>
### Bündel verbinden, teilen und mit Schlaufen versehen

* {cmd:harness.merge_points}: Klicken Sie an, was verschoben wird, dann das Ziel. Ein Punkt eines Bündels auf einem anderen Bündel ergibt dort einen Abzweig. Ebenso verbinden Sie ein Bündel mit einem Clip, einem Führungsteil oder einem Bauteil. Verbundenes bleibt zusammen, wenn sich eines davon bewegt.
* {cmd:harness.merge_bundles}: Klicken Sie auf den Punkt, an dem sich zwei Bündel treffen. Ein Bündel bleibt übrig.
* {cmd:harness.split}: Klicken Sie ein Bündel oder eine Kabelrinne dort an, wo geteilt wird.
* {cmd:harness.place_loop}: Klicken Sie an, wo ein Pfad Mehrlänge speichert. Durchmesser, Windungen oder die Länge stellen Sie unter **Organisatoren** ein.

* {cmd:harness.remove_special}: Klicken Sie einen Spleiß, eine Sicherung, eine Leuchte, einen Kondensator oder einen Widerstand auf einem Pfad an, dann das Ziel. Auf dem Pfad bleibt ein Kontrollpunkt.

Jeder Befehl läuft weiter, bis Sie Esc drücken. Clips und Bauteile können Sie auch im Baum anklicken.

Ein Spleiß oder eine andere Sonderkomponente, die Sie auf einen Pfad setzen, sitzt darauf und bewegt sich mit ihm.

<a id="harness-prototypes"></a>
### Ohne Bibliothek arbeiten

Ein Rapid-Prototyp steht für ein Teil, das Sie noch nicht haben. Eine Bibliothek ist nicht nötig.

1. Öffnen Sie **Rapid-Prototypen** im Dokumentbereich und klicken Sie eine Art an, oder nehmen Sie ihren Befehl, zum Beispiel {cmd:harness.prototype_cable}.
2. Stellen Sie Größe, Farbe, Drähte oder Pins ein und klicken Sie **Fortfahren** oder drücken Sie die rechte Maustaste. Ohne **Vor dem Platzieren anzeigen** gelten sofort die Vorgaben des Projekts.
3. Zeichnen Sie den Draht oder das Kabel wie jedes andere, oder klicken Sie an, wohin das Teil kommt. Die Leertaste nimmt den letzten Prototyp wieder auf.

Ein gestricheltes Quadrat kennzeichnet Prototypen im Baum. Ist einer ausgewählt, ergänzt derselbe Abschnitt Drähte und Pins und ändert seine Eigenschaften. Bei einem verzweigten Flachbandkabel fragt er, an welchen Pin neue Drähte gehen. {cmd:harness.replace} setzt ein Teil der Bibliothek an seine Stelle.

<a id="harness-replace"></a>
### Teile ersetzen und aktualisieren

1. Wählen Sie das neue Teil im Teilenavigator und wählen Sie aus, was es ersetzt: Objekte einer Art.
2. {cmd:harness.replace}. Namen, Orte und Drahtenden bleiben. Fehlt dem neuen Teil etwas, das benutzt wird, zum Beispiel ein Pin mit Draht, wird nichts ersetzt, und ein Fenster nennt, was fehlt.

{cmd:harness.update_parts} nennt die Teile, die in der Bibliothek neuer sind. Haken Sie die gewünschten an und klicken Sie auf **Aktualisieren**.

<a id="harness-reconnect"></a>
### Einen Draht an einen anderen Pin setzen

{cmd:harness.reconnect}: Klicken Sie den Draht oder das Flachbandkabel an, dann den Pin, den das Ende verlässt, dann den neuen. Hat das Teil mehrere Pins, wählen Sie den Pin im Fenster. Wiederholen Sie das, oder drücken Sie Esc.

<a id="harness-cable-units"></a>
### Objekte in Kabeleinheiten aufnehmen

1. Wählen Sie die Objekte aus und nehmen Sie {cmd:harness.add_to_cable_unit}. Ein einzelnes Objekt kommt sofort in die einzige Einheit.
2. Sonst wählen Sie die Einheit und haken an, was hineinkommt: Zu einem Kabel werden auch seine Stecker, Etiketten, Kabelbinder und Schutzhüllen angeboten. Sie können dabei weitere Objekte auswählen.
3. **OK** nimmt sie auf. Ist nichts angehakt, entsteht eine leere Einheit.

Ein Objekt gehört höchstens einer Einheit an. **Kabeleinheit ändern** im Menü einer Einheit zeigt ihren Inhalt.

<a id="harness-groups"></a>
### Objekte in Boxen, komplexen Einheiten und Klemmleisten zusammenfassen

Der Dokumentbereich erstellt die Gruppen, jede in ihrem eigenen Abschnitt: **Boxen**, **Komplexe Einheiten** und **Klemmleisten**.

1. Wählen Sie die Objekte aus und nehmen Sie **Zur Box hinzufügen**, **Zur komplexen Einheit hinzufügen** oder **Zur Klemmleiste hinzufügen** im Abschnitt oder im Menü eines Objekts.
2. Gibt es mehrere Gruppen dieser Art, klicken Sie die gemeinte im Baum an.
3. Bei einer komplexen Einheit zeigt das Fenster **Verwandte Objekte**, was mitkommt, weil es gebraucht wird, zum Beispiel die Stecker eines Kabels. Haken Sie an, was noch dazugehört.

Eine Box kann in einer anderen liegen. Ein grafisches Zubehör verlässt seine Box zusammen mit dem Teil, an dem es sitzt.

Um einen Teil eines Entwurfs wieder zu verwenden, wählen Sie ihn aus und nehmen {cmd:edit.copy}. {cmd:edit.paste} macht aus den Kopien eine komplexe Einheit im geöffneten Dokument, auch in einem anderen Projekt oder in einem zweiten laufenden Seized Schematic. Ein Kabel bringt seine Stecker mit. Namen, die es im Dokument schon gibt, werden weitergezählt: Aus X1 wird X2. Die Kopien liegen an den Stellen der Originale; verschieben Sie sie danach.

Klemmen tragen den Namen ihrer Klemmleiste vor ihrem eigenen, zum Beispiel X1:3. **Alle Zubehörteile platzieren** setzt das Zubehör einer Klemmleiste hinter ihre letzte Klemme in eine Reihe, in der Reihenfolge der **Teilesortierung**.

<a id="harness-workdesk"></a>
### Auf einem Arbeitstisch arbeiten

1. {cmd:harness.bend_segment}: Klicken Sie auf den Punkt, an dem ein Pfad gebogen wird, dann auf den Punkt daneben auf der Seite, die sich dreht. Die Maus dreht diese Seite in den Schritten des radialen Rasters. Ein Klick behält sie. Esc beendet den Befehl.
2. Jedes Segment des gewählten Pfades hat ein Maß. Klicken Sie eines an, um es zu bearbeiten: Geben Sie eine neue **Segmentlänge** oder einen neuen **Abstand** ein, und wählen Sie unter **Ankerpunkt**, welches Ende bleibt. **Gespiegelt** setzt es auf die andere Seite, und **Zusätzlicher Abstand** rückt es ab. Entf entfernt es, und **Neu erzeugen** im Dokumentfenster holt entfernte zurück.
3. {cmd:harness.import_drawing} legt eine DXF- oder DWG-Zeichnung hinter den Kabelbaum. Klicken Sie auf die linke untere Ecke, dann dorthin, wo der rechte Rand liegen soll. {cmd:harness.import_image} macht dasselbe mit einem Bild, über zwei gegenüberliegende Ecken. Statt zu klicken, können Sie Lage und Größe eingeben und **Platzieren** wählen.

Eine gewählte Zeichnung oder ein gewähltes Bild zeigt Größe, Maßstab, Drehung und Randfarbe als Eigenschaften. Ein Bild kann sein **Seitenverhältnis beibehalten** verlieren. Das Projekt behält eine Kopie der Datei. Von einer Zeichnung werden die Linien gezeigt, nicht die Texte. Eine DWG braucht den Konverter aus den Einstellungen.

Auf Nagelbrettern und Kabelzeichnungen platzieren Sie ein Bild mit {cmd:draw.image}. Seine **Randfarbe** zieht eine Linie darum.

<a id="harness-route"></a>
### Drähte durch Bündel führen

Wählen Sie im Routing-Fenster, was Drähte benutzen dürfen, zum Beispiel Bündel und Kabelkanäle, und klicken Sie auf **Alle automatisch verlegen**. **Manuell verlegen** nimmt die Abschnitte, die Sie anklicken, auch für einen Oberflächenschutz. **Pfadsegment routen** führt einen Pfad durch ein weiteres Segment; klicken Sie zuerst den Pfad selbst an, um den Abschnitt zu wählen. Der Durchmesser jedes Bündels ergibt sich aus den Drähten darin.

<a id="harness-tasks"></a>
### Den Kabelbaum mit der Aufgabenliste prüfen

1. {cmd:harness.tasks} dockt die Aufgabenliste rechts an.
2. **Aufgabenverarbeitung durchführen** prüft das geöffnete Dokument: Biegeradien, Kollisionen, Abisolierlängen, fehlende Dichtungen, neuere Teile und vieles mehr. Nach Änderungen führen Sie sie erneut durch.
3. Ein Klick auf eine Aufgabe wählt aus, worum es geht, ein Doppelklick zoomt darauf.
4. **Aufgabe lösen** bringt es in Ordnung. In Blau geschieht das von selbst, sonst öffnet sich, was Sie dafür brauchen, zum Beispiel der Teilenavigator. Aufgaben ohne die Schaltfläche lösen Sie von Hand.

**Alle Aufgaben lösen** nimmt jede blaue. **Ausgewählte Aufgaben lösen** nimmt die angehakten, wenn sie alle blau sind. Beides steht auch im Menü einer Aufgabe.

Sie können eigene Aufgaben hinzufügen. Gelöst bleiben sie durchgestrichen in der Liste. Im **Aufgabenmanager** haken Sie an, welche Arten von Aufgaben ein Filter zeigt, und speichern, exportieren oder importieren Filter.

Kabeleinheiten werden bei jeder Änderung geprüft. Eine ungültige wird für Kabelzeichnungen nicht angeboten.

<a id="nailboard"></a>
### Ein Nagelbrett anlegen

1. {cmd:harness.nailboard_create} fragt nach einer Vorlage, den Kabelbäumen, einer elektrischen Konfiguration und der Darstellungskonfiguration.
2. Das Nagelbrett ist eine Seite im Maßstab 1:1. Verschieben Sie Zweige, damit sie auf das Brett passen; die Längen bleiben.
3. Das Nagelbrettfenster enthält Darstellungseinstellungen, Tabellen und Maße.
4. **Segment verschieben** dreht einen Zweig: Klicken Sie ihn an und dann seine neue Richtung. **Teilbaum verschieben** verschiebt einen ganzen Kabelbaum oder einen Teil davon.
5. **Segment kürzen** zeichnet eine lange Strecke kürzer, mit einer Lücke. Klicken Sie zwei Punkte an und dann, wie lang die Strecke gezeichnet wird. Maße behalten die wahre Länge.
6. **Nagel platzieren**, **Anmerkung** und **Spinnendiagramm** funktionieren ebenso: Klicken Sie an, wozu sie gehören, und dann, wo sie stehen. Esc beendet einen Befehl.
7. Nach Änderungen in 3D aktualisieren Sie es unter **Zeichnungsquelle**. Ihre Anordnung bleibt.

{cmd:harness.cable_drawing_create} macht Zeichnungen von Kabeln mit Steckern an den Enden. Es stellt dieselben Fragen.

<a id="nailboard-objects"></a>
### Objekte auf einer Zeichnung finden, verschieben und hervorheben

Das Nagelbrettfenster steht neben einem geöffneten Nagelbrett oder einer Kabelzeichnung. Es folgt der Seite, an der Sie arbeiten. Haben Sie es geschlossen, zeigt {cmd:harness.drawing_window} es wieder.

1. Der Baum zeigt alles auf der Zeichnung. Klicken Sie auf eine Zeile, um sie auszuwählen, mit Strg oder Umschalt für mehrere. **Filter** behält nur die passenden Zeilen. Die Zeichen in einer Zeile blenden das Objekt aus, sperren es oder heben es hervor.
2. **Eigenschaften** zeigt die ausgewählten Objekte. Geben Sie eine Position ein, oder verschieben, drehen und skalieren Sie mit den Schaltflächen um einen Schritt. Die Längen des Kabelbaums bleiben.
3. **Umgebung** im Baum enthält die Raster. **Am globalen Raster fangen** legt Punkte darauf, ob das Raster sichtbar ist oder nicht.
4. Unter **Ansichten** merkt sich **Ansicht speichern** den Ausschnitt, den Sie sehen. Eine Ansicht kann auch die Hervorhebungen zurückbringen, mit denen sie gespeichert wurde.
5. **Hervorhebungsfarben** gehören dem Projekt. Sie stehen überall zur Wahl, wo Sie etwas dauerhaft hervorheben.
6. Ein ganzer Kabelbaum ist eine eigene Zeile unter **Kabelbäume**. Mit **Maßstab** wird er kleiner oder größer gezeichnet, zum Beispiel 1:2. Die Maße zeigen weiter die wahren Längen.
7. Ein selbst geschriebener Text kann einen Wert der Zeichnung oder des Projekts zeigen. Wählen Sie ihn aus und klicken Sie auf **Formel…**.
8. Eine importierte Zeichnung ist eine Zeile unter **Freie Symbole**. Sie heißt wie die Datei, bis Sie den Namen ändern. Unter **Eigenschaften** können Sie sie auch um drei Achsen drehen und ihre Höhe **Z** festlegen. Die Seite zeigt sie von oben, und ein höheres Symbol verdeckt ein niedrigeres.

Um zwei Nagelbretter zu vergleichen, wählen Sie eines in der Struktur des Projekts und klicken Sie auf **Vergleichen…**. Wählen Sie das zweite Nagelbrett, die Arten der Objekte und die Eigenschaften. Die Ergebnisse stehen unter **Vergleichen** im Nagelbrettfenster. Ein Doppelklick auf ein Ergebnis führt zum Objekt, auf dem zweiten Nagelbrett, wenn nur dieses es hat. Ein Objekt, das nur einen anderen Namen bekommen hat, erscheint als ein Ergebnis, **Name**.

Drücken Sie H, um die ausgewählten Objekte auszublenden. **Isolieren** zeigt nur, was Sie ausgewählt haben, und Befehle erreichen nichts anderes, bis Sie es ausschalten. Mit **Interaktive Sichtbarkeit** zeigt die Seite ausgeblendete Objekte blass: Ein Klick zeigt eines wieder, die rechte Maustaste blendet eines aus. Unter **Suchen** finden Sie Objekte wie in einem 3D-Dokument.

<a id="nailboard-sheet"></a>
### Rahmen und Schriftfeld hinzufügen und drucken

1. Wählen Sie unter **Rahmen und Schriftfelder** einen Rahmen oder ein Schriftfeld aus der Bibliothek, klicken Sie auf **Rahmen platzieren** oder **Schriftfeld platzieren** und dann auf die linke untere Ecke auf der Seite.
2. Öffnen Sie ein Schriftfeld in der Liste, um seine Felder zu sehen. Sie zeigen die allgemeinen Angaben der Zeichnung. Schalten Sie **Wert sperren** aus, um einen eigenen Text einzugeben. Das Schriftfeld in der Bibliothek bleibt unverändert.
3. Klicken Sie unter **Druckbereiche** auf **Druckbereich platzieren** und dann auf die linke untere Ecke dessen, was Sie drucken möchten. Legen Sie Papier und Maßstab fest und bei einer großen Zeichnung die Anzahl der Spalten und Zeilen. Jedes Feld des Bereichs wird auf ein Blatt gedruckt.
4. Wählen Sie einen Drucker für den Bereich und klicken Sie auf **Drucken**. Auch {cmd:project.print} druckt die Bereiche einer Zeichnung. **Eigenschaften…** öffnet die Einstellungen des Druckers. Das dort gewählte Papier ist das Papier des Druckbereichs.

Ohne Druckbereich wird die Seite auf ein Blatt gedruckt. Der Bereich selbst wird nie gedruckt.

<a id="nailboard-template"></a>
### Eine Zeichnung als Vorlage verwenden

Wählen Sie unter **Zeichnungsvorlage**, was eine Vorlage behält, und klicken Sie auf **Als Vorlage speichern…**. Eine neue Zeichnung übernimmt eine Vorlage in ihren ersten Schritten, eine bestehende mit **Vorlage anwenden…**. Die Tabellen füllen sich aus den Kabelbäumen der neuen Zeichnung.

<a id="harness-display"></a>
### Das Aussehen der Zeichnungen festlegen

{cmd:harness.display_configurations} enthält die Darstellungskonfigurationen des Projekts. Eine Konfiguration legt fest, wie jede Art von Objekt in Nagelbrettern und Kabelzeichnungen aussieht.

1. Wählen Sie eine Konfiguration, oder geben Sie einen Namen ein und klicken Sie auf **Hinzufügen** oder **Klonen**.
2. Wählen Sie **Nagelbrett** oder **Kabelzeichnung** und links die Art des Objekts. Rechts stehen seine Farben, Größen und weiteren Einstellungen.
3. **Dekorationen** fügt neben jedem Objekt einer Art einen Text, einen Wert oder ein Symbol hinzu. Eine Formel kann festlegen, wann sie angezeigt wird.
4. **Positionsnummern** gibt jeder Teileart eigene Nummern mit Text davor und danach.

**Drahtsymbole** zeichnet für jede Ader ein Symbol der Bibliothek, in dem 2D-Pin, an den die Ader anschließt. **Aus Bibliothek wählen…** wählt es.

Eine Kabelzeichnung zeigt die erste 2D-Ansicht eines Teils. **Weitere Ansichten platzieren** setzt die übrigen daneben. Ist **Drahtsymbole anzeigen** aus, zeigt ein ausgewähltes Symbol keine Drähte in seinen Pins.

**2D-Zeichnung platzieren…** im Nagelbrettfenster setzt ein Schriftfeld, einen Rahmen, einen Nagel oder ein Symbol der Bibliothek dorthin, wo Sie klicken. Seine Texte mit Formel folgen dem Dokument. Ist **An einem Kontrollpunkt** angehakt, wählen Sie zuerst einen Kontrollpunkt, und die Zeichnung bleibt neben ihm.

Eine Zeichnung ändert sich, wenn Sie die Konfiguration im Nagelbrettfenster wählen und auf **Anwenden** klicken. Mit **Darstellungskonfiguration vermeiden** behalten die ausgewählten Objekte ihr eigenes Aussehen.

<a id="harness-tables"></a>
### Tabellen, Positionsnummern und ein Raster auf einer Zeichnung platzieren

Alles steht im Nagelbrettfenster unter **Tabellen und Positionsnummern** und **Raster**.

1. Wählen Sie die Art der Tabelle, zum Beispiel eine Stückliste, eine Drahtliste oder die Notizen der Zeichnung, und klicken Sie auf **Tabelle platzieren**. Tabellen von Steckern und anderen einzelnen Teilen fragen auch nach dem Teil.
2. **Bearbeiten…** öffnet die Einstellungen der Tabelle: Titel, Spalten, Filter, Ordnung und Aussehen. **Gemeinsam bearbeiten…** ändert alle Tabellen der Art.
3. Eine Tabelle ohne eigene Einstellungen sieht so aus, wie es die Darstellungskonfiguration festlegt. **Der Darstellungskonfiguration folgen** nimmt ihr die eigenen Einstellungen wieder.
4. **Positionsnummern für alle** setzt neben jedes Teil seine Nummer in der Stückliste. **Positionsnummern für Auswahl** tut das für die Teile, die Sie auswählen. Eine verschobene Positionsnummer behält ihren Platz neben ihrem Teil.
5. Ein Raster teilt die Zeichnung in Felder. Drahtlisten können dann angeben, in welchem Feld ein Teil liegt.

Tabellen, Positionsnummern und das Raster werden beim Aktualisieren der Zeichnung neu gezeichnet.

Ein Filter ist eine Liste von Bedingungen, verknüpft mit **Und** oder **Oder**. Eine Gruppe in der Liste ist andersherum verknüpft. Sie können den Filter auch eintippen, mit den englischen Spaltennamen, zum Beispiel `Length > 100 AND Color LIKE R*`.

<a id="harness-instructions"></a>
### Eine Arbeitsanweisung schreiben

1. {cmd:harness.instructions} öffnet die Liste für das offene 3D-Dokument. **Szenario hinzufügen** beginnt eine Anweisung. Ein Doppelklick öffnet sie.
2. Drehen Sie die Ansicht, blenden Sie aus, heben Sie hervor oder schneiden Sie, worum es im Schritt geht, und klicken Sie auf **Schritt hinzufügen**. Der Schritt behält die Ansicht, wie sie ist.
3. Ein Doppelklick öffnet einen Schritt für seine **Kurzbeschreibung** und seine **Details**. Die Schaltflächen über dem Text machen die markierten Wörter fett, kursiv oder unterstrichen und die Zeilen zur Liste. Die Schalter sagen, welche Teile der Ansicht der Schritt zurückbringt.
4. **Ansicht im Schritt durch die aktuelle ersetzen** berichtigt die Ansicht später. **Vorheriger Schritt** und **Nächster Schritt** gehen durch die Anweisung, auf dem letzten Schritt schreiben Sie mit **Schritt hinzufügen** weiter. Mit **Ansicht beim Schrittwechsel anwenden** folgt die 3D-Ansicht.

Ziehen Sie Szenarien und Schritte in die richtige Reihenfolge. Strg und Umschalt wählen mehrere für **Kopieren**, **Erledigt**, **Zurücksetzen** und **Löschen**. **Einfügen** geht auch in einem anderen Dokument oder Projekt: Ausgeblendetes und Hervorgehobenes wird dort am Namen gefunden.

**In PDF exportieren…** schreibt die gewählten Szenarien, oder alle, wenn keins gewählt ist. Wählen Sie das Papier, die Schriftart und wie viele **Schritte auf einer Seite** stehen. Auch der HTML-Export nimmt die Anweisungen mit.

<a id="harness-html"></a>
### Einen 3D-Kabelbaum als Webseite weitergeben

1. {cmd:harness.export_html} schreibt 3D-Dokumente in eine Datei, die jeder Browser öffnet, auch ohne Netz. Wählen Sie den Ordner und geben Sie unter **Dateiname** einen Namen ein.
2. Haken Sie die Dokumente an, oder eine Variante für alle ihre Dokumente. **Mit den gespeicherten Ansichten** und **Mit den Arbeitsanweisungen** nehmen die des jeweiligen Dokuments mit.
3. **Wege in 3D-Exporten** sagt, wie Leitungen und Bündel geschrieben werden. **Darstellung von HTML-Dateien** lässt sich für Browser ohne 3D-Grafik auf Canvas 2D stellen.
4. Wählen Sie **Export**.

Die Seite öffnet sich so, wie Sie das Dokument gerade sehen: mit Kamera, Ausgeblendetem, Hervorgehobenem und Schnittebenen. Wer sie liest, dreht das Modell, klickt ein Objekt für seine Eigenschaften an, wählt eine Ansicht oder geht die Schritte einer Arbeitsanweisung durch und hakt sie ab. Die Haken bleiben im Browser.

<a id="harness-reports"></a>
### Auswertungen anlegen

{cmd:harness.report_create} legt eine Tabelle an, zum Beispiel eine Stückliste oder eine Zuschnittliste. Klicken Sie auf einen Spaltenkopf, um danach zu sortieren, und mit der rechten Maustaste, um die Spalte auszublenden. **Einstellungen…** enthält alle Spalten, den Filter und die Optionen der Auswertung. Wählen Sie dann **Export**. Eine Auswertung zeigt, sortiert und summiert am Bildschirm und in der Datei dieselben Zeilen.

Eine Auswertung behält ihre Zeilen, bis Sie sie aktualisieren. Hat sich das Projekt seitdem geändert, zeigt sie **Veraltet**: **Aktualisieren** füllt sie erneut. **Aktualisieren** an einem Knoten des Projektbaums aktualisiert alle Auswertungen und Zeichnungen darunter. Ein Export schreibt die Zeilen der letzten Aktualisierung.

**Projekt-Stücklisten-IDs** gibt jedem Teil des Projekts eine Nummer, die in allen Auswertungen gleich bleibt. Haken Sie dort **Projekt-Stücklisten-ID in Stücklistenberichten verwenden** an, um sie in den Stücklisten zu zeigen. {cmd:harness.translation_editor} enthält die Texte der Auswertungen und Zeichnungen in anderen Sprachen. Um eine Auswertung oder Zeichnung in einer davon zu zeigen, haken Sie in ihren Einstellungen **Benutzerdefinierte Übersetzung** an und wählen Sie die Sprache.

**Verarbeiten nach** übergibt eine Auswertung an ein anderes Programm, das Sie in den Einstellungen für jede Art von Auswertung nennen. Sie können weiterarbeiten, während es läuft.

<a id="harness-settings"></a>
### Vorgaben für Kabelbäume festlegen

{cmd:settings.open} hat drei Gruppen von Seiten für Kabelbäume: **Kabelbaumprojekte**, **Kabelbaumbibliothek** und **Kabelbaum-Datenaustausch**. Sie gelten auf drei Ebenen.

1. Ihre eigenen Einstellungen enthalten Farben, Trennzeichen, Ordner und die Einheiten der Bibliothek. Sie begleiten Sie von Projekt zu Projekt.
2. Die Einstellungen des Projekts enthalten die Raster des Arbeitstischs, die Namen in den Bäumen, die elektrischen Klassen und die Formatvorlagen der Berichte. Jeder, der das Projekt öffnet, bekommt sie.
3. Die geöffnete Zeichnung oder das geöffnete 3D-Dokument hat eine eigene Seite. Ein neues Dokument übernimmt die Werte des Projekts. Eine spätere Änderung im Projekt ändert vorhandene Dokumente nicht.

Ist **Originaldatei behalten** an, behält ein importiertes 3D-Modell seine Datei. **Originaldatei speichern…** schreibt sie unverändert wieder heraus.

Ein Name in einem Baum ist eine Vorlage aus Eigenschaften und Trennzeichen. Ziehen Sie die Teile in die gewünschte Reihenfolge oder benutzen Sie die Pfeile. Ein Trennzeichen mit **Neben leeren Werten ausblenden** verschwindet, wenn der Wert daneben leer ist.

Der Hub hat **Weitere Einstellungen**: welche Pins und Drähte er hinzufügt und unter **Schemata der Eigenschafts-Tags**, was auf dem Tag jeder Art von Eintrag steht. Um Schemata in ein anderes Projekt mitzunehmen, geben Sie dort einen Dateinamen ein und klicken Sie auf **Export**, im anderen Projekt auf **Importieren**.

Im Fenster der Rapid-Prototypen sorgt **Als Vorgaben des Projekts speichern** dafür, dass neue Prototypen dieser Art mit den gezeigten Einstellungen beginnen.

<a id="harness-library"></a>
### Die Kabelbaumbibliothek pflegen

1. {cmd:harness.library_new} legt eine Bibliothek an, {cmd:harness.library_open} öffnet eine.
2. **Neues Teil…** legt ein Teil einer Art an, zum Beispiel einen Stecker mit seinen Kontakten. **Externe Daten importieren…** liest Teile aus Tabellen und Austauschdateien.
3. Das 2D-Fenster eines Teils enthält seine Zeichnung für Nagelbretter. Das 3D-Fenster enthält sein Modell, seine Kontakte und die Punkte, an denen Drähte austreten.

Das Fenster zeigt links die Kategorien, in der Mitte die Teile der gewählten Kategorie und rechts ihre Daten. Klicken Sie mit der rechten Maustaste auf eine Kategorie, um sie umzubenennen, zu exportieren oder zu löschen. Die Tasten + und - klappen die gewählte Kategorie auf und zu, * und / alle. Ein Doppelklick auf ein Teil öffnet es in einem eigenen Register. Wonach die Kategorien unterteilt sind, etwa nach Hersteller oder Status, legen Sie in den Einstellungen auf der Seite **Kategoriebaum** fest.

Ein neues Teil ist ein Entwurf, bis Sie es speichern. **Speichern** zeigt, welche Teile Fehler haben; ein Teil mit einem Fehler wird nicht gespeichert. Beim Schließen des Registers eines Entwurfs werden Sie dasselbe gefragt.

**Bibliothek exportieren…** und **Bibliothek importieren…** bringen Teile in eine andere Bibliothek. Ist ein Teil dort schon vorhanden, wählen Sie, ob es überschrieben, zusätzlich angelegt oder übersprungen wird. **Kategorien neu laden** ordnet Teile ohne Kategorie nach Art und Lieferant ein. **Stapelaktionen…** ändern alle Teile auf einmal, zum Beispiel **Aus Funktionsdefinitionen ergänzen**; das gibt Teilen die Kontakte und Adern, die ihre Funktionsdefinitionen nennen, **Statistik** zählt sie, und die **AWG-Tabelle** nennt die Drahtgrößen in Millimetern.

Eine Bibliothek aus einer älteren Version wird beim Öffnen aktualisiert. Vorher entsteht eine Sicherung.

<a id="harness-master-data"></a>
### Eine Bibliothek auf dem Stand anderer Stammdaten halten

Eine Kabelbaumbibliothek enthält ihre Teiledaten selbst. Führt Ihre Firma sie in einer anderen Artikeldatenbank, bringt ein Synchronisierer jede gespeicherte Änderung von der einen in die andere.

1. Öffnen Sie die Bibliothek und wählen Sie im Menü Bibliothek **Stammdaten…**. Wählen Sie die Artikeldatenbank, eine Datei oder eine auf einem Server.
2. Wählen Sie im selben Menü **Synchronisierer…** und klicken Sie auf **Synchronisierer starten**. Er läuft weiter, wenn Sie das Programm schließen.
3. **Historie** zeigt, was zuletzt übertragen wurde, was nicht gelang und warum.

Ein gespeichertes Teil, dessen Daten noch nicht in den Stammdaten stehen, ist in der Liste grau. Wurde dasselbe Teil auf beiden Seiten geändert, gilt die spätere Änderung. Ein Teil wird mit allem übertragen, was zu ihm gehört.

Unter **Einstellungen** legen Sie fest, wie oft der Synchronisierer nach Änderungen sieht, ob er nach der Anmeldung startet und welche Bibliotheken er betreut. Ist die Einstellung **Eingebaute Synchronisierung mit den Stammdaten** an, übernimmt das Programm die Arbeit selbst, solange die Bibliothek offen ist; ein Punkt in der Statusleiste zeigt den Zustand. Auf einem Server kann ein Administrator den Synchronisierer als Dienst einrichten, siehe die Dokumentation des Servers.

<a id="harness-window3d"></a>
### Ein Teil im 3D-Fenster bauen

**3D-Fenster** oben auf der Seite des Teils zeigt das Teil allein in der 3D-Ansicht. Das Bibliotheksfenster tritt so lange zurück; **Kabelbaumbibliothek** holt es wieder nach vorn, **Schließen** beendet das 3D-Fenster. Links steht der Baum mit allem, was das Teil enthält, rechts stehen die Befehle und die Eigenschaften der Auswahl.

1. Wählen Sie einen Körper, zum Beispiel **Zylinder**, und klicken Sie seine Punkte in der Ansicht an. Beim Bewegen wird das Maß angezeigt. Die rechte Maustaste beendet eine Folge von Punkten, die Leertaste wiederholt den letzten Befehl, Esc verlässt ihn.
2. Wählen Sie mit einem Klick oder einem Rahmen; Strg erweitert die Auswahl. **Verschieben** und **Drehen** bei den Griffpunkten zeigen Pfeile und Ringe zum Ziehen. Mit Strg dreht ein Ring in Schritten von 15°. Entf löscht die Auswahl.
3. **Importieren …** liest eine oder mehrere Dateien: STEP (auch komprimiert), IGES, IFC, 3MF, glTF, STL, OBJ, VRML, Collada, 3DS oder DXF mit 3D-Objekten. Eine Baugruppe behält ihre Teile als Baum. Was sich nicht lesen lässt, nennt die Statusleiste. **3D-Makro importieren** übernimmt Körper, Griffpunkte und Befestigungspunkte des Makros aus den Montagedaten; beim ersten Mal geschieht das von selbst. **Anschlussbild aktualisieren** setzt die Kontakte dorthin, wo das Makro oder das Anschlussbild sie hat.
4. Setzen Sie die Pins, die Griffpunkte und die Führungspfade. **Pinzuordnung** verbindet die Pins einer Baugruppe mit den Pins der Teile darin.

Umschalt+Klick rückt das Objekt unter der Maus in die Mitte der Ansicht. Alt+Klick listet alles auf, was unter der Maus liegt. **Auf Bereich zoomen** vergrößert einen Rahmen, den Sie zeichnen.

<a id="harness-window2d"></a>
### Ein Teil im 2D-Fenster zeichnen

**2D-Fenster** oben auf der Seite des Teils zeigt die Zeichnungen, die in Nagelbrettern und Kabelzeichnungen für das Teil stehen. Ein Teil kann mehrere haben; die Schaltflächen mit Plus und Minus neben ihren Namen fügen eine hinzu oder entfernen eine. Links steht der Baum, rechts stehen die Befehle und die Eigenschaften der Auswahl.

1. Wählen Sie eine Form, zum Beispiel **Rechteck**, und klicken Sie ihre Punkte an. Sie können die Werte auch in der Leiste unter der Zeichnung eingeben. Die rechte Maustaste beendet eine Folge von Punkten, die Leertaste ebenso, Esc verlässt den Befehl.
2. Ziehen Sie ein Objekt, um es zu verschieben, oder eines seiner kleinen Quadrate, um seine Form zu ändern. **Drehen** unter der Zeichnung zeigt einen Ring; mit Strg dreht er in Schritten von 15°.
3. **Anmerkung** setzt eine Notiz mit einer Linie zu einem Punkt. Beginnt die Linie an einer Ecke, folgt sie dieser Ecke.
4. **Tabelle…** fragt zuerst nach den Zellen, dann nach zwei Ecken. Die Zellen können aus einer Textdatei oder einer XML-Datei kommen. Ein Doppelklick auf die Tabelle öffnet ihre Einstellungen wieder.
5. **Zeichnung importieren** liest eine DXF- oder DWG-Datei; klicken Sie die Stelle für ihre linke untere Ecke an.

**Symbolableitung…** erzeugt die Zeichnung aus dem 3D-Fenster. Drehen Sie das Teil links, bis es zeigt, was Sie wollen, wählen Sie die Linien und klicken Sie auf **Aktualisieren**, um das Symbol rechts zu sehen. **Ableiten** setzt es in das Fenster.

Die Eigenschaften eines 2D-Pins sagen, ob er rund oder quadratisch ist, wie groß er ist, welche Farbe er hat und ob Nagelbretter ihn zeigen. Ein Doppelklick auf einen Text öffnet seine Formel; in einem Adersymbol geht das bei jedem Element. Eine Formel kann die Ader prüfen: **Ist eines von** vergleicht mit einer Liste wie `black; GN`, und **Text wählen** macht aus Ja und Nein zwei Texte.

Rückgängig und Wiederholen wirken auf das Teil, solange sein Fenster offen ist.

<a id="harness-styles"></a>
### Körpern einen Werkstoff und Pfaden eine Schraffur geben

Ein Werkstoff sagt, wie ein Körper in 3D aussieht. Eine Schraffur sagt, wie ein Pfad in Nagelbrettern und Kabelzeichnungen aussieht. Beide haben einen Namen und liegen in der Kabelbaumbibliothek.

1. Klicken Sie auf der Seite **Stilbibliothek** des Bibliotheksfensters neben **Erstellen** auf **Werkstoff** oder **Schraffur**, und geben Sie dem Stil einen Namen.
2. Wählen Sie für einen Werkstoff die Farben und die Transparenz; die Kugel zeigt das Ergebnis. **Durchsuchen…** fügt dem Werkstoff ein Bild hinzu. Wählen Sie es als **Diffuse Textur**, um es auf den Körper zu legen, als **Normal-Map**, damit der Körper uneben aussieht, oder als **Reflexions-Map**, damit der Körper es spiegelt. Ein Bild deckt 100 mm ab.
3. Schalten Sie für eine Schraffur die **Kontur** für Formen neben dem Pfad ein und die Linien, die quer über ihn laufen. Die Vorschau zeigt einen geraden Pfad.
4. Wählen Sie einen Körper im 3D-Fenster eines Teils oder ein Objekt im 3D-Dokument aus, und wählen Sie den Stil. Ein Oberflächenschutz hat beides in seinen Teildaten.

Ein Pfad oder ein Schutz kann in nur einer Zeichnung anders aussehen: Wählen Sie ihn dort aus, und schalten Sie im Fenster der Zeichnung **Eigene Schraffur auf dieser Zeichnung** ein.

In einem Projekt ändert **Bearbeiten** neben der Auswahl nur das Aussehen dieses Objekts; die Bibliothek bleibt, wie sie ist. **Zurücksetzen** nimmt den Stil weg. Klicken Sie einen Stil in der Liste mit der rechten Maustaste an, um ihn zu kopieren oder zu löschen; auch Entf löscht ihn.

<a id="harness-library-search"></a>
### Teile in der Bibliothek finden

Wählen Sie über der Liste eine gespeicherte Abfrage, sie startet sofort. Die **Schnellsuche** sucht in Teilenummern, Bezeichnungen, Beschreibungen, Familien und freien Eigenschaften. **Stoppen** zeigt wieder alles.

Unter **Abfrage** stellen Sie eine eigene zusammen: Klicken Sie auf **Bedingung hinzufügen** und wählen Sie Eigenschaft, Vergleich und Wert. **Aktualisieren/speichern** behält die Abfrage unter ihrem Namen. Auch das Suchfeld oben im Programm findet Bibliotheksteile und platzierte Objekte.

<a id="harness-part-links"></a>
### Zubehör und andere verknüpfte Teile wählen

Öffnen Sie das Teil und gehen Sie zu **Zusatzinformationen**. **Hinzufügen…** unter **Zubehör** oder **Alternative Teile** öffnet den Komponentennavigator. Er zeigt nur passende Teile; mit Strg wählen Sie mehrere. Ein Zubehör hat eine Anzahl oder eine Länge und kann grafisch platziert werden. Die Taste Entf entfernt die gewählte Zeile.

Derselbe Navigator wählt die Crimpapplikatoren einer Aderendhülse und die Stecker eines Kabels.

<a id="harness-functions"></a>
### Stifte Funktionsdefinitionen zuordnen

Ein Teil mit Stiften hat das Register **Funktionsdefinitionen**. Seine Zahl sagt, wie viele Stifte noch eine brauchen; bis dahin wird das Teil nicht gespeichert.

1. **Standard-Funktionsdefinitionen zuordnen** legt passende Definitionen für alle Stifte an.
2. Ziehen Sie einen Stift auf eine andere Definition oder zu **Nicht zugeordnete Stifte**, um ihn herauszunehmen.
3. **Stifte aus der Funktionsdefinition erzeugen** legt die Stifte an, die einer Definition noch fehlen.

## Referenz

<a id="harness-keys"></a>
### Tasten im 3D-Dokument

| Taste | Befehl |
|---|---|
| P | {cmd:harness.part_navigator} |
| C | {cmd:harness.place_connector} |
| W | {cmd:harness.draw_wire} |
| B | {cmd:harness.draw_bundle} |
| M | {cmd:harness.move} |
| R | {cmd:harness.rotate} |
| Strg+Alt+S | {cmd:harness.scale} |
| Alt+M | {cmd:harness.move_segment} |
| . | {cmd:harness.control_point} |
| Strg+T | {cmd:harness.attach_graphical} |
| Strg+M | {cmd:harness.manual_route} |
| Strg+A | {cmd:harness.select_all} |
| H | {cmd:harness.hide} |
| S | {cmd:harness.show} |
| Strg+H | {cmd:harness.hide_others} |
| Alt+H | {cmd:harness.show_all} |
| A | {cmd:harness.interactive_visibility} |
| Strg+I | {cmd:harness.isolate} |
| Strg+P | {cmd:harness.highlight} |
| Umschalt+P | {cmd:harness.remove_highlight} |
| Strg+Umschalt+P | {cmd:harness.remove_highlights} |
| V | {cmd:harness.show_auxiliary} |
| Z | {cmd:harness.zoom_area} |
| L, J, K | {cmd:harness.aim_surface}, {cmd:harness.aim_free}, {cmd:harness.aim_key_point} |
| Umschalt+C | {cmd:harness.toggle_cutting} |
| Strg+B | {cmd:harness.add_bookmark} |
| 1, 3, 4, 6, 7, 9 | Ansichten von vorn, hinten, links, rechts, oben und unten |
| 5, 0 | Isometrische Ansicht, ganzes Dokument |
| 8, 2 | Ansicht im Uhrzeigersinn oder zurück drehen |
| Punkt im Ziffernblock, mit Strg | {cmd:view3d.home}, {cmd:view3d.set_home} |
| Leertaste | Den letzten Befehl wiederholen, der auf Klicks wartet |

<a id="harness-keys-placing"></a>
### Tasten beim Platzieren in 3D

Diese Tasten gelten, solange ein Befehl auf Punkte wartet oder ein Teil in der Hand ist. Z sperrt dann die Achse, statt zu zoomen; in den Tastaturkürzeln steht die Taste deshalb rot.

| Taste | Befehl |
|---|---|
| X, Y, Z | {cmd:harness.lock_x}, {cmd:harness.lock_y}, {cmd:harness.lock_z} |
| Umschalt+X, Umschalt+Y, Umschalt+Z | {cmd:harness.lock_yz}, {cmd:harness.lock_xz}, {cmd:harness.lock_xy} |
| T | {cmd:harness.turn_placed} |
| G | {cmd:harness.switch_system} |
| Pfeil rechts, Pfeil links | {cmd:harness.next_mounting_point}, {cmd:harness.previous_mounting_point} |
| N | {cmd:harness.reverse_alignment} |
| Rücktaste | {cmd:harness.remove_last_point} |

<a id="harness-keys-drawing"></a>
### Tasten in Nagelbrettern und Kabelzeichnungen

| Taste | Befehl |
|---|---|
| M, R, Strg+Alt+S | {cmd:harness.move}, {cmd:harness.rotate}, {cmd:harness.scale} |
| Alt+M | {cmd:harness.move_segment} |
| A | {cmd:harness.segment_base} |
| Strg+L | {cmd:harness.add_gap} |
| Alt+F | {cmd:harness.free_drawing} |
| Alt+V | {cmd:harness.free_grid} |
| Alt+B | {cmd:harness.visible_grid} |
| Alt+C | {cmd:harness.invisible_grid} |
| Alt+K | {cmd:harness.key_points} |
| Strg+Plus, Strg+Alt+Plus | {cmd:harness.forward}, {cmd:harness.to_front} |
| Strg+Minus, Strg+Alt+Minus | {cmd:harness.backward}, {cmd:harness.to_back} |
| H, S | {cmd:harness.hide}, {cmd:harness.show} |
| Strg+H, Alt+H | {cmd:harness.hide_others}, {cmd:harness.show_all} |
| Strg+G, Strg+Umschalt+G | {cmd:harness.group}, {cmd:harness.ungroup} |
| Leertaste | Den letzten Befehl wiederholen |

<a id="harness-keys-library"></a>
### Tasten in den Teilefenstern der Bibliothek

Diese Tasten gelten im 2D- und im 3D-Fenster eines Bibliotheksteils, wenn nichts anderes dabeisteht.

| Taste | Befehl |
|---|---|
| M, R, Strg+Alt+S | {cmd:harness.move}, {cmd:harness.rotate}, {cmd:harness.scale} |
| H, S | {cmd:harness.hide}, {cmd:harness.show} |
| Strg+H, Alt+H | {cmd:harness.hide_others}, {cmd:harness.show_all} |
| Strg+G, Strg+Umschalt+G | {cmd:harness.group}, {cmd:harness.ungroup} |
| Strg+A, Z | {cmd:harness.select_all}, {cmd:harness.zoom_area} |
| Strg+F2 | {cmd:harness.add_window2d} |
| Strg+Umschalt+F2 | {cmd:harness.remove_window2d} |
| L, J, K, P | {cmd:harness.aim_surface}, {cmd:harness.aim_free}, {cmd:harness.aim_key_point}, {cmd:harness.aim_plane} (nur 3D) |
| . | {cmd:harness.control_point} (nur 3D) |
| Strg+S, Strg+Umschalt+S | {cmd:harness.save}, {cmd:harness.save_all} |
| Strg+N, F5 | Neues Teil und {cmd:harness.library_reload}, mit der Maus über dem Bibliotheksfenster |
| F2, Strg+N | {cmd:harness.rename_document}, {cmd:harness.project_wizard}, mit der Maus über der Projektstruktur |

In jeder Liste mit einer Schaltfläche zum Hinzufügen fügt die Taste Einfg einen Eintrag hinzu, solange die Maus über der Liste steht. Alle Tasten lassen sich in den Tastaturkürzeln ändern.

Die Ziffern sowie Plus und Minus des Ziffernblocks gelten wie die der Haupttastatur.
