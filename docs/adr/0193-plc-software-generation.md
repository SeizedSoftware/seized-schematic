# ADR-0193: PLC software generation

**Status:** accepted (2026-11-30) · **Spec:** ECC-015, ECF-044 (T11.38) · **Builds on:** ADR-0180 (the text
generator and text disciplines), ADR-0185 (the IO generator), ADR-0192 (the derived discipline structure)

## Context

The functional model knows which function blocks a configured machine needs: an axis, a clamp, a conveyor, each a
component. The PLC program of the machine is their calls and their instance data, arranged like the machine, in
the syntax of the target platform. The text generator (ADR-0180) already turns templates into files along a
derived discipline structure; what PLC code needs beyond it is the knowledge of variables (inputs, outputs,
statics, temporaries) and of calls, and replace parameters whose tokens do not collide with PLC syntax.

## Decision

* **A PLC discipline is a text discipline** whose configuration says so (`config_text_discipline.plc`). "New PLC
  discipline" creates the same objects as a text discipline, with its top class deriving the Plc system library's
  `FunctionBlock` (a new system type) and its root `PlcDiscipline`; the library must import `Plc`. Its parser's
  tokens are `M8B_` and `_M8E`, which no IEC 61131-3 text uses, and stay editable on the parser configuration.
  The structure and the generated files are those of any text discipline: the two steps of ECC-015 are its
  "generate structure" and "generate code" actions.
* **A function block's parameters have a variable kind**: Input, Output, InOut, Temp, Local, Global, External or
  Replace, stored on the parameter (`config_param.plc_kind`). In a PLC discipline a parameter sequence declares
  it in its type slot, optionally followed by the parameter type: `M8B_Input Boolean:Release=true_M8E`; a
  sequence without one is a Replace parameter, the spec's REPLACE variable. Every sequence is replaced by its value
  in the generated text; one inside a template comment (`(*[ … ]*)`) only declares.
* **The PLC methods** are formula methods of a function-block component in a PLC discipline's structure, written
  bare in a template (`(*{Call}*)`) or on a component (`(*{k.Call}*)`):
  * `Comment`: `//` and the component's comment, empty without one;
  * `Call`: `CALL "<class>","<name>"(<Input/InOut>:=<value>, …)`, parameters without a value left out; text
    values are symbols and quoted, booleans `TRUE`/`FALSE`, numbers as written;
  * `<Kind>VariableDeclaration`: the section of that kind (`VAR_INPUT` … `END_VAR`, `VAR` for Local), empty when
    there is no variable of the kind;
  * `<Kind>Variables`: its lines alone, `Name : TYPE := value; // comment`.

  The data type is the parameter type's: Boolean `BOOL`, Integer `DINT`, Double `LREAL`, String `STRING`, any
  other its last name segment.
* **Instance data** is a function block's Local variables plus one static instance per function block below it in
  the discipline structure (`XAxis : "Axis";`), so a parent's template declares and calls its children in a loop
  over `dos`.

## Consequences

* The target platform is the templates': the methods write IEC 61131-3 declarations and STEP 7 calls, and a
  template for another platform writes its own calls with formulas over the same parameters.
* Symbol tables are templates looping over the structure (`rdos`); importing into and compiling in the target tool
  is not done (KNOWN-GAPS).
* Nothing PLC-specific is stored beyond the discipline flag and the parameters' kinds; the structure stays derived
  (ADR-0192).
