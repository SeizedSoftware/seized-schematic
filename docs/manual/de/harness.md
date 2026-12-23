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

{cmd:data.harness_navigator} listet die Kabelbäume und Kabeleinheiten des Schaltplanprojekts auf. **Neu** legt eine Definition an. Tragen Sie in den Eigenschaften von Steckern, Drähten und Kabeln den Namen ihres Kabelbaums ein.

**Exportieren…** schreibt die Daten eines Kabelbaums für ein Kabelbaumprogramm. **Importieren…** liest Änderungen zurück und zeigt sie vorher zur Bestätigung.

<a id="new-harness"></a>
### Ein Kabelbaumprojekt anlegen

* {cmd:harness.project_wizard} fragt nach Name, Ordner und Anzahl der Varianten.
* {cmd:harness.project_from_schematic} legt eines mit den Daten des offenen Schaltplans an.
* {cmd:harness.project_structure} zeigt Varianten und Dokumente. Das Kontextmenü fügt sie hinzu, kopiert und revidiert sie. Projektdateien wie Datenblätter lassen sich dort ebenfalls anhängen.

<a id="hub"></a>
### Schaltplandaten übernehmen

1. Öffnen Sie {cmd:harness.hub} und wählen Sie unter **Quellen verwalten** das Projekt oder die Austauschdatei.
2. Platzieren Sie Teile aus der Liste im 3D-Dokument. Bei eingeschalteten automatischen Verbindungen werden auch ihre Drähte gezeichnet.
3. Nach Änderungen im Schaltplan klicken Sie auf **Aktualisieren**. Die Liste kennzeichnet neue, geänderte und gelöschte Einträge.

<a id="harness-3d"></a>
### Den Kabelbaum in 3D entwerfen

1. Öffnen Sie einen Arbeitsraum oder einen Arbeitstisch.
2. {cmd:harness.part_navigator}: Suchen Sie ein Teil und klicken Sie auf seine Position.
3. {cmd:harness.draw_bundle}: Zeichnen Sie das Bündel von Stecker zu Stecker. {cmd:harness.draw_wire} zeichnet einen Draht zwischen zwei Kontakten.
4. {cmd:harness.wire_harness_create} macht aus den verbundenen Objekten einen Kabelbaum.

Das Dokumentfenster neben der Ansicht zeigt die Eigenschaften der Auswahl. Es hat Abschnitte für Kabelbinder und Etiketten, Schutzschläuche, Optionen, Maße und Aufgaben. Dichtungen, Blindstopfen und Kontakte setzen Sie mit **Anbauteile automatisch platzieren** für alle Pins auf einmal.

<a id="harness-route"></a>
### Drähte durch Bündel führen

Wählen Sie im Routing-Fenster, was Drähte benutzen dürfen, zum Beispiel Bündel und Kabelkanäle, und klicken Sie auf **Alle automatisch verlegen**. **Manuell verlegen** nimmt die Abschnitte, die Sie anklicken. Der Durchmesser jedes Bündels ergibt sich aus den Drähten darin.

<a id="nailboard"></a>
### Ein Nagelbrett anlegen

1. {cmd:harness.nailboard_create} fragt nach einer Vorlage, den Kabelbäumen, einer elektrischen Konfiguration und der Darstellungskonfiguration.
2. Das Nagelbrett ist eine Seite im Maßstab 1:1. Verschieben Sie Zweige, damit sie auf das Brett passen; die Längen bleiben.
3. Das Nagelbrettfenster enthält Darstellungseinstellungen, Tabellen und Maße.
4. Nach Änderungen in 3D aktualisieren Sie es unter **Zeichnungsquelle**. Ihre Anordnung bleibt.

{cmd:harness.cable_drawing_create} macht Zeichnungen von Kabeln mit Steckern an den Enden. Es stellt dieselben Fragen.

<a id="harness-display"></a>
### Das Aussehen der Zeichnungen festlegen

{cmd:harness.display_configurations} enthält die Darstellungskonfigurationen des Projekts. Eine Konfiguration legt fest, wie jede Art von Objekt in Nagelbrettern und Kabelzeichnungen aussieht.

1. Wählen Sie eine Konfiguration, oder geben Sie einen Namen ein und klicken Sie auf **Hinzufügen** oder **Klonen**.
2. Wählen Sie **Nagelbrett** oder **Kabelzeichnung** und links die Art des Objekts. Rechts stehen seine Farben, Größen und weiteren Einstellungen.
3. **Dekorationen** fügt neben jedem Objekt einer Art einen Text, einen Wert oder ein Symbol hinzu. Eine Formel kann festlegen, wann sie angezeigt wird.
4. **Positionsnummern** gibt jeder Teileart eigene Nummern mit Text davor und danach.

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

<a id="harness-reports"></a>
### Auswertungen anlegen

{cmd:harness.report_create} legt eine Tabelle an, zum Beispiel eine Stückliste oder eine Zuschnittliste. Klicken Sie auf einen Spaltenkopf, um danach zu sortieren, und mit der rechten Maustaste, um die Spalte auszublenden. **Einstellungen…** enthält alle Spalten, den Filter und die Optionen der Auswertung. Wählen Sie dann **Export**. Eine Auswertung zeigt, sortiert und summiert am Bildschirm und in der Datei dieselben Zeilen. **Projekt-Stücklisten-IDs** gibt jedem Teil des Projekts eine Nummer, die in allen Auswertungen gleich bleibt. {cmd:harness.translation_editor} enthält die Texte der Auswertungen und Zeichnungen in anderen Sprachen.

<a id="harness-library"></a>
### Die Kabelbaumbibliothek pflegen

1. {cmd:harness.library_new} legt eine Bibliothek an, {cmd:harness.library_open} öffnet eine.
2. **Neues Teil…** legt ein Teil einer Art an, zum Beispiel einen Stecker mit seinen Kontakten. **Externe Daten importieren…** liest Teile aus Tabellen und Austauschdateien.
3. Das 2D-Fenster eines Teils enthält seine Zeichnung für Nagelbretter. Das 3D-Fenster enthält sein Modell, seine Kontakte und die Punkte, an denen Drähte austreten.

Eine Bibliothek aus einer älteren Version wird beim Öffnen aktualisiert. Vorher entsteht eine Sicherung.

## Referenz

<a id="harness-keys"></a>
### Tasten im 3D-Dokument

| Taste | Befehl |
|---|---|
| P | {cmd:harness.part_navigator} |
| W | {cmd:harness.draw_wire} |
| B | {cmd:harness.draw_bundle} |
| Umschalt+C | {cmd:harness.toggle_cutting} |
| Strg+B | {cmd:harness.add_bookmark} |
