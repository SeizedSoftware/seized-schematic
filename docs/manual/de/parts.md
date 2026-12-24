# Artikel

Artikel sind das, was Sie bestellen: Schütze, Klemmen, Kabel, Gehäuse. Die Artikeldatenbank enthält ihre Daten für alle Projekte. Dieses Kapitel behandelt die Datenbank, das Zuweisen von Artikeln an Betriebsmittel und das Beschaffen von Artikeln aus Katalogen und Dateien.

## Grundlagen

<a id="parts-database"></a>
### Die Artikeldatenbank und das Projekt

Die Artikeldatenbank ist eine Datei, eine SQL-Server-Datenbank oder eine Datenbank auf dem Datenverwaltungsserver. Alle Projekte verwenden sie. Wenn Sie einen Artikel zuweisen, speichert das Projekt eine Kopie, damit es auch auf einem anderen Rechner vollständig ist. {cmd:data.parts_sync} vergleicht beide.

<a id="part-content"></a>
### Was ein Artikel enthält

* Bestelldaten: Artikelnummer, Hersteller, Bestellnummer, Preis, Beschreibungen in mehreren Sprachen.
* Funktionsschablonen: die Funktionen des Geräts, zum Beispiel eine Spule und vier Kontakte mit ihren Anschlüssen. Sie ermöglichen die Betriebsmittelauswahl und das [Platzieren eines Betriebsmittels](devices.md#new-device).
* Zubehör und die Positionen einer Baugruppe.
* [Technische Daten](#technical) für den Schaltschrankbau: Größe, [Makro](glossary.md#macro), 3D-Modell, Lage der Anschlüsse, Bohrbild, Verlustleistung.

Ein Artikel kann Varianten mit derselben Artikelnummer haben. Ein Gehäuse kann zum Beispiel eine Variante mit und eine ohne Montageplatte haben.

## Vorgehensweise

<a id="open-database"></a>
### Eine Artikeldatenbank wählen oder anlegen

1. Wählen Sie {cmd:tools.parts_database}.
2. Wählen Sie die Datei mit **Durchsuchen…**, oder legen Sie mit **Neu…** eine leere Datenbank an.

{cmd:tools.sql_server} verbindet mit einer SQL-Server-Datenbank oder legt eine an. Der Server ist SQL Server 2017 oder neuer, oder Azure SQL. Geben Sie seinen Namen ein, mit Port oder Instanz, wenn er sie hat. **Auswählen…** neben der Datenbank listet die auf, die Ihre Anmeldung öffnen darf. Bei einer Datenbank auf dem Server arbeitet das Programm mit einer lokalen Kopie und fragt, wenn sich beide Seiten geändert haben.

Artikel werden aus derselben Datenbank ausgewählt, solange Sie unter **Artikelauswahl** keine andere festlegen, zum Beispiel eine Datenbank freigegebener Artikel, während Sie neue in der Artikelverwaltung vorbereiten:

* Eine Datei unter **Eigene Datei**, übernommen mit **Verwenden**.
* **Eigene SQL-Server-Datenbank…** hat einen eigenen Server, eine eigene Anmeldung und eine eigene Datenbank.
* **Datenbank der Artikelverwaltung verwenden** kehrt zu einer Datenbank für beides zurück.

<a id="cloud-parts"></a>
### Artikel über die Cloud teilen

1. Öffnen Sie {cmd:data.cloud} und wählen Sie unter den Artikeldatenbanken eine Datenbank. Das Programm arbeitet mit einer lokalen Kopie davon.
2. {cmd:parts.cloud_sync} vergleicht die Kopie mit der Cloud. Hat eine Seite etwas Neues, wählen Sie, welche erhalten bleibt. Das Programm fragt auch beim Start und beim Öffnen und Schließen der Artikelverwaltung.

{cmd:parts.cloud_upload} bringt Artikel in die Cloud: die in der Artikelverwaltung ausgewählten, alle, oder eine ganze Artikeldatenbankdatei. Das Ziel ist eine neue oder eine vorhandene Cloud-Datenbank. Konstrukteure können auch in die Artikelbibliothek und in eine Sammlung hochladen und die Artikel gleich freigeben.

Artikel mit Fehlern werden nicht hochgeladen: doppelte Artikel, fehlerhafte Eigenschaften oder dieselbe ERP/PDM-Nummer bei zwei Artikeln. Sie stehen in der Artikelverwaltung unter **Meldungen**.

{cmd:data.cloud_delete_local} entfernt die lokalen Kopien der Cloud-Artikeldatenbanken und Cloud-Stammdaten.

<a id="database-format"></a>
### Eine Datenbank einer älteren Version aktualisieren

Eine neue Programmversion kann Artikel in einem neuen Format speichern. Eine Datenbank in einem älteren Format öffnet sich schreibgeschützt, bis Sie sie aktualisieren; das Programm fragt danach, wenn Sie sie mit {cmd:tools.parts_database} öffnen, und legt vorher eine Sicherung der alten Datei an. Eine SQL-Server-Datenbank wird genauso aktualisiert, für alle, die sie verwenden.

Frühere Programmversionen öffnen eine aktualisierte Datenbank schreibgeschützt. Aktualisieren Sie eine gemeinsame Datenbank erst, wenn jeder Arbeitsplatz die neue Version hat.

<a id="edit-parts"></a>
### Artikel bearbeiten

1. Öffnen Sie {cmd:master.parts}.
2. Suchen Sie den Artikel im Baum oder in der Liste, oder tippen Sie in **Suchen**. Um einen anzulegen, klicken Sie mit der rechten Maustaste auf eine Gruppe und wählen **Neu**.
3. Bearbeiten Sie die Eigenschaften in den Registern. **Gefüllte** und **Alle** entscheiden, wie viele Sie sehen. Änderungen werden sofort gespeichert.

* **Kopieren** und **Daten einfügen** übernehmen gewählte Teile eines anderen Artikels, zum Beispiel nur die Funktionsschablonen.
* Das Register für Funktionsschablonen listet die Funktionen mit ihren Anschlüssen auf. Die erste ist die [Hauptfunktion](glossary.md#main-function).
* **Maximieren** gibt der Artikelverwaltung das ganze Programmfenster, **Wiederherstellen** ihre vorherige Größe.
* Strg+Klick auf eine Webadresse in einer Eigenschaft öffnet sie im Browser.
* **Favorit** kennzeichnet einen Artikel für das [Einfügezentrum](devices.md#insert-center); Tags werden daneben eingegeben.

<a id="assign"></a>
### Einem Betriebsmittel einen Artikel zuweisen

1. Doppelklicken Sie auf das Betriebsmittel und öffnen Sie das Register **Artikel**.
2. Klicken Sie in der Zeile auf **…**, wählen Sie den Artikel und klicken Sie auf **OK**. Ein Doppelklick übernimmt ihn ebenfalls.
3. Weichen die Daten des Artikels von denen des Betriebsmittels ab, wählen Sie je Wert **Überschreiben** oder **Beibehalten**.

**Geräteauswahl…** bietet nur Artikel an, die zu den Funktionen des Betriebsmittels passen. In der Artikelauswahl können Sie filtern, suchen und bis zu zehn Artikel nebeneinander vergleichen.

<a id="bill-of-materials"></a>
### Mit der Stückliste arbeiten

{cmd:data.parts} listet die Artikel des ganzen Projekts auf, nach Betriebsmittel oder nach Artikel.

* **Artikel hinzufügen…**, **Artikel tauschen…** und **Menge…** wirken auf viele Betriebsmittel zugleich.
* **Projektartikel hinzufügen…** fügt einen Artikel hinzu, der zu keinem Betriebsmittel gehört, zum Beispiel die Dokumentation.
* Die **Liste** hat eine Spalte für die **Platzierung** auf einer Montageplatte und eine für die **Darstellungsart**. Ein Rechtsklick auf einen Spaltentitel wählt weitere Spalten.
* Ein Doppelklick öffnet die Eigenschaften des platzierten Artikels. Bei einem noch nicht platzierten Artikel öffnet er **Artikel bearbeiten…** im Navigator.
* **Positionsnummern neu nummerieren…** gibt den Artikeln ihre Positionsnummern.
* **Exportieren…** schreibt die Liste, **Importieren…** liest Änderungen zurück.

<a id="synchronise-parts"></a>
### Artikel und Datenbank abgleichen

{cmd:data.parts_sync} zeigt die Artikel des Projekts neben denen der Datenbank und kennzeichnet die neuere Seite. Übertragen Sie Artikel in beide Richtungen.

**Gespeicherte Eigenschaften löschen…** entfernt gewählte Daten aus den Kopien im Projekt, zum Beispiel die Preise, bevor Sie das Projekt weitergeben.

<a id="import-export"></a>
### Artikel importieren und exportieren

In der Artikelverwaltung liest **Importieren…** Artikel aus einem Archiv, einer CSV-, XML- oder BMEcat-Datei. Wählen Sie, was mit schon vorhandenen Artikeln geschieht. Eine Feldzuordnung sagt, welche Spalte in welche Eigenschaft geht. **Exportieren…** schreibt die gewählten Artikel oder alle.

<a id="eclass"></a>
### Den ECLASS-Katalog eines Herstellers importieren

Der BMEcat-Katalog eines Herstellers beschreibt seine Artikel mit ECLASS-Klassen und -Merkmalen. Ein ECLASS-Schema sagt, welche Artikeleigenschaften sie füllen.

1. Öffnen Sie im Import **…** neben **ECLASS-Schema** und geben Sie einen Namen ein.
2. **Wörterbuch laden…** liest die Dateien Ihrer ECLASS-Version, XML oder CSV. ECLASS lizenziert sie, deshalb bringt das Programm keine mit. Das ist einmal nötig.
3. Unter **Klassenstruktur** fügt **Neue Klasse…** die Klassen des Katalogs hinzu. Wählen Sie die Produktgruppen, die ihre Artikel bekommen.
4. Unter **BMEcat-Datenfelder** wählen Sie, wohin die allgemeinen Daten gehen, zum Beispiel die Beschreibung.
5. Unter **Eigenschaftszuordnung** fügt **Neues Merkmal…** Merkmale dieser Klassen hinzu, als Baum mit Blöcken (**Erweitert**) oder als Liste (**Basic**). Klicken Sie auf die Schaltfläche in der Zeile, um die Artikeleigenschaften zu wählen. Ein Merkmal mit mehreren Werten füllt sie von oben nach unten. Mit einer Bedingung gilt die Zeile nur, wo ein anderes Merkmal den eingegebenen Wert hat.
6. Unter **Einstellungen** geben Sie das **Herstellerpräfix** ein: Mit `ABC` wird aus Artikel 4711 der Artikel `ABC.4711`. Das Programm kann auch Anschlussbilder und Bohrbilder aus den Anschlüssen und Befestigungspunkten im Katalog erzeugen.
7. Wählen Sie **Speichern**, dann die Datei und **Importieren**. Ein **Dateityp** mit einer ECLASS-Version weist Kataloge einer anderen Version ab.

Werte werden in die Einheit der Artikeleigenschaft umgerechnet, zum Beispiel cm in mm. Artikel ohne Nummer werden ausgelassen, und die Meldungen sagen, was nicht gepasst hat.

<a id="catalog"></a>
### Artikel aus einem Katalog holen

1. Wählen Sie {cmd:parts.catalog} und suchen Sie nach einer Nummer oder einem Wort. `+sicherung` muss vorkommen, `-blau` darf nicht. **Filter** grenzt nach Hersteller, Produktgruppe, Katalog, Klassifikation und Art der Daten ein.
2. **Artikel einfügen** importiert einen Artikel und platziert ihn auf der offenen Seite, **Makro einfügen** platziert nur sein Makro.
3. Für mehrere Artikel haken Sie sie an, wählen **Zur Downloadliste hinzufügen** und dann in der Liste **Importieren**.
4. Fehlt ein Artikel, sendet **Diesen Artikel anfragen…** eine Anfrage. Alle in Ihrer Organisation sehen, was daraus wird.

Unter **Auswahlhilfen** steht, was die Hersteller anbieten: Eine Auswahlhilfe fragt nach Werten und zeigt die Artikel, die sie haben. Ein Name mit einem Pfeil ist ein Konfigurator. Er öffnet sich auf der Seite des Herstellers im Browser, und die dort konfigurierten Artikel kommen in Ihre Downloadliste, sobald Sie sie bestätigen.

Derselbe Katalog steht auf der Startseite des Servers, zum Ansehen im Browser: mit den Bildern eines Artikels in 2D und 3D, seinen Zeichnungen als DXF und der Liste der Anfragen.

Das Portal braucht eine Verbindung zu einem Katalogserver, die in den Einstellungen steht.

<a id="check-parts"></a>
### Die Datenbank prüfen und reparieren

* **Artikel prüfen** in der Artikelverwaltung findet unvollständige Artikel, zum Beispiel ohne Größe. Die Meldungen stehen in einem Register.
* {cmd:tools.parts_database} prüft auch die Datei auf beschädigte Einträge und repariert sie.
* **Datenbank optimieren** macht die Datei nach vielen Änderungen kleiner und schneller.

<a id="configure-parts"></a>
### Die Artikelverwaltung einrichten

* **Baumkonfiguration…** wählt die Ebenen des Baums, zum Beispiel Hersteller über Produktgruppe.
* **Vorauswahllisten** sind Listen erlaubter Artikel, zum Beispiel die eines Kunden. Die Artikelauswahl lässt sich auf eine beschränken.
* **Schreibschutz…** sperrt Eigenschaften, zum Beispiel die, die Ihr ERP-System pflegt.
* **Eigenschaftsschemata** geben Artikeln einen Satz eigener [benutzerdefinierter Eigenschaften](editing.md#user-properties). **Alle exportieren…** und **Importieren…** bringen die Schemata an einen anderen Arbeitsplatz.
* **Anschlussbearbeitungsarten…** ergänzt die Liste, aus der Anschlüsse wählen, um eigene Arten mit einem Text in jeder Sprache.

## Referenz

<a id="technical"></a>
### Technische Daten für den Schaltschrankbau

| Daten | Verwendet für |
|---|---|
| Breite, Höhe, Tiefe | die Größe auf der Montageplatte und in 3D |
| Makro | die Zeichnung oder das 3D-Modell, das platziert wird |
| Einbaufreiraum | der Platz, den das Programm um das Gerät frei hält |
| Anschlussbild | wo Drähte enden, für das Verlegen in 3D |
| Bohrbild | Bohrungen und Ausbrüche in Montageplatte oder Tür |
| Verlustleistung | die [Wärmeberechnung](panel.md#thermal) |

In einem Makroprojekt kennzeichnet {cmd:insert.drilling_pattern_frame} Bohrungen in einer Zeichnung. {cmd:edit.generate_drilling_patterns} schreibt sie in die Artikeldatenbank.

Das Fenster eines Rahmens hat einen Reiter **Daten** mit Name und Ursprung und einen Reiter **Darstellung** für die Texte daneben. Mit **Ursprung verschieben** klicken Sie auf den Punkt, von dem aus die Bohrungen gemessen werden.
