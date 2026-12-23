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

1. {cmd:tools.dictionary}: open a dictionary or create one with **New…**. One dictionary serves all projects.
   * **Local file**: a file on your computer or a shared folder. The path can hold path variables.
   * **SQL Server**: a database that a team edits together. **SQL Server settings…** chooses the server and the database or creates one. The program never stores the password, so it asks again after a restart.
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
* To keep a part of a text out of translation, for example a type code, mark it in the field and choose **Exclude the marked text from translation** in the context menu. The dictionary then sees a placeholder there, as for a number, and the part comes back unchanged in every language.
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
<!-- help: Change of standard; Stored assignments; Extended project structure; Numbering formats of the target project -->
### Convert a project to another standard

{cmd:project.change_standard} makes a copy of a project for another standard, for example with NFPA symbols instead of IEC symbols. The original stays as it is. Only what lies inside the [plot frame](glossary.md#plot-frame) goes into the copy.

1. Enter the name and the **Storage location** of the target project. Its project properties come from the source project or from a basic project.
2. Choose a basic project, if you want its structure or numbering, and whether pages are turned: IEC circuits run downwards, NFPA circuits to the right. Turning towards the other standard chooses its symbol libraries for you.
3. Under **Master data** choose what replaces the project's plot frames, forms and symbol libraries, from the list or from a file. A turned drawing that used the full width of its page needs a plot frame of that height. What you leave empty is copied unchanged. With **Individual assignment**, symbols are replaced one by one by a scheme; without it, the whole library is replaced.
4. Under **Symbols** choose the scheme of each library. The status says whether it covers every symbol the project uses.
5. Choose the structure of pages and devices. **As in the basic project** takes everything from there, **Other…** sets the signs and separators.
6. Choose whether devices are renumbered, and with which formats.
7. Click **Finish**. The copy opens. The system messages name the symbols that could not be replaced; check them, then run a project check.

The program remembers the assignments. {cmd:settings.change_standard_assignments} lists them; what you delete there, with a right-click on its row, is not offered again.

<a id="assignment-schemes"></a>
<!-- help: Symbol assignment scheme; Pick a symbol -->
### Assign symbols to those of another standard

A scheme says which symbol of the target library replaces which symbol of the source library, variant by variant. **Scheme…** in the step **Symbols** opens it.

* **Enter source symbols automatically** adds a row for each symbol of the source library. **Suggest matching target symbols** then fills in the targets as far as possible.
* To choose a symbol yourself, click **…** in its row.
* A symbol can only be replaced by one with the same function definition and at least as many connection points, which must lie in the same place once the page is turned. The status of a row says what does not fit. Such symbols stay as they are in the copy.
* **Export…** saves a scheme for others. **Import…** starts in the folder with the delivered schemes.
