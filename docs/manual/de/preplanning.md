# Vorplanung und R&I-Fließbilder

Die Vorplanung beschreibt eine Anlage, bevor es ihre Einzelheiten gibt: Bereiche, Maschinen, Messstellen und Antriebe. Die ausführlichen Schaltpläne werden später daraus erzeugt.

## Grundlagen

<a id="segments"></a>
### Segmente und Planungsobjekte

* Ein Struktursegment ordnet die Anlage, zum Beispiel ein Gebäude, eine Linie, ein Förderer.
* Ein Planungsobjekt ist etwas, das Sie bauen werden, zum Beispiel ein Antrieb. Es kann Artikel, Texte und ein [Makro](glossary.md#macro) für den Schaltplan tragen.
* Eine PLT-Stelle enthält die Mess- und Regelfunktionen einer Aufgabe, zum Beispiel `T 101` für eine Temperatur.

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
3. Geben Sie Bezeichnung und Daten ein. **EMSR-Stellen nummerieren** gibt den PLT-Stellen ihre Nummern.
4. **Neues Gerät (Planungsobjekt)…** legt ein Planungsobjekt aus einem Artikel an.

**Verknüpfung einfügen** zeigt ein Segment an einer zweiten Stelle des Baums, ohne es zu verdoppeln.

<a id="templates"></a>
### Vorlagen verwenden

* {cmd:data.segment_template_navigator} enthält Vorlagen: Segmente mit Werten, Artikeln und Segmenten darunter. Weisen Sie eine einem Segment zu, oder legen Sie ein Segment daraus an. **Auf Segmentvorlage zurücksetzen** stellt ihre Werte wieder her. Rohrklassen und Stoffe stehen ebenfalls dort.
* {cmd:data.segment_definitions} ändert die Arten von Segmenten: Name, Buchstaben, Symbol und erlaubte Stellen. Sie lassen sich in andere Projekte exportieren.

<a id="import"></a>
### Eine Liste importieren

**Vorplanungsdaten importieren…** liest eine Tabelle, zum Beispiel eine Messstellenliste.

1. Wählen Sie die Datei und klicken Sie auf **Lesen**.
2. Ordnen Sie die Spalten den Ebenen, Eigenschaften und der Segmentdefinition zu. Kennzeichnen Sie die Spalte, die eine Zeile identifiziert.
3. Prüfen Sie die Tabelle: neue, geänderte, gleiche und gelöschte Zeilen. Klicken Sie auf **OK**.

Lesen Sie dieselbe Liste später noch einmal ein, ändert sich nur, was abweicht.

<a id="pid"></a>
### Ein R&I-Fließbild zeichnen

1. Legen Sie eine Seite der Art **R&I-Fließschema** an.
2. Platzieren Sie Symbole aus der mitgelieferten Bibliothek `PID_Symbol`, oder wählen Sie bei einem Segment im [Navigator](glossary.md#navigator) **Platzieren**.
3. Linien dazwischen sind Rohrleitungen. {cmd:insert.piping_definition_point} gibt einer Rohrleitung Namen, Rohrklasse, Stoff und Zustand.
4. {cmd:data.pipings_navigator} listet die Rohrleitungen auf. {cmd:edit.piping_route} zeigt, welche Linien zu einer gehören, und ändert das.

<a id="boxes"></a>
### Mit Kästen zeichnen

Auf einer Seite der Art **Vorplanung** zeichnen Sie {cmd:insert.structure_segment_box} und {cmd:insert.planning_object_box}. Ein Kasten in einem anderen liegt im Baum darunter. {cmd:insert.cable_planning_object} und {cmd:insert.piping_planning_object} verbinden Kästen.

<a id="detailed"></a>
### Den Schaltplan erzeugen und aktualisieren

1. Geben Sie einem Planungsobjekt in seinen Eigenschaften ein Makro.
2. **Neue Seite aus Makro erzeugen** im Kontextmenü legt die Seite an.
3. Nach Änderungen in der Vorplanung überträgt **Detailplanung aktualisieren…** sie. Wählen Sie, was aktualisiert wird: [Kennzeichen](glossary.md#device-tag), Werte von Platzhalterobjekten, Daten der Rohrleitungen oder Artikel.

## Referenz

<a id="planning-reports"></a>
### Auswertungen aus der Vorplanung

Die [Auswertungen](reports.md) der Vorplanung listen Segmente, Planungsobjekte, PLT-Stellen und Rohrleitungen mit ihren Artikeln auf.
