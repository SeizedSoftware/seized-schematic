# Translation and change of standard

A project can hold its texts in many languages at once and be output in any of them. The dictionary translates texts that repeat. This chapter also covers converting a project to another drawing standard.

## Basics

<a id="languages"></a>
### Languages of a project

* The source language is the language you write in.
* Translation languages are the others the project holds.
* The displayed languages are shown on the pages, one or several below each other.

The language of the menus is separate from these; it is in the user settings.

A text can be language-neutral, for example `24 V DC`. It then looks the same in every language.

<a id="dictionary-idea"></a>
### How the dictionary translates

The dictionary holds keywords: a text in each language. The program does not guess. It uses only what the dictionary contains, as whole texts, sentences or words, whichever the settings allow. Words it does not know go to the list of missing words.

## Proceed as follows

<a id="setup"></a>
<!-- help: Translation settings; Dictionary -->
### Set up translation

1. {cmd:tools.dictionary}: open a dictionary or create one with **New…**. It is one file for all projects.
2. Add the languages, then keywords. **Import project texts…** and **Import parts texts…** fill it from existing work.
3. {cmd:tools.translation_settings}: choose the project's translation languages and which pages are translated.

The dictionary also holds words that are never translated, and an **AutoCorrect** list that corrects typing errors.

<a id="translate"></a>
<!-- help: Translate; Multilingual input; Test translation -->
### Translate texts

1. Choose {cmd:tools.translate}.
2. Choose the project, the selected pages or the selected elements, and the languages.
3. Click **OK**. The result says how many texts were translated and how many words are missing.

* To translate one text, open **Multilingual input** in the context menu of its field. It shows the text in all languages and can add it to the dictionary.
* {cmd:tools.translation_test} shows what the dictionary makes of a text.

<a id="missing-words"></a>
### Have missing words translated

1. In the dictionary choose **Export missing-word list…** and send the file to a translator.
2. Read the finished file with **Import…**.
3. Translate the project again.

<a id="remove"></a>
<!-- help: Remove translation -->
### Remove a language

{cmd:tools.remove_translation} deletes the texts of the languages you choose from the project. The source language stays.

<a id="output-languages"></a>
### Output in several languages

The PDF export has its own **Output languages**. One run can write a file for each language.

<a id="standard"></a>
<!-- help: Change of standard; Symbol assignment scheme; Stored assignments -->
### Convert a project to another standard

{cmd:project.change_standard} makes a copy of a project with other symbols, for example IEC symbols instead of NFPA. The original stays as it is.

1. Choose source and target project.
2. Choose whether pages are turned, because one standard draws circuits downwards and the other to the right.
3. Assign [plot frames](glossary.md#plot-frame), forms and symbol libraries. For symbols with other numbers choose a **Symbol assignment scheme**. **Suggest matching target symbols** fills it as far as possible.
4. Choose the page structure and whether devices are renumbered.
5. Click **Finish**, then check the copy.

The program remembers the assignments. {cmd:settings.change_standard_assignments} lists them.
