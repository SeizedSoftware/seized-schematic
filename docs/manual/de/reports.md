# Prüfungen und Auswertungen

Auswertungen machen aus Projektdaten Seiten: Artikellisten, Klemmenpläne, Kabelübersichten. Prüfungen finden Lücken und Widersprüche, bevor jemand die Maschine baut. Dieses Kapitel behandelt auch Listen für Beschriftungsdrucker und andere Programme.

## Grundlagen

<a id="report-idea"></a>
### Auswertungen entstehen aus Daten

Eine Auswertung zeichnen Sie nie. Das Programm sammelt die Daten und füllt ein [Formular](libraries.md#form-structure). Wenn sich das Projekt ändert, aktualisieren Sie die Auswertung. Was Sie von Hand auf eine Auswertungsseite schreiben, geht dabei verloren; ändern Sie stattdessen die Daten.

<a id="report-kinds"></a>
### Seiten, eingebettete Auswertungen und Vorlagen

* Eine Auswertung kann auf eigenen Seiten stehen oder auf einer Seite platziert sein, die Sie zeichnen, zum Beispiel eine kleine Artikelliste neben einem Schaltschrankaufbau.
* Eine Auswertungsvorlage merkt sich Art, Filter, Sortierung und Ziel. {cmd:tools.project_reports} erzeugt alle Auswertungen der aktiven Vorlagen und aktualisiert die übrigen.

<a id="check-idea"></a>
### Prüfungen und Meldungen

Jede Prüfung hat eine Nummer, etwa 005001. Ein Prüfschema sagt, ob sie ein **Fehler**, eine **Warnung** oder eine **Hinweis** ist oder ausgeschaltet. Alle Prüfungen stehen unter {table:messages}.

* Eine Offline-Prüfung läuft, wenn Sie sie starten.
* Eine Online-Prüfung läuft, während Sie arbeiten.
* Eine Prüfung mit Verhinderung weist die falsche Eingabe ab.

## Vorgehensweise

<a id="create-report"></a>
### Auswertungen erzeugen

1. Wählen Sie {cmd:tools.reports}, dann **Neu…**.
2. Wählen Sie den **Auswertungsart** und die Struktur und Seite, an der sie beginnt.
3. Setzen Sie bei Bedarf einen **Filter**, die **Sortierung** und das **Formular**.
4. Klicken Sie auf **Erzeugen**. **Auf Seite platzieren** bettet die Auswertung stattdessen in eine offene Seite ein. **Als Vorlage speichern** behält die Eingaben.

Der Dialog listet alle Auswertungen mit ihren Seiten auf. **Aktualisieren** und **Löschen** wirken auf die gewählte. **Einfrieren** lässt eine Auswertung, wie sie ist, zum Beispiel für eine freigegebene Revision.

{cmd:tools.project_reports} aktualisiert alles auf einmal.

<a id="report-settings"></a>
### Formulare für die Auswertungen wählen

Im Dialog **Auswertungen** legt **Ausgabe auf Seiten…** je Auswertungsart das Formular, die Seitennamen und die Einordnung in die Struktur der Betriebsmittel fest. Das Formular wird in das Projekt kopiert. **Auswertungseinstellungen…** enthält die Optionen für alle Auswertungen.

**Auswertungsprojekt erzeugen…** schreibt die Auswertungen der Vorlagen in ein eigenes Projekt. **Auswertungsprojekt überschreiben…** schreibt sie in ein bestehendes, nachdem Sie es bestätigt haben: Der gesamte Inhalt dieses Projekts wird ersetzt.

<a id="check"></a>
### Ein Projekt prüfen

1. Wählen Sie {cmd:tools.check}.
2. Wählen Sie das **Prüfschema**. **…** bearbeitet die [Schemata](glossary.md#scheme): Kategorie, Art der Prüfung und Filter je Meldung.
3. Haken Sie **Auf gesamtes Projekt anwenden** an, oder lassen Sie es für die gewählten Seiten weg. Klicken Sie auf **Prüfen**.
4. {cmd:tools.messages} listet die Ergebnisse auf. Ein Doppelklick auf eine Meldung führt zu ihrer Stelle. **Hilfe** im Kontextmenü öffnet die Erklärung der Meldung.
5. Beheben Sie die Ursache und prüfen Sie erneut. Ist eine Meldung in Ordnung, haken Sie **Erledigt** an.

**Filter…** beschränkt die Liste auf Fehler, Warnungen oder Hinweise. **Auswahl** zeigt nur Meldungen der gewählten Objekte.

<a id="labeling"></a>
### Listen für Beschriftungsdrucker und Maschinen schreiben

{cmd:tools.labeling} schreibt Projektdaten in eine Datei: Text, CSV, Excel oder XML.

1. Wählen Sie **Neu…** und den **Auswertungsart**, zum Beispiel Klemmen oder Kabel.
2. Wählen Sie im Register **Beschriftung** die Eigenschaften jedes Eintrags und ihr Format. **Kopfzeile** und **Fußzeile** sind möglich, aber nicht nötig.
3. Legen Sie Dateiname und Sprache in den Registern für Datei und Einstellungen fest.
4. Klicken Sie auf **Export**.

Ein Etikett kann für jedes Stück stehen: Eine Einstellung wiederholt Einträge, zum Beispiel zweimal je Verbindung für beide Drahtenden.

## Referenz

<a id="report-types"></a>
### Häufige Auswertungsarten

| Auswertungsart | Zeigt |
|---|---|
| **Stückliste** | eine Zeile je Betriebsmittel und Artikel |
| **Summarische Stückliste** | eine Zeile je Artikel mit der Gesamtmenge |
| **Klemmenplan** | die Ziele jeder Klemme, intern und extern |
| **Kabelplan** | die Adern jedes Kabels mit Quelle und Ziel |
| **Kabelübersicht** | eine Zeile je Kabel |
| **Verbindungsliste** | alle Verbindungen mit Farbe, Querschnitt und Länge |
| **Betriebsmittelverzeichnis** | alle Betriebsmittel |
| **SPS-Diagramm** | die Kanäle einer Karte und was daran verdrahtet ist |
| **Inhaltsverzeichnis** | alle Seiten |
| **Titelblatt / Deckblatt** | die erste Seite |

<a id="report-page"></a>
### Auf einer Auswertungsseite arbeiten

Ein Doppelklick auf einen Wert ändert die Daten des Betriebsmittels selbst. Strg und Klick springt zum Betriebsmittel im Schaltplan.
