# Makros und Varianten

Ein [Makro](glossary.md#macro) ist ein Stück eines Projekts, das Sie wieder verwenden: ein Motorabgang, eine SPS-Karte, eine ganze Seite, ein 3D-Modell. Dieses Kapitel zeigt, wie Sie Makros speichern und einfügen, wie Sie sie konfigurierbar machen und wie Sie Teile eines Projekts ein- und ausschalten.

## Grundlagen

<a id="macro-kinds"></a>
### Arten von Makros

| Art | Enthält |
|---|---|
| Fenstermakro | einen Bereich einer Seite mit Symbolen, Grafik und Daten |
| Symbolmakro | ein einzelnes Symbol oder eine kleine Gruppe, eingefügt wie ein Symbol |
| Seitenmakro | eine oder mehrere ganze Seiten |
| [3D-Makro](panel.md#macros-3d) | Elemente eines Bauraums mit ihren 3D-Modellen |

Eine Makrodatei kann mehrere Varianten enthalten, A bis P, zum Beispiel für einen, zwei oder drei Motoren. Sie kann auch mehrere Darstellungsarten enthalten, etwa allpolig und Übersicht.

<a id="macro-project"></a>
### Makroprojekte

Sie können ein Makro direkt von einer Seite speichern. Für eine Bibliothek halten Sie die Makros in einem eigenen Projekt, einem Makroprojekt. Dort umgibt ein Makrokasten jedes Makro und trägt Namen, Variante und Beschreibung, und alle Dateien entstehen in einem Zug.

<a id="placeholder-idea"></a>
### Platzhalterobjekte und Projektoptionen

Zwei Werkzeuge machen einen Entwurf veränderlich:

* Ein [Platzhalterobjekt](glossary.md#placeholder) bindet Eigenschaften an Variablen, etwa Artikelnummern oder Texte, und enthält Wertesätze dafür. Die Wahl des Satzes „4 kW“ füllt sie alle.
* Eine [Projektoption](#options) schaltet Seiten oder Objekte eines Projekts ein und aus, zum Beispiel eine Pumpe, die es wahlweise gibt.

## Vorgehensweise

<a id="save-macro"></a>
### Ein Makro speichern

1. Wählen Sie die Elemente und dann {cmd:edit.save_macro}. Für Seiten wählen Sie {cmd:page.save_macro}.
2. Geben Sie den **Dateiname** ein und wählen Sie **Variante** und **Darstellungsart**.
3. **Bezugspunkt festlegen** setzt den Punkt, an dem das Makro beim Einfügen hängt.
4. Klicken Sie auf **OK**. Gibt es die Variante schon, fragt das Programm, bevor es sie ersetzt.

Unter **Extras** bindet **Artikeldaten zuordnen…** Eigenschaften an Daten des Artikels, für den das Makro später eingefügt wird, zum Beispiel den Strom an einen Text im Makro.

<a id="insert-macro"></a>
### Ein Makro einfügen

1. Wählen Sie {cmd:insert.macro} und ein Makro der Liste, oder nehmen Sie das Makro aus dem [Einfügezentrum](devices.md#insert-center). Die Vorschau zeigt das Bild, die **Beschreibung** und das **Quellprojekt**. **Andere Datei…** öffnet ein Makro außerhalb des Makroordners.
2. Wählen Sie die **Variante** und klicken Sie auf die Position. Mit Strg und einer Mausbewegung gehen Sie vor dem Klick durch die Varianten.
3. Der **Einfügemodus** fragt, was mit den [Betriebsmittelkennzeichen](glossary.md#device-tag) geschieht: behalten oder neu nummerieren.
4. Hat das Makro Platzhalterobjekte, wählen Sie für jedes einen Wertesatz.

{cmd:page.insert_macro} fügt Seitenmakros ein. Hier wählt Strg und ein Klick mehrere, und die Vorschau zeigt auch die **Anzahl Seiten**. Danach sagen Sie für jedes Makro, wohin seine Seiten kommen.

<a id="update-macros"></a>
### Eingefügte Makros aktualisieren und tauschen

* {cmd:edit.update_macro} ersetzt ein platziertes Makro durch den aktuellen Inhalt seiner Datei. Die Kennzeichen bleiben. {cmd:edit.update_all_macros} macht das im ganzen Projekt.
* {cmd:edit.exchange_macro_variant} ersetzt es durch eine andere Variante.
* {cmd:settings.macro_update} sagt, welche Daten des Projekts bleiben und welche aus der Datei kommen.

Das gilt für Makros, die mit ihrem Makrokasten eingefügt wurden.

<a id="macro-boxes"></a>
### Eine Makrobibliothek aufbauen

1. Legen Sie ein Makroprojekt an und zeichnen Sie den Inhalt.
2. Ziehen Sie um jedes Makro einen {cmd:insert.macro_box} auf und geben Sie Namen und Variante des Makros ein. Der Name kann Ordner enthalten.
3. {cmd:data.macro_navigator} listet alle Makros des Projekts auf.
4. {cmd:macros.prepare} setzt die Griffpunkte und gruppiert die Kästen mit ihrem Inhalt.
5. {cmd:macros.generate} schreibt alle Dateien.

Alles im Kasten gehört zum Makro. {cmd:edit.macro_box_assign} wählt den Inhalt stattdessen von Hand.

{cmd:edit.group_device} fasst die mehrpolige Hauptfunktion eines Betriebsmittels und seine Paarquerverweis-Hauptfunktion zu einer Gerätegruppe zusammen. Eine Gerätegruppe bleibt zusammen: Platzierung löschen und erneut platzieren umfasst alle ihre Funktionen.

<a id="placeholders"></a>
### Ein Makro konfigurierbar machen

1. Wählen Sie die Objekte, deren Daten wechseln, und dann {cmd:insert.placeholder}.
2. Wählen Sie im Register **Zuordnung** jede wechselnde Eigenschaft und geben Sie einen Variablennamen ein.
3. Legen Sie im Register **Werte** Wertesätze an und geben Sie je Variable einen Wert ein.
4. Speichern Sie das Makro.

{cmd:data.placeholder_navigator} listet die Platzhalterobjekte auf. {cmd:edit.placeholder_assign_set} wählt später einen anderen Satz.

<a id="options"></a>
### Teile eines Projekts ein- und ausschalten

1. Wählen Sie Seiten oder Objekte und dann {cmd:data.project_option_section}. Geben Sie eine Gruppe und eine Option ein, zum Beispiel `Antrieb` und `Mit Bremse`.
2. Weisen Sie dem Abschnitt bei Bedarf weitere Objekte zu.
3. {cmd:data.project_options} schaltet Optionen ein und aus. In einer Gruppe ist höchstens eine Option eingeschaltet.

Objekte einer ausgeschalteten Option fehlen auf den Seiten, in Auswertungen und Prüfungen, bleiben aber erhalten. {cmd:data.project_options_navigator} listet die Optionen auf und kann eine ausgeschaltete blass anzeigen.

## Referenz

<a id="macro-sources"></a>
### Woher Makros kommen

* Der Makroordner in den Einstellungen enthält Ihre Makros. {cmd:master.update_macro_collection} liest ihn für das Einfügezentrum neu ein.
* {cmd:macros.from_dxf} macht Makros aus Zeichnungen, {cmd:macros.from_step} macht [3D-Makros](panel.md#macros-3d) aus STEP-Dateien.
* Der [Artikelkatalog](parts.md#catalog) bietet Makros zu Artikeln von Herstellern an.
* Ein Artikel nennt sein Makro. Es wird dann eingefügt, wenn Sie das Betriebsmittel des Artikels platzieren.
