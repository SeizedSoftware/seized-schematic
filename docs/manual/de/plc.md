# SPS

SPS-Karten, ihre Kanäle und ihre Adressen sind Projektdaten wie alle anderen Betriebsmittel. Sie können mit der Zeichnung, mit einer Adressliste oder mit der Konfiguration des SPS-Programms beginnen.

## Grundlagen

<a id="plc-model"></a>
### Karten, Kanäle und Stationen

* Ein SPS-Kasten ist die Karte. Sein [Betriebsmittelkennzeichen](glossary.md#device-tag) geht an die Anschlüsse darin.
* Ein SPS-Anschluss ist ein Kanal oder ein Versorgungsanschluss. Er hat eine Bezeichnung, eine Adresse, eine symbolische Adresse und einen Funktionstext.
* Ein **Konfigurationsprojekt** enthält eine CPU mit ihren Stationen und Baugruppenträgern. Die Eigenschaft **CPU: Name** an jeder Karte sagt, zu welcher CPU sie gehört. Adressen sind innerhalb einer CPU eindeutig.

<a id="where-to-start"></a>
### Drei Arbeitsweisen

| Sie haben | Beginnen Sie mit |
|---|---|
| noch nichts | dem Zeichnen der Karten, danach [adressieren](#address) |
| eine Adressliste | der [Zuordnungsliste](#assignment-list) |
| eine Hardwarekonfiguration | dem [Einlesen](#exchange), danach [Seiten erzeugen](#generate) |

## Vorgehensweise

<a id="draw-plc"></a>
### Eine Karte zeichnen

1. Wählen Sie {cmd:insert.plc_box} und ziehen Sie den Kasten auf.
2. Platzieren Sie darin die Anschlüsse: {cmd:insert.plc_point_di}, {cmd:insert.plc_point_do}, {cmd:insert.plc_point_ai}, {cmd:insert.plc_point_ao}, die Versorgungen und {cmd:insert.plc_bus_port}.
3. Verdrahten Sie die Anschlüsse wie andere Bauteile. Der Funktionstext des angeschlossenen Betriebsmittels geht an den Anschluss.

Eine Übersichtsseite kann dieselbe Karte mit allen Kanälen zeigen. Die Anschlüsse beider Seiten verweisen aufeinander.

<a id="plc-navigator"></a>
### Im SPS-Navigator arbeiten

{cmd:data.plc} zeigt die Karten nach Betriebsmittel, Adresse, Kanal oder Baugruppenträger.

* **Baugruppenträger bearbeiten…** ordnet die Karten und nummeriert ihre Positionen.
* **SPS-Ein-/Ausgänge verschieben…** verschiebt die Daten eines Kanals, etwa Adresse und Text, auf einen freien. Die Verdrahtung auf der Seite bleibt.
* {cmd:data.plc_reuse} lässt gezeichnete Anschlüsse [unplatzierte](glossary.md#unplaced) übernehmen, die ein Artikel oder ein Import angelegt hat.

<a id="address"></a>
### Adressen vergeben

1. Wählen Sie Karten oder Anschlüsse und dann {cmd:data.plc_address}.
2. Geben Sie die Startadressen für digitale und analoge Ein- und Ausgänge und das **Schema** an.
3. Prüfen Sie die Vorschau. Rote Adressen gibt es in der CPU mehrfach.

{cmd:data.plc_start_addresses} berechnet die Startadresse jeder Karte aus den Datenlängen der Karten davor.

<a id="assignment-list"></a>
### Die Zuordnungsliste bearbeiten und austauschen

{cmd:data.plc_assignment_list} zeigt alle Adressen einer CPU mit symbolischer Adresse, Datentyp und Text.

* Ändern Sie Zellen, oder fügen Sie Adressen hinzu, die noch kein Anschluss verwendet.
* **Zuordnungsliste exportieren** und **Zuordnungsliste importieren** tauschen die Liste mit dem SPS-Programm aus.
* {cmd:data.plc_use_addresses} gibt gewählten Anschlüssen freie Adressen aus der Liste.

<a id="number-by-plc"></a>
### Die Verdrahtung nach Adressen benennen

{cmd:tools.number_plc} benennt die Klemmen, Kontakte und Betriebsmittel an einem Anschluss nach dessen Adresse, zum Beispiel Klemme `I0.1`. Ein [Schema](glossary.md#scheme) sagt, welche Teile der Daten verwendet werden und wie weit die Nummerierung reicht. Die Vorschau zeigt alte und neue Namen.

<a id="exchange"></a>
### Daten mit dem SPS-Programm austauschen

* {cmd:data.plc_export} schreibt ein Konfigurationsprojekt als AutomationML. Fehler der SPS-Prüfung halten die Ausgabe an, führen Sie deshalb zuerst die [Prüfung](reports.md#check) aus.
* {cmd:data.plc_import} liest eine solche Datei. Neue Karten erscheinen unplatziert. **Artikel vor dem Import prüfen** listet fehlende Artikel auf und importiert nichts.
* **"SPS-Schaltplan generieren" starten** öffnet die [Generierung](#generate) für die importierten Karten.
* Ein Wert, den die Datei leer lässt, überschreibt Ihren nie. Was die Datei nicht mehr enthält, wird zum Löschen markiert, und die Prüfung listet es auf.
* Eine neue Karte ohne Betriebsmittelkennzeichen in der Datei bekommt eines mit Fragezeichen, etwa `?A1`.

<a id="generate"></a>
### Seiten aus SPS-Daten erzeugen

1. Wählen Sie die Karten im [Navigator](glossary.md#navigator) und dann {cmd:data.plc_generate_schematic}.
2. Wählen Sie, was erzeugt wird: einpolig, allpolig, Übersichten oder Übersichten der Baugruppenträger, und die Startseiten. Die Schaltfläche neben einer Startseite öffnet ihren vollständigen Namen mit den Strukturkennzeichen.
3. Die Tabelle zeigt die Makrodatei jeder Karte. Sie kommt vom Artikel. Der Status sagt, was fehlt.
4. Wählen Sie eine Karte, um die Verdrahtungsmakros ihrer Anschlüsse festzulegen. Bereits platzierte werden gefunden. **Eigenschaften (global)** bearbeitet die Karte und kehrt zur Tabelle zurück.
5. **Seiten berechnen** zeigt, wie viele Seiten entstehen, dann **Erzeugen**.

## Referenz

<a id="plc-settings"></a>
### SPS-spezifische Einstellungen

{cmd:data.plc_schemes} enthält die Schemata der Kennungen, Datentypen und Adressformate je SPS-Familie: zum Beispiel, dass ein digitaler Eingang `I0.0` mit acht Bits je Byte geschrieben wird. Kopieren Sie ein ausgeliefertes Schema, um es zu ändern. Die Projekteinstellungen wählen das verwendete Schema.

{cmd:data.plc_fill_data_types} gibt Anschlüssen ohne Datentyp den üblichen. {cmd:data.plc_copy_network_names} gibt den Slaves eines Netzwerks den Netzwerknamen ihres Masters.
