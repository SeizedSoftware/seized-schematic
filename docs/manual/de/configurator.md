# Der Konfigurator

Der Konfigurator beschreibt ein Produkt als Modell mit Parametern und Regeln, zum Beispiel einen Förderer mit Länge, Geschwindigkeit und Optionen. Aus eingegebenen Werten entsteht dann ein vollständiger Schaltplan. Dieses Kapitel gibt einen Überblick für Anwender und für Autoren von Modellen.

## Grundlagen

<a id="config-model"></a>
### Bibliotheken, Klassen und Komponenten

* Ein Modell ist eine Datei (`.sscm`). Es enthält Bibliotheken und Projekte.
* Eine Bibliothek enthält Klassen. Eine Klasse ist ein Baustein, etwa ein Motorabgang. Sie hat Parameter, Regeln und [Makros](glossary.md#macro) für die Seiten, die sie erzeugt.
* Ein Projekt enthält Komponenten. Eine Komponente ist eine Verwendung einer Klasse mit Werten für ihre Parameter.

Ein Parameter hat einen festen Wert oder eine Formel. Ändert sich ein Wert, wird alles neu berechnet, was davon abhängt. Ein Disabler schaltet eine nicht benötigte Komponente ab.

<a id="config-roles"></a>
### Anwender und Autoren

Anwender öffnen ein Formular, geben Werte ein und erzeugen. Sie müssen das Modell nicht kennen. Autoren bauen Klassen, Formeln und Formulare.

## Vorgehensweise

<a id="configure"></a>
### Ein Produkt konfigurieren

1. Wählen Sie {cmd:configurator.workbench} und öffnen Sie das Modell.
2. Öffnen Sie im Projektkatalog eine Formularseite des Projekts.
3. Geben Sie die Werte ein. Felder, die von anderen abhängen, ändern sich mit.
4. Klicken Sie auf **Speichern**.
5. Erzeugen Sie mit den Schaltflächen des Formulars oder mit denen unter dem Projektkatalog.

<a id="config-generate"></a>
### Den Schaltplan erzeugen

Wählen Sie das Projekt im Projektkatalog. Die Schaltflächen unter dem Baum gelten dann für dieses Projekt:

* **Elektroprojekt generieren** macht aus den Komponenten ein Schaltplanprojekt im Ausgabeordner: je Seitenkomponente eine Seite, mit platzierten Makros und eingetragenen Werten. **Elektroprojekt öffnen** öffnet es.
* **Schaltplan generieren** tut dasselbe in einen Ordner und unter einem Namen, die Sie eingeben.
* **Struktur generieren** zeigt vorher, welche Seiten entstehen.
* **IO aktualisieren** vergibt die fehlenden SPS-Adressen. **IO überschreiben** vergibt alle neu.

Formulare können Schaltflächen enthalten, die einzelne Seiten oder 3D-Bauräume erzeugen.

<a id="workbench"></a>
### Ein Modell bauen

1. Legen Sie im Bibliothekskatalog eine Bibliothek, eine Unit und eine Klasse an.
2. Öffnen Sie die Klasse. Fügen Sie Parameter mit Typ, Vorgabe und zulässigen Werten hinzu.
3. Weisen Sie Makros als Ressourcen zu und verbinden Sie ihre Platzhalter mit Parametern.
4. Legen Sie im Projektkatalog ein Projekt an und ziehen Sie Klassen darauf, um Komponenten zu bilden.
5. Wählen Sie eine Komponente und geben Sie zum Testen Werte in den Eigenschaften ein.

In einem Formelfeld listet Strg+Leertaste auf, was dort stehen kann.

Das Kontextmenü eines Objekts enthält, was sich mit ihm tun lässt: öffnen, löschen, eine Komponente aus einer Klasse bilden oder ein Projekt in der Projektperspektive öffnen, in diesem Fenster oder in einem eigenen. Strg+Klick markiert mehrere Objekte. **Ansicht zeigen** im Bibliothekskatalog öffnet die anderen Ansichten. **Anheften** in einem Editor hält eine Seite neben der nächsten gewählten sichtbar.

Eine Aktion stellt Befehle in ein Kontextmenü. Geben Sie im Bibliothekskatalog einen Namen ein und klicken Sie auf **Neue Aktion**. Wählen Sie dann die Klasse, für die sie gilt, wo sie angeboten wird und die Befehle, die sie der Reihe nach ausführt.

<a id="config-forms"></a>
### Formulare bauen

Ein Formular ist ein XML-Dokument in einer Klasse. Das Fenster mit dem Formularquelltext bearbeitet es als Text oder als Baum. Es bietet die an der Schreibmarke erlaubten Elemente an und listet Fehler auf.

<a id="config-analysis"></a>
### Fehler in einem Modell finden

* Die Suche findet Text in Formeln, Objekte nach Art, **Fehlgeschlagene Formelergebnisse** und **Unbenutzte Objekte**. **Modell prüfen** sucht im ganzen Modell nach Fehlern.
* In der Analyse zeigt **Beziehungen**, was ein gewähltes Objekt benutzt und was es benutzt. **Formelinspektor** berechnet einen Parameter Schritt für Schritt und zeigt die gelesenen Werte.
* Das Meldungsprotokoll listet auf, was in der Arbeitsumgebung getan wurde, mit Warnungen und Fehlern. Neue Meldungen sind fett.

<a id="config-exchange"></a>
### Gemeinsam an einem Modell arbeiten

Das Fenster für die Teamarbeit verbindet Ihr Modell mit einem gemeinsamen Modell, einer Datei auf einem gemeinsamen Laufwerk, die in den Einstellungen steht.

* **Veröffentlichen** schreibt Ihren Stand mit einem Kommentar in das gemeinsame Modell.
* **Änderungen abrufen und anwenden** übernimmt, was andere veröffentlicht haben. Haben beide Seiten dasselbe geändert, wählen Sie bei jedem Konflikt, was gilt.
* **Lokale Änderungen verwerfen** kehrt zum gemeinsamen Stand zurück.

Ein Modell kann auch auf dem Server liegen, mit dem das Programm verbunden ist. **Datenbasis wechseln** im Bibliothekskatalog listet die Modelle des Servers auf und legt neue an. **Speichern** sendet Ihre Änderungen dorthin und übernimmt, was andere inzwischen gespeichert haben. Ohne Verbindung bleiben Ihre Änderungen auf Ihrem Computer, bis Sie erneut speichern.

Das Fenster für die Teamarbeit exportiert außerdem Bibliotheken und Projekte in eine Datei und importiert sie. **Modellvariablen…** öffnet Werte außerhalb der Klassen, zum Beispiel eine Preisliste für einen Kunden.

<a id="config-import"></a>
### Werte aus anderen Programmen lesen

**Importieren** unter dem Projektkatalog liest eine Datei in das gewählte Projekt oder mit **Neues Projekt erstellen** in ein neues, zum Beispiel einen Auftrag des ERP-Systems. Es nimmt Excel-, CSV-, XML- und IMX-Dateien. Das Schema sagt, wie die Datei aufgebaut ist, zum Beispiel ein Parameter je Zeile.

## Referenz

<a id="config-commands"></a>
### Befehle in Formularen und Skripten

Der Befehlsbrowser listet alle Befehle auf, die eine Schaltfläche in einem Formular ausführen kann, mit ihren Parametern. Auch {table:commands} listet sie auf; ihre Namen beginnen mit `config.`.

<a id="config-web"></a>
### Im Browser

Dieselben Formulare laufen in einem Webbrowser, ohne dass das Programm installiert ist. Den Server richtet Ihr Administrator ein. Tabellen, Bäume und Bilder in einem Formular zeigt nur das Desktop-Programm.
