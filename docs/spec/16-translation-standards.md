# Dictionaries, Translation and Change of Standard

## Overview
This area covers two related capabilities that adapt a project to a different audience. First, the translation subsystem: a shareable dictionary of keywords with per-language translation texts, plus the project-level and user-level settings that decide which texts are translated, how they are segmented and matched, and which languages are shown on the drawing pages. Second, the change-of-standard wizard, which converts a copy of a project to another country or norm by swapping plot frames, forms, function definition libraries, symbol libraries and individual symbols, rotating or flipping content, and re-applying page/device structure and device numbering from a basic project. The source project is never modified.

## Concepts and data model

### Dictionary
| Entity | Attributes / rules |
|---|---|
| Dictionary | A database shared by many projects and users. Storage is either a local file database (extension `.db`) or a database on an SQL server. Holds a set of dictionary languages, keywords, a do-not-translate word list and an AutoCorrect list. Unicode-capable. |
| Dictionary language | A locale code such as `en_US` or `fr_FR`. A dictionary can hold any number of them. A keyword can only be created in a language that is a dictionary language. |
| Keyword | Case-sensitive text stored under exactly one source language. It must carry a translation text in that source language (the source-language text is the lookup key); texts in the other dictionary languages are optional. Has an optional free-text comment used to tell identical keywords with different meanings apart. Number of keywords is unlimited. |
| Keyword kinds | Single word; sentence (two or more words separated by space or punctuation, so a two-word term is a sentence); several sentences; keyword with placeholders. A single word in one language may translate into a multi-word phrase in another and vice versa. |
| Placeholder | `%0` to `%99` in a keyword (max 100 per keyword). Stands for a numeric value that is carried over unchanged when translating. |
| Separator suggestion | A vertical bar character inside a stored translation text marking a spot where a line break may be placed. |
| Do-not-translate word | A word that stays identical in all languages; only honoured in word-by-word segmentation. |
| AutoCorrect entry | Pair (unwanted word, replacement text) used to enforce uniform terminology while typing. |
| Special language code `yy_XX` | A pseudo language that may be used as source language so that an ID text always resolves to one specific translation (disambiguation). |

### Reserved characters in keywords
| Character | Rule |
|---|---|
| `%` | Introduces a placeholder. |
| `\|` | Introduces a separator suggestion (stored in translation text). |
| `.` `!` `?` at the end of a keyword | Allowed; whether lookup uses the keyword with or without it is governed by the user option "Remove end of sentence character". |
| `.` `!` `?` inside a keyword | Allowed, but only reliable if segmentation is "Entire entry"; otherwise it is read as a sentence boundary. |
| Paragraph/line-break symbol (pilcrow) | Not allowed in keywords; it is the in-editor representation of a line break. |
| Tab | Not allowed; it is the field separator in text export files. |

### Settings scopes
| Scope | Contains |
|---|---|
| Project (per project) | Translation languages, source language, display languages, translate-on-input, match case, change translated texts, manual selection for multi-meaning terms, segment, additional word separators, text-based line breaks, letter-case mode, missing-translation marker, translation extent (properties/free texts/path function texts/hyperlinks), translatable page types, "allow any entry" option. |
| User (per user) | Dictionary location, remove end of sentence character, treat numbers as text, detect decimal numbers, import options (append new, existing-translation policy), AutoComplete, AutoCorrect, plus a project-independent block (for parts and other non-project data) that repeats the language/segment/case settings, and a parts-management block for translatable parts properties. |
| Company | Font selection for graphical text. |

### Multilingual text state
- A text in a multilingual field is either language-neutral (no language assigned, shown as typed in every language context) or language-dependent (assigned to the current source language and holding per-language translations).
- A text can additionally be flagged "excluded from translation"; in property editors such a fragment appears wrapped in double braces.
- Transitions: neutral to dependent by any translation run, translate-on-input, accepting the multilingual input dialog (even without edits), or the Translate item; dependent to neutral by Remove translation.

