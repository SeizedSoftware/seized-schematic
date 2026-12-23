# Übersetzung und Normwechsel

Ein Projekt kann seine Texte in vielen Sprachen zugleich enthalten und in jeder davon ausgegeben werden. Das Wörterbuch übersetzt Texte, die sich wiederholen. Dieses Kapitel behandelt auch die Umwandlung eines Projekts in eine andere Zeichnungsnorm.

## Grundlagen

<a id="languages"></a>
### Sprachen eines Projekts

* Die Ausgangssprache ist die Sprache, in der Sie schreiben.
* Übersetzungssprachen sind die übrigen Sprachen des Projekts.
* Die Anzeigesprachen erscheinen auf den Seiten, eine oder mehrere untereinander.

Die Sprache der Menüs ist davon getrennt; sie steht in den Benutzereinstellungen.

Ein Text kann sprachneutral sein, zum Beispiel `24 V DC`. Er sieht dann in jeder Sprache gleich aus.

<a id="dictionary-idea"></a>
### Wie das Wörterbuch übersetzt

Das Wörterbuch enthält Schlüsselwörter: einen Text in jeder Sprache. Das Programm rät nicht. Es verwendet nur, was im Wörterbuch steht, als ganze Texte, Sätze oder Wörter, je nach Einstellung. Unbekannte Wörter kommen in die Liste fehlender Wörter.

## Vorgehensweise

<a id="setup"></a>
### Die Übersetzung einrichten

1. {cmd:tools.dictionary}: Öffnen Sie ein Wörterbuch, oder legen Sie mit **Neu…** eines an. Ein Wörterbuch dient allen Projekten.
   * **Lokale Datei**: eine Datei auf Ihrem Rechner oder in einem gemeinsamen Ordner. Der Pfad kann Pfadvariablen enthalten.
   * **SQL Server**: eine Datenbank, die ein Team gemeinsam bearbeitet. **Einstellungen für SQL Server…** wählt den Server und die Datenbank oder legt eine an. Das Programm speichert das Kennwort nie und fragt deshalb nach einem Neustart wieder danach.
2. Fügen Sie die Sprachen hinzu, dann Schlüsselwörter. **Projekttexte importieren…** und **Artikeltexte importieren…** füllen es aus vorhandener Arbeit.
3. {cmd:tools.translation_settings}: Wählen Sie die Übersetzungssprachen des Projekts und welche Seiten übersetzt werden.

Das Wörterbuch enthält auch Wörter, die nie übersetzt werden, und eine Liste **AutoKorrektur**, die Tippfehler korrigiert.

<a id="translate"></a>
### Texte übersetzen

1. Wählen Sie {cmd:tools.translate}.
2. Wählen Sie das Projekt, die gewählten Seiten oder die gewählten Elemente und die Sprachen.
3. Klicken Sie auf **OK**. Das Ergebnis sagt, wie viele Texte übersetzt wurden und wie viele Wörter fehlen.

* Für einen einzelnen Text öffnen Sie **Mehrsprachige Eingabe** im Kontextmenü seines Felds. Der Dialog zeigt den Text in allen Sprachen und kann ihn in das Wörterbuch aufnehmen.
* Um einen Teil eines Textes nicht zu übersetzen, zum Beispiel eine Typbezeichnung, markieren Sie ihn im Feld und wählen im Kontextmenü **Markierten Text von der Übersetzung ausnehmen**. Das Wörterbuch sieht dort dann einen Platzhalter wie bei einer Zahl, und der Teil steht in jeder Sprache unverändert wieder da.
* {cmd:tools.translation_test} zeigt, was das Wörterbuch aus einem Text macht.

<a id="missing-words"></a>
### Fehlende Wörter übersetzen lassen

1. Wählen Sie im Wörterbuch **Fehlwortliste exportieren…** und schicken Sie die Datei an einen Übersetzer.
2. Lesen Sie die fertige Datei mit **Importieren…** ein.
3. Übersetzen Sie das Projekt noch einmal.

