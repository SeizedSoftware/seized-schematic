# Projektgenerator und Fertigung

Der Projektgenerator baut einen Schaltplan aus Fragen und Antworten. Die Fertigungsführung zeigt der Werkstatt Schritt für Schritt, was einzubauen und zu verdrahten ist. Beides gehört zum selben Weg: vom Standard zum fertigen Schrank.

## Grundlagen

<a id="generator-idea"></a>
### Was der Projektgenerator tut

Ein Konstrukteur baut einmal eine Bibliothek:

* Ein Typical enthält [Makros](glossary.md#macro) und die Regeln, die sagen, wann und wo jedes platziert wird.
* Ein Konfigurator enthält Typicals und die Fragen, die ein Anwender beantwortet.
* Eine Version ist ein fester Stand der Bibliothek. Nur veröffentlichte Versionen werden Anwendern angeboten.

Ein Anwender wählt einen Konfigurator, beantwortet die Fragen und erzeugt. Der [Konfigurator](configurator.md) für Produkte mit vielen abhängigen Parametern ist das größere Werkzeug. Der Projektgenerator eignet sich für Standardschränke mit Optionen.

<a id="production-idea"></a>
### Was die Fertigungsführung tut

Ein Fertigungsauftrag ist eine Kopie der Daten, die die Werkstatt braucht: Schienen und Kanäle, Komponenten und Verbindungen. Jeder Eintrag hat einen Zustand wie **Zu erledigen** oder **Erledigt**. Der Auftrag liegt auf dem [Server](collaboration.md), sodass mehrere daran arbeiten können.

## Vorgehensweise

<a id="generate"></a>
### Einen Schaltplan erzeugen

1. Wählen Sie {cmd:tools.project_generator} und dann **Generierung**.
2. Wählen Sie die Bibliothek und ihre Version, das Projekt und den Konfigurator.
3. Beantworten Sie die Fragen. **Nur Pflichtfelder** blendet die aus, die keine Antwort brauchen.
4. Klicken Sie auf **Erzeugen**. Die Seiten entstehen in einem Schritt, einmal Rückgängig entfernt sie also.

<a id="author"></a>
### Eine Generatorbibliothek pflegen

Für **Erstellung** brauchen Sie die Rolle eines Konstrukteurs.

1. Wählen Sie links eine Art von Objekt, zum Beispiel **Bibliotheken**, **Makro-Typicals** oder **Konfiguratoren**.
2. Geben Sie einen Namen ein und klicken Sie auf **Erstellen**. **Umbenennen**, **Vervielfältigen** und **Löschen** gelten für das gewählte Objekt.
3. **Veröffentlichen** hält den Stand der Bibliothek als neue Version für ihre Anwender fest.
4. **Teilen** legt die Bibliothek mit ihren Versionen in einen Ordner auf dem [Server](collaboration.md). **Freigegebene importieren** übernimmt eine von dort.

Das Fenster zeigt die Makros, Variablen und Elemente eines Typicals. Bearbeiten kann es sie noch nicht. Ein Skript oder die Befehlszeile fügt Makros hinzu, mit dem Befehl `generator.add_macro`; ein Typical mit seinen Regeln kommt mit einer Bibliotheksdatei, mit `generator.import_library`.

<a id="create-order"></a>
### Fertigungsaufträge anlegen und verwalten

Stellen Sie den [Schaltschrankaufbau](panel.md) fertig, verlegen Sie die Drähte und [verbinden Sie sich mit dem Server](collaboration.md#connect).

1. Wählen Sie {cmd:tools.production_client} und öffnen Sie die **Administration** mit ihrem Zugangscode.
2. Wählen Sie **Aufträge verwalten** und dann **Neuer Auftrag…**. Ein Auftrag kommt aus dem geöffneten Projekt, einer Projektsicherung oder einer Tabelle. **Vorlage speichern…** schreibt eine leere Tabelle mit den richtigen Spalten.
3. Geben Sie einen Namen an. Eine Serie ergibt mehrere gleiche Aufträge; ihre Arbeitsplätze werden der Reihe nach vergeben.
4. Markieren Sie Aufträge in der Liste, um sie zusammen umzubenennen, zuzuweisen oder zu löschen.

* **Aktualisieren…** vergleicht einen Auftrag mit einem neueren Stand seines Projekts. **Prüfansicht** listet auf, was sich ändert, bevor etwas geschieht. Erledigte Arbeit, Kommentare, Markierungen und Sperren bleiben.
* **Anweisungen…** fügt hinzu, was die Werkstatt lesen muss, für den ganzen Auftrag, einen Arbeitsschritt oder einen Eintrag. Sie können aus einer Datei kommen.
* **Link kopieren** gibt eine Adresse, die den Auftrag bei seinem Arbeitsschritt öffnet.

<a id="work-order"></a>
### Einen Auftrag abarbeiten

1. {cmd:tools.production_client} schaltet das Fenster auf die Werkstattansicht um.
2. Wählen Sie Ihren Arbeitsplatz und melden Sie sich an, oder geben Sie den Zugangscode der **Administration** ein. Wählen Sie den Auftrag und einen Arbeitsschritt: **Schienen und Kanäle**, **Komponenten** oder **Verbindungen**.
3. Die Liste zeigt die Einträge, und die 3D-Ansicht zeigt, wo der gewählte sitzt. Klicken Sie auf **Montieren**, wenn ein Eintrag eingebaut ist; der nächste offene folgt.
4. Kennzeichnen Sie einen falschen Eintrag als **Fehlerhaft** und schreiben Sie einen Kommentar.

* Die Suche findet einen Eintrag über sein [Kennzeichen](glossary.md#device-tag) oder durch Scannen seines Barcodes.
* Mit **Mehrere markieren** markiert ein Klick Einträge, und eine Aktion gilt dann für alle.
* Die 3D-Ansicht kann das Fenster füllen oder ein eigenes Fenster sein, zum Beispiel auf einem zweiten Bildschirm.
* **Fertigung verlassen** kehrt zum normalen Fenster zurück.

<a id="order-items"></a>
### Eigenschaften eines Eintrags nachsehen und ändern

**Eigenschaften** zeigt alles, was der Auftrag über einen Eintrag weiß. **Änderungen** listet auf, wer was geändert hat, mit dem Wert vorher und nachher.

**Eigenschaften bearbeiten** berichtigt die markierten Einträge. Welche Eigenschaften sich ändern lassen und auf welche Werte, legt der Administrator je Arbeitsschritt fest. Ein Auftrag aus einer Tabelle kann auch neue Einträge bekommen. Ein gesperrter Eintrag ändert sich erst nach **Entsperren**.

<a id="order-annotations"></a>
### Kommentieren und Anweisungen lesen

**Anmerkungen** zeigt die Kommentare und die Anweisungen des Auftrags.

* Ein Kommentar kann Dateien tragen. **3D-Ansicht anhängen** fügt ein Bild dessen hinzu, was die 3D-Ansicht zeigt.
* Manche Anweisungen müssen bestätigt werden. Die Bestätigung wird mit Name und Zeit gespeichert.

<a id="check-order"></a>
### Einen Auftrag prüfen und verfolgen

Nach der Arbeit prüft eine zweite Person die Verbindungen und kennzeichnet sie als **Geprüft** oder **Fehlerhaft**. Während der Prüfung ändert sich sonst nichts am Auftrag.

**Überwachung** zeigt den Fortschritt der Aufträge eines Zeitraums, je Auftrag auch nach Arbeitsschritt. **Bericht…** speichert die Zahlen als Tabelle. Die Überwachung gehört zur **Administration**, die einen Zugangscode verlangt.

<a id="production-user-settings"></a>
### Die eigene Ansicht einrichten

**Meine Einstellungen** ändert die Ansicht für Sie auf diesem Computer: hell oder dunkel, die **Akzentfarbe**, kompakte Schaltflächen, die **Statussymbole**, die Spalten, die Eigenschaftsliste und die Schaltflächen jedes Arbeitsschritts und die 3D-Ansicht. Änderungen sind sofort zu sehen.

Tastenkürzel sind anfangs aus. Sind sie an, montiert I den gewählten Eintrag, F11 zeigt nur die 3D-Ansicht, D zeigt ihre Maße, und Esc schließt den obersten Dialog.

<a id="production-admin-settings"></a>
### Die Regeln für die Werkstatt festlegen

Die Einstellungen in der **Administration** gelten für jeden Arbeitsplatz:

* **Arbeitsablauf**: die Reihenfolge der Arbeit, die Meldungen, die Prüfung und nach wie vielen Minuten ohne Eingabe eine Person abgemeldet wird.
* **Elemente bearbeiten**: welche Eigenschaften sich in jedem Arbeitsschritt ändern lassen, ihre zulässigen Werte und welche gesperrt sind.
* **Arbeitslisten**: die Spalten, Eigenschaftslisten und Schaltflächen, aus denen gewählt werden kann. Ziehen Sie eine Spalte, um sie zu verschieben.
* **Markierungen an Einträgen**: die Zeichen, die sich an Einträge setzen lassen, jedes mit einer Farbe oder einer Grafik.

Einige davon ändern sich nur, während niemand an einem Auftrag arbeitet.

## Referenz

<a id="item-states"></a>
### Zustände eines Eintrags

| Zustand | Bedeutung |
|---|---|
| **Zu erledigen** | noch nicht begonnen |
| **Teilweise installiert** | begonnen, zum Beispiel ein Ende eines Drahts |
| **Erledigt** | eingebaut |
| **Zu prüfen** | eingebaut, wartet auf die Prüfung |
| **Geprüft** | für richtig befunden |
| **Fehlerhaft** | für falsch befunden |
| **Muss ausgebaut werden** | nach einer Änderung nicht mehr im Projekt |
| **Entfernt** | ausgebaut |
