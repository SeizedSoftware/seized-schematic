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

Ein Fertigungsauftrag ist eine Kopie der Daten, die die Werkstatt braucht: Schienen und Kanäle, Komponenten und Verbindungen. Jeder Eintrag hat einen Zustand wie **Öffnen** oder **Erledigt**. Der Auftrag liegt auf dem [Server](collaboration.md), sodass mehrere daran arbeiten können.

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
### Einen Fertigungsauftrag anlegen

1. Stellen Sie den [Schaltschrankaufbau](panel.md) fertig und verlegen Sie die Drähte.
2. Verbinden Sie sich mit dem [Server](collaboration.md#connect).
3. Führen Sie den Befehl `production.create_order` mit einem Namen aus einem Skript oder auf der Befehlszeile aus. Im Fenster gibt es dafür noch keine Schaltfläche.

<a id="work-order"></a>
### Einen Auftrag abarbeiten

1. {cmd:tools.production_client} schaltet das Fenster auf die Werkstattansicht um.
2. Wählen Sie Ihren Arbeitsplatz und melden Sie sich an, oder geben Sie den Zugangscode der **Administration** ein. Wählen Sie den Auftrag und einen Arbeitsschritt: **Schienen und Kanäle**, **Komponenten** oder **Verbindungen**.
3. Die Liste zeigt die offenen Einträge, und die 3D-Ansicht zeigt, wo der gewählte sitzt. Klicken Sie auf **Montieren**, wenn ein Eintrag eingebaut ist; der nächste offene folgt.
4. Kennzeichnen Sie einen falschen Eintrag als **Fehlerhaft** und schreiben Sie einen Kommentar. **Anmerkungen** zeigt alle Kommentare und Anweisungen.

* Die Suche findet einen Eintrag über sein [Kennzeichen](glossary.md#device-tag) oder durch Scannen seines Barcodes.
* Die 3D-Ansicht kann ein eigenes Fenster sein, zum Beispiel auf einem zweiten Bildschirm.
* **Fertigung verlassen** kehrt zum normalen Fenster zurück.

<a id="check-order"></a>
### Einen Auftrag prüfen und verfolgen

Nach der Arbeit prüft eine zweite Person die Verbindungen und kennzeichnet sie als **Geprüft** oder **Fehlerhaft**. **Überwachung** zeigt den Fortschritt aller Aufträge. Es gehört zur **Administration**, die einen Zugangscode verlangt.

## Referenz

<a id="item-states"></a>
### Zustände eines Eintrags

| Zustand | Bedeutung |
|---|---|
| **Öffnen** | noch zu tun |
| **Teilweise installiert** | begonnen, zum Beispiel ein Ende eines Drahts |
| **Erledigt** | eingebaut |
| **Zu prüfen** | eingebaut, wartet auf die Prüfung |
| **Geprüft** | für richtig befunden |
| **Fehlerhaft** | für falsch befunden |
| **Muss ausgebaut werden** | nach einer Änderung nicht mehr im Projekt |
| **Entfernt** | ausgebaut |
