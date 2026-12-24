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
2. Wählen Sie die Version einer Bibliothek.
3. Wählen Sie das Projekt: das geöffnete, ein anderes oder mit **Erstellen und weiter** ein neues aus einer Vorlage.
4. Wählen Sie den Konfigurator und beantworten Sie die Fragen. **Nur Pflichtfelder** blendet die aus, die keine Antwort brauchen. Mit **Instanzen** kommt ein Element mehrmals, jedes Mal mit eigenen Antworten.
5. Klicken Sie auf **Erzeugen**. Die Seiten entstehen in einem Schritt, einmal Rückgängig entfernt sie also.

**Antworten exportieren…** speichert die Antworten als Tabelle oder XML-Datei. **Antworten importieren…** liest eine solche Datei, zum Beispiel nachdem Sie sie anderswo ausgefüllt haben.

<a id="generate-in-browser"></a>
### Ein Projekt im Browser erzeugen

Mit einer Rolle für den Dienst Konfigurator erzeugen Sie auch ohne das Programm. Öffnen Sie die Seite des Servers in einem Browser, melden Sie sich an und klicken Sie auf **Konfigurator**.

1. Wählen Sie eine Version einer Bibliothek, die jemand mit der Rolle Designer geteilt hat.
2. Wählen Sie ein Projekt in der Datenverwaltung oder geben Sie einem neuen einen Namen, einen Ordner und eine Vorlage. Dafür brauchen Sie auch die Rolle Designer für die Datenverwaltung. Vorlagen sind die Basisprojekte (`.sschb`), die dort liegen.
3. Wählen Sie den Konfigurator und beantworten Sie die Fragen wie im Programm. Die Antworten bleiben, solange der Browser-Tab offen ist. Die Schaltflächen für den Export heben sie in einer Datei für später auf.
4. Klicken Sie auf **Erzeugen**. Ist das Projekt fertig, zeigt es ein Link in der Datenverwaltung. In einem Projekt, das es schon gab, kommen die neuen Seiten hinzu.

Ein Konfigurator, der einen Bauraum anlegt oder ein Skript ausführt, ist gekennzeichnet: Er geht nur im Programm.

<a id="author"></a>
### Eine Generatorbibliothek pflegen

Für **Erstellung** brauchen Sie die Rolle eines Konstrukteurs. In einer Organisation auf einem Server ist das die Rolle für den Dienst Konfigurator: Mit der Rolle Benutzer generieren Sie aus veröffentlichten Bibliotheken.

1. Wählen Sie links eine Art von Objekt, zum Beispiel **Bibliotheken**, **Makro-Typicals** oder **Konfiguratoren**.
2. Geben Sie einen Namen ein und klicken Sie auf **Erstellen**. **Umbenennen**, **Vervielfältigen** und **Löschen** gelten für das gewählte Objekt.
3. **Veröffentlichen** hält den Stand der Bibliothek als neue Version für ihre Anwender fest.
4. **Teilen** legt die Bibliothek mit allen Versionen und den Dateien, die sie verwendet, auf den [Server](collaboration.md) Ihrer Organisation. Teilen Sie sie erneut, wird sie dort ersetzt. **Freigegebene importieren** übernimmt von dort die Bibliotheken, die Sie noch nicht haben, mit ihren Dateien. Eine gleichnamige Datei in Ihrem Makroverzeichnis bleibt, wie sie ist, und eine Meldung nennt sie, wenn sie sich unterscheidet.

Jede Änderung wird sofort gespeichert. Die Version, die Anwender sehen, bleibt, wie sie war, bis Sie erneut veröffentlichen.

<a id="author-typical"></a>
### Ein Typical schreiben

