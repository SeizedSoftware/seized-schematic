# ADR-0290: Searching and maintaining configurator models

**Status:** accepted (2026-12-24) · **Spec:** ECM-019, ECM-020, ECM-021, ECM-022 (T14.26)

## Context

The searches ran in the window's own thread and could not be stopped. Formulas name classes and components in text
(`type('L.Motor')`, `ref('P.Line1')`), and a rename did not reach them. A copied class did not know its original. The
caller relation compared parameter names only, so every parameter with a common name had the same callers.

## Decision

* **A search runs on a thread of its own**, on a copy of the model taken when it starts. Cancelling sets a flag that the
  searches ask in their loops; a cancelled search has no result. The document is cheap to copy next to evaluating
  its formulas, and nothing has to be locked while the user goes on.
* **Names in formulas are rewritten in the text**, not by writing the parsed formula anew, so comments and spacing stay.
  Only a text that is the first argument of a function taking a name (`type`, `ref`, `absRef`, `existsRef`,
  `existsType`, `mos`, `rmos`, `isKindOf`, `isTypeOf`) counts. The same words elsewhere are the author's text.
* **Maintain absolute type names** repairs `type`, `mos`, `rmos`, `isKindOf` and `isTypeOf` too. It leaves the functions
  that ask whether an object exists alone, since they may name one that is not there, and `ref`, whose component may
  come with the project.
* **A copy notes its original's id**, which moving and renaming do not change, and its name. Maintain copy sources
  takes an original up again that was deleted and made again under its name, and drops the note otherwise.
* **The caller relation** looks at what a parameter is read from. For `this` and `mc` the model says which classes can
  stand there, and the parameter has to be one of theirs. For any other expression the class is known only when the
  formula runs, and the name decides as before.
* **The message log is the user's**, kept in the settings folder when the program ends. It is not part of the model.

## Not needed

* ECM-020 asks for actions that rename the mechatronic roots and the project libraries to the words of the current
  language. The program stores no such words: the root is shown in the language of the window and has no name in the
  model. There is nothing that could be in another language, so there is no action for it.
