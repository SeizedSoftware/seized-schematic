# Automatisierung

Alles, was das Programm tut, ist ein Befehl mit Namen und Parametern. Sie können Befehle verketten, sie von der Kommandozeile starten, Skripte schreiben und sie von einem Server ausführen lassen.

## Grundlagen

<a id="commands"></a>
### Befehle und Parameter

Jede Schaltfläche führt einen Befehl aus. {table:commands} listet alle auf. {cmd:help.last_action} zeigt den letzten mit seinen Parametern zum Kopieren.

Auf der Kommandozeile folgt der Befehl dem Projekt, und jeder Parameter beginnt mit einem Schrägstrich:

```
seized-schematic project.ssch export /TYPE:PDFPROJECTSCHEME /EXPORTFILE:out.pdf
```

`seized-schematic-cli` macht dasselbe ohne Fenster, für Server und geplante Aufgaben.

<a id="which-tool"></a>
### Welches Werkzeug wofür

| Werkzeug | Verwendung |
|---|---|
| [Automatisierte Abläufe](#processing) | dieselben Befehle nacheinander, ohne Programmieren |
| [Skripte](#scripts) | Bedingungen, Schleifen, eigene Befehle und Menüpunkte |
| [Plug-ins](#plugins) | große, übersetzte Erweiterungen |
| [Job-Server](#jobs) | Arbeit, die andere anfordern, auf einem anderen Rechner |
| [Fernzugriff](#remote) | eigene Programme, die hier Befehle ausführen |
| [KI-Agenten](agents.md) | Aufgaben in normaler Sprache |

## Vorgehensweise

<a id="processing"></a>
### Mehrere Befehle in einem Zug ausführen

1. Wählen Sie {cmd:tools.automation_settings} und geben Sie einen **Name** ein.
2. Wählen Sie Befehle unter **Verfügbare Aktionen** und fügen Sie sie hinzu. **Einstellungen…** legt ihre Parameter fest. Bringen Sie sie in die richtige Reihenfolge.
3. Speichern Sie das [Schema](glossary.md#scheme) mit **Speichern**.
4. {cmd:tools.automation_run} führt es im offenen Projekt aus oder in mehreren Projekten nacheinander.

Ein Beispiel für eine Freigabe: Auswertungen aktualisieren, Prüfung ausführen, PDF ausgeben, Projekt sichern.

<a id="scripts"></a>
### Skripte schreiben und ausführen

Ein Skript ist eine Textdatei in der Sprache Rhai mit der Endung `.rhai`. Dieses gibt das Projekt als PDF aus:

```
/// @start
fn main(file) {
    execute("project.export_pdf", #{ file: file, entire: "1" });
}
```

* {cmd:script.run} führt ein Skript einmal aus.
* {cmd:script.load} behält es geladen, auch nach einem Neustart. Seine mit `@action` gekennzeichneten Funktionen werden Befehle, die mit `@menu` Menüpunkte, die mit `@event` laufen beim Start oder Beenden.
* {cmd:script.scripts} listet die geladenen Skripte auf.

Die Datei `docs/scripting.md` im Quelltext des Programms beschreibt alle Funktionen.

<a id="plugins"></a>
### Plug-ins verwenden

{cmd:plugin.manage} lädt und entlädt Plug-ins. Ein Plug-in ist eine WebAssembly-Datei (`.wasm`). Es erreicht das Projekt nur über die Funktionen, die das Programm ihm anbietet.

<a id="part-request"></a>
### Artikel für ein Skript auswählen

Ein Skript oder ein anderes Programm kann Sie bitten, Artikel auszuwählen. Der Dialog zeigt die Artikeldatenbank: Wählen Sie einen Artikel, oder mehrere, wenn das Skript es erlaubt, und klicken Sie auf **OK**. Das Skript erhält Ihre Auswahl. **Abbrechen** sagt ihm, dass nichts gewählt wurde.

<a id="lists"></a>
### Betriebsmittel- und Verdrahtungslisten importieren

**Gerätedaten importieren** in {cmd:data.mounting_layout_3d_navigator} legt Betriebsmittel aus einer Tabelle an oder ändert sie, zum Beispiel aus einer Liste einer anderen Abteilung. **Verbindungsdaten importieren** tut dasselbe für Verbindungen.

1. Wählen Sie die Art der Datenquelle: eine Excel-Arbeitsmappe, eine Textdatei oder, für Betriebsmittel, eine IFC-Datei eines Gebäudemodells. **Datenquelle wählen** öffnet die Datei. Bei einer Arbeitsmappe wählen Sie unter **Tabelle** das Blatt.
2. Steht über den Spaltennamen ein Titel, geben Sie an, in welcher Zeile die Namen stehen und wie viele Zeilen über den Daten liegen.
3. **Bearbeiten…** öffnet die Feldzuordnung. Jede Zeile ordnet eine Spalte der Liste einer Eigenschaft zu. **Neu** nimmt die nächste Spalte ohne Eigenschaft auf. Schemata bewahren eine Zuordnung für die nächste Liste auf.
4. **Synchronisieren…** vergleicht die Liste mit dem Projekt. **Status** zeigt, welche Zeilen neu, geändert oder zusätzlich sind, also nur im Projekt stehen. Dunklere Zellen weichen ab: Zeigen Sie darauf, um den Wert im Projekt zu sehen. Wählen Sie für jede Zeile eine Aktion und klicken Sie auf **OK**.

Eine hervorgehobene Artikelnummer fehlt in der Artikeldatenbank. **Artikel zuordnen** sucht die fehlenden Artikel nach Bestellnummer und Typnummer, bei Drähten nach Farbe und Querschnitt. Mit der Schaltfläche neben einer Artikelnummer wählen Sie den Artikel selbst.

Die Klemmen einer Leiste haben ein gemeinsames Betriebsmittelkennzeichen. Ordnen Sie auch die Klemmenbezeichnung zu, bei mehrstöckigen Klemmen zudem die Ebene. Geben Sie bei einer Verdrahtungsliste an, wie die Liste die interne und die externe Seite einer Klemme nennt. Ein Draht, der ein Kabel nennt, wird eine Ader dieses Kabels.

<a id="jobs"></a>
### Einen Server arbeiten lassen

Ein Job-Server nimmt Aufträge an, zum Beispiel „erzeuge dieses Projekt mit diesen Werten“, und gibt sie an Worker weiter. Ein Worker ist ein Rechner mit Seized Schematic.

1. Den Server richtet Ihr Administrator ein. Tragen Sie seine Adresse in den Einstellungen ein.
2. {cmd:JobWorkerStart} macht diesen Rechner zum Worker. Solange er läuft, sind seine Einstellungen gesperrt. {cmd:JobWorkerStop} beendet ihn.
3. {cmd:JobServerOpen} zeigt Worker, Jobs und Protokolle des Servers in einem Fenster. {cmd:JobServerBrowser} öffnet dasselbe im Browser, für alle, die das Programm nicht haben.

Das Fenster fragt nach Ihrem **Token**, das Sie von Ihrem Administrator bekommen. Es wird vergessen, wenn das Programm geschlossen wird.

* **Worker** listet die Rechner und die Arten von Jobs, die jeder ausführen kann. Gelb heißt, dass ein Job auf zwei Workern verschieden beschrieben ist: Zeigen Sie auf den markierten Wert, um den erwarteten zu sehen. Rot heißt, dass die Beschreibung nicht brauchbar ist.
* **Jobs** ist die Warteschlange, die neuesten zuerst. **Höchste**, **Nächsthöhere** und **Niedrigste** verschieben einen wartenden Job. **Stoppen** beendet einen laufenden Job und reiht ihn wieder ein, **Abbrechen** beendet ihn endgültig. Klicken Sie auf den Namen eines Jobs, um seine Meldung, seine Dateien und Ihre eigene Notiz zu sehen.
* **Protokolle** zeigt, was der Server getan hat. Haken Sie die Arten von Meldungen an, die Sie sehen möchten. **Protokoll** neben einem Job zeigt nur diesen Job.

<a id="remote"></a>
### Dieses Programm von einem anderen steuern lassen

Mit dem Fernzugriff führen Ihre eigenen Programme, zum Beispiel ein ERP-System, Befehle im geöffneten Projekt aus.

1. Öffnen Sie in den Einstellungen die Seite **Fernzugriff** und schalten Sie **Fernzugriff erlauben** ein.
2. Programme, die Sie auf diesem Rechner starten, dürfen das Projekt jetzt bearbeiten. **Profil Ihrer eigenen Programme** legt fest, was sie dürfen. Die Profile sind die der [Agenten](agents.md#agent-rights).
3. Für jedes andere Programm geben Sie einen Namen ein und klicken auf **Token erzeugen**. Das Token wird einmal angezeigt. Tragen Sie es in das Programm ein, zusammen mit der Adresse aus der Statusleiste.

Jeder Aufruf ist ein Schritt in der Rückgängig-Liste. **Fernzugriff beenden** in der Statusleiste beendet ihn, bis Sie das Programm neu starten.

Lassen Sie **Schnittstelle** auf `127.0.0.1`. Mit einer anderen Adresse erreichen auch andere Rechner das Programm, und die Token gehen unverschlüsselt durch das Netzwerk.

## Referenz

<a id="script-tags"></a>
### Kennzeichnungen in Skripten

| Kennzeichnung | Bedeutung |
|---|---|
| `@start` | die Funktion, die {cmd:script.run} aufruft |
| `@action Name` | die Funktion wird ein Befehl |
| `@menu Text` | die Funktion wird ein Menüpunkt |
| `@event startup`, `@event shutdown` | läuft beim Start oder Beenden des Programms |
| `@register`, `@unregister` | läuft beim Laden oder Entladen des Skripts |