1. Erstellen Sie ein Typical unter **Makro-Typicals**. Geben Sie ihm mit **Neue Variable** eine Variable für alles, was ein Anwender entscheiden muss.
2. Wählen Sie eine Variable, um ihren Typ, ihre **Auswahlwerte**, ihren **Standardwert** und die Bedingung zu ändern, unter der sie abgefragt wird, **Sichtbar, wenn**.
3. Klicken Sie auf **Makro hinzufügen…** und wählen Sie ein Makro aus dem Makroverzeichnis. Wählen Sie es in der Liste, um seine Regeln zu sehen.
4. Legen Sie **Status** und **Position** des Makros fest und was seine eigenen Variablen bekommen: einen festen Wert, eine Variable des Typicals oder eine Formel. **Variable erzeugen** macht aus einer Variable des Makros eine des Typicals.
5. Erstellen Sie einen Konfigurator. **Elemente hinzufügen…** nimmt Typicals in ihn auf.

* Eine Typical-Gruppe enthält andere Typicals, sodass mehrere zusammen kommen. Mit **Variablen in die Gruppe importieren** fragt der Fragebogen ihre Variablen für die Gruppe ab.
* Ein Bauraum-Typical enthält ein 3D-Makro eines Schranks. Geben Sie jeder Tragschiene die Funktionsdefinitionen der Betriebsmittel, die darauf sitzen.
* Ein Skript-Typical führt ein Skript aus, nachdem die Seiten generiert sind.
* **Verwendung der Variablen** und **Verwendung des Makros** zeigen, wo etwas gebraucht wird, bevor Sie es ändern. Bekommt eine Variable einen neuen Namen, gilt er in jeder Formel, die sie liest.
* Ein Klick mit Strg wählt mehrere Zeilen. **Verschieben** setzt sie an eine andere Position.

<a id="formula-editor"></a>
### Eine Formel schreiben

Ein Text, der mit `=` beginnt, ist eine Formel, zum Beispiel `='Feeder ' + Motor`. Der **Formeleditor** zeigt lange Formeln auf mehreren Zeilen. Strg+Leertaste listet die Variablen, die Sie verwenden können. Ein Fehler steht schon beim Tippen unter dem Feld.

<a id="create-order"></a>
### Fertigungsaufträge anlegen und verwalten

