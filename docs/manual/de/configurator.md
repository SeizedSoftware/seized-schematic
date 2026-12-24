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
* **Struktur generieren** zeigt vorher, welche Seiten entstehen. Die Struktur steht unter dem Projektkatalog; ein Klick auf eine Komponente darin führt zur Komponente im Projekt.
* **IO aktualisieren** vergibt die fehlenden SPS-Adressen. **IO überschreiben** vergibt alle neu.

Formulare können Schaltflächen enthalten, die einzelne Seiten oder 3D-Bauräume erzeugen.

Ein Schaltplan wird nach jeder Änderung der Werte neu generiert. Seiten, die Sie selbst gezeichnet haben, bleiben. Hat sich die Vorlage seitdem geändert, generieren Sie einmal das ganze Projekt.

**Komponente im Konfigurator öffnen** führt von einem generierten Objekt oder von seiner Seite zurück zu der Komponente, aus der es entstanden ist. Die Einstellungen unter Konfigurator, Schaltplangenerierung sagen, was generierte Seiten behalten: Makrokästen, Platzhalterobjekte und die Texte, die sagen, wo Teilbilder hinkommen.

<a id="workbench"></a>
### Ein Modell bauen

1. Legen Sie im Bibliothekskatalog eine Bibliothek, eine Unit und eine Klasse an.
2. Öffnen Sie die Klasse. Fügen Sie Parameter mit Typ, Vorgabe und zulässigen Werten hinzu.
3. Weisen Sie Makros als Ressourcen zu und verbinden Sie ihre Platzhalter mit Parametern.
4. Legen Sie im Projektkatalog ein Projekt an und ziehen Sie Klassen darauf, um Komponenten zu bilden.
5. Wählen Sie eine Komponente und geben Sie zum Testen Werte in den Eigenschaften ein.

In einem Formelfeld listet Strg+Leertaste auf, was dort stehen kann. Die Klammer an der Schreibmarke und ihr Gegenstück sind markiert. F2 oder die Schaltfläche neben dem Feld öffnet den Formeleditor mit Suchen und Ersetzen, Rückgängig und einer Zeile für das, was an der Formel falsch ist.

Eine Formel, die im Projekt stimmt, kann die der Klasse werden. **In die Bibliothek verschieben** in den Eigenschaften schreibt sie in die Klasse der Komponente. **In die installierte Komponente verschieben** schreibt sie in die Klasse, die die Komponente mitgebracht hat. Im Klasseneditor macht **In diese Komponente verschieben** aus einem Wert einer installierten Komponente einen Parameter der Klasse, den die installierte dann liest.

Das Kontextmenü eines Objekts enthält, was sich mit ihm tun lässt: öffnen, löschen, eine Komponente aus einer Klasse bilden oder ein Projekt in der Projektperspektive öffnen, in diesem Fenster oder in einem eigenen. Strg+Klick markiert mehrere Objekte, Alt+Klick öffnet die Klasse einer Komponente. **Vervielfältigen** kopiert eine Klasse; die Kopie kennt ihr Original. In einem noch leeren Projekt fragt **Hinzufügen** nach einer Ebene und listet dann deren Komponenten auf, von denen sich mehrere auf einmal einfügen lassen. **Ansicht zeigen** im Bibliothekskatalog öffnet die anderen Ansichten. **Anheften** in einem Editor hält eine Seite neben der nächsten gewählten sichtbar.

Eine Ressource lässt sich von ihrer Komponente aus bearbeiten. **Ressource bearbeiten** öffnet ein Makro als eigenes Projekt; wenn Sie dieses Projekt schließen, wird das Makro in die Komponente gespeichert. Hat das Makro neue Variablen, zeigt eine Liste sie an, und **Übertragen** macht Parameter daraus. Welches Programm welchen Dateityp öffnet, ist eine Einstellung: **Editoren der Ressourcen**.

Eine Aktion stellt Befehle in ein Kontextmenü. Geben Sie im Bibliothekskatalog einen Namen ein und klicken Sie auf **Neue Aktion**. Wählen Sie dann die Klasse, für die sie gilt, wo sie angeboten wird und die Befehle, die sie der Reihe nach ausführt.

<a id="config-forms"></a>
### Formulare bauen

Ein Formular ist ein XML-Dokument in einer Klasse. Das Fenster mit dem Formularquelltext bearbeitet es als Text oder als Baum. Es bietet die an der Schreibmarke erlaubten Elemente an und listet Fehler auf.

**Zuführungsbeispiel hinzufügen** im Bibliothekskatalog fügt ein kleines Beispielmodell ein. Das Formular „Elements“ seiner Klasse Feeder enthält die üblichen Elemente, die Sie in eigene Formulare kopieren können. Für einen anderen XML-Editor nehmen Sie die Schemadatei formui.xsd aus dem Ordner des Programms.

<a id="config-3d"></a>
### Einen Schaltschrank in 3D beschreiben

Komponenten eines Bauraums stehen für den Schrank, seine Montageplatte, Schienen, Kanäle, Sammelschienen und Geräte.

* Geben Sie einer Komponente eine Artikelnummer. Ihre Größe, ihr 3D-Makro und ihr Bohrbild kommen dann aus der Artikeldatenbank. Die Artikeldatenbank des Modells wird in **Modellvariablen…** eingestellt; ohne sie benutzt der Konfigurator die geöffnete.
* Eine Koordinate zählt von der linken unteren Ecke der Fläche. Statt mit einer Koordinate lässt sich eine Komponente an einem Punkt einer anderen platzieren, zum Beispiel ein Ausschnitt in der Tür vor einem Schalter auf einer Schiene.
* Eine Tür hat zwei Flächen, `Outside` und `Inside`.

