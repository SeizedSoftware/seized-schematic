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

1. {cmd:tools.dictionary}: Öffnen Sie ein Wörterbuch, oder legen Sie mit **Neu…** eines an. Es ist eine Datei für alle Projekte.
2. Fügen Sie die Sprachen hinzu, dann Schlüsselwörter. **Projekttexte importieren…** und **Artikeltexte importieren…** füllen es aus vorhandener Arbeit.
3. {cmd:tools.translation_settings}: Wählen Sie die Übersetzungssprachen des Projekts und welche Seiten übersetzt werden.

Das Wörterbuch enthält auch Wörter, die nie übersetzt werden, und eine Liste **AutoKorrektur**, die Tippfehler korrigiert.

<a id="translate"></a>
### Texte übersetzen

1. Wählen Sie {cmd:tools.translate}.
2. Wählen Sie das Projekt, die gewählten Seiten oder die gewählten Elemente und die Sprachen.
3. Klicken Sie auf **OK**. Das Ergebnis sagt, wie viele Texte übersetzt wurden und wie viele Wörter fehlen.

* Für einen einzelnen Text öffnen Sie **Mehrsprachige Eingabe** im Kontextmenü seines Felds. Der Dialog zeigt den Text in allen Sprachen und kann ihn in das Wörterbuch aufnehmen.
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

{cmd:project.change_standard} macht eine Kopie eines Projekts mit anderen Symbolen, zum Beispiel IEC-Symbolen statt NFPA. Das Original bleibt, wie es ist.

1. Wählen Sie Quell- und Zielprojekt.
2. Wählen Sie, ob Seiten gedreht werden, denn die eine Norm zeichnet Stromkreise nach unten und die andere nach rechts.
3. Ordnen Sie [Normblätter](glossary.md#plot-frame), Formulare und Symbolbibliotheken zu. Für Symbole mit anderen Nummern wählen Sie ein **Symbolzuordnungsschema**. **Passende Zielsymbole vorschlagen** füllt es, soweit möglich.
4. Wählen Sie die Seitenstruktur und ob Betriebsmittel neu nummeriert werden.
5. Klicken Sie auf **Fertig stellen** und prüfen Sie dann die Kopie.

Das Programm merkt sich die Zuordnungen. {cmd:settings.change_standard_assignments} listet sie auf.