Stellen Sie den [Schaltschrankaufbau](panel.md) fertig, verlegen Sie die Drähte und [verbinden Sie sich mit dem Server](collaboration.md#connect).

1. Wählen Sie {cmd:tools.production_client} und öffnen Sie die **Administration** mit ihrem Zugangscode.
2. Wählen Sie **Aufträge verwalten** und dann **Neuer Auftrag…**. Ein Auftrag kommt aus dem geöffneten Projekt, einer Projektsicherung oder einer Tabelle. **Vorlage speichern…** schreibt eine leere Tabelle mit den richtigen Spalten.
3. Geben Sie einen Namen an. Eine Serie ergibt mehrere gleiche Aufträge; ihre Arbeitsplätze werden der Reihe nach vergeben.
4. Markieren Sie Aufträge in der Liste, um sie zusammen umzubenennen, zuzuweisen oder zu löschen.

* **Aktualisieren…** vergleicht einen Auftrag mit einem neueren Stand seines Projekts. **Prüfansicht** listet auf, was sich ändert, bevor etwas geschieht. Erledigte Arbeit, Kommentare, Tags und Sperren bleiben.
* **Anweisungen…** fügt hinzu, was die Werkstatt lesen muss, für den ganzen Auftrag, einen Arbeitsschritt oder einen Eintrag. Sie können aus einer Datei kommen.
* **Link kopieren** gibt eine Adresse, die den Auftrag bei seinem Arbeitsschritt öffnet.

<a id="production-package"></a>
### Ein Paket für eine andere Anwendung exportieren

{cmd:file.export_production_package} schreibt ein Archiv mit den Bauräumen, ihren 3D-Grafiken, den Seiten und den verlegten Drähten. Eine Anwendung zur Montageführung liest es. Ohne **Gesamtes Projekt** enthält das Archiv, was in den Navigatoren gewählt ist.

<a id="work-order"></a>
### Einen Auftrag abarbeiten

1. {cmd:tools.production_client} schaltet das Fenster auf die Werkstattansicht um.
2. Wählen Sie Ihren Arbeitsplatz und melden Sie sich an, oder geben Sie den Zugangscode der **Administration** ein. Wählen Sie den Auftrag und einen Arbeitsschritt: **Schienen und Kanäle**, **Komponenten** oder **Verbindungen**.
3. Die Liste zeigt die Einträge, und die 3D-Ansicht zeigt, wo der gewählte sitzt. Klicken Sie auf **Montieren**, wenn ein Eintrag eingebaut ist; der nächste offene folgt.
4. Kennzeichnen Sie einen falschen Eintrag als **Fehlerhaft** und schreiben Sie einen Kommentar.

* Die Suche findet einen Eintrag über sein [Kennzeichen](glossary.md#device-tag) oder durch Scannen seines Barcodes.
* Mit **Mehrere markieren** markiert ein Klick Einträge, und eine Aktion gilt dann für alle.
* Die 3D-Ansicht zeigt die Formen der Artikel, die Drähte und die Bohrungen. Wählen Sie einen Draht, um seinen Weg zu sehen; **Gehe zu Quelle** und **Gehe zu Ziel** zeigen seine Enden.
* **Schaltplanseite anzeigen** zeigt ein Bild der Seite, auf der der Eintrag gezeichnet ist. Mit Strg und dem Mausrad vergrößern Sie, durch Ziehen verschieben Sie; **Ganze Seite** passt sie wieder ein. Nur Aufträge aus dem geöffneten Projekt haben diese Bilder.
* **Gruppieren** verbindet nebeneinanderliegende Klemmen mit demselben Artikel. Sie werden dann zusammen bearbeitet.
* **Artikelportal** öffnet die Webseite eines Artikels, sobald der Administrator die Adresse angegeben hat.
* Die 3D-Ansicht kann das Fenster füllen oder ein eigenes Fenster sein, zum Beispiel auf einem zweiten Bildschirm.
* **Fertigung verlassen** kehrt zum normalen Fenster zurück.

<a id="print-labels"></a>
### Etiketten drucken und Drähte an eine Maschine senden

**Etiketten drucken** druckt ein Etikett für jeden markierten Eintrag oder für alle Einträge des Arbeitsschritts. Unter **Meine Einstellungen** wählen Sie, was ein Drahtetikett zeigt, und die Größe der Etiketten für einen normalen Drucker.

Ein Arbeitsplatz kann einen Etikettendrucker oder eine Maschine haben, die Drähte zuschneidet. Beides richtet der Administrator beim Arbeitsplatz ein. **Markierte Drähte senden** gibt die Drähte an die Maschine. **Datei der Maschine einlesen…** liest, in welchem Halter jeder fertige Draht liegt.

<a id="order-items"></a>
### Eigenschaften eines Eintrags nachsehen und ändern

**Eigenschaften** zeigt alles, was der Auftrag über einen Eintrag weiß. **Änderungen** listet auf, wer was geändert hat, mit dem Wert vorher und nachher.

**Eigenschaften bearbeiten** berichtigt die markierten Einträge. Welche Eigenschaften sich ändern lassen und auf welche Werte, legt der Administrator je Arbeitsschritt fest. Ein Auftrag aus einer Tabelle kann auch neue Einträge bekommen. Ein gesperrter Eintrag ändert sich erst nach **Entsperren**.

<a id="order-annotations"></a>
### Kommentieren und Anweisungen lesen

**Anmerkungen** zeigt die Kommentare und die Anweisungen des Auftrags.

* Kommentare lassen sich mit ihren Dateien per E-Mail senden. Den Mailserver richtet der Administrator ein.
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
* **Spaltenschemata**, **Eigenschaftslisten** und **Schaltflächenschemata**: woraus gewählt werden kann. Ziehen Sie eine Spalte, um sie zu verschieben.
* **Artikelportal**: die Webadresse eines Artikels, mit `{part}` an der Stelle der Artikelnummer.
* **Mailserver**: der Server, der Kommentare sendet. Das Passwort geht nur über eine verschlüsselte Verbindung. Geben Sie es neu ein, wenn Sie die Adresse oder den Port ändern.
* **Tags**: die Zeichen, die sich an Einträge setzen lassen, jedes mit einer Farbe oder einer Grafik.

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
