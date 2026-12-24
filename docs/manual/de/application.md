# Programmfenster, Einstellungen und Hilfe

Das Programmfenster hat ein Menüband mit den Befehlen, Fenster, die Sie rund um den grafischen Editor andocken können, und eine Statusleiste. Dieses Kapitel erklärt sie, zeigt, wie Sie sie an Ihre Arbeit anpassen, und wie Sie dieses Handbuch benutzen.

## Grundlagen

<a id="window"></a>
### Das Programmfenster

* Das Menüband zeigt die Befehle auf Registerkarten. Registerkarten, die eine offene Seite brauchen, etwa zum Einfügen, Bearbeiten und Ansehen, erscheinen, sobald eine Seite offen ist.
* **Befehl suchen** rechts oben findet einen Befehl über seinen Namen. Das erreicht auch Befehle, die keinen Platz im Menüband haben oder die ein schmales Fenster abschneidet.
* Die Pfeile links oben gehen durch Ansichten und Seiten zurück und vor, daneben stehen Rückgängig und Wiederholen.
* **Datei** öffnet die Projekt- und Programmbefehle als ganze Seite. Escape kehrt zum Projekt zurück.
* Der grafische Editor zeigt offene Seiten als Registerkarten. Die Fenster darum herum listen und bearbeiten die Daten des Projekts.
* Die Statusleiste unter dem Editor zeigt den laufenden Befehl und was er erwartet, die Position des Cursors, das Raster und die Fangarten. Ein Klick auf einen Eintrag schaltet ihn um. Ein # dort heißt, dass das Projekt veraltete Verbindungen hat, *, dass die offene Seite oder der offene Bauraum welche hat, und ~, dass die Verlegung in einem Bauraum veraltet ist. Ein + heißt, dass **Erweitertes Protokoll** eingeschaltet ist: Es zeichnet jeden Befehl auf, um einen Fehler zu finden; ein Klick beendet es.
* Die Zeile am unteren Fensterrand meldet, was der letzte Befehl getan hat.

Jede Änderung wird sofort gespeichert. Es gibt keinen Befehl zum Speichern, und Rückgängig wirkt auch noch, nachdem Sie das Projekt geschlossen und wieder geöffnet haben.

<a id="view"></a>
### Sich auf einer Seite bewegen

| Eingabe | Wirkung |
|---|---|
| Mausrad | blättert; mit Umschalt seitlich |
| Strg und Mausrad | zoomt um den Cursor |
| Ziehen mit der mittleren oder rechten Maustaste | verschiebt die Seite |
| {cmd:view.zoom_page} | passt die Seite in das Fenster ein |
| {cmd:view.zoom_window} | zeigt einen Bereich, den Sie mit zwei Ecken angeben |
| Escape | beendet den laufenden Befehl |

Eine Einstellung vertauscht Blättern und Zoomen für alle, die das von CAD-Programmen gewohnt sind.

Die Position in der Statusleiste zählt Rasterschritte von der linken oberen Ecke der Seite (RX nach rechts, RY nach unten). Ein Klick darauf zeigt stattdessen Millimeter.

<a id="panels"></a>
### Fenster und Arbeitsbereiche

