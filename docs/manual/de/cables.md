# Klemmen, Stecker und Kabel

Dieses Kapitel behandelt Klemmenleisten, Stecker mit ihren Kontakten und Kabel: wie Sie sie zeichnen, nummerieren und Artikel dafür wählen.

## Grundlagen

<a id="strips"></a>
### Klemmen und Leisten

Alle Klemmen mit demselben [Betriebsmittelkennzeichen](glossary.md#device-tag) bilden eine Leiste. Eine Klemme hat eine Bezeichnung, etwa 1 oder PE, und eine interne und eine externe Seite. Die Reihenfolge in der Leiste kommt aus dem Editor, nicht aus der Lage im Schaltplan.

Die Daten der Leiste selbst, etwa ihr Text und ihre Artikel, stehen an einer Klemmenleistendefinition. {cmd:insert.terminal_strip_definition} platziert eine.

<a id="cables"></a>
### Kabel

Ein Kabel entsteht durch seine Definitionslinie: Jede Verbindung, die die Linie kreuzt, ist eine Ader des Kabels. Ohne Typ hat das Kabel so viele Adern, wie Sie zeichnen. Mit einem Artikel aus der Artikeldatenbank bekommen die Adern ihre Farben oder Nummern vom Artikel.

## Vorgehensweise

<a id="place-terminals"></a>
### Klemmen platzieren

{cmd:insert.terminal} platziert Klemmen. Eine neben einer Klemme platzierte gehört zu deren Leiste und nimmt die nächste Bezeichnung. {cmd:insert.distributed_terminal} zeigt dieselbe Klemme an mehreren Stellen, zum Beispiel an jedem Verbraucher, der auf sie verdrahtet ist.

<a id="edit-strip"></a>
### Eine Klemmenleiste bearbeiten

1. {cmd:data.terminal_strips} listet die Leisten auf. Wählen Sie eine und dann {cmd:edit.terminal_strip}.
2. Die Tabelle zeigt jede Klemme mit Zielen, Kabeln und Brücken. Verschieben Sie Zeilen, um die Reihenfolge zu ändern.
3. Fügen Sie Endplatten, Schilder und anderes Zubehör hinzu, soweit die Artikel es nennen.
4. Klicken Sie auf **OK**.

* Steckbrücken erscheinen von selbst zwischen benachbarten Klemmen eines [Potenzials](glossary.md#potential). Sie können manuelle ergänzen.
* {cmd:edit.multi_level_terminal} macht aus den gewählten Klemmen eine Mehrstockklemme, {cmd:edit.multi_level_terminals} viele auf einmal. {cmd:edit.disconnect_multi_level} trennt sie wieder.

<a id="number-terminals"></a>
### Klemmen und Kontakte nummerieren

1. Wählen Sie Leisten und dann {cmd:edit.number_terminals}, oder Stecker und {cmd:edit.number_pins}.
2. Wählen Sie **Reihenfolge** und **Bereich**, geben Sie **Startwert** und **Schrittweite** ein.
3. Entscheiden Sie, was mit PE-, N- und Schirmklemmen geschieht, und klicken Sie auf **OK**.

{cmd:edit.optimize_distributed} fasst verteilte Klemmen zu so wenigen wirklichen Klemmen zusammen, wie die Zahl ihrer Ziele erlaubt.

<a id="terminal-devices"></a>
### Klemmen aus einem Artikel anlegen

Im Klemmenleisten-Navigator legt **Neue Klemmen (Geräte)…** [unplatzierte](glossary.md#unplaced) Klemmen eines Artikels an. Das **Nummerierungsmuster** ergibt ihre Bezeichnungen, zum Beispiel `1-10,PE`.

<a id="plugs"></a>
### Mit Steckern arbeiten

1. {cmd:insert.pin} platziert Kontakte. Ein neben einem Kontakt platzierter gehört zu dessen Stecker.
2. {cmd:insert.plug_definition} trägt die Daten des Steckers, etwa seinen Artikel.
3. {cmd:data.plugs} listet die Stecker auf. {cmd:edit.plug} ändert Reihenfolge und Bezeichnungen der Kontakte.

Ein Kontakt gehört zur Stiftseite, zur Buchsenseite oder zu beiden. Auswertungen können die Seiten getrennt zeigen.

<a id="draw-cable"></a>
### Ein Kabel zeichnen und bearbeiten

1. Wählen Sie {cmd:insert.cable} und ziehen Sie die Linie über die Verbindungen.
2. Geben Sie das Kennzeichen des Kabels ein. **Typ: Artikelauswahl…** nimmt ein Kabel aus der Artikeldatenbank.
3. {cmd:edit.cable} zeigt die Adern des Artikels neben den Verbindungen. Verschieben Sie Verbindungen auf die Adern, die sie benutzen, und holen Sie Verbindungen von anderen Seiten in das Kabel.

{cmd:insert.shield} zeichnet den Schirm um Adern. {cmd:data.cables} listet alle Kabel auf.

<a id="generate-cables"></a>
### Kabel erzeugen, nummerieren und auswählen

* {cmd:tools.generate_cables} macht Kabel aus Verbindungen, die ein Definitionspunkt als Kabelverbindungen kennzeichnet, gruppiert nach ihren Zielen.
* {cmd:tools.number_cables} nummeriert Kabel nach einem Format, zum Beispiel mit Quelle und Ziel. Prüfen Sie die Vorschau, dann **Anwenden**.
* **Automatische Kabelauswahl** wählt je Kabel einen Artikel aus einer Vorauswahl, nach Spannung, Adernzahl und Querschnitt. Verlangte Reserveadern bleiben frei.
* **Kabellängen summieren** gibt jedem Kabeltyp seine Gesamtlänge für die Bestellung.
* {cmd:tools.delete_automatic_cables} entfernt erzeugte Kabel. {cmd:tools.cables_to_manual} schützt sie vor dem nächsten Lauf.

## Referenz

<a id="terminal-kinds"></a>
### Elemente von Klemmen und Kabeln

| Element | Zweck |
|---|---|
| {cmd:insert.phase_busbar} | kennzeichnet Verbindungen durch eine Schiene, die keinen Draht brauchen |
| **Hauptklemme** | die Klemme, die den Artikel trägt, wenn mehrere zu einem Betriebsmittel gehören |
| **Schaltbrücke (innen)** | eine Brücke, die sich öffnen lässt |
| **Brückenziele ausblenden** | lässt die Ziele einer Brücke im Plan weg |
| {cmd:edit.overwrite_bundle_points} | schreibt die Aderfarben oder Nummern an die Enden eines einpoligen Kabels |