<a id="remove"></a>
### Eine Sprache entfernen

{cmd:tools.remove_translation} löscht die Texte der gewählten Sprachen aus dem Projekt. Die Ausgangssprache bleibt.

<a id="output-languages"></a>
### In mehreren Sprachen ausgeben

Die PDF-Ausgabe hat eigene **Ausgabesprachen**. Ein Lauf kann je Sprache eine Datei schreiben.

<a id="standard"></a>
### Ein Projekt in eine andere Norm umwandeln

{cmd:project.change_standard} macht eine Kopie eines Projekts für eine andere Norm, zum Beispiel mit NFPA-Symbolen statt IEC-Symbolen. Das Original bleibt, wie es ist. Nur was innerhalb des [Normblatts](glossary.md#plot-frame) liegt, kommt in die Kopie.

1. Geben Sie den Namen und den **Speicherort** des Zielprojekts ein. Seine Projekteigenschaften kommen aus dem Quellprojekt oder aus einem Basisprojekt.
2. Wählen Sie ein Basisprojekt, wenn Sie dessen Struktur oder Nummerierung möchten, und ob Seiten gedreht werden: IEC-Stromkreise verlaufen nach unten, NFPA-Stromkreise nach rechts. Eine Drehung zur anderen Norm wählt deren Symbolbibliotheken für Sie aus.
3. Wählen Sie unter **Stammdaten**, was die Normblätter, Formulare und Symbolbibliotheken des Projekts ersetzt, aus der Liste oder aus einer Datei. Eine gedrehte Zeichnung, die die ganze Breite ihrer Seite nutzte, braucht ein Normblatt dieser Höhe. Was Sie leer lassen, wird unverändert kopiert. Mit **Einzelzuordnung** ersetzt ein Schema die Symbole einzeln, ohne sie wird die ganze Bibliothek ersetzt.
4. Wählen Sie unter **Symbole** das Schema jeder Bibliothek. Der Status sagt, ob es jedes Symbol abdeckt, das das Projekt verwendet.
5. Wählen Sie die Struktur der Seiten und Betriebsmittel. **Wie im Basisprojekt** übernimmt alles von dort, **Sonstige…** stellt die Vorzeichen und Trennzeichen ein.
6. Wählen Sie, ob Betriebsmittel neu nummeriert werden und mit welchen Formaten.
7. Klicken Sie auf **Fertig stellen**. Die Kopie wird geöffnet. Die Systemmeldungen nennen die Symbole, die nicht ersetzt werden konnten; prüfen Sie diese und führen Sie dann eine Projektprüfung durch.

Das Programm merkt sich die Zuordnungen. {cmd:settings.change_standard_assignments} listet sie auf; was Sie dort mit einem Rechtsklick auf die Zeile löschen, wird nicht wieder angeboten.

<a id="assignment-schemes"></a>
### Symbole denen einer anderen Norm zuordnen

Ein Schema sagt, welches Symbol der Zielbibliothek welches Symbol der Quellbibliothek ersetzt, Variante für Variante. **Schema…** im Schritt **Symbole** öffnet es.

* **Quellsymbole automatisch eintragen** legt für jedes Symbol der Quellbibliothek eine Zeile an. **Passende Zielsymbole vorschlagen** trägt dann die Ziele ein, soweit möglich.
* Um ein Symbol selbst zu wählen, klicken Sie in seiner Zeile auf **…**.
* Ein Symbol kann nur durch eines mit derselben Funktionsdefinition und mindestens ebenso vielen Anschlüssen ersetzt werden, die nach dem Drehen der Seite an derselben Stelle liegen müssen. Der Status einer Zeile sagt, was nicht passt. Solche Symbole bleiben in der Kopie, wie sie sind.
* **Exportieren…** speichert ein Schema für andere. **Importieren…** beginnt im Ordner mit den mitgelieferten Schemas.
