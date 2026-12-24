# ADR-0262: Dictionaries on an SQL Server, and text fragments excluded from translation

**Status:** accepted (2026-12-23) · **Spec:** TRN-001, TRN-004, TRN-014, TRN-018 (T14.17) · **Amends:** ADR-0091 (the
dictionary), ADR-0105 (SQL Server databases)

## Context

ADR-0105 could test and create a dictionary database on an SQL Server, but the program edited and translated with a file
only. TRN-001 asks for both storages behind one dialog, with a list of the databases used last. TRN-004 asks that a marked
part of a text ("+A" in "Emergency stop +A") fills a placeholder of a keyword as a number does. Only a whole text could be
kept out of translation. Languages were shown by their codes.

## Decision

* **One interface, two stores.** `DictionaryStore` holds the operations of a dictionary: load it, add and remove a
  language, write and delete keywords, words not translated and AutoCorrect entries. The checks of texts live in the
  interface, so both stores refuse the same. `DictionaryFile` keeps the SQLite file of ADR-0091; `DictionaryServer` keeps
  the same tables in a database. Both are loaded whole into the `Dictionary` that every lookup uses, so translation does
  not know where a dictionary lies.
* **A connection per operation.** A dictionary is edited now and then, over hours. A connection kept open would be dead
  after a restart of the server or after a laptop has slept. Each edit runs in one transaction. Opening the Dictionary
  dialog loads a server's dictionary again, because others may have worked in it.
* **A server that does not answer is asked once.** Dialogs ask for the dictionary in every frame. The refusal is kept with
  the connection it belongs to, until the connection changes or the Dictionary dialog is opened again.
* **The password is kept for the session only**, like that of the parts database (ADR-0105). The settings hold server,
  database, kind of login and user. The list of recent databases holds the same four. After a restart the dictionary says
  that its password is missing, and the dialog asks for it.
* **Excluded fragments are kept beside the text**, not in it: property `excluded_fragments` of the object, by property and
  slot. Marks inside the text would have to be removed by every place that shows, exports, sorts or compares it, and one
  forgotten place would print them. A fragment counts wherever it occurs in the text; one the text no longer holds does
  nothing.
* **A fragment is one placeholder value.** For a lookup, each fragment becomes one private-use character, which matches
  `%n` as a number does and which no segmentation splits. It gets its text back after the letter case has been applied, so
  upper case output leaves it alone. Missing-word lists write it as a placeholder.
* **Language names.** The program knows the names of 53 languages and shows "German (Austria) (de_AT)" where a language is
  chosen. Any other code can still be typed.
* **The exchange format keeps its extension `.xdict`** (TRN-014): the format is our own, and the extension the
  specification names belongs to files of another program, which would look readable and are not.

## Consequences

* Two people editing the same keyword at once: the last one wins, as for a file on a share.
* The store is tested by one test for both storages. The server half runs where `SEIZED_TEST_SQL_SERVER` names a server;
  it passes against SQL Server 2022 (ADR-0313).
