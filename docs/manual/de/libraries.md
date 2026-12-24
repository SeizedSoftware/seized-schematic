# Symbolbibliotheken, Formulare und Normblätter

Symbole, [Normblätter](glossary.md#plot-frame), Formulare für Auswertungen und [Makros](glossary.md#macro) sind [Stammdaten](glossary.md#master-data). Sie liegen in Ordnern, die alle Projekte gemeinsam nutzen, und jedes Projekt behält eine Kopie dessen, was es verwendet. Dieses Kapitel zeigt, wie Sie sie bearbeiten und beide Seiten gleich halten.

## Grundlagen

<a id="master-data"></a>
### Gemeinsame Ordner und Kopien im Projekt

Ein Projekt speichert die Bibliotheken, Normblätter und Formulare, die es verwendet. Deshalb sieht es auf jedem Rechner gleich aus und ändert sich nicht, wenn jemand den gemeinsamen Ordner bearbeitet. Um Änderungen zu übernehmen, gleichen Sie das Projekt ab.

Die Einstellungen nennen die Ordner, unter den Verzeichnissen der Station oder der Firma. Ein benannter Satz von Ordnern ist ein Verzeichnisschema.

<a id="editors"></a>
### Die drei Editoren

Der Symboleditor, der Formulareditor und der Normblatteditor arbeiten gleich:

* Ein geöffnetes Symbol, Formular oder Normblatt erscheint als Seite. Ihr Projekt wartet im Hintergrund.
* Sie zeichnen mit den üblichen [Zeichenbefehlen](drawing.md). Das Register **Stammdaten** enthält die besonderen Elemente.
* Speichern schreibt die Dateien in den gemeinsamen Ordner. Das Schließen des Editors führt zurück zu Ihrem Projekt.

<a id="form-structure"></a>
### Wie ein Formular arbeitet

Ein Formular ist die Vorlage einer [Auswertungsseite](reports.md). Dynamische Bereiche sagen, was mit ihrem Inhalt geschieht:

| Bereich | Wird ausgegeben |
|---|---|
| **Kopfzeile**, **Fußzeile** | einmal je Auswertung oder Seite |
| **Datenkopfbereich** | über jeder Gruppe von Daten |
| **Datenbereich** | einmal je Eintrag, zum Beispiel je Klemme |
| **Bedingter Bereich** | nur wenn die Bedingung erfüllt ist |

Platzhaltertexte in einem Bereich werden mit den Eigenschaften des Eintrags gefüllt. Sondertexte zeigen Daten der Seite oder des Projekts.

## Vorgehensweise

<a id="project-libraries"></a>
### Die Symbolbibliotheken eines Projekts wählen

1. Wählen Sie {cmd:master.symbol_libraries}.
2. Fügen Sie eine Bibliothek mit **Symbolbibliothek hinzufügen…** hinzu. Das Vorzeichen bestimmt die Reihenfolge in der Symbolauswahl.
3. {cmd:master.update_symbol_libraries} übernimmt geänderte Grafik aus den Dateien. Die Funktionen platzierter Symbole bleiben, wie sie sind.

<a id="synchronise"></a>
### Stammdaten abgleichen

* {cmd:master.synchronize_project} zeigt die Stammdaten des Projekts und die gemeinsamen Ordner nebeneinander. Übertragen Sie Einträge in beide Richtungen.
* {cmd:master.update_project} ersetzt ältere Einträge des Projekts. {cmd:master.complete_project} holt, was das Projekt verwendet, aber nicht enthält.
* {cmd:master.synchronize_system} vergleicht die gemeinsamen Ordner mit dem, was mit dem Programm kam. Nach einem Update des Programms fragt es beim Start, ob neue Einträge übernommen werden.

<a id="backup-master-data"></a>
### Stammdaten sichern

{cmd:master.backup_master_data} schreibt Stammdaten einer Art in eine Sicherungsdatei. {cmd:master.restore_master_data} holt sie zurück, in ihren Ordner oder in einen Unterordner.

<a id="cloud-master-data"></a>
### Stammdaten über den Server teilen

{cmd:data.cloud_master_data} vergleicht Ihre Ordner mit dem [Schema](glossary.md#scheme) auf dem [Datenverwaltungsserver](collaboration.md) und überträgt Einträge. Hat der Server neuere Stammdaten, bietet das Programm beim Start an, sie herunterzuladen. In den Listen ist eine Symbolbibliothek ein Eintrag.

Die Übertragung läuft im Hintergrund. Die Statusleiste zeigt den Fortschritt, und **Stoppen** beendet sie nach der laufenden Datei. Die betroffenen Symbolbibliotheken können bis dahin nicht bearbeitet werden. Dateien, die Sie selbst in die Ordner eines Cloud-Schemas legen, sind beim nächsten Öffnen des Fensters zum Hochladen ausgewählt.

<a id="symbols"></a>
### Ein Symbol anlegen und bearbeiten

1. Wählen Sie {cmd:master.new_symbol}. Wählen Sie Bibliothek, Nummer und Name. Oder öffnen Sie ein vorhandenes mit {cmd:master.symbols}, oder kopieren Sie eines mit {cmd:master.copy_symbols}.
2. Zeichnen Sie die Grafik.
3. Platzieren Sie die Anschlüsse mit {cmd:insert.symbol_point}.
4. Platzieren Sie die Eigenschaften, die das Symbol zeigt, mit {cmd:insert.symbol_property}.
5. {cmd:master.check_symbols} findet fehlende oder doppelte Anschlüsse.
6. {cmd:master.save_symbols}, dann {cmd:master.close_symbol_editor}.

{cmd:master.symbol_properties} legt den Namen und die [Funktionsdefinition](glossary.md#function-definition) fest: was das Symbol für das Programm ist. Mit **Topologiesymbol** ist es für Topologieseiten des eingegebenen Maßstabs gemacht. Wege enden dann an seinem Einfügepunkt, und es hat keine Anschlüsse.

<a id="symbol-details"></a>
### Varianten, Anschlüsse und Lage der Eigenschaften

* {cmd:master.new_variant} macht aus einer vorhandenen eine gedrehte oder gespiegelte Variante. Üblich sind bis zu acht Varianten.
* Ein Anschluss hat eine Richtung: Nur von dort kann ihn eine Linie treffen. Tab dreht ihn vor dem Platzieren.
* {cmd:master.number_symbol_points} nummeriert die Anschlüsse einer Variante nach ihrer Lage.
* {cmd:master.symbol_arrangements} speichert mehrere Anordnungen der Eigenschaftstexte unter Namen.
* {cmd:master.symbol_contact_image} entscheidet, wohin der Kontaktspiegel kommt.

<a id="library-files"></a>
### Bibliotheksdateien verwalten

* {cmd:master.new_symbol_library} legt eine Bibliothek an, {cmd:master.symbol_library_properties} beschreibt und exportiert sie.
* {cmd:master.import_symbol_library} liest eine Bibliothek aus einer Austauschdatei. {cmd:master.export_symbols} und {cmd:master.import_symbol} tauschen einzelne Symbole aus.
* {cmd:master.scale_symbol_library} kopiert eine Bibliothek auf ein anderes Raster, zum Beispiel von 4 mm auf 5 mm.
* {cmd:master.print_symbol_library} druckt alle Symbole auf Übersichtsseiten.

<a id="forms"></a>
### Ein Formular für eine Auswertung anlegen

1. Kopieren Sie ein ausgeliefertes Formular mit {cmd:master.copy_form}, oder beginnen Sie mit {cmd:master.new_form}.
2. {cmd:master.form_properties} legt fest, wie es sich füllt: Zeilen, Spalten, ihre Größe und die Richtung.
3. Zeichnen Sie die Bereiche, zum Beispiel {cmd:insert.form_area_data}.
4. Platzieren Sie die [Platzhaltertexte](#form-elements).
5. {cmd:master.check_form} listet Fehler auf.
6. {cmd:master.save_forms}. Wählen Sie das Formular in den Auswertungseinstellungen des Projekts.

{cmd:view.form_paths} zeigt die Zeilen und Spalten, die die Auswertung verwenden wird.

<a id="form-elements"></a>
### Platzhaltertexte in Formularen

* {cmd:insert.form_placeholder}: Wählen Sie die Eigenschaft, die der Text zeigt. Die Liste bietet die Daten der Auswertungsart an.
* {cmd:insert.form_special_text}: eine Eigenschaft der Seite oder des Projekts.
* {cmd:insert.form_next_form}: wo ein anderes Formular auf derselben Seite weitergeht.
* {cmd:edit.assign_to_form_area} verschiebt Texte in einen anderen Bereich.

<a id="plot-frames"></a>
### Ein Normblatt anlegen

1. Kopieren Sie eines mit {cmd:master.copy_plot_frame}, oder beginnen Sie mit {cmd:master.new_plot_frame}.
2. {cmd:master.plot_frame_properties} legt die Blattgröße und die Spalten und Zeilen fest. Das sind die Pfade, die [Querverweise](glossary.md#cross-reference) nennen.
3. Zeichnen Sie das Schriftfeld und platzieren Sie seine Felder mit {cmd:insert.frame_field}, zum Beispiel den Projektnamen oder die Seitenbeschreibung. **Segmenteigenschaft** zeigt Daten des Segments der [Vorplanung](preplanning.md), zu dem die Seite gehört.
4. {cmd:edit.replace_path_texts} setzt die Spalten- und Zeilentexte nach einer Änderung neu an die Ränder.
5. {cmd:master.save_plot_frames}.

Die Projekteinstellungen wählen das Normblatt für neue Seiten. Eine Seite kann ihr eigenes haben.

<a id="outlines"></a>
### Konturen für Bearbeitung und Profile anlegen

Eine Kontur ist eine geschlossene Zeichnung in Millimetern, eine Datei des Makroverzeichnisses. Sie öffnet sich neben Ihrem Projekt wie ein Normblatt, und alle Zeichenwerkzeuge arbeiten mit ihr.

1. Wählen Sie {cmd:master.new_outline}. Der Typ bleibt: **Kontur (Extrusion)** für das Profil einer Schiene oder eines Verdrahtungskamms, **Kontur (NC-Satzgenerierung)** für einen Ausbruch, den eine Maschine fräst, **Form (Kupfer)** für den Verlauf einer [gebogenen Kupferschiene](panel.md#busbars).
2. Zeichnen Sie sie mit Linien, Polylinien, Rechtecken, Kreisen und Bögen. Der rote Kreis ist der Ursprung: der Punkt, der auf der Linie liegt, an der Sie eine Schiene platzieren. {cmd:edit.move_outline_origin} verschiebt ihn.
3. {cmd:master.check_outline} findet Lücken, doppelte Elemente und zu tief verschachtelte Konturen. {cmd:master.clean_up_outline} entfernt, was eine Kontur nicht haben darf, und löst Blöcke auf.
4. {cmd:master.close_outline_editor} speichert alle offenen Konturen und kehrt zu Ihrem Projekt zurück.

Sie können Konturdateien auch auf das Programmfenster ziehen. Artikel nennen Konturen in ihren [Bohrbildern](parts.md#technical).

<a id="outline-points"></a>
### Festlegen, was ein Profil trägt

Definitionspunkte sagen der 3D-Ansicht, was auf einer Extrusionskontur montiert werden kann. Setzen Sie sie mit Fang, außen herum im Uhrzeigersinn:

* {cmd:insert.outline_mounting_surface}: Zwei Punkte auf einer geraden Kante ergeben eine Fläche entlang der Schiene.
* {cmd:insert.outline_mounting_surface_nc} ergibt eine Fläche, die bearbeitet wird. {cmd:insert.outline_field_size} daneben legt die Größe fest, die die Maschine sieht.
* {cmd:insert.outline_guide_rail} ergibt eine Linie, auf die Betriebsmittel gerastet werden. {cmd:insert.outline_guide_rail_aligned} nimmt einen zweiten Klick für die Richtung.
* {cmd:insert.outline_comb_front} (zwei Punkte) und {cmd:insert.outline_comb_rear} (ein Punkt) sagen, wo Drähte durch einen Verdrahtungskamm laufen.

Ein Doppelklick auf einen Punkt ändert seine Nummer und was er zeigt. Wählen Sie die Kontur danach unter **Kontur** in den Optionen von {cmd:view3d.user_rail} oder {cmd:view3d.wiring_comb}.

<a id="nc-records"></a>
### Eine Kontur für eine Fräsmaschine vorbereiten

1. {cmd:insert.nc_record}: Wählen Sie Maschine, Fräser und Anfahrt, dann klicken Sie den Startpunkt auf eine gerade Kante, mindestens 2 mm von einer Ecke entfernt. Jede Maschine hat einen Satz je Kontur.
2. {cmd:insert.nc_drill} fügt Bohrungen hinzu. Die Liste bietet die Durchmesser aus dem Schema der Maschine.
3. {cmd:insert.nc_fin} lässt einen Steg im Schnitt stehen, der das Teil hält.

Rot ist der Fräser im Blech, grün der Fräser darüber, blau ein Vorbohrloch. {cmd:view.next_nc_record} und {cmd:view.previous_nc_record} wechseln zwischen den Maschinen. Sehen Sie sich den Weg an, bevor Sie die Kontur schließen: Das Programm prüft nicht, ob die Maschine ihn fräsen kann.

{cmd:master.import_nc_file} liest eine Perforex/Secarex-Datei: Eine gefräste Kontur wird eine Konturdatei, Bohrzyklen werden ein Bohrbild der Artikeldatenbank.

<a id="function-definitions"></a>
### Funktionsdefinitionen nachschlagen

{cmd:master.function_definitions} ist die Liste von allem, was ein Symbol sein kann, nach Kategorie und Gruppe. Zu jeder Definition zeigt sie die Anschlüsse und die Merkmale, zum Beispiel ob sie eine [Hauptfunktion](glossary.md#main-function) sein kann.

Neben den mitgelieferten Definitionen, die bleiben, wie sie sind, können Sie eigene anlegen:

1. Wählen Sie die Definition, die am nächsten kommt, und dann **Neu…**.
2. Wählen oder schreiben Sie **Kategorie** und **Definitionsgruppe** und füllen Sie **Name** aus.
3. Stellen Sie die Zahl der **Anschlüsse** ein. **Logik…** legt fest, was jeder von ihnen tut.
4. Wählen Sie unter **Speichern in** das **Projekt**, die **Benutzerbibliothek** oder beides.
5. Bestätigen Sie mit **OK**.

Die Benutzerbibliothek ist eine Datei im Ordner der Symbolbibliotheken. Ihre Definitionen finden Sie in jedem Projekt, und ebenso alle, die diesen Ordner benutzen. Ein Projekt behält die Definitionen, die es benutzt, ebenso Makros, Symbole und exportierte Artikel. Sie können sie ohne Ihre Bibliothek weitergeben.

**Bearbeiten…** ändert eine Definition überall im geöffneten Projekt. Die Zahl der Anschlüsse bleibt, solange die Definition benutzt wird. **Löschen** entfernt eine Definition, die das Projekt nicht benutzt, aus dem Projekt und der Benutzerbibliothek.

## Referenz

<a id="editor-navigation"></a>
### Zwischen Symbolen und Varianten wechseln

{cmd:master.next_symbol} und {cmd:master.previous_symbol} gehen durch die geöffneten Symbole und bleiben auf derselben Variante. {cmd:master.delete_variant} entfernt die gezeigte Variante.
