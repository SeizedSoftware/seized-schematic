# Fluidtechnik, Topologie und einpolige Darstellung

Dieses Kapitel behandelt drei besondere Sichten auf eine Maschine: Hydraulik- und Pneumatikpläne, die Verlegewege einer Anlage und Schaltpläne mit einer Linie je Stromkreis.

## Grundlagen

<a id="fluid-idea"></a>
### Fluidpläne

Auf einer Seite der Art **Fluidschaltplan** arbeiten Sie wie auf einer elektrischen: Symbole platzieren, verbinden, Artikel zuweisen. Anders ist:

* Die Linien sind Schläuche und Rohre. Ihre Daten sind Durchmesser, Druck und Länge.
* Die Kennzeichen folgen DIN ISO 1219-2: Anlage, Medium, Kreis und Bauteilnummer.
* Jeder Artikel gehört zu einem Gewerk: Hydraulik, Pneumatik, Kühlung, Schmierung, Gas oder Verfahrenstechnik.

Ein Ventil und seine Spule sind ein Betriebsmittel. Die Spule steht auf der elektrischen Seite, das Ventil auf der Fluidseite, und beide verweisen aufeinander.

<a id="topology-idea"></a>
### Topologie

Eine Topologieseite zeigt, wo Betriebsmittel in der Anlage stehen und welche Wege Kabel nehmen können, zum Beispiel Kabelpritschen. Das Programm findet dann den Weg jedes Kabels und seine Länge.

<a id="single-line-idea"></a>
### Einpolige Schaltpläne

Auf einer Seite der Art **Schaltplan einpolig** steht eine Linie für einen ganzen Stromkreis oder ein Kabel. Dieselben Betriebsmittel können auch im allpoligen Schaltplan stehen. Ihre Daten gibt es einmal.

## Vorgehensweise

<a id="draw-fluid"></a>
### Einen Fluidplan zeichnen

1. Legen Sie eine Seite der Art **Fluidschaltplan** an.
2. Platzieren Sie Symbole aus der mitgelieferten Bibliothek `Fluid_Symbol` oder eine fertige Schaltung aus dem Makroordner `Fluid power`. Linien verbinden sich von selbst, siehe [Verbindungen](connections.md).
3. Geben Sie die Kennzeichen ein, mit derselben Kreisnummer für alle Betriebsmittel eines Kreises.
4. Passt ein Artikel zu mehreren Gewerken, fragt das Programm nach dem richtigen.
5. {cmd:insert.cable} zeichnet auf einer Fluidseite die Linie eines Schlauchpakets, einer Rohrleitung oder einer Schlauchleitung quer über die Verbindungen darin. Der [Filter](devices.md) **Schlauchleitungen** und seine Nachbarn im Betriebsmittel-Navigator zeigen nur diese.

Das Basisprojekt `Hydraulics` zeigt das alles: Kennzeichen nach ISO 1219-2, ein Aggregat, zwei Zylinder und konfigurierte Schlauchleitungen.

<a id="fluid-tags"></a>
### Fluidgeräte nach ISO 1219-2 kennzeichnen

1. Schalten Sie in den Projekteinstellungen **Gewerkekennbuchstabe als Kennbuchstabe (Mediencode)** ein. Ein neues Ventil auf einer Hydraulikseite bekommt dann ein Kennzeichen wie `H1.3`: Mediencode, Kreisnummer und Bauteilnummer.
2. In den Eigenschaften eines Betriebsmittels zeigt **BMK auswählen…** die verwendeten Kreise und Bauteile. Wählen Sie die Nummer eines Bauteils, oder klicken Sie bei einem Kreis auf **Nächste** für die nächste freie.
3. {cmd:tools.numbering} hat eine Tabelle für Fluidgeräte: Startwert und Schrittweite für die Bauteile jedes Kreises.
4. {cmd:edit.edit_in_table} kann Mediencode, Kreis- und Bauteilnummer in eigenen Spalten zeigen.

<a id="hoses"></a>
### Schlauchleitungen konfigurieren

1. Wählen Sie Schläuche, oder nichts für alle, und dann {cmd:data.configure_hose_lines}.
2. Wählen Sie Zeilen und klicken Sie auf **Bearbeiten…**. Wählen Sie Schlauchtyp, Hersteller und die Armaturen beider Seiten und geben Sie die Länge ein.
3. **OK** schreibt die Daten und den Typenschlüssel an die Schläuche.

**Einstellungen…** öffnet den Schlauchleitungskonfigurator. Er enthält Hersteller, Schlauchtypen, Armaturen und was davon zusammenpasst. **Format Typschlüssel** sagt, wie der Typenschlüssel aus den Daten entsteht.

<a id="topology"></a>
### Kabel durch die Anlage führen

