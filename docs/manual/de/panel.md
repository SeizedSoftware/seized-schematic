# Schaltschrankaufbau in 2D und 3D

Dieses Kapitel behandelt den Einbau der Betriebsmittel eines Schaltplans: auf 2D-Seiten im Maßstab oder in einem 3D-Bauraum. Daraus entstehen Zeichnungen mit Maßen, Drahtlängen, Bohrdaten und die Wärmeberechnung.

## Grundlagen

<a id="two-ways"></a>
### 2D oder 3D

| | 2D-Seite | 3D-Bauraum |
|---|---|---|
| Braucht | Breite und Höhe der Artikel | auch die Tiefe oder ein 3D-Modell |
| Ergibt | eine Zeichnung im Maßstab mit Legende | auch Ansichten von allen Seiten, verlegte Drähte, Kollisionen, Bearbeitung |

Beide verwenden die Betriebsmittel und Artikel des Schaltplans. Ein Artikel, der in dem einen platziert ist, gilt im anderen noch als [unplatziert](glossary.md#unplaced).

<a id="layout-space"></a>
### Bauräume, Montageflächen und Griffpunkte

Ein [Bauraum](glossary.md#layout-space) ist ein 3D-Raum für einen Schrank oder eine Platte. Schrank, Montageplatte, Schiene und Tür haben Montageflächen. Ein Gerät braucht eine Fläche, auf der es steht. Beim Platzieren liegt es mit der Rückseite auf der Fläche und hängt an seinem Griffpunkt, meist der linken unteren Ecke.

<a id="view-3d"></a>
### Bewegen in der 3D-Ansicht

{cmd:view.view3d} öffnet die Ansicht.

* Halten Sie die mittlere Maustaste und bewegen Sie die Maus, um zu verschieben. Mit der Umschalttaste dreht sich die Ansicht. Eine Einstellung vertauscht beides.
* Das Mausrad zoomt.
* Der Würfel in der Ecke dreht die Ansicht: Klicken Sie auf eine Seite, eine Kante oder eine Ecke. {cmd:view3d.home} kehrt zum Anfang zurück.

<a id="select-3d"></a>
### In der 3D-Ansicht auswählen

* Das Teil unter der Maus wird umrandet. Ein Klick wählt es mit seiner Gruppe aus. Strg und ein Klick nimmt ein Teil dazu oder heraus.
* Alt und ein Klick listet alle Teile an der Stelle auf, auch die dahinter.
* Ziehen Sie einen Rahmen von links nach rechts, um auszuwählen, was darin liegt. Von rechts nach links wählt er auch aus, was er berührt.
* Ziehen Sie ein ausgewähltes Teil, um die Auswahl zu verschieben. Mit Strg ziehen Sie eine Kopie.
* Ein Doppelklick öffnet die Eigenschaften. Die rechte Maustaste bietet die Befehle für die Auswahl an.

## Vorgehensweise

<a id="panel-2d"></a>
### Eine Platte in 2D aufbauen

1. Legen Sie eine Seite der Art **Montageaufbau** an und setzen Sie ihren Maßstab, zum Beispiel 1:5.
2. Zeichnen Sie eine {cmd:insert.mounting_panel} oder platzieren Sie eine aus der Artikeldatenbank, dazu Schienen und Kanäle aus der Artikeldatenbank.
3. {cmd:data.panel_layout_navigator} listet die Artikel der Betriebsmittel mit der noch unplatzierten Menge auf.
4. Wählen Sie Artikel, dann **Auf Tragschiene platzieren** oder **Auf Montageplatte platzieren**, und klicken Sie. Mehrere Artikel stehen nebeneinander.

* {cmd:insert.locked_area} hält eine Fläche frei.
* Das Programm weigert sich, Artikel übereinander zu platzieren. Sie können eine solche Lage für einzelne Artikel annehmen.
* Eine Schiene ist jede Linie, jeder Linienzug, jedes Polygon, Rechteck oder jeder Spline, den Sie gezeichnet haben. Artikel stehen darauf nebeneinander und drehen sich mit.
* Ein Artikel wird mit seinem [Makro](glossary.md#macro) gezeichnet, wenn er eines hat, sonst als Rechteck. **Einstellungen…** im Navigator öffnet die **Einstellungen Schaltschrankaufbau**: den **Drehwinkel**, den Griff und woher Größe und Aussehen kommen.
* Eine Montageplatte aus der Artikeldatenbank wird immer mit ihrem Makro gezeichnet. Hat sie keines, fragt das Programm, ob die Abmessungen des Artikels gelten sollen.
* **Artikelabmessungen aktualisieren** übernimmt geänderte Größen aus der Artikeldatenbank.
* **Hauptelemente aktualisieren** gibt den Hauptfunktionen die Artikel der gewählten Platzierungen, für Platten, die vor dem Schaltplan gezeichnet wurden.

Der Navigator zeigt einen **Baum** oder eine **Liste**. Ein Haken bedeutet, dass ein Artikel platziert ist. Der Baum ist **Kennzeichenbasiert** oder, mit einer Ebene für die Makros der Artikel, **Makrobasiert**. Halten Sie Strg oder Umschalt, um mehrere Zeilen zu wählen. Ein Doppelklick führt zum Artikel auf seiner Seite. Ein Rechtsklick auf einen Spaltentitel wählt die Spalten der Liste. **Artikelvorschau** zeigt den zuletzt gewählten Artikel.

<a id="placement-properties"></a>
### Einen platzierten Artikel oder eine Montageplatte bearbeiten

Doppelklicken Sie auf einen platzierten Artikel oder eine Montageplatte.

* Das erste Register enthält das Kennzeichen. Bei einem platzierten Artikel stehen dort auch die Funktionsdefinition, der Artikel und die **Darstellungsart**. **…** neben dem Artikel tauscht ihn, und die Zeichnung folgt.
* **Detaillierter Aufbauplan** ist für einen Artikel, der ein zweites Mal gezeichnet ist, zum Beispiel vergrößert. Er wird nicht noch einmal gezählt.
* Eine Montageplatte hat das Register **Artikel**, wenn sie **Hauptfunktion** ist.
* **Eigenschaften hinzufügen…** fügt der Tabelle Zeilen hinzu: Haken Sie die gewünschten Eigenschaften an. Das Kreuz in einer Zeile entfernt die Eigenschaft mit ihrem Wert.
* **Darstellung** und **Format** ordnen die Texte an, wie bei einem [Bauteil](devices.md#component-properties). Die Texte drehen sich mit dem Artikel.

<a id="legend"></a>
### Eine Schaltschranklegende anlegen

Eine Legende nummeriert die Artikel auf einer Platte und listet sie auf. {cmd:insert.window_legends} hängt die Legende jeder Platte der Seite nacheinander an den Mauszeiger: Klicken Sie, wohin sie soll. Die Auswertungsart für Schaltschranklegenden setzt sie auf eine eigene Seite. {cmd:insert.cut_out_legends} macht dasselbe für die Bohransichten der Seite: Deren Legende listet jeden Ausschnitt mit Lage und Größe auf. {cmd:edit.legend_items} ändert Reihenfolge und Nummern; für einen Bauraum hat dessen [Navigator](glossary.md#navigator) denselben Befehl.

<a id="look-around-3d"></a>
### Sich in der 3D-Ansicht umsehen

* Ziehen Sie mit der mittleren Maustaste, um das Bild zu verschieben, mit Umschalt, um es zu drehen. Die Einstellungen vertauschen beides. Das Mausrad zoomt an der Stelle der Maus. {cmd:view3d.rotate_mode} lässt die linke Taste drehen.
* Klicken Sie auf eine Fläche, Kante oder Ecke des Würfels oben rechts, um von dort zu schauen. Dieselben Blickpunkte stehen in der Gruppe **3D-Ansicht** der Registerkarte **Ansicht**, von {cmd:view3d.front} bis {cmd:view3d.nw}.
* Ist die Maus über der Ansicht und läuft kein Befehl, zeigt 7 die Ansicht von oben, 1 von vorn, 3 von rechts und 5 von Südwesten. Mit Strg zeigen 7, 1 und 3 die Gegenseite und 5, 6 und 4 die anderen Ecken. Strg+8 und Strg+2 drehen das Bild um einen rechten Winkel.
* {cmd:view3d.set_home} merkt sich den jetzigen Blickpunkt, und {cmd:view3d.home} kehrt zu ihm zurück.

Die Tasten mit Strg und die der Ausgangsansicht lassen sich in {cmd:settings.keys} ändern.

<a id="panel-3d"></a>
### Einen Schrank in 3D aufbauen

1. Öffnen Sie {cmd:data.layout_spaces_navigator} und legen Sie einen Bauraum an.
2. Wählen Sie in der 3D-Ansicht **Platzieren**, dann **Gehäuse** oder **Freie Montageplatte**. Stellen Sie die Größe in der Zeile über der Ansicht ein und klicken Sie auf den Standort. Oder klicken Sie dort auf **Artikel…** und wählen einen Artikel der Artikeldatenbank: Ein Gehäuse bringt dann die Türen, Montageplatten und Sperrflächen seines Artikels mit oder sieht aus, wie dessen 3D-Makro es zeichnet.
3. Wählen Sie **Platzieren**, dann **Tragschiene** oder **Kabelkanal**. Klicken Sie auf der Montageplatte den Anfangs- und den Endpunkt an. Der Befehl macht mit dem nächsten Teil weiter, bis Sie Esc drücken. **Artikel…** gibt auch Schienen, Kanälen und Montageplatten die Größe eines Artikels. {cmd:view3d.adopt_length} und {cmd:view3d.place_centred} machen eine Schiene so lang wie eine andere, neben ihr oder mittig zu einer zweiten. Auch ein **Sammelschienensystem** braucht zwei Klicks. **Artikel…** gibt ihm die Schienen, ihren Abstand und die **Stützer**, die sein Artikel nennt; fehlt dort etwas, sagt das Programm, was. Schienen, die länger sind als die Lieferlänge ihres Artikels, werden aus mehreren zusammengesetzt.
4. {cmd:data.mounting_layout_3d_navigator} listet die Betriebsmittel auf. Markieren Sie einige, mit Strg oder Umschalt mehrere, klicken Sie auf **Geräte platzieren** und dann in der Ansicht auf eine Schiene oder Platte. Sie stehen im eingestellten **Abstand** nebeneinander, zwischen den Kanten oder **Mitte zu Mitte** gemessen. Mit einer kleineren **Anzahl** platziert ein Klick nur so viele; ändern Sie bei Bedarf den Abstand und klicken Sie in die Nähe des Reihenendes, wo die übrigen anschließen. Sie können sie auch auf die Fläche ziehen. Fehlen einem Artikel Breite, Höhe oder Tiefe, fragt das Programm zuerst danach. Ein Würfel kennzeichnet die platzierten Betriebsmittel; ein Doppelklick zeigt sie in der Ansicht, und **Platzierung löschen** nimmt sie wieder heraus. **Neues Gerät…** legt ein Betriebsmittel aus einem Artikel der Artikeldatenbank an und platziert es mit dem nächsten Klick. Eine Baugruppe, für deren Artikel die verteilte Platzierung eingeschaltet ist, zeigt ihre Artikel unter dem Betriebsmittel: Jeder Klick platziert den nächsten, und **Platzieren** neben einem Artikel nimmt nur diesen.

Die Vorschau zeigt, wohin ein Klick platziert. Lässt sich ein Artikel auf mehrere Arten montieren, wählt **Verwendetes Bohrbild** über der Ansicht, welche Löcher er braucht. Die Vorschau wird rot, wo Teile kollidieren würden, und das Programm lehnt eine solche Lage ab.

* Ecken, Mitten und Lochmitten werden gefangen, wenn die Maus in ihrer Nähe ist. **Am Raster fangen** fängt die Schnittpunkte eines Rasters auf der Fläche.
* Strg und zwei Klicks ergeben den Punkt in der Mitte dazwischen.
* Eine Tür vor der Platte stört nicht: Der Klick geht auf die Platte dahinter. **Direkt aktivieren** zeigt eine Fläche allein, von vorn und mit ihrem Raster.
* Ruht die Maus eine Sekunde lang auf einer Fläche, wird die Fläche umrahmt, und die Maus bleibt auf ihr. Für eine andere Fläche wählen Sie über der Ansicht **Fläche freigeben**, oder klicken Sie im Bauraum-Navigator mit der rechten Maustaste auf ein Objekt und wählen Sie **Gehe zu (Grafik)**.
* Ein Betriebsmittel oder eine Schiene braucht eine Montagefläche. Hat das Objekt keine, starten Sie {cmd:view3d.mounting_surface}, ohne das Platzieren zu beenden, und klicken Sie auf eine Seite. Danach geht das Platzieren weiter.
* {cmd:view3d.next_handle} wechselt den Bezugspunkt, an dem das Teil hängt, bei Gehäuse und Montageplatte die Ecke. **Montagefreiraum berücksichtigen** hält zwischen Bezugspunkt und Teil den Platz frei, den der Artikel braucht. Auf einer Schiene werden Betriebsmittel in ihrer Mitte gehalten. Hat das 3D-Makro eines Betriebsmittels einen eigenen Bezugspunkt, kann es daran hängen: Wählen Sie über der Ansicht unter **Bezugspunkt** den Eintrag **Grafisches Makro**.
* Lässt dieser Bezugspunkt nur bestimmte Montagepunkte zu, kommt das Betriebsmittel nur auf diese, und die Ansicht markiert sie. Schalten Sie über der Ansicht **Erweiterte Bezugspunktlogik** aus, um es frei zu platzieren.
* Liegen mehrere Montageflächen an derselben Stelle oder kann ein Betriebsmittel dort auch auf einen Montagepunkt, einen Basispunkt oder ein Montageraster, öffnet sich eine Liste. Wählen Sie mit den Pfeiltasten oder einem Klick einen Eintrag aus, die Ansicht zeigt, wohin das Teil kommt, und drücken Sie die Eingabetaste oder doppelklicken Sie. Auf einem Punkt ist das Betriebsmittel so gedreht wie der Punkt. Nach **Am Montageraster fangen** kommen die nächsten Betriebsmittel ohne Frage auf die Kreuzungen des Rasters; **Fangen an** über der Ansicht ändert das.
* Linien führen vom Betriebsmittel in der Hand zu den Betriebsmitteln, mit denen es verbunden ist, soweit sie platziert sind. **Verbindungsvorschau** über der Ansicht blendet sie aus.
* Statt zu klicken, können Sie einen Wert eingeben: X und Y auf der Fläche, `Winkel<Länge` oder eine Länge zur Maus hin. Nach dem ersten Punkt zählen X und Y von ihm aus. Die erste Ziffer öffnet ein Eingabefeld neben der Maus, die Eingabetaste übernimmt den Wert und Esc schließt das Feld. Mit **Eingabefeld** über der Ansicht bleibt es offen, solange ein Befehl läuft.
* Eine Montageplatte oder ein Schrank steht frei im Bauraum. Mit **In die Schrankhierarchie einordnen** über der Ansicht hängt das Teil unter dem, auf das Sie es setzen, und beide bewegen sich zusammen. Um das später zu ändern, starten Sie {cmd:view3d.move}, schalten die Option um und setzen das Teil wieder ab.

**Baum** und **Liste** schalten den Bauraum-Navigator zwischen dem Aufbau und einer sortierten Liste um. Ein Doppelklick auf ein Objekt holt es in den Blick. Mit der rechten Maustaste zeigt **Liste mit Vorauswahl** nur die markierten Objekte, und **In Tabelle bearbeiten** öffnet ihre Eigenschaften in einer Tabelle. Sperrflächen und Ausbrüche stehen unter der Montagefläche, auf der sie liegen; dort können Sie sie löschen. **Darstellung konfigurieren** legt fest, was die Namen der Teile zeigen, hier und in der 3D-Ansicht. {cmd:view3d.only_mounting_panels} und {cmd:view3d.only_doors} lassen den Rest aus der Ansicht weg, und {cmd:view3d.show_all} holt alles zurück.

{cmd:view3d.simplified} macht einen vollen Schrank übersichtlicher und lässt ihn schneller drehen: Eine Klemmenleiste wird ein Block mit ihrem BMK, und 3D-Makros, Schienen und Kabelkanäle werden einfache Quader. Der Befehl gilt für die im Navigator gewählten Bauräume, sonst für den geöffneten, auch für alles, was Sie dort später platzieren. Nichts verschiebt sich, und jedes Teil lässt sich weiter anklicken. Rufen Sie den Befehl erneut auf, um alle Einzelheiten zu sehen. **Klemmenleisten vereinfachen** und **3D-Makros, Schienen und Kabelkanäle vereinfachen** in den 3D-Einstellungen legen fest, was vereinfacht wird.

<a id="views-3d"></a>
### Eine Ansicht eines Schranks speichern

1. Öffnen Sie {cmd:view.layout_space_views}. Das Fenster zeigt die Ansichten des geöffneten Bauraums und kann wie jedes andere am Rand des Programmfensters ausklappen.
2. Drehen Sie die 3D-Ansicht wie gewünscht, blenden Sie aus, was im Weg ist, klicken Sie auf eine der zehn Kacheln und dann auf **Aktuelle Ansicht hinzufügen**. Ein Doppelklick auf eine leere Kachel tut dasselbe.
3. Geben Sie ihr einen Namen.

Jede Kachel zeigt ein Bild ihrer Ansicht. **Ansicht verwenden** oder ein Doppelklick auf die Kachel holt sie zurück. **Blickwinkel** und **Sichtbarkeit** legen fest, ob sie die Blickrichtung, das Ausgeblendete oder beides ändert. Jede Kachel kann in den Einstellungen der Tastenkürzel eine eigene Taste bekommen.

<a id="copy-layout-space"></a>
### Bauräume kopieren

1. Klicken Sie in {cmd:data.layout_spaces_navigator} mit der rechten Maustaste auf einen Bauraum und wählen Sie **Kopieren** oder **Ausschneiden**. Für mehrere klicken Sie diese zuerst mit Strg an.
2. Klicken Sie im Navigator dieses oder eines anderen Projekts auf **Bauräume einfügen…**.
3. Prüfen Sie die Tabelle. Jede Zeile hat eine Quelle und das, was daraus wird. **Automatischer Bauraumname** nummeriert die Kopien ab der höchsten Nummer weiter; ohne ihn geben Sie die Namen ein. Ohne **Überschreiben** wird ein vorhandener Name abgelehnt.
4. Ändern Sie die Strukturkennzeichen, wenn die Kopie zu einem anderen Teil der Anlage gehört. Betriebsmittel, die das Kennzeichen ihres Bauraums hatten, bekommen das neue. **Zurücksetzen** holt die Kennzeichen der Quelle zurück.

Gespeicherte Ansichten werden nicht mitkopiert.

<a id="edit-3d"></a>
### Einen 3D-Aufbau ändern

1. Wählen Sie die Teile in der 3D-Ansicht aus.
2. Wählen Sie einen Befehl unter **Bearbeiten** oder **Ausrichten** über der Ansicht oder mit der rechten Maustaste.
3. Klicken Sie an, wonach die Zeile über der Ansicht fragt.

| Befehl | Was er tut |
|---|---|
| {cmd:view3d.move} | Verschiebt die Auswahl von einem Basispunkt zu einem Ziel. **Um Versatz verschieben** über der Ansicht verschiebt sie ohne Klick um **Versatz X**, **Versatz Y** und **Versatz Z**. Ein Teil, das auf einer anderen Fläche abgesetzt wird, gehört von da an zu ihr |
| {cmd:view3d.duplicate} | Kopiert auf die gleiche Weise. **Gesamt** gibt an, wie viele es insgesamt sind. Der Einfügemodus des Projekts bestimmt, ob die Kopien neue Nummern in Betriebsmittelkennzeichen und Gruppierungszeichen bekommen; soll er fragen, erscheint zuerst der Dialog **Einfügemodus**. Das Gleiche gilt für einen eingefügten Bauraum |
| {cmd:view3d.group} | Wählt mehrere Teile von da an gemeinsam aus. Ein Bezugspunkt, den Sie unter **Montagehilfen** an einem von ihnen festlegen, wird der Bezugspunkt der Gruppe: **Verschieben** und **Vervielfältigen** halten die Gruppe dann dort und fragen nur noch nach dem Ziel |
| {cmd:view3d.rotate_90} | Dreht die Auswahl auf ihrer Fläche um einen rechten Winkel |
| {cmd:view3d.rotate} | Dreht die Auswahl um ihre Mitte um einen beliebigen **Winkel**. Die gewählte Kante oder Hilfslinie gibt die Richtung der Achse an; solange die Montagehilfen angezeigt werden, sind auch die Achsen von Montagepunkten wählbar. Das näher angeklickte Ende bestimmt die Richtung |
| {cmd:view3d.change_length} | Verschiebt das nähere Ende einer Schiene, eines Kanals oder einer einzelnen Sammelschiene. Eine eingegebene Zahl ist die Längenänderung |
| {cmd:view3d.fit} | Lässt die ausgewählten Schienen und Kanäle an einem Punkt enden |
| {cmd:layout_space.unite} | Macht aus mehreren Teilen eines. Der angeklickte Punkt ist sein Bezugspunkt |
| {cmd:view3d.align_horizontal} | Setzt die Mitten auf eine Linie |
| {cmd:view3d.space_horizontal} | Macht die Lücken gleich groß |
| {cmd:view3d.line_up_left} | Schließt die Lücken |
| {cmd:view3d.line_up_end} | Schließt die Lücken und verschiebt die Reihe an das angeklickte Ende der Schiene. Rote Quadrate markieren die Enden |
| {cmd:view3d.measure} | Misst zwischen zwei Punkten oder Kanten. Ein Fenster zeigt den kürzesten Abstand und die Koordinaten. **Parallel zur Montagefläche** misst auf der Fläche, die beide teilen, ohne die Höhe |
| {cmd:view3d.auxiliary_line} | Zeichnet eine Linie, deren Enden und Schnittpunkte gefangen werden |
| {cmd:view3d.parallel_line} | Zeichnet eine Linie parallel zu einer Kante oder einer anderen Linie durch den Punkt, den Sie wählen. Ein Klick wählt eine Linie aus. Ziehen Sie sie, oder verwenden Sie {cmd:view3d.move} und {cmd:view3d.duplicate} wie bei Teilen und {cmd:view3d.delete} zum Entfernen |
| {cmd:view3d.mounting_point} | Legt einen Punkt fest, an dem Teile beim Platzieren einrasten. Die rote Linie zeigt seine X-Achse: {cmd:view3d.rotate_90} dreht sie um einen rechten Winkel, **Winkel** um jeden anderen. **Versatz X**, **Versatz Y** und **Versatz Z** rücken ihn vom angeklickten Ort weg. Bezugspunkte und Basispunkte werden genauso festgelegt. Solange {cmd:view.mounting_aids} sie anzeigt, wählen Sie einen mit einem Klick aus und ziehen, drehen oder löschen ihn wie ein Teil |
| {cmd:view3d.mounting_surface} | Macht aus der angeklickten Seite eine Montagefläche und öffnet ihre Eigenschaften. Liegen weitere Seiten in derselben Ebene, werden sie gelb umrahmt, und das Programm fragt, ob sie zu einer Fläche zusammengeführt werden. Solange {cmd:view.mounting_aids} die Flächen anzeigt, wählen Sie eine mit einem Klick auf ihren Rand aus |
| {cmd:view3d.surface_size} | Legt den nutzbaren Bereich einer Montagefläche fest. Klicken Sie auf die Fläche und ziehen Sie dann ihre Seiten, oder geben Sie ein, um wie viel eine Seite nach außen rückt. Was darauf steht, bleibt an seinem Ort. Die Leertaste beendet den Befehl |
| {cmd:view3d.field_size} | Legt auf die gleiche Weise den Bereich einer Montagefläche fest, der bearbeitet wird. Ohne diese Angabe gilt die ganze Fläche |
| {cmd:view3d.locked_area} | Hält ein Rechteck einer Montagefläche frei. {cmd:view3d.restricted_area} hält nur Ausbrüche fern. **Versatz X** und **Versatz Y** verschieben die Ecken gegenüber der angeklickten Stelle. {cmd:view3d.area_size} verschiebt die Seiten wie bei einer Montagefläche; die Eigenschaften der Fläche im Bauraum-Navigator haben ihre **Breite** und **Höhe** |

Ein Doppelklick auf einen Bezugspunkt im Bauraum-Navigator öffnet seine Eigenschaften, wie bei jeder Montagehilfe. Sie haben die Registerkarte **Logik des Bezugspunkts**. Schalten Sie **Alle Montagepunkte zulässig** aus und weisen Sie die Montagepunkte zu, auf die der Bezugspunkt darf. Die Liste links enthält die Punkte des Projekts. **Neu** fügt den Namen eines Punkts hinzu, den das Projekt noch nicht hat. Tun Sie das, bevor Sie das 3D-Makro speichern.

Hat ein Artikel neue Maße oder ein anderes 3D-Makro, klicken Sie seine Platzierungen im Bauraum-Navigator mit der rechten Maustaste an und wählen **Artikelplatzierung aktualisieren**. Das aktualisiert auch, was unter dem Eintrag liegt. Das Programm listet die Elemente zuerst auf. Ein Betriebsmittel wird an derselben Ecke neu gezeichnet, und was darauf montiert ist, bleibt. Eine Schiene oder ein Kanal behält Länge und Mitte und übernimmt Höhe und Tiefe des Artikels als Profil. Eine Montageplatte wächst oder schrumpft von ihrer unteren linken Ecke aus. Haben Sie die Artikel zuerst im 3D-Aufbau gewählt, gibt **Hauptelemente aktualisieren** im Menü des Bauraums sie an die Betriebsmittel mit demselben vollständigen Kennzeichen auf den Schaltplanseiten weiter.

Um mehrere Bauräume gleichzeitig zu sehen, klicken Sie einen im Bauraum-Navigator mit der rechten Maustaste an und wählen **In neuem Fenster öffnen**. Die Befehle über einer Ansicht arbeiten in dem Fenster, das Sie zuletzt angeklickt haben. Ein laufender Befehl endet, wenn Sie in ein anderes Fenster klicken.

Um ein Gehäuse zu ersetzen, klicken Sie es im Bauraum-Navigator mit der rechten Maustaste an und wählen **Artikel austauschen…**. Wählen Sie den neuen Artikel und, wenn sein 3D-Makro mehrere hat, die Variante. Was im Gehäuse montiert ist, bleibt an der gleichen Stelle der gleichen Platte. Was im neuen Gehäuse keine Montagefläche hat, steht unter **Falsch platziert**, bis Sie es auf eine Fläche verschieben. Zubehör bleibt, wenn auch der neue Artikel es nennt. Lücken zu den Gehäusen daneben schließen Sie von Hand.

Um zu tauschen, was auf zwei Montageflächen steht, wählen Sie {cmd:view3d.exchange_surfaces} und klicken auf die erste oder auf ein Betriebsmittel darauf. Sie wird hellgrün, ihre Elemente werden dunkler grün. Klicken Sie dann auf die andere, sie ist gelb. Die Ansicht zeigt schon vor dem Klick, wohin alles kommt. Statt zu klicken, können Sie mit der Tabulatortaste durch die Montageflächen gehen und mit der Leertaste die gezeigte nehmen. Umschalt+Tab geht zurück.

Die Eigenschaften eines Teils haben die Registerkarte **Artikelplatzierung (3D)**. **Verwendetes Bohrbild** wählt für dieses Teil eines der Bohrbilder des Projekts anstelle derer seines Artikels. Ein Teil, das **Unverrückbar am übergeordneten Objekt befestigt** ist, nimmt dieses beim Verschieben mit, so wie eine Tür ihr Gehäuse. **Darstellung** bestimmt, welche Eigenschaften die Beschriftungen der Ansicht zeigen, und eine dort unter einem Namen gespeicherte Anordnung steht jedem Teil mit derselben Funktionsdefinition zur Verfügung. **Funktionsschablonen** listet auf, woraus das Gerät laut seinem Artikel besteht.

**Transparenz (%)** in den Eigenschaften eines Teils lässt erkennen, was dahinter liegt. Bei 100 % wird das Teil nicht gezeichnet. **Montagefreiräume** im Kontextmenü des Bauraum-Navigators zeigt den Platz, den Artikel frei brauchen, als durchscheinende Körper, und die Kollisionsprüfung hält ihn frei.

Die Farben der 3D-Ansicht stehen in den Einstellungen auf der Seite **3D**.

<a id="models-3d"></a>
### 3D-Modelle verwenden

* {cmd:layout_space.import_step} liest eine STEP-Datei in ein Makroprojekt. Vereinen Sie ihre Teile, legen Sie über der Ansicht unter **Montagehilfen** ihre Montageflächen, Bezugspunkte und Basispunkte fest und speichern Sie sie als 3D-Makro. Nennen Sie das [Makro](glossary.md#macro) am Artikel. **Detaillierungsgrad** bestimmt, wie fein Rundungen gezeichnet werden. **Einzelne Elemente** macht jedes Objekt der Datei zu einem eigenen Objekt.
* {cmd:layout_space.import_design_space} liest ein Gehäuse aus einem mechanischen CAD-System in einen neuen Bauraum. **Importieren** liest die Datei und listet dann ihre Objekte auf: Geben Sie jedem seine **Funktionsdefinition**, und schließen Sie mit **Importieren** ab. Die Zuordnungen lassen sich als **Schema** aufheben.
* Eine große Datei braucht eine Weile. **Abbrechen** oder das Schließen des Dialogs beendet den Import und lässt das Projekt, wie es war.
* Ein Gerät, dessen Artikel ein 3D-Makro als **Grafisches Makro** nennt, wird so platziert, wie das Makro es zeichnet. Ein Artikel ohne ein solches erscheint als Quader in seiner Größe.

<a id="macros-3d"></a>
### 3D-Makros speichern und einfügen

Ein 3D-[Makro](glossary.md#macro) enthält Elemente eines Bauraums mit ihren Modellen, so wie ein Fenstermakro einen Teil einer Seite enthält.

1. Wählen Sie die Elemente aus und dann {cmd:view3d.save_macro}. Ohne Auswahl wird der ganze Bauraum gespeichert.
2. Geben Sie **Dateiname**, **Variante** und **Beschreibung** ein. Mit **Bezugspunkt festlegen** klicken Sie den Punkt an, an dem das Makro hängt. Sonst ist es die obere linke Ecke des ersten Elements.
3. Zum Platzieren wählen Sie {cmd:view3d.insert_macro} oder nehmen das Makro aus dem Einfügezentrum und klicken auf eine Montagefläche. Über der Ansicht wählen Sie die **Variante**, den Bezugspunkt, den **Winkel** und die Abstände. **Drehwinkel ändern** dreht das Makro um einen rechten Winkel. {cmd:view3d.next_handle} wechselt zwischen den Ecken, den Mitten und dem eigenen Bezugspunkt des Makros.

In einem Makroprojekt entsteht die Struktur eines Makros im Bauraum-Navigator:

* Ziehen Sie ein Element auf ein anderes, um es dort anzuhängen, oder auf den Bauraum, um es zu lösen. Es bleibt, wo es ist.
* **Baugruppe erstellen** im Kontextmenü fasst die ausgewählten Elemente zusammen. **Baugruppe auflösen** trennt sie wieder.
* **Neues Platzhalterobjekt** macht Eigenschaften der ausgewählten Elemente und des Bauraums [variabel](macros.md#placeholders).
* **Eigenschaften** eines Bauraums enthält seinen Namen, seine **Strukturkennzeichen** und das Makro, das aus ihm wird. Unter **Makrodefinition** fügt **Neu** einen weiteren Namen hinzu, sodass ein Bauraum mehrere Makros ergibt.

{cmd:macros.generate} schreibt die 3D-Makros aller Bauräume zusammen mit den anderen Makros. {cmd:macros.from_step} macht aus jeder STEP-Datei, die Sie wählen, ein 3D-Makro.

<a id="interpret-3d"></a>
### Einen importierten Schrank wie einen ähnlichen definieren

Ein importierter Schrank ist zunächst nur eine Menge von Körpern. Ist ein ähnlicher schon definiert, können Sie dessen Definitionen übernehmen.

1. Drehen Sie den Import so, wie er montiert wird. Wählen Sie seine Elemente aus.
2. Wählen Sie {cmd:view3d.interpret}. Ohne Auswahl ziehen Sie einen Rahmen um die Elemente.
3. Haken Sie eine oder mehrere Vorlagen an. **Projektspezifisch** zeigt die Bauräume, Schränke und Montageplatten aller offenen Projekte, **Artikelspezifisch** die Artikel mit 3D-Makro.
4. Bei mehreren Vorlagen zeigt **Übereinstimmungen**, wie ähnlich jede ist, die ähnlichste zuerst. Wählen Sie eine und dann **OK**.

Die Elemente erhalten die Funktionsdefinitionen, Namen, Farben und Transparenz der Vorlage sowie deren Montageflächen, Bezugspunkte und Montagepunkte in ihrer eigenen Größe. Ist die Vorlage ein Schrank, werden sie unter einem neuen zusammengefasst. Elemente ohne Entsprechung bleiben ausgewählt, damit Sie sie von Hand definieren.

<a id="route-wires"></a>
### Die Drähte in 3D verlegen

1. Platzieren Sie Kanäle. Wo Drähte außerhalb von Kanälen laufen, zeichnen Sie Wege mit {cmd:view3d.routing_path}: Jeder Klick setzt den letzten Weg fort, bis Sie Esc drücken, und die Enden von Kanälen und Wegen fangen den Klick.
2. {cmd:routing3d.generate} verbindet sie zu einem Netz.
3. {cmd:routing3d.route} führt jede Verbindung vom Anfang zum Ende und berechnet ihre Länge. Ein Draht tritt gegenüber seinem Anschlusspunkt in den Kanal ein.
4. {cmd:routing3d.wiring_manager} listet die Verbindungen dessen auf, was Sie zuletzt auswählen: eines Bauraums, eines Geräts, einer Seite oder einer Verbindung. Jede hat ihre Länge, ihren Status und die erste Meldung dazu. Klicken Sie auf einen Status, um nur dessen Verbindungen zu sehen. Das Kontextmenü führt zur Verbindung und ihren Enden im Schaltplan und in der 3D-Ansicht und routet. **Exportieren…** [schreibt die Daten für Drahtkonfektionierer](#wire-fabrication).

Die Längen folgen den Wegen und den Anschlüssen der Artikel. Hat ein Artikel kein Anschlussbild, endet der Draht an seinem Rand. Eine Tilde (~) in der Statusleiste sagt, dass ein Kanal oder Weg geändert wurde, seit das Netz generiert wurde.

Beim Routen bekommt jeder Draht auch die Endbehandlung, die sein Anschluss verlangt. Für eine Crimpung oder einen Kabelschuh wird der Artikel ergänzt, den das Anschlussbild nennt. Nennt es keinen, wird ein passender aus der Artikeldatenbank genommen: eine Aderendhülse nach Querschnitt und Länge, ein Kabelschuh nach seinem Bereich, ein Crimpkontakt nach Art und Durchmesser. **Zulässige Leiterarten** im Anschlussbild enthält die erlaubten Leiterklassen, je eine Ziffer: 56 erlaubt die Klassen 5 und 6. Ein Draht, der nicht passt, bekommt eine Meldung.

Eine Verbindung, die im Schaltplan durch einen Stromwandler oder ein anderes Gerät mit Durchführung führt, läuft auch im Schrank durch dieses Gerät. Sein Anschlussbild braucht beide Durchführungsanschlüsse.

In {cmd:settings.open} geben die Projekteinstellungen **Routingverbindungen** jedem Draht eine Zusatzlänge, in Millimetern und in Prozent, je Gewerk. Dort steht auch, wie Drähte an Geräten ohne Anschlussbild enden. Der Wert `maximum` prüft beide Richtungen und nimmt die längste Verlegestrecke, damit kein Draht zu kurz ist.

Drähte zeigen die Anzeigefarbe, die {cmd:data.connection_tables} ihrem Farbkürzel gibt.

{cmd:view3d.routing_path_properties} gibt einem Weg eine eigene Länge, etwa für den Spielraum an einer Tür.

<a id="routes"></a>
### Ändern, wo Drähte verlaufen

Das Menü **Verlegewege ändern** über der 3D-Ansicht enthält die Befehle. Wege, die Sie wählen können, zeigen in ihrer Mitte einen kleinen Ring.

* {cmd:view3d.change_route} verlegt Drähte von einem Weg auf einen anderen. Klicken Sie den Quellweg an, dann den Zielweg. Das Fenster **Verbindungen** listet die Drähte auf dem Quellweg auf: Haken Sie die an, die umziehen. Mit **Mehrere Wege** wählen Sie jeweils beliebig viele, die Leertaste beendet die Auswahl. Auch ein unverlegter Draht hat einen Ring und lässt sich auf einen Weg legen. Ein verlegter Draht bleibt auf dem Weg, den Sie ihm geben, gleich was die Verbindungsfilter sagen.
* {cmd:view3d.entry_point} lässt die Drähte der ausgewählten Geräte an dem Kanal, Weg oder Ausschnitt ins Netz eintreten, den Sie anklicken.
* {cmd:view3d.routing_connection} verbindet zwei Anschlüsse, die keine Seite verbindet. Klicken Sie einen Anschluss an, oder ein Gerät und dann einen seiner Anschlüsse in der Liste. **Verbindung frei verlegen** führt sie außerhalb der Kanäle. Zeichnen Sie sie später im Schaltplan: Bis dahin meldet sie die Projektprüfung.
* {cmd:routing3d.filter} legt fest, welche Drähte die ausgewählten Kanäle und Wege nutzen dürfen. Die Werte kommen aus den Projekteinstellungen.
* {cmd:view3d.track_network} färbt alles, was Drähte von einem Kanal oder Weg aus erreichen. Ein Klick auf einen anderen wechselt dorthin.
* {cmd:view.routing_paths_3d} zeigt nur, wodurch Drähte laufen dürfen, und macht den Rest durchsichtig. **Verbindungsfilter** beschränkt sie auf einige Werte.
* {cmd:routing3d.fill} zeigt, wie voll Kanäle und Wege sind: grün, gelb nahe der Grenze, rot darüber. Rufen Sie den Befehl nach einer Änderung erneut auf. {cmd:view.fill_3d} blendet es aus.

Ein Klick auf einen Draht wählt seine Verbindung aus.

{cmd:routing3d.free_route} führt die ausgewählten Verbindungen außerhalb der Kanäle: Drähte und Schläuche über Kurven, Rohre mit Bögen. Ist nichts ausgewählt, ziehen Sie einen Rahmen um die Geräte. Escape beendet den Befehl.

Rohre haben gerade Abschnitte und Bögen. {cmd:view3d.move_bend} verschiebt einen Abschnitt oder Bogen, {cmd:view3d.new_bend} zieht einen neuen Bogen heraus, {cmd:view3d.delete_bend} nimmt einen Bogen weg, {cmd:view3d.bend_radius} gibt einem Bogen einen eigenen Radius und {cmd:view3d.bend_angle} einen anderen Winkel als 90°. Klicken Sie den Ring an, dann einen der Pfeile, dann die neue Stelle, oder tippen Sie den Abstand ein. Ein Radius braucht keinen Pfeil: Ziehen Sie nach innen, oder tippen Sie ihn ein. Ein Bogen, der enger ist, als der Artikel erlaubt, ist hellblau.

<a id="nets"></a>
### Geräte mit weniger Drähten verbinden

Für eine Phasenschiene wählen Sie {cmd:routing3d.phase_busbars} und ziehen einen Rahmen um die Geräte. Das Fenster listet die Verbindungen auf, die darin beginnen und enden. Wählen Sie die aus, die die Schiene herstellt, und klicken Sie auf **Phasenschienenverbindung erzeugen**: Sie brauchen keinen Draht mehr. **Phasenschiene zuordnen…** gibt ihnen ein BMK und einen Artikel. Platzieren Sie die Schiene aus dem Navigator des 3D-Montageaufbaus: Nahe den Anschlüssen, die sie verbindet, legt sie sich auf diese. Eine Schiene ohne 3D-Makro fragt nach ihrer Größe.

{cmd:routing3d.optimize_nets} bildet Daisy-Chains: Der Befehl verbindet die Anschlüsse jedes Netzes auf dem kürzesten Weg, bei Netzen mit bis zu 40 Anschlüssen durch die Kanäle gemessen. Er gilt für die Netze der ausgewählten Verbindungen oder Geräte oder für das gesamte Projekt. Die Vorschau zeigt die neuen Verbindungen, bevor Sie sie übernehmen. Brücken und andere feste Verbindungen bleiben. Netze über der Höchstzahl werden übersprungen und in den Systemmeldungen aufgeführt.

Für eine eigene Reihenfolge wählen Sie eine Verbindung des Netzes aus und dann {cmd:view3d.optimize_nets}. Die Geräte des Netzes sind rot. Klicken Sie sie in der Reihenfolge des Drahts an: Gelb hat einen Draht, Grün braucht keinen mehr. N beginnt eine weitere Kette. Ist alles verbunden, fragt das Programm, ob es die Ketten zum Ring schließen und routen soll.

{cmd:routing3d.undo_net_optimization} kehrt zu den Verbindungen des Schaltplans zurück.

<a id="wire-bundles"></a>
### Drahtbündel nummerieren

1. Routen Sie die Drähte, wählen Sie sie im Verbindungsnavigator aus und wählen Sie im Kontextmenü **Bündeln…**. {cmd:routing3d.bundle} nimmt die Auswahl der 3D-Ansicht.
2. Klicken Sie auf **Neu** und dann in der Zeile auf **…**. Geben Sie dem Schema einen Filter, etwa alle roten Drähte. **Sortierung** legt fest, welche Drähte zusammengehören. **Neues Bündel bei Änderung des Eigenschaftswerts** beginnt darin ein neues Bündel.
3. Fügen Sie weitere Schemas hinzu. Sie laufen von oben nach unten, und jedes nimmt nur Drähte, die kein Schema darüber genommen hat.
4. Legen Sie, wenn nötig, die Grenzen für ein Bündel fest und klicken Sie auf **OK**. Die Vorschau zeigt die Nummern. Tippen Sie eine andere Nummer, um einen Draht in ein anderes Bündel zu legen.

Die Sortierung nach der X-, Y- oder Z-Position der Quelle fasst Drähte derselben Anschlussebene zusammen. **Gliederungszeichen für Gegenstandsbezeichnung** macht ein Bündel je Schrank oder Montageplatte.

<a id="routing-aids"></a>
### Drähte außerhalb von Kanälen führen

Das Menü **Verlegehilfen** platziert, was Drähte führt, wo es keine Kanäle gibt. {cmd:routing3d.generate} nimmt es in das Netz auf.

* {cmd:view3d.curve} zeichnet eine Kurve durch die Punkte, die Sie anklicken, die Leertaste beendet sie. O hält den nächsten Punkt auf einer Achse oder Ebene. G dreht die Richtung am letzten Punkt, B biegt die Kurve dort stärker, Umschalt+B schwächer.
* {cmd:view3d.control_point} fügt einer Kurve einen Punkt hinzu, {cmd:view3d.curve_run} verschiebt einen, und {cmd:view3d.align_curve} lässt ein Ende parallel zu einer Kante austreten. Mit Umschalt tritt es in Gegenrichtung aus.
* {cmd:view3d.routing_range} zeichnet einen Raum, in dem Drähte den direkten Weg nehmen, etwa hinter einer Montageplatte.
* {cmd:view3d.wiring_cutout} zeichnet eine Öffnung durch eine Platte. Jeder Draht darin erhält die **Zusatzlänge**.
* {cmd:view3d.aid_size} verschiebt eine Ecke eines Bereichs oder Ausschnitts entlang eines Pfeils. Bei einem Ausschnitt zeigt die Ansicht die Abstände zu dem, was daneben liegt.
* Ein Verdrahtungskamm bringt einen Ausschnitt mit. Wählen Sie über der Ansicht eine **Kontur**, während Sie den Kamm platzieren: Ihre Punkte für Verdrahtungskämme sagen, wo die Öffnung ist.
* {cmd:view3d.clamp}, {cmd:view3d.tie} und {cmd:view3d.protection} halten und schützen Drähte. **Artikelauswahl…** gibt ihnen einen Artikel, der dann in der Stückliste zählt. Hat der Artikel ein 3D-Makro, sieht die Schelle so aus, und Drähte nehmen die Routingstrecke im Makro. {cmd:routing3d.check_bundles} meldet Binder und Schutzhüllen, deren Drähte zu dünn oder zu dick für sie sind.

Doppelklicken Sie auf eine Kurve, einen Bereich oder einen Ausschnitt, um Punkte oder Größe als Zahlen zu ändern. Der Layoutraum-Navigator listet alle Verlegehilfen auf.

<a id="connection-points"></a>
### Festlegen, wo Drähte ein Gerät verlassen

Die Anschlüsse kommen vom Artikel. So ändern Sie sie an einem platzierten Gerät:

1. Wählen Sie über der Ansicht {cmd:view3d.connection_point} im Menü **Verlegung**.
2. Klicken Sie die Fläche an, aus der die Drähte kommen, dann die Stelle des Anschlusses. **Bezeichnung** benennt ihn. Bleibt sie leer, erhält er die nächste freie.
3. {cmd:view3d.connection_point_direction} richtet einen Anschluss oder alle Anschlüsse eines Geräts nach einer angeklickten Fläche aus.

Die Eigenschaften des Geräts listen die Anschlüsse unter **Anschlussbild** auf. **Status** vergleicht jeden mit dem Artikel. **Lokales Anschlussbild** sagt, dass das Gerät eigene Anschlüsse hat. Nehmen Sie den Haken weg, um zu denen des Artikels zurückzukehren. **Anschlussbild anpassen** fügt die Anschlüsse hinzu, die das Gerät im Schaltplan hat.

**Anschlussbild generieren** im Kontextmenü des Objekts im Navigator schreibt die Anschlüsse als neues Anschlussbild in die Artikeldatenbank. Benennen Sie es dort um und ordnen Sie es Artikeln zu.

<a id="model-views"></a>
### Zeichnungen aus dem 3D-Aufbau machen

1. Wählen Sie auf einer Seite {cmd:insert.model_view} und klicken Sie zwei Ecken des Rahmens an. {cmd:insert.drilling_view} und {cmd:insert.copper_unfold} erzeugen die anderen Arten von Ansichten auf dieselbe Weise.
2. Wählen Sie auf der Registerkarte **Ansicht** den Bauraum, die Blickrichtung, den Stil und den Maßstab. Ohne **Basisobjekte** zeigt die Ansicht den ganzen Bauraum. Die Schaltfläche daneben öffnet die Liste seiner 3D-Objekte: Was Sie dort auswählen, wird mit allem gezeichnet, was darauf montiert ist.
3. **Objektbeschriftung** legt fest, welche Objekte Texte erhalten und welche Eigenschaften diese zeigen. **Darstellung** ordnet die Eigenschaften dieser Ansicht an, **Rechteck** stellt den Rahmen in Zahlen ein, und **Format** gibt ihm eine Linie.
4. Wählen Sie **OK**. Die Ansicht wird gezeichnet.

Um eine Ansicht zu ändern, doppelklicken Sie auf ihren Rahmen. Bei ausgewählter Ansicht helfen diese Befehle:

* {cmd:edit.model_view_visibility} blendet einzelne 3D-Objekte nur in dieser Ansicht aus. Im Baum gilt ein Häkchen für ein Objekt und alles darunter, in der Liste nur für das Objekt.
* {cmd:edit.model_view_update} zeichnet die Ansicht neu, nachdem sich der Aufbau geändert hat. Das Programm kennzeichnet veraltete Ansichten.
* {cmd:edit.model_view_center} und {cmd:edit.model_view_move} platzieren das Bild in seinem Rahmen.
* Ziehen Sie einen Text der Ansicht, um ihn zu verschieben, mit Umschalt in feineren Schritten. Beim Aktualisieren der Ansicht bleibt er dort. {cmd:edit.model_view_reset_texts} setzt ihn zurück.

Ein Schema für **Objektbeschriftung** oder **Auswahlschema** enthält Zeilen. Jede gilt für eine Art von 3D-Objekt, eine Funktionsdefinition oder beides. Es zählt die erste Zeile, die zu einem Objekt passt; stellen Sie die besonderen also über die allgemeinen. **Aus Bauraum** übernimmt die Texte, die der Bauraum zeigt.

Ein Schema für **Automatische Bemaßung** sagt, was die Ansicht selbst bemaßt. Die Registerkarte **Elemente** nennt die Objekte, bis zu einer Hierarchieebene. Tragschienen und Sammelschienen bekommen ihre Länge. Von anderen Objekten in einer Reihe wird das erste bemaßt, und nach einer Lücke wieder das erste. Die Registerkarte **Bemaßung** legt fest, wo das Messen beginnt und auf welcher Seite die Maße stehen. **Ausbrüche bemaßen** nimmt die Ausbrüche der Montageflächen dazu. Ein Maß stimmt nur, wo die Ansicht gerade auf die Montagefläche blickt. Tut sie das nicht, sagt das Programm es: Schalten Sie dann **Blickrichtung auf Montagefläche anwenden** ein. Aktualisieren erneuert die automatischen Maße einer Ansicht und lässt Ihre stehen. Ein Maß, das Sie in eine Ansicht zeichnen, zeigt die wahre Länge, nicht die auf dem Papier. Mit gedrückter Strg-Taste und zwei Punkten messen Sie von deren Mitte aus.

{cmd:tools.model_views}, {cmd:tools.drilling_views} und {cmd:tools.copper_unfolds} listen die Ansichten jeder Art nach Bauraum auf. Dort aktualisieren und nummerieren Sie sie, frieren sie ein, löschen sie oder erzeugen Seiten aus Vorlagen. Eine eingefrorene Ansicht behält ihr Bild, was auch immer mit dem Aufbau geschieht.

Auf der Registerkarte **Vorlagen** legt eine Vorlage fest, welche Seiten erzeugt werden. Der **Filter** nimmt ein Schema des Bauraum-Navigators: Jedes Element, das er durchlässt, bekommt eine Seite. Ohne Filter bekommt jeder Bauraum eine. Das Format kommt aus den Feldern darunter oder aus einem **Makro**: Zeichnen Sie eine Seite so, wie Sie sie wollen, speichern Sie sie als Fenster- oder Seitenmakro und wählen Sie die Datei hier. Die Seiten bekommen ihre Kennzeichen von der **Startseite** und, wo die **Seitensortierung** es sagt, vom Element. Das Erzeugen der Projektauswertungen aktualisiert auch diese Ansichten und ergänzt fehlende.

{cmd:edit.go_to_all_representations} an einem Gerät listet auch die Ansichten auf, die es zeigen, und hebt dort seine Linien hervor.

Hilfslinien des Bauraums erscheinen gestrichelt. Eine Ansicht einzelner Objekte zeigt nur die Linien neben ihnen.

<a id="busbars"></a>
### Kupferschienen biegen

1. Zeichnen Sie die Form im Kontureditor ({cmd:master.new_outline}, Typ **Form (Kupfer)**): Linien ab dem Nullpunkt, eine nach der anderen.
2. Wählen Sie {cmd:insert.copper_busbar}. Geben Sie Artikel, Form und Biegeradius an. **Flachkant biegen** geht über die breite Seite, **Hochkant biegen** über die schmale. Enthält das 3D-Makro des Artikels eine gebogene Schiene, kommen Form und Radius aus dem Makro.
3. Klicken Sie auf die Stelle der Schiene. N legt sie in ein neues Kupferbündel; auf einer Schiene kommt sie in deren Bündel. **Um 180° gedreht hinter der Fläche** in der Zeile über der Ansicht setzt sie auf die Rückseite.

Ein Klick wählt das ganze Kupferbündel, mit Umschalt eine einzelne Schiene. Der Bauraum-Navigator zeigt die Bündel unter **Kupferbündel**. Während Sie eine Schiene setzen, hat das Bündel, in das sie kommt, einen farbigen Umriss; **Farbe des aktiven Kupferbündels** in den 3D-Einstellungen ändert die Farbe.

Um eine Schiene zu formen, wählen Sie einen dieser Befehle und klicken auf einen Griff. Statt des letzten Klicks können Sie einen Wert eingeben.

* {cmd:view3d.copper_length} verschiebt ein Ende.
* {cmd:view3d.copper_angle} dreht alles hinter einer Biegung. Ein Winkel von 0 entfernt die Biegung.
* {cmd:view3d.copper_positions} verschiebt eine Biegung oder einen Schenkel entlang der Pfeile. Beide Enden bleiben.
* {cmd:view3d.copper_new_position} fügt eine Biegung ein: Klicken Sie auf das Ende, das bleibt, dann auf die Stelle. Eine breite Seite ergibt eine flache Biegung, eine schmale eine hochkante.

{cmd:edit.copper_rail} zeigt das Kupferbündel, den Radius jeder Biegung und die gestreckte Länge. **Vorgefertigt** schützt die Form.

Eine Schiene auf einer anderen übernimmt deren Ausbrüche. Wenn Sie das automatische Aktualisieren in den Einstellungen ausschalten, nutzen Sie nach einer Änderung {cmd:view3d.copper_cut_outs}. Klicken Sie auf eine Schiene und dann auf einen Schenkel einer anderen, um Ausbrüche von Hand weiterzugeben.

{cmd:settings.bending_tables} enthält, wie viel Länge eine Biegung verbraucht, je Dicke und Radius. Daraus ergibt sich die gestreckte Länge. Klicken Sie in der Tabelle auf einen Radius oder Winkel, um ihn zu ändern oder zu löschen.

<a id="thermal"></a>
### Wärme und Gewicht berechnen

* {cmd:tools.power_dissipation} addiert die Verlustleistung der platzierten Artikel je Klimatisierungsfeld. Geben Sie vorher dem Schrank, der Montageplatte oder einzelnen Geräten in ihren Eigenschaften die Nummer ihres Felds. Der Dialog listet die Felder auf. **Alle Felder des Projekts anzeigen** zeigt auch die der anderen Bauräume. Temperaturen und Aufstellung des Gehäuses können Sie dort eingeben.
* {cmd:tools.power_distribution_check} meldet Felder, in denen eine Hälfte viel mehr Wärme bekommt als die andere.
* {cmd:view.power_density_3d} färbt die Geräte nach der Wärme je Fläche.
* {cmd:view.airflow_3d} zeichnet, wo Geräte kalte Luft ansaugen (blau) und warme ausblasen (rot). Bei einem Klimagerät ist es umgekehrt. {cmd:view.cooled_area_3d} zeigt, wie weit seine kalte Luft reicht. {cmd:view.airflow_area_3d} zeigt die freizuhaltenden Bereiche.
* {cmd:tools.enclosure_weight} addiert das Gewicht.

Die Werte kommen von den Artikeln. Ein Artikel ohne Wert zählt nicht mit. Eine Baugruppe ohne Gewicht hat das ihrer Komponenten. Die Luftströmung kommt aus den Eigenschaften der Platzierung unter **Klimatisierung**: die Winkel (0 ist gerade von der Montagefläche weg, 90 nach oben), die Reichweite und der freizuhaltende Bereich. Das 3D-Makro eines Artikels kann sie mitbringen.

<a id="cut-outs"></a>
### Bohrungen und Ausbrüche platzieren

1. Wählen Sie {cmd:view3d.cutout} oder {cmd:view3d.cutout_pattern}. In der Zeile über der Ansicht stehen Typ und Maße oder das Bohrbild.
2. Klicken Sie auf die Stelle der Bohrung. {cmd:view3d.next_handle} wechselt die Ecke oder Seite, die an der Maus hängt. Mehrere Ausbrüche lassen sich in einer Reihe mit gleichem Abstand platzieren.
3. Doppelklicken Sie auf einen Ausbruch, um Typ, Maße oder Lage als Zahlen zu ändern.

{cmd:view3d.area_size} verschiebt die Seiten einer Sperrfläche. Eine Sperrfläche nimmt keine Geräte auf, eine Ausschnitt-Sperrfläche keine Bohrungen. Eine Bohrung einer Schiene oder eines Kanals, die darin läge, rückt am Teil entlang auf den nächsten freien Platz.

<a id="machining"></a>
### Daten an die Fertigung geben

* {cmd:tools.machining_export} schreibt Bohrungen und Ausbrüche von Platten und Türen als DXF oder für eine Maschine. Ein Maschinenschema ordnet den Durchmessern Bohrer zu. Der Export rechnet mit den Werten im Fenster; ein gespeichertes Schema behält sie für das nächste Mal.
* Der Fräser läuft innerhalb der Kante eines Ausschnitts. Eine NC-Kontur wird nach ihrem NC-Satz für die Maschine gefräst; fehlt er, sagt die Meldung nach dem Export, dass sie wie ein normaler Ausschnitt gefräst wurde. Mit **Stege nachbearbeiten** nimmt ein zweites Programm weg, was das Blech hält.
* {cmd:file.export_3d} schreibt Bauräume als STEP, VRML, IFC oder glTF. Die Einstellungen eines Formats lassen sich als **Schema** aufheben. **Auf gesamtes Projekt anwenden** nimmt alle Bauräume.
* {cmd:file.export_3d_pdf} schreibt Bauräume als PDF, dessen 3D-Modelle sich drehen lassen, siehe [Ein PDF ausgeben](pages.md#export-pdf).
* {cmd:file.export_design_space} schreibt eine STEP-Datei je Artikel und eine XML-Liste, wo die Artikel stehen, für ein mechanisches CAD-System.
* {cmd:file.export_production_planning} schreibt die Bearbeitung von Gehäusen als AutomationML.
* {cmd:view.drilling_view_3d} zeigt alle Bohrungen durch die Geräte hindurch.

<a id="wire-fabrication"></a>
### Drähte für eine Maschine exportieren

1. Routen Sie die Drähte. Wählen Sie sie im Verdrahtungsmanager, in einem Navigator oder in der 3D-Ansicht aus, oder wählen Sie nichts aus, wenn Sie das ganze Projekt exportieren wollen.
2. Wählen Sie {cmd:tools.wire_fabrication} oder **Exportieren…** im Verdrahtungsmanager.
3. Wählen Sie die Maschine. Die **Allgemeine Drahtliste** ist eine Tabelle, die jedes Programm liest.
4. Wählen Sie ein **Schema**. **…** öffnet die Schemata der Maschine: Ordner, Dateiname, Grenzen, Befehle und Beschriftungen.
5. Klicken Sie auf **OK**. Das Ergebnis zeigt, wie viele Drähte exportiert wurden, wo die Dateien liegen und welche Drähte die Maschine warum nicht verarbeiten kann.

Ein Draht wird einmal exportiert. **Gefertigte Verdrahtungen erneut exportieren** wiederholt es. Zu kurze Drähte werden mit der kleinsten Länge der Maschine geschrieben.

Die Dateien sind Tabellen mit einer Spalte je Wert. Es sind nicht die eigenen Dateiformate der Maschinen, die Software der Maschine muss also eine Tabelle lesen.

Die Registerkarten eines Schemas hängen von der Maschine ab. **Leiterendbearbeitung** sagt, was eine Crimpung oder ein Kabelschuh für die Maschine bedeutet, und **Maschinenbefehl**, welcher Befehl das bis zu welchem Querschnitt ausführt. Bei Komax hat **Drahtendbearbeitung** eine Zeile für jeden Schritt an einem Drahtende. Eine Zeile mit Artikelnummer gilt nur für Drähte, die diesen Artikel bekommen haben. Unter **Beschriftung** ergeben **Formatelemente** die Texte. **Aktualisieren** ergänzt Zeilen für das, was die gerouteten Drähte haben.

Das mitgelieferte Schema lässt sich nicht ändern. Geben Sie einen Namen ein und klicken Sie auf **Neu…**, um ein eigenes anzulegen. Die Firmeneinstellungen **Drahtkonfektionierung** schalten Maschinen ab, die Sie nicht haben.

<a id="wire-removal"></a>
### Nicht mehr benötigte Drähte auflisten

{cmd:tools.wire_removal_list} listet Drähte auf, die exportiert wurden und deren Verbindung seitdem gelöscht wurde. Ohne **Nur gelöschte Verbindungen** führt die Liste auch Drähte auf, deren Länge sich geändert hat.

<a id="category-terminations"></a>
### Drahtendbearbeitung nach Anschlusskategorie festlegen

Normalerweise sagt das Anschlussbild, wie ein Draht dort endet. Für Anschlussbilder ohne diese Angabe öffnen Sie die Projekteinstellungen **Drahtendbearbeitung** und klicken auf **Drahtendbearbeitung nach Anschlusskategorie…**. Geben Sie jeder Kategorie, etwa **Schraube** oder **Push-in**, eine Bearbeitung. Die Standardbearbeitung gilt für Anschlüsse ohne Kategorie.

## Referenz

<a id="view-commands"></a>
### Was die 3D-Ansicht zeigen kann

| Befehl | Zeigt |
|---|---|
| {cmd:view.mounting_aids} | Montageflächen, Punkte und Griffpunkte |
| {cmd:view.connection_points_3d} | Anschlüsse mit ihren Bezeichnungen, an durchscheinenden Geräten |
| {cmd:view.connection_directions_3d} | die Richtung, in der Drähte jeden Anschluss verlassen |
| {cmd:view.routing_network_3d} | die Wege, die Drähte nehmen können |
| {cmd:view.drilling_view_3d} | Bohrungen und Ausbrüche |