Ziehen Sie ein Fenster an seinem Reiter, um es anderswo anzudocken, oder legen Sie es als Flyout an den Rand, das sich öffnet, wenn Sie auf seinen Reiter zeigen. Das Menü links neben den Reitern löst ein Fenster vom Programmfenster. Ein [Arbeitsbereich](glossary.md#workspace) speichert diese Anordnung unter einem Namen.

{cmd:view.workspaces} speichert die aktuelle Anordnung und wendet Arbeitsbereiche an, kopiert, benennt um, exportiert und importiert sie. {cmd:view.reset_layout} stellt die ausgelieferte Anordnung wieder her.

<a id="properties-panel"></a>
### Eigenschaftenfenster

Es zeigt die Eigenschaften der Auswahl und bearbeitet sie an Ort und Stelle. Sind mehrere Objekte ausgewählt, gilt ein eingegebener Wert für alle.

* **Alle** zeigt jede Eigenschaft, **Gefüllte** die mit einem Wert, **Schema** die der gewählten Konfiguration.
* **Suchen** schränkt die Liste über den Namen ein.
* Werte in Grau pflegt das Programm; sie lassen sich nicht bearbeiten.
* Ein Klick mit der rechten Maustaste auf den Namen einer Eigenschaft bietet **Eigenschaften kopieren** und **Eigenschaften / Werte einfügen** an: Damit übernehmen Sie Eigenschaften von einem Objekt in ein anderes, in jeder Eigenschaftentabelle.

**Konfigurieren…** öffnet die Konfigurationen: benannte Listen von Eigenschaften, für Sie selbst oder für das Projekt. Die ausgelieferte lässt sich nicht ändern, kopieren Sie sie zuerst. {cmd:tools.property_arrangements} verwaltet, wo Symbole ihre Eigenschaften auf der Seite zeigen.

## Vorgehensweise

<a id="use-help"></a>
### Dieses Handbuch benutzen

1. Drücken Sie F1 in einem Dialog oder nach einem Klick in ein Fenster. Das Handbuch öffnet sich beim passenden Thema. {cmd:help.manual} öffnet es dort, wo Sie es verlassen haben.
2. Geben Sie im Suchfeld etwas ein. Ein Wortteil genügt, und kleine Tippfehler werden verziehen. Alle Wörter müssen vorkommen, `"Wörter in Anführungszeichen"` müssen zusammenstehen, und `-Wort` schließt ein Wort aus.
3. Wählen Sie unter dem Feld einen Vorschlag, um das Wort zu ergänzen.
4. Wählen Sie neben dem Feld, worin gesucht wird: im ganzen Handbuch, in einem seiner Teile oder in einem Kapitel. Die Vorschläge richten sich danach.
5. Mit der Sprachschaltfläche sehen Sie dasselbe Thema in der anderen Sprache.
6. Mit der Kopierschaltfläche kopieren Sie die Adresse des Themas. Fügen Sie eine Adresse in das Suchfeld ein, um das Thema zu öffnen.

Unterstrichene Begriffe erklärt das [Glossar](glossary.md). Ein Klick zeigt die Bedeutung in einem kleinen Fenster neben dem Text.

<a id="customize"></a>
### Das Menüband anpassen

1. Wählen Sie {cmd:view.customize_ribbon}.
2. Unter **Schnellzugriff** wählen Sie die Befehle links oben, unter **Menüband** die Registerkarten, Gruppen und Befehle.
3. **Neue Registerkarte** und **Neue Befehlsgruppe** fügen eigene hinzu. Befehle lassen sich nur in eigene Gruppen aufnehmen.
4. **Bearbeiten…** ändert den angezeigten Namen, das Bild, den Tooltip und die Befehlszeile eines Befehls. Eine Befehlszeile führt eine Aktion mit festen Parametern aus.
5. **Zurücksetzen…** kehrt zum ausgelieferten Menüband zurück. **Menüband exportieren…** und **Menüband importieren…** tragen ein Menüband an einen anderen Arbeitsplatz.

<a id="shortcuts"></a>
### Tastaturkürzel zuweisen

1. Wählen Sie {cmd:settings.keys}.
2. Suchen Sie den Befehl, klicken Sie auf **Tastenkürzel aufnehmen** und drücken Sie die Tasten.
3. Für ein Kürzel aus zwei Tasten nacheinander klicken Sie auf **Zweite Taste hinzufügen** und drücken Sie sie. Die erste Taste wartet dann auf die zweite; Esc oder ein Klick beendet das Warten.
4. Gehören die Tasten einem anderen Befehl, nimmt **Trotzdem zuweisen** sie ihm weg, und **Beide behalten** lässt sie beiden. Das ist nützlich, wenn die Befehle nie gleichzeitig gelten.

Die aktuelle Belegung steht unter {table:shortcuts}.

<a id="mouse3d"></a>
### Eine 3D-Maus verwenden

Eine 3D-Maus ist ein Knopf, den Sie drücken und drehen, um die Ansicht zu bewegen. Das Programm liest sie unter Linux und macOS über den freien Treiber spacenavd, der installiert sein und laufen muss. Für Windows gibt es keinen solchen Treiber.

1. Setzen Sie den Mauszeiger über eine 3D-Ansicht, eine Seite oder eine Zeichnung. Diese Ansicht folgt dem Knopf, auch wenn der Zeiger danach zu einem Befehl geht.
2. Drücken Sie den Knopf zur Seite, nach oben oder nach unten, um den Inhalt zu verschieben, und von sich weg oder zu sich hin, um zu zoomen.
3. Drehen Sie den Knopf, um eine 3D-Ansicht zu drehen. Sie dreht sich um die Mitte der ausgewählten Objekte oder, wenn keines ausgewählt ist, aller Objekte. Ein schwarzer Punkt zeigt diese Stelle; **Drehpunkt einer 3D-Maus anzeigen** in den Einstellungen schaltet ihn ab.

Um einer Taste einen Befehl zu geben, wählen Sie {cmd:settings.keys}, suchen Sie den Befehl, klicken Sie auf **Tastenkürzel aufnehmen** und drücken Sie die Taste. Jeder Befehl, der ein Kürzel haben kann, kann eine Taste haben. Geschwindigkeit und vertauschte Richtungen stellen Sie im Treiber ein.

<a id="settings"></a>
### Einstellungen ändern

1. Wählen Sie {cmd:settings.open}.
2. Geben Sie unter **Suchen** einen Teil des Namens ein, oder öffnen Sie eine Seite im Baum.
3. Ändern Sie den Wert. Er gilt sofort.
4. **Standardwerte wiederherstellen** setzt die Seite zurück.

Um Einstellungen auf einen anderen Rechner mitzunehmen, klicken Sie mit der rechten Maustaste auf eine Seite oder eine Gruppe im Baum und wählen **Exportieren…**. **Importieren…** liest sie dort ein. **Weitere Einstellungsbereiche** nimmt dazu, was keine Seite hat, etwa Tastenkürzel, das Menüband oder Favoriten. **Zieldatei erweitern** ergänzt eine vorhandene Datei, und **Alles exportieren** nimmt jede Seite.

Um einzelne Einstellungen mitzunehmen, schalten Sie **Einstellungen zum Exportieren auswählen** ein, haken Sie sie auf ihren Seiten an und klicken Sie auf **Ausgewählte exportieren…**. Ein ⚠ kennzeichnet eine Einstellung, die auf einem anderen Rechner falsch sein kann, etwa einen Ordner. **Einstellungen zum Importieren auswählen…** zeigt den Inhalt einer Datei neben Ihren eigenen Werten; übernommen wird nur, was Sie dort anhaken. **Ersetzte Werte zuerst sichern** schreibt Ihre eigenen Werte vorher in eine Datei.

Einstellungen haben vier Ebenen: Firma, Arbeitsplatz, Benutzer und Projekt. Was die Startdatei setzt, lässt sich nur lesen. Alle Einstellungen stehen unter {table:settings}.

Nach einer Aktualisierung fragt das Programm, ob es die Einstellungen der früheren Version behalten soll, getrennt für Benutzer, Arbeitsplatz und Firma. Was Sie nicht behalten, wird zurückgesetzt.

<a id="filter"></a>
### Eine Liste oder einen Navigator filtern

Navigatoren und Auswahldialoge haben eine Zeile **Filter**. Sie schaltet einen gespeicherten Filter ein und aus; die Schaltfläche daneben bearbeitet die Filter.

1. Klicken Sie neben dem Filter auf die Schaltfläche mit den Punkten. Der Dialog zum Filtern öffnet sich.
2. Legen Sie einen Filter an und geben Sie ihm einen Namen unter **Name**.
3. **Kriterium hinzufügen** fügt eine Zeile hinzu: ein **Kriterium** wie das [Betriebsmittelkennzeichen](glossary.md#device-tag) oder eine Eigenschaft, einen **Operator** und einen **Wert**. **Werte im Projekt** bietet an, was vorkommt.
4. **ODER hinzufügen** und **(...) hinzufügen** verknüpfen Zeilen. Ohne sie muss jede Zeile zutreffen. **Negiert** kehrt eine Zeile um.
5. Haken Sie **Schnelleingabe** für einen Wert an, den Sie oft ändern: Er steht dann neben dem Filter, ohne dass Sie den Dialog öffnen.
6. **Anwenden** zeigt die Wirkung, **OK** behält sie.

Filter gehören Ihnen oder dem Projekt; dann hat sie jeder, der es öffnet. **Deaktivieren** zeigt wieder alles.

Für [Strukturkennzeichen](glossary.md#structure-identifier) öffnet sich eine Auswahl mit Baum und Liste, in der Sie die gewünschten Kennzeichen angeben.

<a id="undo"></a>
### Mehrere Schritte zurücknehmen

{cmd:edit.undo} und {cmd:edit.redo} gehen einen Schritt. {cmd:edit.history} listet die Schritte auf: Ein Klick geht zu diesem Schritt zurück. Arbeiten mehrere in einem Projekt, wird ein Schritt nicht zurückgenommen, wenn danach jemand anders dasselbe Objekt geändert hat.

{cmd:help.last_action} zeigt den letzten Befehl als Befehlszeile mit seinen Parametern, zum Kopieren in ein Skript oder eine Schaltfläche des Menübands.

<a id="messages"></a>
### Wenn etwas nicht funktioniert

* {cmd:view.system_messages} listet interne Probleme dieser Sitzung auf. **CSV exportieren…** schreibt sie in eine Datei.
* Die Prüfung der Umgebung erscheint beim Start, wenn dem Rechner etwas fehlt: Sie nennt, was gefunden wurde, was nötig ist und wie es sich beheben lässt. Nach einer Warnung können Sie fortfahren, nach einem Fehler nur beenden.
* {cmd:help.about} zeigt die Version. Unter **Datei** und dann **Hilfe** stehen auch der Ordner der Einstellungen und der Projekte.
* {cmd:InformationPortal} öffnet die Internetseite, die Ihre Firma dafür in den Einstellungen eingetragen hat. Ohne Adresse sagt das Programm das.

<a id="crash"></a>
### Nach einem unerwarteten Programmende

Änderungen an Projekten werden sofort gespeichert, deshalb geht wenig oder nichts verloren. Beim nächsten Start sagt das Programm, dass es abgebrochen ist, und nennt den Absturzbericht.

* **Projekt wieder öffnen** öffnet das Projekt, das offen war.
* **Problembericht packen** schreibt neben den Bericht ein Archiv, das Sie dem Support schicken können. Von selbst wird nichts gesendet.

<a id="problem-report"></a>
### Ein Problem melden

**Problembericht…** im Bibliothekskatalog des Konfigurators sammelt, was der Support braucht.

1. Beschreiben Sie, was Sie getan haben und was schiefging, und wählen Sie eine **Priorität**.
2. Haken Sie an, was mitgeht: **Das ganze Modell**, die Dateien, die es benutzt, **Plug-ins** und **Aufgezeichnete Datenbankabfragen**.
3. **Speichern** schreibt das Archiv. **Speichern und Mail schreiben** öffnet dazu eine Mail an den Support: Hängen Sie das Archiv daran an.

Öffnen Sie das Archiv vorher, wenn Sie etwas herausnehmen möchten.

<a id="updates"></a>
### Eine neue Version oder ein Add-on holen

1. Wählen Sie {cmd:UpdatesOpen}.
2. **Jetzt prüfen** liest die Liste der Versionen.
3. **Herunterladen** holt eine Datei, **Öffnen** startet sie.

**Frühere Versionen** listet auf, was es vorher gab. **Add-ons** schaltet die optionalen Funktionen und installiert Add-ons; hat eines eine Lizenz, klicken Sie vorher auf **Übernehmen**. **Kompatibilität** zeigt die Betriebssysteme und anderen Programme, mit denen diese Version getestet ist.

<a id="seats"></a>
### Ein Modulbündel wählen

Jedes Modul des Programms steht allen zur Verfügung. Nur wenn Ihre Firma einen *Platzserver* betreibt oder eine Modulrichtlinie neben das Programm gelegt hat, gibt es Grenzen: Befehle von Modulen, die Sie nicht haben, fehlen, und Daten daraus können Sie nur ansehen.

1. Beim ersten Start mit einem Platzserver öffnet sich das Fenster **Plätze**. {cmd:tools.seats} öffnet es jederzeit, ebenso die gedrückte Umschalttaste beim Start des Programms.
2. Wählen Sie eines der **Bündel für Sie**. Ist ein Bündel anderswo in Gebrauch oder Ihnen nicht erlaubt, steht das dabei.
3. Haken Sie bei Bedarf **Immer dieses Bündel verwenden, ohne zu fragen** an und klicken Sie auf **Mit diesem Bündel starten**.

Fehlt ein Modul, wählen Sie es unter **Module anfragen** und klicken Sie auf **Anfrage senden**. Die Administration des Platzservers sieht es.

Antwortet der Server längere Zeit nicht, öffnet sich das Fenster von selbst und bleibt, bis es wieder einen Platz gibt. Ihre Arbeit ist gespeichert.

<a id="borrow-seat"></a>
### Ohne den Platzserver arbeiten

Ein ausgeliehener Platz gilt ohne Verbindung bis zum Ende seiner Frist, zum Beispiel auf einer Baustelle.

* Mit Verbindung: Wählen Sie das Bündel und die Tage und klicken Sie auf **Ausleihen**.
* Ohne Verbindung: Öffnen Sie **Ohne Verbindung ausleihen** und klicken Sie auf **Anforderungsdatei schreiben…**. Schicken Sie die Datei der Administration und laden Sie die Datei, die Sie zurückbekommen, mit **Bestätigungsdatei laden…**. Sie gilt einmal und nur auf diesem Rechner.

**Ab heute verlängern** beginnt die Frist neu, **Platz zurückgeben** beendet sie. Beides braucht eine Verbindung. In einer Remotedesktop-Sitzung können Sie nicht ausleihen.

<a id="seat-administration"></a>
### Einen Platzserver verwalten

{cmd:tools.seat_administration} ist für Administratoren. Geben Sie die Adresse des Servers und sein Kennwort ein.

1. **Modulbündel**: Klicken Sie auf **Neues Bündel…**, wählen Sie rechts Module aus und fügen Sie sie hinzu. Ein statisches Bündel hält seine Module frei, ein variables nimmt sie, wenn es gestartet wird.
2. **Rechteverwaltung**: Wählen Sie, wer jedes Bündel verwenden und ausleihen darf. Wem ein Eintrag es nicht erlaubt, der darf es nicht, was immer ein anderer erlaubt.
3. **Anwenden** behält Ihre Änderungen. Sie gelten erst nach **Dienst aktualisieren**.

**Anforderungsdatei bestätigen…** antwortet denen, die ohne Verbindung ausleihen. {cmd:tools.seat_monitor} zeigt, wer gerade was verwendet, und **Bericht erstellen…** schreibt die Nutzung eines Zeitraums in eine Datei. Wie man den Server, einen Ersatzserver und die Ports einrichtet, steht in `docs/seat-server.md` im Quelltext des Programms.

<a id="exit"></a>
### Das Programm beenden

{cmd:app.exit} schließt das Programm. Projekte müssen nicht gespeichert werden. Beim nächsten Start öffnet das Programm die Projekte und die Seite, die offen waren, wenn die Einstellungen das nicht abschalten.

## Referenz

<a id="tables"></a>
### Tabellen

Alle Tabellen verhalten sich gleich. Die Befehle stehen im Kontextmenü der Spaltenköpfe:

* ein Doppelklick auf einen Spaltenkopf sortiert aufsteigend, dann absteigend, dann wieder in der ursprünglichen Reihenfolge;
* Ziehen am Rand eines Kopfes ändert die Breite, ein Doppelklick auf den Rand passt sie dem Inhalt an;
* **Darstellung konfigurieren…** wählt die Spalten;
* **Fenster fixieren** lässt die Zeilen über der ausgewählten stehen, während der Rest blättert;
* **Zeile anpassen…** stellt Zeilenhöhe und Fettschrift ein;
* Strg und das Mausrad ändern die Schriftgröße.

Das Programm merkt sich das für jede Tabelle.

Felder mit mehreren Zeilen nehmen Strg+Eingabe für eine neue Zeile, weil Eingabe den Dialog bestätigt.

<a id="start"></a>
### Startoptionen

Optionen in der Startdatei neben dem Programm, oder in der mit `-startup DATEI` genannten, liest das Programm vor allem anderen. Eine Option steht in einer Zeile, ihr Wert in der nächsten.

| Option | Wirkung |
|---|---|
| `-data ORDNER` | der Arbeitsordner: wo Projekte und [Stammdaten](glossary.md#master-data) liegen |
| `-configuration ORDNER` | der Ordner der Einstellungen |
| `-nl de` | die Sprache der Oberfläche |
| `-showlocation NAME` | zeigt den Arbeitsordner und einen Namen im Fenstertitel |
| `-consoleLog` | schreibt Systemmeldungen auch in die Konsole |

In der Befehlszeile können Sie außerdem eine Projektdatei zum Öffnen und eine Aktion nennen: `seized-schematic projekt.ssch export /TYPE:PDFPROJECTSCHEME /EXPORTFILE:aus.pdf`.

<a id="installation"></a>
### Arten der Installation

Dasselbe Programm bedient alle Arten; nur die Optionen unterscheiden sich.

* Einzelplatz: Programm, Einstellungen und Projekte auf einem Rechner.
* Gemeinsam: Programm und Daten auf einer Freigabe; jeder Arbeitsplatz hat eine eigene Startdatei, die einen lokalen Ordner für die Einstellungen nennt.
* Jobserver und Arbeitsprozesse: `seized-schematic-cli` führt Jobs ohne Fenster aus. Siehe [den Jobserver](automation.md#jobs).

Wer nur in die mit `-configuration` und `-data` genannten Ordner schreiben darf, kann das Programm benutzen.
