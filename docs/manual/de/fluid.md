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
2. Platzieren Sie Symbole aus einer Fluidbibliothek. Das Programm bringt keine mit: Verwenden Sie die Bibliothek Ihrer Firma oder eines Herstellers, oder zeichnen Sie die Symbole, siehe [Symbolbibliotheken](libraries.md). Linien verbinden sich von selbst, siehe [Verbindungen](connections.md).
3. Geben Sie die Kennzeichen ein, mit derselben Kreisnummer für alle Betriebsmittel eines Kreises.
4. Passt ein Artikel zu mehreren Gewerken, fragt das Programm nach dem richtigen.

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
4. {cmd:topology.route} findet für jede markierte Verbindung, ohne Markierung für alle, den kürzesten Weg und speichert Weg und Länge. Geroutete Verbindungen werden entlang ihrer Wege gezeichnet, die übrigen als direkte Linien.
5. Für ein anderes Stockwerk platzieren Sie {cmd:insert.partial_routing_path_up} auf einem Routingpunkt, dann {cmd:insert.partial_routing_path_down} auf dem Punkt des anderen Stockwerks. Die beiden gehören zusammen, und Kabel gehen von einem zum anderen über.

* {cmd:data.topology_navigator} listet Wege, Punkte und Ziele auf. **Kabel / Verbindungen…** zeigt, was in einem Weg liegt.
* {cmd:topology.change_route} verlegt Kabel auf einen anderen Weg. Mit der Maus ziehen Sie die Mitte eines Wegs auf einen anderen Weg.
* **Verbindungsfilter…** im Kontextmenü eines Wegs wählt, welche Verbindungen ihn benutzen dürfen. Die Liste der Werte steht in den Projekteinstellungen. **Verbindungsfilter aus** lässt alle durch, ohne die Auswahl zu verlieren.
* {cmd:insert.structure_routing_point} platziert einen Punkt, der für einen ganzen Ort steht, zum Beispiel einen Schrank. **Topologiefunktionen erzeugen…** in seinem Kontextmenü im Navigator bindet die Betriebsmittel dieses Orts an ihn an. Mit **Die erzeugten Funktionen automatisch platzieren** stehen sie danach in Spalten neben dem Punkt.
* **Bestelllängen…** addiert, was Sie bestellen müssen, in den Längen, die der Lieferant liefert. Eine Artikelsummenstückliste kann dieselben Mengen zeigen.

<a id="single-line"></a>
### Mit einpoligen Schaltplänen arbeiten

1. Legen Sie eine Seite der Art **Schaltplan einpolig** an und platzieren Sie Symbole aus der mitgelieferten Bibliothek `IEC_single_line`.
2. Geben Sie einem Symbol das Kennzeichen eines vorhandenen Betriebsmittels. Beide Darstellungen sind dann dasselbe Betriebsmittel.
3. {cmd:edit.swap_representation} tauscht ein Symbol gegen sein Gegenstück. {cmd:data.sync_representations} gleicht die Daten an.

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
