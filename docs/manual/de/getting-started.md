# Ihr erstes Projekt

Dieses Kapitel baut einen kleinen Motorabgang: Hauptschalter, Motorschutz, Schütz, Motor und einen Steuerstromkreis mit Halt- und Starttaster. Am Ende haben Sie eine Artikelliste, einen Klemmenplan, einen Prüflauf und ein PDF. Das dauert etwa eine Stunde. Jeder Abschnitt baut auf dem vorigen auf.

## Grundlagen

<a id="idea"></a>
### Wie das Programm denkt

* Ein Projekt hat Seiten. Auf einer Seite platzieren Sie Symbole aus einer Bibliothek.
* Ein Symbol steht für eine Funktion eines Betriebsmittels. Symbole mit demselben [Betriebsmittelkennzeichen](glossary.md#device-tag) sind ein Betriebsmittel: die Spule `-K1` und ihre Kontakte `-K1`, auch auf verschiedenen Seiten.
* Leitungen zeichnen Sie nicht. Wenn sich zwei Anschlüsse in gerader Linie gegenüberliegen, verbindet das Programm sie. Winkel und T-Stücke führen eine Verbindung um die Ecke oder verzweigen sie.
* Auswertungen wie die Artikelliste entstehen aus diesen Daten und folgen deshalb dem, was Sie zeichnen.

<a id="grid"></a>
### Positionen in diesem Kapitel

Eine Position wie 20,18 bedeutet 20 Rasterschritte von links und 18 von oben. Die Statusleiste zeigt sie als RX und RY, während Sie die Maus bewegen. Die Positionen müssen nicht genau stimmen, aber Symbole, die sich verbinden sollen, müssen genau untereinander stehen.

Strg mit dem Mausrad zoomt. Rückgängig nimmt jeden Schritt einzeln zurück.

## Vorgehensweise

<a id="first-project"></a>
### 1. Projekt und erste Seite anlegen

1. Wählen Sie auf dem Startbildschirm {cmd:project.new}.
2. Geben Sie `Pilot` als **Projektname** ein und klicken Sie auf **Erstellen**.
3. Wählen Sie {cmd:page.new}.
4. Geben Sie `M1` als **Anlage** und `CAB` als **Einbauort** ein. Der Seitenname 1 wird vorgeschlagen. Lassen Sie die Seitenart auf **Schaltplan mehrpolig**.
5. Geben Sie `Hauptstromkreis` als **Beschreibung** ein und klicken Sie auf **OK**.

Die Seite öffnet sich mit einem Rahmen und einem Raster von 4 mm. Im Menüband erscheinen die Register zum Einfügen, Bearbeiten und für die Ansicht.

<a id="first-main-circuit"></a>
### 2. Den Hauptstromkreis zeichnen

{cmd:insert.symbol} öffnet die **Symbolauswahl**. Übernehmen Sie ein Symbol mit einem Doppelklick und klicken Sie dann auf seine Position auf der Seite. Nach jedem Klick öffnet sich der Dialog **Eigenschaften (Bauteile)**. **OK** behält das Symbol. Es bleibt für die nächste Position am Mauszeiger; Escape beendet den Befehl.

Platzieren Sie diese Symbole aus der Bibliothek IEC_Symbol. Die Namen der Symbole kommen aus der Bibliothek und sind englisch:

| Symbol | Position | Kennzeichen |
|---|---|---|
| Terminal | 20,12 und 21,12 und 22,12 | `-X1` |
| Main switch, three-pole | 20,18 | `-Q1` |
| Motor overload switch, three-pole | 20,26 | `-Q2` |
| Power NO contact | 20,34 und 21,34 und 22,34 | `-K1` |
| Terminal | 20,42 und 21,42 und 22,42 | `-X2` |
| Three-phase motor with PE | 21,50 | `-M1` |

* Das Programm schlägt für jedes Symbol ein freies Kennzeichen vor. Die Klemmen setzen ihre Leiste von selbst fort.
* Ersetzen Sie bei den Kontakten das vorgeschlagene Kennzeichen durch `-K1` und geben Sie die **Anschlussbezeichnung** ein: `1` und `2` für den ersten Kontakt, `3` und `4` für den zweiten, `5` und `6` für den dritten. Jede Bezeichnung steht in einer eigenen Zeile; Strg+Eingabe beginnt eine neue Zeile.

Die Verbindungen erscheinen, sobald die Symbole untereinander stehen.

<a id="first-cable"></a>
### 3. Das Motorkabel hinzufügen

1. Wählen Sie {cmd:insert.cable}.
2. Klicken Sie auf 19,47 und dann auf 23,47, sodass die Linie alle drei Verbindungen kreuzt.
3. Das Kennzeichen `-W1` wird vorgeschlagen. Klicken Sie auf **OK** und drücken Sie dann Escape.

<a id="first-control-circuit"></a>
### 4. Den Steuerstromkreis zeichnen

1. Wählen Sie {cmd:page.new}. Die Struktur und der Seitenname 2 werden vorgeschlagen. Geben Sie `Steuerstromkreis` als **Beschreibung** ein und klicken Sie auf **OK**.
2. Platzieren Sie diese Symbole:

| Symbol | Position | Kennzeichen | Anschlüsse |
|---|---|---|---|
| Fuse | 30,12 | `-F1` | `1` `2` |
| Pushbutton, NC contact | 30,18 | `-S1` | `11` `12` |
| Pushbutton, NO contact | 30,26 | `-S2` | `13` `14` |
| Coil | 30,36 | `-K1` | `A1` `A2` |
| NO contact | 35,26 | `-K1` | `13` `14` |

Für die Spule schlägt das Programm `-K2` vor. Geben Sie `-K1` ein, damit sie dasselbe Betriebsmittel wird wie die drei Kontakte auf Seite 1. Unter der Spule erscheint eine Liste ihrer Kontakte, und jeder Kontakt zeigt, wo die Spule ist.

<a id="first-latch"></a>
### 5. Den Selbsthaltekontakt verbinden

Der Kontakt auf 35,26 überbrückt den Starttaster. Er braucht zwei Abzweige und zwei Ecken.

1. {cmd:insert.t_node}: Platzieren Sie es auf 30,23 und auf 30,31.
2. {cmd:insert.angle}: Platzieren Sie ihn auf 35,23 und auf 35,31.

Halten Sie vor dem Klicken Strg gedrückt und bewegen Sie die Maus, um die Richtungen des Symbols durchzugehen. Gestrichelte Linien zeigen, was sich verbinden wird. Wenn keine Richtung des Winkels eine Linie zum T-Stück zeigt, zweigt das T-Stück zur falschen Seite ab: Machen Sie es rückgängig und nehmen Sie seine nächste Richtung.

<a id="first-parts"></a>
### 6. Artikel anlegen und zuweisen

Sie brauchen eine Artikeldatenbank. Wenn Ihre Firma schon eine hat, öffnen Sie diese und überspringen Sie die Schritte 1 bis 4.

1. Wählen Sie {cmd:tools.parts_database}, dann **Neu…**, geben Sie den Dateinamen `Pilot parts` ein und bestätigen Sie.
2. Öffnen Sie {cmd:master.parts}, klicken Sie mit der rechten Maustaste auf **Artikel** und wählen Sie **Neu**.
3. Geben Sie Artikelnummer und Beschreibung ein, zum Beispiel `CON-9A-230` und `Schütz 9 A, Spule 230 V AC`. Tippen Sie den Namen des Felds in **Suchen**, wenn Sie es nicht sehen.
4. Machen Sie dasselbe für den Hauptschalter, den Motorschutzschalter und den Motor. Schließen Sie das Fenster.
5. Doppelklicken Sie auf die Spule `-K1`. Klicken Sie im Register **Artikel** auf **…**, wählen Sie den Artikel und bestätigen Sie beide Dialoge.
6. Machen Sie dasselbe für `-Q1`, `-Q2` und `-M1`.

<a id="first-reports"></a>
### 7. Die Auswertungen erzeugen

1. Wählen Sie {cmd:tools.reports} und klicken Sie auf **Neu…**.
2. **Auswertungsart** steht auf **Stückliste**. Klicken Sie auf **Erzeugen**.
3. Klicken Sie noch einmal auf **Neu…**, wählen Sie **Klemmenplan** und klicken Sie auf **Erzeugen**. Danach **Schließen**.

Beide Auswertungen sind jetzt Seiten des Projekts. Öffnen Sie sie mit einem Doppelklick im Seiten-Navigator. Wenn sich die Schaltung später ändert, bringt {cmd:tools.project_reports} oder **Aktualisieren** sie auf den neuen Stand.

<a id="first-check"></a>
### 8. Das Projekt prüfen

1. Wählen Sie {cmd:tools.check}, haken Sie **Auf gesamtes Projekt anwenden** an und klicken Sie auf **Prüfen**.
2. {cmd:tools.messages} listet die Ergebnisse auf. Ein Doppelklick auf eine Meldung führt zu ihrer Stelle.

Dieses Projekt ergibt Warnungen von zwei Arten. Meldung 005001 nennt Anschlüsse ohne Verbindung: die Einspeiseklemmen, die Sicherung, A2 der Spule und PE des Motors, weil das Beispiel dort endet. Meldung 011001 nennt Betriebsmittel ohne Artikel.

<a id="first-pdf"></a>
### 9. Ein PDF ausgeben

1. Wählen Sie {cmd:project.export_pdf}.
2. Haken Sie **Auf gesamtes Projekt anwenden** an und klicken Sie auf **OK**.

Die Datei `Pilot.pdf` mit vier Seiten liegt im Ordner `documents` des Datenordners des Projekts, wenn Sie nichts anderes wählen.

## Referenz

<a id="next-steps"></a>
### Wie es weitergeht

* [Symbole und Betriebsmittel](devices.md): Eigenschaften, Nummerierung, [Querverweise](glossary.md#cross-reference).
* [Klemmen, Stecker und Kabel](cables.md): Klemmen nummerieren, Kabeltypen wählen.
* [Makros und Varianten](macros.md): diesen Motorabgang speichern und wieder verwenden.
* [Schaltschrankaufbau in 2D und 3D](panel.md): den Schrank aus diesen Betriebsmitteln bauen.
* [Projektgenerator und Fertigung](production.md): solche Projekte aus Regeln erzeugen.
