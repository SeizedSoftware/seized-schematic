# Schaltpläne bearbeiten

Dieses Kapitel behandelt die Arbeit an vielen Objekten zugleich: Suchen und Ersetzen, Bearbeiten in Tabellen, eigene Eigenschaften, Schutz und das Korrigieren von Betriebsmitteln, deren Funktionen sich widersprechen.

## Grundlagen

<a id="one-many"></a>
### Ein Objekt oder viele

Es gibt vier Wege, mehrere Objekte zu ändern:

| Weg | Wann |
|---|---|
| das [Eigenschaftenfenster](application.md#properties-panel) oder **Eigenschaften** | alle gewählten Objekte bekommen denselben Wert |
| {cmd:edit.edit_in_table} | jedes Objekt bekommt seinen eigenen Wert |
| **Ersetzen…** in den Suchergebnissen | ein Teil eines Texts ändert sich überall |
| {cmd:data.external_edit} | Sie wollen eine Tabellenkalkulation verwenden, siehe [externes Bearbeiten](projects.md#exchange) |

<a id="where-selected"></a>
### Was Sie auswählen können

Ein Befehl wirkt auf die Auswahl, gleich wo Sie sie getroffen haben: auf der Seite, in einem [Navigator](glossary.md#navigator) oder in den Suchergebnissen. {cmd:view.synchronize_selection} wählt in den Navigatoren dieselben Objekte wie auf der Seite.

## Vorgehensweise

<a id="find"></a>
### Suchen und ersetzen

1. Wählen Sie {cmd:edit.find} und geben Sie den Text bei **Suchen nach** ein. `*` steht für beliebigen Text, `?` für ein Zeichen.
2. Unter **Suchen in** wählen Sie [Betriebsmittelkennzeichen](glossary.md#device-tag), alle Eigenschaften, Texte, Seitendaten oder Projektdaten.
3. Klicken Sie auf **Suchen**. Die Suchergebnisse zeigen jeden Treffer mit seiner Seite.
4. Ein Doppelklick auf einen Treffer führt dorthin. {cmd:edit.next_result} und {cmd:edit.previous_result} gehen durch die Liste.
5. Zum Ersetzen wählen Sie die Treffer, dann **Ersetzen…**, und geben den neuen Text ein.

Die Liste bleibt bis zur nächsten Suche. {cmd:edit.insert_into_results} fügt die gewählten Objekte hinzu. So sammeln Sie eine Liste zum Abarbeiten.

<a id="table"></a>
### In einer Tabelle bearbeiten

1. Wählen Sie die Objekte, auch in einem Navigator, und dann {cmd:edit.edit_in_table}.
2. Ändern Sie die Zellen. Jede Änderung wirkt sofort.
3. Für eine Tabellenkalkulation wählen Sie **Kopieren**, ändern die Zeilen dort und fügen sie mit Strg+V wieder ein.

**Schema** wählt die Spalten. **Konfigurieren…** legt ein eigenes [Schema](glossary.md#scheme) an; das ausgelieferte kann nicht geändert werden. **BMK auf Spalten verteilen** gibt Kennbuchstabe, Zähler und Struktur je eine Spalte. **Indizierte Eigenschaft hinzufügen** macht einen Index einer Eigenschaft, die viele hat, zur Spalte, zum Beispiel Zusatzfeld 150.

<a id="block-edit"></a>
### Eine Eigenschaft mehrerer Objekte ändern

Wählen Sie die Objekte und wählen Sie {cmd:edit.properties}. Unterschiedliche Werte erscheinen als `<<...>>`. Was Sie darüber tippen, gilt für alle; was Sie lassen, bleibt, wie es ist. Enthält die Auswahl verschiedene Arten von Objekten, wählen Sie zuerst die Art. Busports und SPS-Anschlüsse zählen als zwei Arten: Die **Objektauswahl** fragt, welche davon Sie bearbeiten möchten.

<a id="global"></a>
### Ein Betriebsmittel von überall ändern

{cmd:edit.properties_global} öffnet die Eigenschaften der gewählten Funktion. Ein neues Kennzeichen benennt dann das ganze Betriebsmittel um, auch wenn die Funktion nur ein Kontakt ist. Ist {cmd:edit.global_editing} eingeschaltet, arbeitet jeder Eigenschaftendialog so. Sie können Daten auch auf einer Auswertungsseite ändern: Die Änderung geht an das Betriebsmittel.

<a id="main-functions"></a>
### Betriebsmittel korrigieren

* Ein Betriebsmittel braucht genau eine [Hauptfunktion](glossary.md#main-function). {cmd:data.correct_main_functions} lässt je Betriebsmittel eine übrig und macht die anderen zu Nebenfunktionen. {cmd:edit.assign_main_function} macht die gewählte Funktion zur Hauptfunktion.
* Dieselbe Funktion kann in mehreren Darstellungsarten vorkommen. Weichen ihre Daten ab, überträgt {cmd:data.sync_representations} die Werte der einen auf die anderen.
* {cmd:edit.swap_representation} tauscht einpolige und allpolige Symbole.
* {cmd:edit.convert_to_graphic} macht aus Bauteilen einfache Zeichnungen ohne Daten.

<a id="user-properties"></a>
### Eigene Eigenschaften anlegen

1. Wählen Sie {cmd:data.user_properties} und klicken Sie auf **Neu**.
2. Geben Sie den **Identifizierender Name** ein, zum Beispiel `Firma.Pruefung.Datum`. Die Punkte bilden einen Baum.
3. Geben Sie den **Angezeigter Name** ein und wählen Sie **Feldtyp** und **Zuordnung**: welche Arten von Objekten die Eigenschaft haben.
4. Klicken Sie auf **Erstellen**.

Die Eigenschaft erscheint nun in Eigenschaftendialogen, Tabellen, Filtern und Auswertungen. **Verwendung prüfen** zählt, wo sie verwendet wird. Markieren Sie eine Eigenschaft mit **Nicht mehr verwenden**, bevor Sie sie entfernen. **Exportieren…** und **Importieren…** übertragen die Definitionen in andere Projekte.

<a id="protect"></a>
### Daten gegen Änderungen schützen

* {cmd:edit.device_protection_on} sperrt die Funktionen der gewählten Betriebsmittel. {cmd:edit.device_protection_off} gibt sie frei.
* {cmd:edit.protection} setzt den Schutz für einzelne Funktionen, Seiten und andere Objekte.

Den Schreibschutz eines ganzen Projekts beschreibt [Schutz](projects.md#protect).

## Referenz

<a id="placeholders"></a>
### Suchmuster

| Muster | Findet |
|---|---|
| `K1` | jeden Text, der K1 enthält |
| `K?` | K und ein weiteres Zeichen |
| `K*1` | K, beliebigen Text, 1 |
| `K#` | K und eine Ziffer |
| `[KQ]1` | K1 und Q1 |
| `[?]` | das Fragezeichen selbst |
| **Nur ganze Texte suchen** | nur Texte, die von Anfang bis Ende passen |
| **Groß-/Kleinschreibung beachten** | unterscheidet `k1` und `K1` |
