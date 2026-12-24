# Symbole und Betriebsmittel

Ein Schaltplan besteht aus Symbolen. Jedes Symbol ist eine Funktion eines Betriebsmittels: eine Spule, ein Kontakt, ein Motor. Dieses Kapitel behandelt das Platzieren von Symbolen, Betriebsmittelkennzeichen und ihre Nummerierung, den Betriebsmittel-Navigator und das Planen von Betriebsmitteln vor dem Zeichnen.

## Grundlagen

<a id="device"></a>
### Betriebsmittel, Funktionen und Symbole

* Ein Betriebsmittel ist das, was Sie kaufen und montieren, zum Beispiel ein Schütz. Sein Name ist das [Betriebsmittelkennzeichen](glossary.md#device-tag), zum Beispiel `=M1+CAB-K1`.
* Ein Betriebsmittel hat Funktionen: Die Spule ist seine [Hauptfunktion](glossary.md#main-function), die Kontakte sind seine Nebenfunktionen. Die Hauptfunktion trägt die Artikel.
* Eine Funktion kann auf mehreren Seitenarten platziert sein: im allpoligen Schaltplan, in einer Übersicht, auf der Montageplatte. Ihre Daten gibt es einmal.
* Eine Funktion kann auch [unplatziert](glossary.md#unplaced) sein. Dann steht sie im Betriebsmittel-Navigator, aber noch auf keiner Seite.

Die [Funktionsdefinition](glossary.md#function-definition) sagt, was eine Funktion ist, zum Beispiel „Spule, 2 Anschlüsse“. Sie entscheidet, wie das Programm das Symbol behandelt. {cmd:master.function_definitions} zeigt alle.

<a id="cross-references"></a>
### Querverweise

Funktionen eines Betriebsmittels verweisen von selbst aufeinander. Unter einer Spule listet der Kontaktspiegel die Kontakte und ihre Stellen auf; ein Kontakt zeigt, wo seine Spule ist. Strg und Klick auf einen [Querverweis](glossary.md#cross-reference) springt dorthin. Das Format wählen die Projekteinstellungen.

<a id="numbering-basics"></a>
### Betriebsmittel nummerieren sich selbst

Wenn Sie ein Symbol platzieren, schlägt das Programm das nächste freie Kennzeichen vor: den Kennbuchstaben aus der Funktionsdefinition, etwa K für ein Schütz, und einen Zähler. Die [Nummerierungsformate](#numbering-formats) legen das Muster fest. Ein Fragezeichen im Kennzeichen, wie `-X?`, sagt, dass noch keines vergeben ist.

## Vorgehensweise

<a id="place-symbol"></a>
### Ein Symbol platzieren

1. Wählen Sie {cmd:insert.symbol}.
2. Wählen Sie die Bibliothek und das Symbol, oder tippen Sie in **Direkteingabe**. Die Vorschau zeigt die Varianten des Symbols, gedreht und gespiegelt.
3. Klicken Sie auf **OK** und dann auf die Position auf der Seite. Vor dem Klick gehen Sie mit Strg und einer Mausbewegung durch die Varianten.
4. Prüfen Sie die Eigenschaften und klicken Sie auf **OK**. Dasselbe Symbol steht für die nächste Position bereit. Escape beendet.

Die Projekteinstellungen entscheiden, welche [Symbolbibliotheken](libraries.md) angeboten werden.

<a id="component-properties"></a>
### Die Eigenschaften eines Bauteils bearbeiten

Doppelklicken Sie auf ein Bauteil. Die Register hängen davon ab, was es ist:

| Register | Inhalt |
|---|---|
| erstes Register, nach der Art benannt | Kennzeichen, Anschlussbezeichnungen, Funktionstext |
| **Darstellung** | die neben dem Symbol gezeigten Eigenschaften, ihre Lage, ihr Format und ihr jetziger Wert |
| **Symbol- / Funktionsdaten** | das Symbol, seine Variante und die Funktionsdefinition; **Logik…** zeigt, wie sich die Anschlüsse verhalten |
| **Artikel** | die [Artikel](parts.md#assign) des Betriebsmittels |

* **…** neben dem Kennzeichen zerlegt es in Struktur, Kennbuchstaben und Zähler.
* Ein neues Kennzeichen an der Hauptfunktion benennt alle Funktionen des Betriebsmittels um.
* **Eigenschaften hinzufügen…** unter der Tabelle bietet alle übrigen Eigenschaften an. Haken Sie die gewünschten an und geben Sie ihre Werte ein.
* Felder mit mehreren Einträgen, etwa die Anschlussbezeichnungen, nehmen einen Eintrag je Zeile.

<a id="insert-center"></a>
### Das Einfügezentrum verwenden

{cmd:insert.insert_center} öffnet ein Fenster mit allem, was eine Seite aufnehmen kann: Symbole, Betriebsmittel aus der Artikeldatenbank und [Makros](glossary.md#macro). Doppelklicken Sie auf einen Eintrag oder ziehen Sie ihn auf die Seite.

* **Zuletzt verwendet** enthält das zuletzt Verwendete, **Favoriten** das mit dem Stern Markierte.
* Schlagwörter gruppieren Symbole nach Ihren eigenen Begriffen. Vergeben Sie sie im Kontextmenü eines Symbols; {cmd:master.tags} verwaltet sie.
* **Suchen** sucht in allen Ordnern.
* Die Vorschau eines Betriebsmittels zeigt, was am Mauszeiger hängen wird: sein Makro oder die Symbole seiner Funktionsschablonen.
* **Einfügezentrum anpassen** blendet Ordner aus und begrenzt das Angebot je Seitenart.

<a id="boxes"></a>
### Geräte- und Strukturkästen zeichnen

* {cmd:insert.device_box} gibt sein Kennzeichen an alles darin weiter. Verwenden Sie ihn für Geräte ohne eigenes Symbol, mit Anschlüssen am Rand.
* {cmd:insert.structure_box} gibt allem darin eine Struktur, zum Beispiel einem Taster im Feld einen anderen Ort.
* {cmd:insert.locked_area}, {cmd:insert.macro_box} und {cmd:insert.plc_box} haben eigene Aufgaben: siehe [Schaltschrankaufbau](panel.md), [Makros](macros.md) und [SPS](plc.md).

Kästen können ineinander liegen. Es zählt der nächste Kasten um ein Bauteil.

<a id="device-navigator"></a>
### Im Betriebsmittel-Navigator arbeiten

{cmd:data.devices} zeigt jedes Betriebsmittel mit seinen Funktionen, platziert und unplatziert. Ein Doppelklick führt zur Funktion auf ihrer Seite.

* **Platzieren…** oder das Ziehen einer Funktion auf die Seite platziert sie. Ein aus einem Artikel erzeugtes Betriebsmittel platziert seine Funktionen nacheinander: N geht zur nächsten, die Leertaste beginnt wieder mit der ersten, Escape lässt den Rest unplatziert. Ein Gehäuseteil oder ein anderes mechanisches Betriebsmittel kommt stattdessen in den geöffneten Bauraum, alles zusammen.
* Hat ein Artikel des Betriebsmittels ein Makro, wird stattdessen das Makro platziert. Die Variante mit den meisten der gewählten Funktionen kommt zuerst. Drücken Sie vor dem Platzieren die Rücktaste, um ein anderes Makro oder **Einzelne Funktionen** zu wählen.
* Mit der Projekteinstellung **Makro beim Erzeugen von Geräten berücksichtigen** bekommt ein Betriebsmittel auch die Funktionen, die nur andere Varianten seines Makros enthalten. Sie bleiben unplatziert.
* **Umbenennen…** benennt ein Betriebsmittel mit allen Funktionen um.
* **Löschen** entfernt Funktionen aus dem Projekt. {cmd:edit.delete_placement} nimmt sie nur von der Seite und behält die Daten.
* **Gehe zu (Grafik)** und {cmd:edit.go_to_all_representations} finden eine Funktion auf allen Seiten.
* {cmd:data.exchange_devices} tauscht die Kennzeichen zweier Betriebsmittel.

<a id="new-functions"></a>
### Funktionen vor dem Zeichnen anlegen

1. Wählen Sie im Kontextmenü des Betriebsmittel-Navigators **Neue Funktionen…**.
2. Geben Sie **Vollständiges BKZ** ein und wählen Sie die **Funktionsdefinition**.
3. Für mehrere auf einmal geben Sie ein **Nummerierungsmuster** ein. `1-10` ergibt zehn Funktionen, `1a,1b` ergibt zwei.

Die Funktionen sind unplatziert. Ziehen Sie sie auf eine Seite, wenn Sie sie brauchen.

<a id="new-device"></a>
### Ein Betriebsmittel aus einem Artikel anlegen

* **Neues Gerät…** im Betriebsmittel-Navigator: Wählen Sie einen Artikel. Das Programm legt das Betriebsmittel mit allen Funktionen des Artikels an.
* {cmd:data.device_selection} geht den umgekehrten Weg: Es bietet die Artikel an, die zu den schon gezeichneten Funktionen passen. **Automatischer Filter aktiv** blendet unpassende aus.

<a id="device-list"></a>
### Mit einer Betriebsmittelliste planen

**Geräteliste…** im Betriebsmittel-Navigator enthält die Artikel, die Sie einsetzen wollen, mit der erlaubten und der schon verwendeten Anzahl.

1. Fügen Sie Artikel mit **Neu** und **Artikel hinzufügen…** hinzu, oder lesen Sie eine Liste mit **Importieren…** ein.
2. **Gerät einfügen** platziert eines. **Zuweisen** gibt den Artikel dem gewählten Betriebsmittel.

<a id="function-texts"></a>
### Allen Funktionen eines Betriebsmittels denselben Text geben

{cmd:data.sync_function_texts} listet die Funktionen eines Betriebsmittels mit ihren Funktionstexten auf. Wählen Sie einen Text und übertragen Sie ihn auf alle. {cmd:data.sync_device} macht dasselbe mit den übrigen Eigenschaften des Betriebsmittels.

<a id="number-devices"></a>
### Betriebsmittel neu nummerieren

1. Wählen Sie Betriebsmittel oder Seiten, oder nichts für das ganze Projekt, und dann {cmd:tools.numbering}.
2. Wählen Sie das **Format**, den Startwert und die Schrittweite je Kennbuchstabe.
3. Haken Sie **Vorschau des Ergebnisses** an, klicken Sie auf **OK** und prüfen Sie die alten und neuen Kennzeichen. Ein neues Kennzeichen lässt sich in der Tabelle noch ändern.
4. Klicken Sie auf **Anwenden**.

<a id="numbering-formats"></a>
### Einrichten, wie Betriebsmittel nummeriert werden

* {cmd:tools.numbering_formats}: je Gruppe von Betriebsmitteln, ob neue nummeriert werden und wie das Kennzeichen aufgebaut ist, zum Beispiel aus Seite, Kennbuchstabe und Spalte: `-1K3`.
* {cmd:tools.identifiers}: welche Buchstaben eine Funktionsdefinition bekommt. Der erste ist der Standard.
* {cmd:tools.identifier_subclasses}: feinere Klassen mit einer Beschreibung, wie IEC 81346-2 sie kennt. Im Feld für das Kennzeichen bietet **Unterklasse auswählen…** sie an.

<a id="syntax-check"></a>
### Kennzeichen mit falscher Syntax korrigieren

Die Projekteinstellungen können eine Syntax für Kennzeichen verlangen. Wenn eine Eingabe dagegen verstößt, markiert das Programm die falschen Zeichen. Mit **Abbrechen** korrigieren Sie sie, **Ignorieren** lässt sie, wie sie sind.

<a id="designations"></a>
### Anschlussbezeichnungen einrichten

{cmd:tools.designation_sets} enthält je Funktionsdefinition die Bezeichnungen, die neue Funktionen angeboten bekommen, zum Beispiel `13;14` und `23;24` für Kontakte. Jede Zeile ist ein Satz. Ein zugewiesener Artikel bringt seine eigenen Bezeichnungen mit.

<a id="block-formats"></a>
### Mehrere Eigenschaften in einem Text zeigen

Eine Blockeigenschaft fügt mehrere Eigenschaften zu einem Text neben dem Symbol zusammen. Der Dialog **Format** baut sie auf:

1. Wählen Sie links ein Element und fügen Sie es hinzu: eine Eigenschaft des Betriebsmittels, seiner Seite, seines Projekts, ein Trennzeichen oder einen Zeilenumbruch.
2. Stellen Sie seine Optionen ein, zum Beispiel die Mindestzahl der Stellen und wann es ausgeblendet wird.
3. Prüfen Sie die **Vorschau**.

**Ersatztext** zeigt für einen Wert andere Wörter, zum Beispiel „Ja“ für 1.

## Referenz

<a id="go-to"></a>
### Von Funktion zu Funktion gehen

| Befehl | Führt zu |
|---|---|
| {cmd:edit.go_to_counterpiece} | der Hauptfunktion oder dem Partner einer [Unterbrechungsstelle](glossary.md#interruption-point) |
| {cmd:edit.go_to_cross_referenced} | den Funktionen in den Querverweisen |
| {cmd:edit.go_to_all_representations} | jeder Stelle, an der das Betriebsmittel gezeigt wird, auch in den Bauräumen |
| {cmd:edit.go_to_part_assemblies} | den Auswertungen, die die Artikel des Betriebsmittels nennen |