<a id="config-plc"></a>
### Ein SPS-Programm generieren

Eine SPS-Disziplin schreibt das Programm aus Vorlagen. Wählen Sie in ihren Eigenschaften eine **Symboltabelle**, wenn das Zielwerkzeug eine braucht: sie listet die verbundenen Sensoren und Aktoren mit ihren Adressen auf. **Befehl des SPS-Werkzeugs** in den Einstellungen startet nach jeder Generierung ein Programm, das die Dateien übernimmt.

<a id="config-analysis"></a>
### Fehler in einem Modell finden

* Die Suche findet Text in Formeln, Objekte nach Art, **Fehlgeschlagene Formelergebnisse** und **Unbenutzte Objekte**. **Modell prüfen** sucht im ganzen Modell nach Fehlern, auch nach fehlenden Ressourcendateien. Eine Suche läuft neben dem Fenster und lässt sich abbrechen.
* **Kopierquellen pflegen** und **Absolute Typnamen pflegen** bringen in Ordnung, worauf Kopien und Formeln verweisen, nachdem Klassen gelöscht und neu angelegt wurden.
* In der Analyse zeigt **Beziehungen**, was ein gewähltes Objekt benutzt und was es benutzt. **Formelinspektor** berechnet einen Parameter Schritt für Schritt und zeigt die gelesenen Werte. Ein Ergebnis, das Komponenten nennt, öffnet sie.
* Das Meldungsprotokoll listet auf, was in der Arbeitsumgebung getan wurde, mit Warnungen und Fehlern. Neue Meldungen sind fett. Das Protokoll bleibt erhalten, wenn das Programm geschlossen wird.

<a id="config-exchange"></a>
### Gemeinsam an einem Modell arbeiten

Das Fenster für die Teamarbeit verbindet Ihr Modell mit einem gemeinsamen Modell, einer Datei auf einem gemeinsamen Laufwerk, die in den Einstellungen steht.

* **Veröffentlichen** schreibt Ihren Stand mit einem Kommentar in das gemeinsame Modell.
* **Änderungen abrufen und anwenden** übernimmt, was andere veröffentlicht haben. Haben beide Seiten dasselbe geändert, wählen Sie bei jedem Konflikt, was gilt.
* **Lokale Änderungen verwerfen** kehrt zum gemeinsamen Stand zurück.

Ein Modell kann auch auf dem Server liegen, mit dem das Programm verbunden ist. **Datenbasis wechseln** im Bibliothekskatalog listet die Modelle des Servers auf und legt neue an. **Speichern** sendet Ihre Änderungen dorthin und übernimmt, was andere inzwischen gespeichert haben. Ohne Verbindung bleiben Ihre Änderungen auf Ihrem Computer, bis Sie erneut speichern.

Während jemand veröffentlicht, warten die anderen. **Veröffentlichen** sagt, wer es ist.

**Modelldaten exportieren…** schreibt Bibliotheken und Projekte in eine Datei. Was eine Bibliothek oder ein Projekt braucht, geht mit. Eine Einheit ohne Häkchen bleibt weg; wer die Datei importiert, behält die eigene. **Modelldaten importieren…** liest eine solche Datei und fragt, wie:

* **Hinzufügen** übernimmt, was neu ist, und ändert nichts, was Sie haben.
* **Überschreiben** macht Ihr Modell zu dem, was die Datei enthält, und löscht, was in der Datei fehlt.
* **Hinzufügen/Überschreiben (zusammenführen)** vergleicht beide mit einem gemeinsamen Stand und zeigt die Konflikte, über die Sie entscheiden.

**Modellvariablen…** öffnet Werte außerhalb der Klassen, zum Beispiel eine Preisliste für einen Kunden.

<a id="config-sources"></a>
### Daten und Bilder aus Dateien und Datenbanken verwenden

Über eine Datenquelle lesen Formeln Tabellen. Geben Sie im Bibliothekskatalog einen Namen ein und klicken Sie auf **Neue Datenquelle**. Das Programm liest CSV-Dateien, SQLite-Dateien, Datenbanken eines Office-Pakets, PostgreSQL und SQL Server. Oracle, Java DB und andere Datenbanken brauchen den Java-Treiber ihres Herstellers und Java auf Ihrem Computer.

* **Zeilen anzeigen** zeigt, was die Datenquelle antwortet.
* Das Kennwort wird verschlüsselt gespeichert. Es öffnet sich nur auf Computern mit demselben Schlüssel; andere geben es also neu ein.
* **Internalisieren** legt die Datei in das Modell, damit das Modell ohne sie auskommt. **Ressource bearbeiten** öffnet die Datei. Haben Sie eine Datei aus dem Modell geändert, klicken Sie auf **Bearbeitete Datei übernehmen**.

**Neues Bild** stellt Formularen ein Bild bereit. Ein Bildregister sagt, welches Bild zu welcher Komponente gehört; klicken Sie auf **Neues Bildregister** und füllen Sie seine Tabelle aus. **Bildregister erweitern** ergänzt Bilder aus einer anderen Bibliothek, ohne das Register zu ändern.

Einen ganzen Ordner mit Bildern oder Datendateien importieren Sie mit **Modell aus Ressourcen erzeugen** in den Eigenschaften einer Bibliothek.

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

Ein Formular kann auch eine Webseite zeigen. Manche Seiten verbieten das: Benutzen Sie dann den Link unter der Seite. Unter Linux braucht das Desktop-Programm dafür WebKitGTK und eine Sitzung mit X11, sonst zeigt es nur den Link.