1. Legen Sie eine Seite der Art **Topologie** an, wenn vorhanden mit einem Gebäudeplan im Hintergrund.
2. Platzieren Sie {cmd:insert.routing_point} an Ecken und Abzweigen und verbinden Sie sie mit {cmd:insert.routing_path}. Geben Sie die Länge jedes Wegs ein.
3. Wählen Sie Betriebsmittel im Betriebsmittel-Navigator und platzieren Sie sie mit {cmd:insert.topology_function}.
4. {cmd:topology.route} findet für jede Verbindung den kürzesten Weg und speichert Weg und Länge.

* {cmd:data.topology_navigator} listet Wege, Punkte und Ziele auf. **Kabel / Verbindungen…** zeigt, was in einem Weg liegt.
* {cmd:topology.change_route} verlegt Kabel auf einen anderen Weg.
* {cmd:insert.structure_routing_point} platziert einen Punkt, der für einen ganzen Ort steht, zum Beispiel einen Schrank. **Topologiefunktionen erzeugen…** in seinem Kontextmenü im Navigator bindet die Betriebsmittel dieses Orts an ihn an.
* **Bestelllängen…** addiert, was Sie bestellen müssen, in den Längen, die der Lieferant liefert.

<a id="single-line"></a>
### Mit einpoligen Schaltplänen arbeiten

1. Legen Sie eine Seite der Art **Schaltplan einpolig** an und platzieren Sie Symbole aus der mitgelieferten Bibliothek `IEC_single_line`.
2. Geben Sie einem Symbol das Kennzeichen eines vorhandenen Betriebsmittels. Beide Darstellungen sind dann dasselbe Betriebsmittel.
3. {cmd:edit.swap_representation} tauscht ein Symbol gegen sein Gegenstück. {cmd:data.sync_representations} gleicht die Daten an.

Die Seite entscheidet, welche Form ein Symbol bekommt: Einfügezentrum und Symbolauswahl nehmen hier die einpolige, auf allpoligen Seiten die allpolige. Wollen Sie trotzdem die andere, wählen Sie die Kachel daneben.

Eine einpolige Klemme steht für eine Klemme oder für die ganze Leiste: siehe **Steht für** in ihren Eigenschaften.

<a id="single-line-connections"></a>
### Festlegen, was eine Linie enthält

1. Platzieren Sie einen {cmd:insert.connection_definition_point} auf der Linie und öffnen Sie seine Eigenschaften.
2. Markieren Sie auf der Registerkarte **Geräte verbinden** Anschlüsse des linken und des rechten Betriebsmittels und klicken Sie auf **Verbindungen erzeugen**. Jedes Paar ist eine allpolige Verbindung mit eigener Bezeichnung und Farbe.
3. Geben Sie ein **Kabel-BMK** ein und wählen Sie den **Kabeltyp**, um sie in ein Kabel zu legen. Der Dialog sagt, wie viele Adern frei sind.

{cmd:data.interconnect_devices} macht dasselbe zwischen zwei beliebigen Betriebsmitteln, ohne Linie. Das Kontextmenü eines Anschlusses enthält **Drahtbrücke erzeugen**, **Isolierung hinzufügen…** für eine Ader, die unverbunden endet, und **Anschlusslogik…**. Bei einer Klemmenleiste wählen Sie, ob die innere, die äußere oder beide Seiten aufgeführt werden.

<a id="bundles"></a>
### Verbindungen als Bündel zeichnen

1. Platzieren Sie einen {cmd:insert.bundle_connection_point}, wo Verbindungen zusammenkommen, und einen weiteren, wo sie sich trennen. Die dicke Linie dazwischen ist das Bündel.
2. Doppelklicken Sie auf einen Punkt und geben Sie die **Bezeichnung** der Verbindung ein. Jede kommt zweimal vor: wo die Verbindung eintritt und wo sie austritt. Sind mehrere Punkte markiert, gelten die geänderten Felder für alle.
3. {cmd:edit.overwrite_bundle_points} ersetzt die Bezeichnungen durch die Farben oder Nummern der Verbindungen des markierten Kabels.

Ein Bündel, das an einer [Abbruchstelle](connections.md#interruption) endet, geht an ihrem Partner weiter. Die Linie dort wird dick, wenn die Verbindungen aktualisiert werden.

<a id="sequence"></a>
### Funktionsabläufe zeichnen

Auf Seiten der Art **Funktionsübersicht (Fluid)** zeichnen Sie, was wann geschieht.

* {cmd:insert.place_functional} platziert eine Funktion aus dem Betriebsmittel-Navigator in einer Zeile des Blatts.
* {cmd:insert.grafcet_step_with_transition} und {cmd:insert.grafcet_action} zeichnen einen GRAFCET. Ein unter einer Transition platzierter Schritt schließt sich ihr an.

## Referenz

<a id="routing-data"></a>
### Daten eines Verlegewegs

| Eigenschaft | Wirkung |
|---|---|
| Länge | geht in die Länge jedes Kabels auf dem Weg ein |
| Füllgrad | wie viel vom Querschnitt belegt ist |
| Verbindungsfilter | nur passende Verbindungen dürfen den Weg benutzen |