### Change of standard entities
| Entity | Attributes |
|---|---|
| Source project | The open project to convert; never modified. |
| Target project | New project, name without extension, in a chosen folder (default: the user's configured projects directory). |
| Basic project | A basic-project file (`.sschb`) or a project backup (`.sschz`) that supplies country/standard-specific settings: page and device structure schemes, numbering formats, designations and names. |
| Master-data assignment | A row: master item used by the source project (name, type, modification date) mapped to a replacement (new name). Types: plot frame, form, function definition library, symbol library. Empty replacement means copy unchanged. Symbol library rows additionally have the flag "individual assignment". |
| Symbol assignment scheme | Named, reusable mapping from symbols of a source library to symbols of a target library; each row has source symbol (name, number, variant, description), target symbol (name, number, variant, description) and a check status. The variant of the target defines rotation/flip. |
| Assignment check | Status "OK" when the function definitions of source and target symbols match and the target has at least as many connection points as the source. |

## Requirements

### TRN-001 Dictionary storage, creation and selection `[core]`
**Shall:** Seized Schematic shall let a user create, open and switch between multiple dictionaries, each stored either in a local file database or on an SQL server.
**Details:**
- Several dictionaries may exist; each project/user chooses one. The choice is a user setting (see the user dictionary settings requirement).
- Creating a dictionary: choose local file or SQL server. For SQL server a database-generation dialog collects the server connection data. After creation the new dictionary is registered as the current dictionary automatically.
- Selecting: for the local option, pick an existing database file via a file chooser; the path may contain a path variable, offered by a context action that opens a path-variable picker. For the SQL option, pick from a drop-down of the 15 most recently used SQL databases (most recent first), or open the SQL server settings dialog.
- The recent-SQL list may evict its oldest entry when a new database is added; a context action "Delete entries" empties the list except the entry currently in use.
- Dictionary storage must be Unicode-safe so keywords in any script can be stored.
- A dictionary is not tied to one project; it is used for project data and for project-independent data such as parts.
**UI:** Dictionary dialog, tab Management: dictionary location (radio: local file / SQL server), file chooser button, SQL drop-down, SQL settings button, New button, Extras menu (see TRN-014), dictionary-languages list with add/delete.
**Acceptance:** Create a local dictionary, then switch to another one; the user setting reflects the newest choice, and the SQL recent list never exceeds 15 and is purged by "Delete entries" except the active entry.

### TRN-002 Dictionary languages `[core]`
**Shall:** Seized Schematic shall let users add and remove the languages a dictionary manages.
**Details:**
- Adding offers the full list of languages that can be accepted; the user picks them one after another.
- Importing texts into a dictionary for a language that is not a dictionary language is rejected with a "language not available" message.
- The manual "add to dictionary" action in the multilingual input dialog is unavailable when the source language of the text is not a dictionary language.
- Languages with special characters need a suitable font configured (see TRN-030) or PDF output will be wrong.
**Acceptance:** Remove `fr_FR` from a dictionary and try importing French project texts; the language-not-available message appears.

### TRN-003 Keyword structure and case rules `[core]`
**Shall:** Seized Schematic shall store keywords as single words, sentences, multiple sentences or keywords with placeholders, matched case-sensitively unless the project says otherwise.
**Details:**
- Source-language text is mandatory; other-language texts optional. Source text and target text may differ in kind (word vs phrase).
- A sentence is any keyword with at least two words; a two-word term counts as a sentence.
- Dictionary lookup is case-sensitive by default; the "match case" setting (see TRN-017) relaxes this for automatic translation only.
- Comment field distinguishes duplicate keywords with different meanings; the comment is shown next to suggestions in the found-words dialog.
- Keywords whose source text is identical but whose translations differ are all kept (see multiple meanings, TRN-027).
**Acceptance:** Store "Connector" twice with comments "Function definition" and "Symbol" and different French texts; both appear as suggestions with comments.

### TRN-004 Placeholders in keywords `[core]`
**Shall:** Seized Schematic shall support keywords containing numbered numeric placeholders so one entry covers texts that differ only in numbers or in fragments excluded from translation.
**Details:**
- Syntax `%n`, n from 0 to 99, so up to 100 placeholders per keyword; the same keyword in the target language contains the same placeholders, possibly reordered.
- During translation the numeric value found in the text is substituted for the placeholder in the output.
- A text fragment flagged "excluded from translation" is treated as one placeholder value: a keyword "Emergency stop %0" translates "Emergency stop +A", "... +B" and "... +AP" and leaves the flagged part untouched. This only works when the matching keyword with placeholder exists, and works regardless of segment type when segmentation is entire entry.
- Lookup order during translation: exact keyword including digits first; if absent, keyword with placeholders.
**Acceptance:** With keyword "Terminal with %0 connectors" and French equivalent, "Terminal with 3 connectors" translates with 3 preserved.

### TRN-005 End-of-sentence and reserved character handling `[core]`
**Shall:** Seized Schematic shall treat period, exclamation mark and question mark as end-of-sentence characters according to the segmentation mode and the "remove end of sentence character" option, and shall forbid the reserved characters.
**Details:**
- In word and sentence segmentation, one of these marks followed by a space or line break ends a sentence. In entire-entry segmentation only a mark at the very end of the whole entry counts, so abbreviations with periods inside the text survive.
- Option on (recommended): at lookup, a trailing end-of-sentence mark of the text is dropped and a keyword without the mark is searched; also on import (project/parts texts, manual add) keywords are stored without the mark, and the missing-word export writes sentences/entries without it. Option off: lookup, import and export keep the mark, and keywords with and without the mark are distinct entries.
- The editor rejects keywords containing line-break symbol or tab.
- Pipe and percent are interpreted as in the concepts table.
**Acceptance:** With the option on and entire-entry segmentation, "Parts a. Devices. Part list." finds keyword "Parts a. Devices. Part list"; with it off, the keyword must include the final period.

### TRN-006 Segmentation modes `[core]`
**Shall:** Seized Schematic shall support three segmentation modes (word, sentence, entire entry) controlling dictionary lookup and the unit written to missing-word lists.
**Details:**
- Word: first try the whole sentence as a keyword; if not found, split into words at spaces, line breaks and punctuation (and optional additional separators) and look each up. If any word is missing, the whole sentence stays untranslated. Missing-word export yields one segment per word; punctuation fragments and split pieces (for example the remainder after a hyphen) can be separate segments.
- Sentence: split at sentence ends; each sentence must exist as a keyword or it is left untranslated. One segment per sentence in the export. Preferred where context matters.
- Entire entry: the whole content of a text field is one unit; sentence marks inside are not boundaries. One segment per field.
- Do-not-translate words and "excluded from translation" markers are included in exports under entire-entry so entries remain complete.
- Additional word separators (only in word mode): a list of characters (for example hyphen, slash) at which compound words are split into separate words for lookup and export. With the separator list empty, "Not-Aus" is one segment; with hyphen configured it yields the words separately (sorted alphabetically in the export). A configured separator appearing in the do-not-translate list is omitted from the export; otherwise it is exported as its own segment.
- When importing project or parts texts into a dictionary the whole entry is always imported regardless of the segment setting.
**Acceptance:** Export the same text three times with each mode and verify one, several, and one-per-word segments respectively.

### TRN-007 Number handling `[core]`
**Shall:** Seized Schematic shall treat digits in texts and keywords consistently per operation: replaced by placeholders on text import and missing-word export, preserved on dictionary import/export, and resolved on translation by exact match first and placeholder match second.
**Details:**
- Import of project/parts texts and missing-word export: each digit run in a segment becomes a numbered placeholder. If a segment contains more than ten digits, none are replaced.
- Dictionary import/export: digits are retained as plain text.
- Translation: exact keyword with digits wins; otherwise a placeholder keyword is used.
- Option "treat numbers as text" (user): for texts consisting only of digits, look the number up in the dictionary; if found it is translated, if not it is reported as a missing word and appears in missing-word exports. Off: pure numbers pass through untouched and are not exported. Does not apply to mixed alphanumerics such as A1234.
- Option "detect decimal numbers" (user): on, a number token is any run containing at least one digit plus signs, comma, point, plus, minus or slash with no spaces; one keyword with a single placeholder (e.g. "Voltage %0V") then covers 12V, 2,5V, 2.5V, +12V, -12V, +-2.5V. Off: each digit run is separate, so separate keywords are needed for each punctuation pattern (e.g. "%0,%1V", "%0.%1V", "+%0V", "-%0V", "+-%0.%1V"). A trailing plus/minus is not part of a number (in "1-pole" only 1 is a number). Fractions are integer/integer with optional sign; "400V/230V" gives two separate numbers.
**Acceptance:** With detect-decimal on, "Voltage -12V" translates through "Voltage %0V"; off, it does not.

### TRN-008 Keyword editor (Edit words / Select words) `[core]`
**Shall:** Seized Schematic shall provide an editor to create, edit, copy, save and delete keywords and their per-language texts.
**Details:**
- Source-language selector chooses which language's text is the key being edited/browsed.
- Keyword list supports incremental search by typing the beginning of a keyword, multi-selection for bulk delete (translation texts are not shown with multi-selection), and clicking a keyword shows one row per dictionary language plus a comment row.
- Full-text filter: filters the list to entries containing the search text; clearing returns to the full list. Wildcards (`*`, `?`, `_`) are not evaluated, search is case-insensitive, no AND/OR.
- Creating: choose source language, press New, type the source text, then texts for other languages, optional comment, Save. The new keyword appears in the list.
- The same tab is reachable in a reduced "Select words" mode from the multilingual input dialog's Dictionary button.
**UI:** Source language drop-down, Find box with find/clear, keyword list, keyword grid (language / text), comment row, toolbar New/Save/Copy/Delete.
**Acceptance:** Create keyword "Relay" in `en_US` with `fr_FR` text, save; it appears in list and is found by full-text filter "rel".

### TRN-009 Separator suggestions `[core]`
**Shall:** Seized Schematic shall allow a marker inside a stored text that permits a line break at that position when a translated text is wrapped.
**Details:**
- The user finds the keyword, puts the cursor at the desired position in the translation text and inserts the pipe character; saving stores it (e.g. "Tacho|meter").
- The marker is invisible in output and counts as a break opportunity alongside space and hyphen.
- Word-division detection in source text: a hyphen at a line break is treated as a word division only if followed by a lower-case letter or if the word is entirely upper case. A division before an inner upper-case letter (e.g. "Siemens-S7" broken before S7) is not treated as division, so lookup uses the hyphenated form.
**Acceptance:** A translation containing a separator wraps at that spot when the target box is narrower than the word.

### TRN-010 Do-not-translate word list `[core]`
**Shall:** Seized Schematic shall maintain a list of words that are never translated.
**Details:**
- Words are identical in every language and skipped by translation; effective only with word-by-word segmentation.
- Editor tab with Find field and an edit field for the word, with standard toolbar for new/save/copy/delete.
- Separator characters listed here are excluded from missing-word exports (see TRN-006).
**Acceptance:** Add "PLC" to the list, translate with word segmentation; "PLC" remains while the surrounding words change.

### TRN-011 AutoCorrect list `[core]`
**Shall:** Seized Schematic shall replace unwanted words by preferred ones during text entry, driven by a per-dictionary list.
**Details:**
- List entries: word to replace and replacement text; Find field filters, selecting an entry shows both values; toolbar creates, saves, copies and deletes.
- Active only when the user option AutoCorrect is on. Replacement happens in the source language only; texts in other display languages are untouched.
- After replacement, a translation is also produced if one exists for the new text (triggered when the user runs Translate on the entry).
- Requires that a dictionary containing AutoCorrect entries is selected.
**Acceptance:** With entry "breaker, switch" and the option on, entering "breaker" and translating yields "switch" in the source language.

### TRN-012 Import project texts into dictionary `[core]`
**Shall:** Seized Schematic shall import all translatable texts of an open project, per selected language, as keywords of the current dictionary.
**Details:**
- Preconditions: a dictionary is selected; the project's translation languages list contains the languages to import; the project contains texts in those languages.
- The user chooses languages in a multi-select dialog (ctrl-click for several); languages that are not dictionary languages trigger the "language not available" message.
- Entire entries are imported, even when segmentation is word. Texts flagged do-not-translate are also imported so entries stay complete.
- Digits become placeholders (TRN-007); trailing end-of-sentence marks are kept only if "remove end of sentence character" is off.
- Result can be verified in the keyword editor by choosing the language as source.
**Acceptance:** Import `en_US` texts of a project; each distinct text appears as a keyword with digits replaced by `%n`.

### TRN-013 Import parts texts into dictionary `[core]`
**Shall:** Seized Schematic shall import translatable texts from the parts database into the dictionary the same way.
**Details:**
- Preconditions: a parts database is configured; parts have texts in one or more languages; the dictionary and the project-independent translation languages are set.
- The import command lives in the parts management Extras > Translation menu; language picking, failure on non-dictionary languages and digit/placeholder rules are identical to project text import.
**Acceptance:** Parts text in `de_DE` imported becomes keywords under `de_DE`.

### TRN-014 Dictionary import, export and missing-word lists `[core]`
**Shall:** Seized Schematic shall exchange dictionaries and missing-word lists with external translators through two file formats.
**Details:**
- Formats: an XML dictionary format (extension `.opdict`) for internal exchange, and a tab-separated Unicode text file (`.txt`) for spreadsheets and other tools.
- Extras menu on the Management tab: Import, Export, Export missing-word list. Export and missing-word export first ask which languages to include.
- Export missing-word list: scope is the whole project (project or pages chosen in the page navigator) or individual selected translatable elements on an open page. The user chooses file location, type, name, then the target languages. The source language is the one in the user's general translation settings; source/segment type come from the project settings. Texts which could not be translated are written as segments (digits to placeholders; end-of-sentence marks per the option).
- Import (also used to bring back a filled-in missing-word list): choose file type, file, then the source language of the file's contents; the target language texts are added.
- Import policy (user settings): "append new translations" decides whether keywords not yet present are added; "existing translations" is one of overwrite (replaces keyword and all dictionary languages, even those absent in the file), do not overwrite, prompt per entry, or allow multiple translations (create an additional entry when the same keyword arrives with a different translation).
- Dictionary import/export preserve digits verbatim.
**Acceptance:** Export a missing-word list, fill the target column in a spreadsheet, re-import with overwrite off; only new keywords are added.

### TRN-015 Language selection dialog `[core]`
**Shall:** Seized Schematic shall present a multi-select language dialog wherever an operation needs a set of languages.
**Details:**
- Used by Remove translation, Import project texts and Export missing-word list. Single click selects one; ctrl-click adds languages. The list contains the project's translation languages.
**Acceptance:** Selecting two languages with ctrl and confirming applies the operation to both.

### TRN-016 Automatic and manual translation, multilingual fields `[core]`
**Shall:** Seized Schematic shall support automatic translation runs and manual per-text translation for every multilingual property and free text in projects and parts data.
**Details:**
- Automatic: translation is applied in a translation run over the selection (project, pages or elements) using the dictionary, and optionally on input. Language-neutral texts in scope become language-dependent under the current source language.
- Manual: the user opens multilingual input or Translate on a field, choosing from dictionary texts or typing one-off ones. Confirming the dialog turns the text language-dependent even without changes. Manual translation ignores match case, change translated texts and manual selection options (it always overwrites and always shows suggestions).
- Multilingual fields are marked by an optional icon: a neutral-state icon (language-neutral or empty) and a language-dependent icon (double-click opens multilingual input). User interface settings decide whether icons show for all multilingual fields, only editable ones, or never. A field with no icon is not multilingual.
- Context menu items: Multilingual input, Translate, Remove translation (active only for language-dependent text), Mark text as excluded from translation.
- Remove translation on one text returns it to the language-neutral state.
**Acceptance:** Type a text in a multilingual field, run translation; the icon flips to language-dependent and Remove translation becomes enabled.

### TRN-017 Project translation settings: languages and behaviour `[core]`
**Shall:** Seized Schematic shall provide per-project translation settings controlling languages and matching behaviour.
**Details:**
- Translation languages: list (add/delete). Source language: any translation language or the pseudo-option "dialog language" which follows the UI language; it is the project's data-entry language (shown in the status bar during text entry) and the language shown in dialogs, and the language used as lookup key.
- Translate on input: on, texts, page, project and device properties are translated as typed; if no dictionary text is found, the text stays language-neutral and is shown in the entry language everywhere. Off, translation happens only in a run; page properties need the page selected and project properties need the project selected in that run.
- Match case: automatic translation only; on requires exact letter case, off compares case-insensitively, finding more keywords.
- Change translated texts: automatic only; on re-translates and overwrites existing translations, off keeps them.
- Manual selection for terms with multiple meanings: automatic only; on shows suggestions to choose from; off picks automatically from an existing translation and otherwise takes the first keyword in the list.
- Segment (TRN-006) and additional word separators.
- Settings are per project so one workstation can host projects with different setups.
**UI:** Settings dialog "Translation > General" with a Translation group (languages, source language, translate on input, match case, change translated texts, manual selection, segment, additional separators, text-based line breaks, letter case) and a Display group (see TRN-018).
**Acceptance:** Turn off change-translated-texts, re-run; previously translated text is unchanged.

### TRN-018 Display languages and missing-translation marker `[core]`
**Shall:** Seized Schematic shall let each project choose which translation languages appear on drawing pages, in which order, and what to show where a translation is missing.
**Details:**
- Display languages: ordered list of languages (the source language may but need not be one) or the "dialog language" option, which tracks the UI language of whoever opens the project. Up to five display positions exist. Text objects in the graphical editor show all display languages in order.
- A text can be set (Format > Language property) to "one language (variable)": then it shows only one language, chosen by the project-level "one language (variable)" setting, which may be any translation language, dialog language, or "displayed language 1" to "displayed language 5".
- Dialogs always show translatable texts in the source language; display languages affect only the graphical editor.
- Missing translation: a checkbox "Display" plus an info text; where a translation is absent, the info text is drawn in the graphical editor. If enabled with empty text, a line feed is drawn so absence is visible.
**Acceptance:** Source `en_US`, translations `en_US,fr_FR,zh_CN`, display `zh_CN`: pages show only Chinese, dialogs English; a text lacking Chinese shows the info text.

### TRN-019 Letter-case output mode `[core]`
**Shall:** Seized Schematic shall offer a letter-case mode that normalizes the output of source and/or translated texts.
**Details:** Seven modes: translation as in dictionary; translation upper case; translation lower case; translation first letter upper case; all as in dictionary; all upper case; all lower case; all first letter upper case. "Translation ..." modes change only translated texts, "all ..." modes change source and translated texts. First-letter modes capitalize the first letter of each sentence, or only the first letter of the whole entry under entire-entry segmentation. Available for project data and project-independent data.
**Acceptance:** "Translation upper case" leaves the source text unchanged and uppercases the other.

### TRN-020 Text-based line breaks `[core]`
**Shall:** Seized Schematic shall control where line breaks fall in translated text with a "text-based line breaks" option.
**Details:**
- Available only with word segmentation. On: a break between two source words becomes a break between their translations; breaks inside a word do not occur.
- Off, or sentence/entire-entry segmentation: the program mirrors the approximate position by source word length; no break is inserted if the translation is short enough; possible break points in the translation are spaces, hyphens and dictionary separator suggestions.
**Acceptance:** Source "Schematic¶Placeholder" with option on gives two lines matching the source break; with option off the break may fall mid-phrase.

### TRN-021 User dictionary settings `[core]`
**Shall:** Seized Schematic shall store user-specific dictionary and translation-assist options.
**Details:**
- Dictionary location (as TRN-001) and read-only list of its languages.
- Remove end of sentence character, treat numbers as text, detect decimal numbers (TRN-005, TRN-007).
- Import group: append new translations (bool) and existing translations policy (TRN-014).
- AutoComplete: while typing in translatable fields words are completed from the dictionary case-insensitively; accepting the suggestion (click, Enter, focus change) adapts the case to the dictionary. "Multilingual input" translates only the typed word; "Translate" (also Ctrl+L) shows suggestions for the full entry.
- AutoCorrect on/off (TRN-011).
- Reachable from translation settings, parts-management translation settings, and the main settings.
**Acceptance:** With AutoComplete on, typing "tach" proposes dictionary words beginning with it.

### TRN-022 Project-independent translation settings `[core]`
**Shall:** Seized Schematic shall provide a per-user settings block for texts that are not in a project, such as parts data.
**Details:** Identical option set to the project block except: no display-language group and no missing-translation marker; translate on input applies to project-independent texts even before they are placed or output; translation languages, source language (or dialog language), match case, change translated texts, manual selection, segment, additional separators (text exactly as word-mode description), text-based line breaks and letter-case mode are all present. Same font warning for special-character languages.
**Acceptance:** Change source language here; project translation settings are unaffected.

### TRN-023 Translation extent `[core]`
**Shall:** Seized Schematic shall let a project choose which texts and properties are translated.
**Details:**
- Extent selector chooses a category: items (function-specific), form and plot frame, project, page, symbol, symbol library, pre-planning. The "describing properties" list then shows that category's translatable properties, each with a checkbox; checked properties are translated in the next run.
- Separate checkboxes for free texts, path function texts, and hyperlink text/designation.
- "Allow any entry for texts not to be translated": with rights management restricting users to dictionary words, when on, texts flagged excluded from translation (and user-defined properties) may be entered freely.
- Correction button: converts texts that are flagged untranslated but still hold translations into language-neutral ones. Prompt: Yes removes all such translations; No only converts texts having an empty translation (legacy data); Cancel does nothing.
**Acceptance:** Uncheck a property, run a translation; that property is not changed.

### TRN-024 Translatable page types `[core]`
**Shall:** Seized Schematic shall let a project decide per page type whether pages are translated.
**Details:** All page types listed with a checkbox; unchecked page types are skipped by translation. Multi-select with ctrl/shift and toggling one checkbox applies to the selection. Stored per project. The page type of a page is visible in its properties.
**Acceptance:** Uncheck the report page type; translation leaves report pages alone.

### TRN-025 Parts-management translatable properties `[core]`
**Shall:** Seized Schematic shall let a user choose which multilingual part properties are translated.
**Details:** Per-user list of describing properties with checkboxes (checked ones are translated in the next run); the "allow any entry" option and the correction button behave as in TRN-023 but apply to parts, including user-defined part properties (correction dialog with Yes/No/Cancel).
**Acceptance:** Disable a part description property; part translation run skips it.

### TRN-026 Translate on input and test input `[core]`
**Shall:** Seized Schematic shall translate as the user types when enabled, and provide a test dialog to check dictionary configuration.
**Details:**
- With translate on input active, entering a word that exists as a keyword produces the translated text on confirming.
- Test input dialog: free input field, Translate button, and an output list with one row per project translation language. The text must exist as a keyword for output to appear. Troubleshooting checklist for an empty row: correct dictionary selected; language is a dictionary language; keyword exists (find/create); correct texts attached. A Settings button opens project and user translation settings. A test project is needed to try individual words.
**Acceptance:** Enter an existing keyword in Test input; all configured languages show texts.

### TRN-027 Found-words (ambiguity) dialog `[core]`
**Shall:** Seized Schematic shall present word suggestions when an entered word has several dictionary meanings or when dictionary words begin with it.
**Details:**
- Opened from the Translate item of text, path function text or property text fields in schematic, form, plot frame and symbol editors.
- Suggestion list shows keyword, translations and comments. Example: two "Connector" keywords with different comments; entering "Coil" proposes "Coil", "coil current", "coil voltage", "Coil, AC".
- Context block (only for automatic translation with manual selection on): text type or function category, device tag, property name, and the whole text containing the word. For already translated text a Multilingual-input action on the full text shows existing translations read-only.
**Acceptance:** Entering "Connector" lists both meanings with comments.

### TRN-028 Multilingual input and Translate dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog listing translations per language for a text.
**Details:**
- Two columns: language code, translation text found in the dictionary. Texts typed here apply once and are not stored.
- Dictionary button: opens the dictionary and creates a keyword from the typed text; if the keyword exists the typed translation is not saved; enabled only when the keyword's language is a dictionary language.
- Editing starts by double-click or F2.
- Callable from text fields in schematic pages, form editor, plot frame editor and symbol editor.
**Acceptance:** Type a translation for an unknown word, press Dictionary and save; the keyword exists afterwards.

### TRN-029 Remove translation `[core]`
**Shall:** Seized Schematic shall delete translation texts of selected languages from a project.
**Details:** Operates on the project selected in the page navigator; asks for languages (multi-select); deletes all texts of those languages including not displayed ones; those languages cease to be translation languages of the project.
**Acceptance:** After removing `fr_FR`, no French text remains and `fr_FR` is absent from the project language list.

### TRN-030 Translation fonts `[core]`
**Shall:** Seized Schematic shall allow selecting a font that contains the characters of translation languages.
**Details:** Company-level (and project-level) setting for graphical text font; required when target languages use glyphs missing from default fonts, otherwise PDF export is wrong.
**Acceptance:** Select a CJK font; Chinese text renders in PDF export.

### TRN-031 Change-of-standard overview `[core]`
**Shall:** Seized Schematic shall provide a step-by-step change-of-standard wizard that produces a converted copy of a project.
**Details:**
- Purpose: adapt a project to a different country/standard. Capabilities: new copy keeps source unchanged; swap plot frames (so pages can change between portrait and landscape); swap symbol libraries or single symbols; swap forms for reports; adopt designations and names from a different basic project; change page/device structure; renumber devices; hide connection-point designations.
- Only objects inside the plot frame's reporting range (the rows and columns area) are copied into the target.
- Steps in order: Project, Rotation/flipping, Master data, Symbols (only if individual assignment chosen), Structure, Numbering; Next advances, Finish ends; the target project then appears in the page navigator.
- Preconditions: a project is open (selected in navigator if several), a basic project exists.
**Acceptance:** After Finish, a new project exists and the source is byte-identical.

### TRN-032 Wizard step Project `[core]`
**Shall:** Seized Schematic shall collect source/target project data in the first wizard step.
**Details:** Source project name (read-only); target project name (no extension); storage location (default is the user's configured projects directory, path variables allowed through context action); checkbox "apply project properties from the source project": on takes properties from the source, off takes them from the basic project; user-defined properties always come from the source.
**Acceptance:** With the checkbox off, the target's project properties equal the basic project's.

### TRN-033 Wizard step Rotation/flipping and basic project `[core]`
**Shall:** Seized Schematic shall let the user pick the basic project and a rotation mode.
**Details:**
- Basic project: file chooser for `.sschb` or `.sschz` (path variables allowed); supplies structure schemes, numbering formats, names. If properties come from the source, they are not taken from the basic project.
- Rotation modes: 0 degrees (nothing rotated); 90 degrees counter-clockwise (graphical elements such as lines, texts, hyperlinks and symbol insertion points rotate; symbol rotation/flip is controlled via variants in the assignment scheme; for special symbols a suitable symbol library is preselected in master data, individual assignment is switched on, and an IEC-to-NFPA scheme is available; intended to go from IEC to NFPA); 270 degrees counter-clockwise (= 90 clockwise; same presets with the NFPA-to-IEC scheme; intended to go from NFPA to IEC).
- Page types that are never rotated: graphic, panel layout, fluid power schematic, P&I diagram, model view and all report pages.
**Acceptance:** 90-degree run rotates a schematic page but leaves a panel layout page untouched.

### TRN-034 Master-data replacement `[core]`
**Shall:** Seized Schematic shall list all exchangeable master data used by the project and allow replacement.
**Details:**
- Table columns: name, type (plot frame, form, function definition library, symbol library), modification date of source, new name (file chooser), individual assignment (symbol libraries only).
- Empty new name means the item is copied unchanged.
- Individual assignment on: symbols are matched pairwise via scheme; off: the whole library is substituted.
- If any row has individual assignment the Symbols step is shown, otherwise skipped.
**Acceptance:** Replace a plot frame; every page in the target uses the new frame.

### TRN-035 Symbol exchange rules `[core]`
**Shall:** Seized Schematic shall exchange symbols only between compatible symbols.
**Details:**
- Same structure and size; function definitions must match; target may have equal or more connection points than the source; connection-point directions must fit the chosen rotation.
- Legacy symbols with numbers above 3000 cannot be converted automatically; they need manual replacement.
- IEC single-symbol library to NFPA single-symbol library conversion is approximate; manual rework is expected.
**Acceptance:** Assigning symbols with different function definitions yields a non-OK status and is blocked/flagged.

### TRN-036 Symbols step and assignment scheme editor `[core]`
**Shall:** Seized Schematic shall provide scheme selection per library pair and an editor to create and manage symbol assignment schemes.
**Details:**
- Symbols step rows: source library, target library (both without extension), scheme drop-down, status (OK per assignment check). Scheme button opens the editor.
- Editor: scheme selector with toolbar to create new; assign-symbols table with New (empty row) and Delete (selected row); columns for source symbol name (opens library picker, shows properties), symbol number, variant (source variants used in project), description; target name, number, variant (defines rotation/flip), description; status.
- Extras menu: Select source and target symbol library (two pickers in sequence, offering libraries having individual assignment); Enter source symbols automatically (all source symbols as rows); Suggest matching target symbols (auto-assign).
- Manual workflow: select libraries, New row, pick source symbol, pick target symbol; assignment is verified on pick; repeat; Save then OK writes the scheme to the step.
- Ready-made schemes are shipped in a default scheme directory and importable.
- Schemes and master-data pairings are remembered across projects per user (see TRN-038).
**Acceptance:** Auto-fill then auto-suggest populates rows with OK for symbols with matching function definition.

### TRN-037 Structure step `[core]`
**Shall:** Seized Schematic shall let the user choose project-structure identifier schemes for the target.
**Details:** Page structure scheme drop-down with manager button; one scheme drop-down per device category (general devices through mechanical devices) with manager button; schemes come from the basic project. "Other" opens an extended structure dialog for preceding signs and classification points. Legacy "Superior" option (terminal strips, plugs, cables, interruption points, only with identifying/describing identifier blocks): device tags without a leading minus are treated like sequentially numbered devices and carry no structure block (e.g. "-X3" becomes "Z1+A1-X3", "X3" stays). Shown only for projects already using it or when a compatibility setting enables non-compliant structures; deprecated.
**Acceptance:** Selecting a different page scheme changes page identifiers in the target.

### TRN-038 Numbering step and persisted assignments `[core]`
**Shall:** Seized Schematic shall optionally renumber devices in the target and keep reusable cross-project assignments.
**Details:**
- Renumber devices checkbox plus device numbering scheme (online numbering formats from the basic project; manager button opens numbering formats settings). Useful when structures differ.
- User settings pages list stored master-data assignments (name, type, date, new name, individual-assignment flag) and stored symbol schemes (source library, target library, scheme, status); rows can be deleted, which removes them for all projects; using a stored assignment substitutes source with target items. Table context menus follow the common table menu conventions.
**Acceptance:** Delete a stored assignment; it no longer appears in a new wizard run.
