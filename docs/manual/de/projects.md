# Projekte

Ein Projekt enthält alles zu einer Maschine oder Anlage: Seiten, Betriebsmittel, Verbindungen, Artikel, Auswertungen und Einstellungen. Es ist eine `.ssch`-Datei mit einem gleichnamigen Datenordner daneben. Verschieben oder kopieren Sie immer beide, oder nehmen Sie die Befehle dieses Kapitels, die das tun.

## Grundlagen

<a id="structure"></a>
### Strukturkennzeichen

Seiten und Betriebsmittel werden nach [Strukturkennzeichen](glossary.md#structure-identifier) geordnet. Die häufigsten sind das Funktionskennzeichen mit dem Vorzeichen `=`, das Ortskennzeichen mit `+` und die Dokumentart mit `&`. Die Seite `=M1+CAB/2` ist Seite 2 der Funktion M1 am Ort CAB.

Die Eigenschaften des Projekts legen fest, welche Kennzeichen Seiten benennen und welche Betriebsmittel. {cmd:data.structure_identifiers} listet die Kennzeichen mit Beschreibung und Reihenfolge auf.

<a id="template"></a>
### Basisprojekte

Ein Basisprojekt ist eine Vorlage: Seiten, Einstellungen, Struktur und [Stammdaten](glossary.md#master-data) für neue Projekte. Meist stellt Ihre Firma eines bereit. Ohne Basisprojekt ist ein neues Projekt leer.

<a id="modes"></a>
### Öffnungsarten und mehrere Benutzer

Mehrere Personen können ein Projekt gleichzeitig öffnen. Während jemand ein Objekt bearbeitet, können andere es lesen, aber nicht ändern. Änderungen der anderen erscheinen nach einer Aktualisierung.

Im Modus **Exklusiv** kann niemand sonst das Projekt öffnen. Im Modus **Schreibgeschützt** können Sie es nicht ändern.

<a id="revisions"></a>
### Revisionen

Es gibt zwei Wege, festzuhalten, was sich nach der Freigabe eines Projekts geändert hat:

* Änderungsverfolgung: {cmd:data.revision_generate} beginnt eine neue Revision. Seiten, die Sie danach ändern, gelten als Entwurf, bis Sie sie abschließen.
* Vergleich: Ein Referenzprojekt ist eine schreibgeschützte Kopie. Später vergleichen Sie das Projekt damit und sehen jede abweichende Eigenschaft.

## Vorgehensweise

<a id="new"></a>
### Ein Projekt anlegen

1. Wählen Sie {cmd:project.new}.
2. Geben Sie **Projektname** und **Speicherort** ein.
3. Wählen Sie ein **Basisprojekt**, oder lassen Sie das Feld für ein leeres Projekt frei.
4. Geben Sie bei Bedarf Erstellungsdatum und Ersteller an. Sonst kommen sie aus dem Basisprojekt.
5. Klicken Sie auf **Erstellen**.

<a id="open"></a>
### Ein Projekt öffnen

1. Wählen Sie {cmd:project.open}.
2. Klicken Sie auf ein zuletzt benutztes Projekt, oder wählen Sie die **Projektdatei** mit **Durchsuchen…**. Die Nadel hält ein Projekt in der Liste.
3. Wählen Sie den **Modus** und klicken Sie auf **Öffnen**.

Hat eine ältere Version des Programms das Projekt erstellt, fragt das Programm, bevor es das Projekt umwandelt. Die alten Daten bleiben daneben liegen, aber ältere Versionen können das umgewandelte Projekt nicht öffnen.

Das Programm fragt auch, wenn das Projekt in einem Ordner liegt, den ein Synchronisierungsdienst kopiert, denn solche Dienste können eine offene Datenbank beschädigen. Legen Sie gemeinsame Projekte stattdessen auf einen Dateiserver.

<a id="information"></a>
### Projekteigenschaften, Struktur und Statistik

{cmd:app.backstage} öffnet die Seite **Informationen**.

* **Eigenschaften** bearbeitet die Daten des Projekts, etwa Auftragsnummer und Kunde. **Neu…** fügt eine Eigenschaft hinzu. **Umbenennen** benennt das Projekt mit seinen Dateien um.
* Die Einstellungen der Struktur dort legen fest, welche Kennzeichen Seiten und Betriebsmittel benennen und welche Vorzeichen und Trennzeichen gelten.
* **Statistik** zählt die Seiten nach Seitentyp und zeigt, wer das Projekt geöffnet hat.

{cmd:project.read_customer_data} übernimmt eine Adresse aus der Artikeldatenbank.

<a id="read-customer"></a>
### Kundendaten einlesen

1. Wählen Sie {cmd:project.read_customer_data}.
2. Wählen Sie die Adresse und ob sie Ersteller, Kunde oder Endkunde des Projekts wird.

<a id="identifiers"></a>
### Strukturkennzeichen verwalten

1. Wählen Sie {cmd:data.structure_identifiers} und dann die Art des Kennzeichens.
2. Ändern Sie Bezeichnungen und Beschreibungen in der Tabelle. Verschieben Sie Zeilen nach oben oder unten, um die Reihenfolge der Seiten zu ändern.
3. **Anwenden** oder **OK** führt die Änderungen im ganzen Projekt aus.

Das Übernehmen benennt die Kennzeichen auf allen Seiten und Betriebsmitteln um, legt gleich gewordene zusammen und sortiert die Seiten neu. Das lässt sich nicht rückgängig machen, darum fragt das Programm vorher.

Geben Sie ein Kennzeichen ein, das es noch nicht gibt, etwa im Dialog einer Seite, fragt das Programm, an welche Stelle der Reihenfolge es gehört.

<a id="basic-project"></a>
### Ein Projekt als Vorlage speichern

{cmd:project.save_basic} speichert das ganze Projekt als Basisprojekt. Geben Sie **Name** und **Ordner** an.

<a id="copy-delete"></a>
### Ein Projekt kopieren oder löschen

* {cmd:project.copy} kopiert das Projekt ganz oder teilweise, etwa ohne seine Auswertungen.
* {cmd:project.delete} schließt das Projekt und legt es mit seinem Datenordner in den Papierkorb Ihres Rechners.

<a id="backup"></a>
### Sichern und wiederherstellen

1. Wählen Sie {cmd:project.backup}.
2. Geben Sie eine **Beschreibung** ein und wählen Sie **Sicherungsverzeichnis** und **Methode**. Eine Sicherung lässt sich in Teile aufteilen.
3. Haken Sie **Referenzierte Dokumente in die Sicherung kopieren** an, um verknüpfte Dateien mitzunehmen.
4. Klicken Sie auf **Sichern**.

{cmd:project.restore} listet die Sicherungen eines Verzeichnisses auf. Wählen Sie eine oder mehrere und das **Zielverzeichnis**. Bevor ein vorhandenes Projekt ersetzt wird, nennt das Programm es und fragt.

{cmd:project.store_files} kopiert Dokumente, Bilder und verlinkte Dateien, auf die das Projekt verweist, in seinen Ordner.

<a id="management"></a>
### Viele Projekte verwalten

{cmd:project.management} listet die Projekte der Ordner, die Sie laden, mit ihren Eigenschaften auf.

1. Legen Sie beim ersten Mal mit **Neue Datenbank…** eine Datenbank an.
2. **Verzeichnis laden…** nimmt die Projekte eines Ordners auf.
3. Wählen Sie Projekte aus und dann, was geschehen soll: öffnen, kopieren, sichern, komprimieren, bereinigen, prüfen, exportieren oder Stammdaten abgleichen. Die Befehle arbeiten mit mehreren Projekten auf einmal.

**Aus der Projektverwaltung entfernen** nimmt ein Projekt nur aus der Liste.

<a id="synchronize"></a>
### Ein Projekt in Ordnung halten

* {cmd:project.sync_data} übernimmt Einstellungen und [Schemata](glossary.md#scheme) aus einem anderen Projekt.
* {cmd:tools.compress} entfernt Daten, die das Projekt nicht mehr braucht, etwa nicht platzierte Objekte oder unbenutzte Stammdaten, so weit das gewählte Schema es vorsieht.
* {cmd:tools.clean_up} berichtigt Klemmen- und Steckerdaten nach einem Schema.
* {cmd:project.reorganize} verkleinert die Datenbank des Projekts, nachdem viel gelöscht wurde.

<a id="revise"></a>
### Änderungen mit Revisionen verfolgen

1. {cmd:data.revision_generate}: Geben Sie den Namen der Revision und einen Kommentar ein.
2. Arbeiten Sie weiter. Jede geänderte Seite wird als Entwurf markiert.
3. {cmd:data.revision_complete_pages}: Geben Sie für die ausgewählten Seiten **Revisionsindex**, **Beschreibung** und **Änderungsgrund** ein. **Auswertungen vor dem Abschließen aktualisieren** bringt zuerst die Auswertungen auf den Stand.
4. {cmd:data.revision_complete_project} schließt die übrigen Seiten ab und schützt das Projekt vor Änderungen. {cmd:data.revision_remove_protection} macht es wieder bearbeitbar.

{cmd:data.revision_edit} listet die Revisionen mit ihren Seiten auf, führt sie zusammen und löscht die letzte. {cmd:data.revision_deleted_pages} zeigt, was inzwischen gelöscht wurde. {cmd:data.revision_delete_markers} entfernt die Markierungen von ausgewählten Seiten oder dem Projekt.

<a id="compare"></a>
### Ein Projekt mit einem früheren Stand vergleichen

1. {cmd:data.reference_generate} erstellt die schreibgeschützte Kopie. Tun Sie das, wenn Sie ein Projekt übergeben.
2. Wählen Sie später {cmd:data.compare_projects}, das Referenzprojekt und was verglichen wird.
3. Die Ergebnisse nennen zu jeder Abweichung den alten und den neuen Wert. **Gehe zu (Grafik)** zeigt das Objekt auf seiner Seite. **Auf alten Wert zurücksetzen** nimmt eine Änderung zurück.
4. {cmd:data.revision_add_markers} markiert die Abweichungen auf den Seiten.

<a id="verify"></a>
### Ein Projekt gegen einen Standard prüfen

{cmd:tools.verify_project} vergleicht das Projekt mit einem Vergleichsprojekt: Einstellungen, Eigenschaften, Strukturen und Ebenen, auf Wunsch auch mit den Projektprüfungen. Das Ergebnis nennt zu jedem Punkt einen Status.

<a id="protect"></a>
### Objekte schützen und Konflikte lösen

* Wählen Sie Objekte aus und dann {cmd:edit.protection}. **Änderungsschutz** verbietet, sie zu ändern und zu löschen. **Geräteschutz** bewahrt ihr [Betriebsmittelkennzeichen](glossary.md#device-tag) vor einer neuen Nummerierung.
* {cmd:edit.device_protection_on} und {cmd:edit.device_protection_off} tun Letzteres direkt.
* Das Konfliktfenster erscheint, wenn Sie etwas bearbeiten, das gerade jemand anders bearbeitet. Es nennt die Person, mit Telefon und E-Mail, falls eingetragen. Schließen Sie es; die Daten bleiben lesbar.

<a id="rights"></a>
### Benutzer und Rechte einrichten

{cmd:settings.rights_management} ist für Administratoren. Wählen Sie die Betriebsart, legen Sie Benutzer und Rechtegruppen an und haken Sie an, welche Befehle und Daten jede Gruppe benutzen darf. Ein Benutzer hat die Rechte seiner Gruppen. Befehle ohne Recht werden nicht angeboten, und der Inhalt von Fenstern ohne Recht lässt sich nicht ändern.

* **Aus dem Betriebssystem importieren…** übernimmt Benutzer und Gruppen dieses Rechners oder seiner Domäne, **Vom Server importieren…** die Konten und Teams des Datenverwaltungsservers. Mit den Konten des Servers ist jeder als das Konto angemeldet, das mit dem Server verbunden ist.
* Bevor Sie die Betriebsart wechseln, nehmen Sie einen Benutzer, der sich mit ihr anmelden kann, in **Administratoren** auf. Sonst lehnt das Programm ab, weil danach niemand die Rechte ändern könnte.
* **Speicherort der Rechtedatenbank** ist ebenfalls Administratoren vorbehalten. Für ein Team legen Sie sie in einen gemeinsamen Ordner, den andere nur lesen können. Mit **Lokale Kopie von** kopiert ein Arbeitsplatz die zentrale Datenbank bei jedem Start und arbeitet ohne Netzwerk mit der Kopie.

Rechte im Programm ersetzen nicht die des Dateisystems: Wer eine Datei schreiben darf, kann sie mit anderen Programmen ändern.

<a id="sections"></a>
### Ein Projekt unter Bearbeitern aufteilen

* {cmd:project.working_sections}: Ein Arbeitsbereich im Projekt ist ein Teil, den ein Seitenfilter beschreibt. Aktivieren Sie Ihren, und Sie ändern nur diesen Teil. {cmd:project.working_sections_admin} legt die Teile für alle fest.
* {cmd:project.subprojects} lagert einen Teil als eigenes Projekt aus, etwa für einen Zulieferer. Im Hauptprojekt ist er gesperrt, bis **Zurückspeichern** ihn zurückholt.

<a id="exchange"></a>
### Projektdaten mit anderen Programmen austauschen

* {cmd:project.export_xml} schreibt das ganze Projekt in eine Austauschdatei, {cmd:project.import_xml} macht daraus ein Projekt.
* {cmd:data.external_edit} schreibt Seiten, Funktionen, Verbindungen oder Artikel in eine Tabelle, die Sie in einer Tabellenkalkulation bearbeiten. Das Schema bestimmt Dateityp und Spalten und welche Spalten geändert werden dürfen. {cmd:data.external_import} liest die Datei zurück und ändert nur, was dort geändert wurde.

## Referenz

<a id="files"></a>
### Dateien eines Projekts

| Datei | Inhalt |
|---|---|
| `Name.ssch` | die Projektdatei, die Sie öffnen |
| `Name.sschdata` | der Ordner mit Datenbank, Bildern und abgelegten Dokumenten |

Sicherungen sind einzelne Dateien. Ein gelöschtes Projekt liegt im Papierkorb des Betriebssystems und ist nicht verloren.
