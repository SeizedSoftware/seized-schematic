# ADR-0091: The dictionary

**Status:** accepted (2026-11-17) · **Spec:** TRN-001…011 (T6.16); the exchange formats TRN-012…015 (T6.17)
and the translation of projects TRN-016… (T6.18, T6.19) build on it · **Builds on:** ADR-0005 (settings),
ADR-0064 (SQLite files of the store)

## Context

Project texts are multilingual (`MlText`). Translating them is a lookup in a dictionary: keywords in a source
language with their texts in the other languages. One dictionary serves many projects and the parts database, so
it lives outside both. The spec defines the lookup closely: how a text is cut into units (segmentation), how
numbers in a text match placeholder keywords, how end-of-sentence marks and case are treated, which words are never
translated. It also defines lists kept with the dictionary: do-not-translate and AutoCorrect.

## Decision

* **A dictionary is a SQLite file of its own** (`.sdict`), written by `seized-store`. It does not use the project
  schema: a dictionary is not an object tree, and its tables are flat. There are five tables: `language` (the
  managed languages), `keyword` (id, comment), `text` (keyword, language, text), `do_not_translate` (word) and
  `autocorrect` (word, replacement). SQLite stores UTF-8, which covers TRN-001's Unicode requirement. The file is
  loaded whole into a `seized_core::dictionary::Dictionary`. Dictionaries hold thousands of keywords, not
  millions, and every lookup runs against an in-memory index. Each edit is written through at once, one statement
  per keyword or list entry.
* **SQL Server dictionaries are not built here.** TRN-001's server option goes to T6.39 with the other server-side
  databases. The recent list the plan names is the list of recently opened dictionary files (15 entries, "Delete
  entries" keeps the current one).
* **A keyword has no "source" of its own.** Any language of a keyword can be the side looked up. The editor's
  source-language selector only picks which text names the keyword in the list. Two keywords may have the same text
  in a language, told apart by their comment (TRN-003). Automatic translation takes the first by id, and
  `candidates` returns them all for the found-words dialog (T6.19).
* **The lookup is pure core code** (`dictionary::Index`, built for one source and one target language with the
  options):
  * *Units.* Entire entry: the whole text. Sentence: the text cut where `.`, `!` or `?` is followed by a blank or
    a line break. Word: per sentence, the whole sentence first; failing that, its words, split at blanks, line
    breaks, punctuation and the additional separators. A sentence with a missing word stays untranslated as a
    whole. In sentence mode each sentence is left untranslated when missing; the others are still translated.
  * *End of sentence.* With "remove end-of-sentence character" on, a unit's trailing mark is dropped for the
    lookup and put back after the translation. Off, the mark is part of the key.
  * *Numbers.* The exact text, digits included, is looked up first. Failing that, the text is turned into a
    pattern: each number becomes `%0`, `%1`, … in order, unless the unit holds more than ten digits. The pattern
    is looked up, and the numbers are substituted into the target's placeholders, which may be reordered. What a
    number is depends on "detect decimal numbers". Off, each digit run is a number. On, a run of digits, signs,
    comma, point and slash with at least one digit is a number, with any trailing sign or separator trimmed off.
    Pure numbers pass through untouched unless "treat numbers as text" is on.
  * *Case.* Matching is case-sensitive. The project's "match case" off (TRN-017, T6.18) folds both sides.
  * *Do-not-translate* words pass through in word mode.
  * A translation reports its missing units, which T6.17 writes to missing-word lists.
* **Separator suggestions** (`|` in a stored text, TRN-009) become a zero-width space (U+200B) in the translation
  output. Text wrapping in alignment boxes breaks there, and the character is never drawn. A literal `|` in
  project texts keeps its meaning. The dictionary's texts are the only place the pipe is reserved.
* **AutoCorrect** (TRN-011) replaces whole words of the source text. The input-time option is T6.19's; the
  function and the list editor come now.
* **Where the settings live.** The current dictionary and the recent list are user settings. Segmentation, the
  end-of-sentence option and the additional separators are project settings, because they shape what the
  project's texts translate to. The number options are user settings (TRN-007).

## Consequences

* A dictionary can be copied, mailed and versioned as one file, and opening it needs no project.
* All lookup rules are unit-tested in core with no file and no UI. T6.17's import and export, and T6.18's
  translation run, reuse `Index` and `segments` unchanged.
* "Excluded from translation" fragments (TRN-004) need a marker inside project texts. That marker arrives with
  project translation (T6.18), and the lookup then treats a marked fragment as one placeholder value.
