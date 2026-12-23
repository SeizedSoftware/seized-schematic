# Configurator: Formula Language, Regular Expressions, Text Generator and Data Imports/Transformations

## Overview
The Seized Schematic configurator generates projects from a library of reusable, parameterised building blocks. Almost all of its behaviour is driven by a small expression language (the "formula language") that computes parameter values, decides whether a component is enabled, navigates the component tree, queries external data sources and builds text. This section specifies that formula language (types, operators, methods, functions), the regular-expression dialect it uses, the text generator that turns templates into documents or PLC source code, and the import pipeline (IMX files, XML/XSLT, Excel and CSV transformations) that creates or fills configurator projects from external data. Other areas of the configurator (library editing, form-based user interfaces, project catalog, job execution) consume these services and are described elsewhere.

## Concepts and data model

### Object model
| Concept | Meaning |
|---|---|
| Component | A node of a configurator model. Either a *discipline component* (belongs to one engineering discipline, e.g. electrical CAD) or a *mechatronic component* (may itself contain further mechatronic and discipline components). |
| Library component | A reusable component definition stored in a library. Every library component has exactly one parent class (inheritance); it inherits all methods/parameters of the parent. |
| Project component | The instance created when a library component is used in a project (instantiation). Each project component refers to exactly one library component. |
| Basic types | String, Boolean (three-valued, see ECF-009), Integer (32-bit signed), Double (64-bit IEEE float). |
| Collections | List (ordered, duplicates allowed), Set (unordered, unique), Bag (unordered, duplicates allowed), Map family (key/value). Collections may contain components, basic types and other collections. |
| Parameter | A named, typed slot in a component interface. Its type may be any object type (component, basic type, collection). Its value is either typed in directly or is a formula (a value text beginning with `=`). A parameter may also carry a default (a literal or formula), a comment, and a list of allowed selection values. |
| Disabler | A formula-capable switch on every nested component; when it evaluates to disabled, the component is hidden in the project and is excluded from navigation results unless a method is told to include disabled components. |
| Structures | A project has a *mechatronic structure* (the configuration tree) and optionally a generated *discipline structure* (the derived discipline-specific tree). Each discipline object has an *origin* in the mechatronic structure; each mechatronic object may have a *derived* discipline object once the discipline structure exists. |
| Placeholder / extension point | A slot in a mechatronic component that accepts a limited or unlimited number of child components later (multiplicity `*` = unlimited). |
| Data source | An external table source (CSV, spreadsheet, database) registered as a library object and queried from formulas. |

### Formula evaluation rules shared by many requirements
- A formula is an expression. A parameter value or disabler is treated as a formula when its text starts with `=`; inside templates that already declare a formula context (e.g. the text generator) the leading `=` is not needed.
- `this` is the project component on which the formula is evaluated; names that are not otherwise bound are resolved as members of `this` (so `name` equals `this.name`).
- Methods are applied with dot notation. A method that takes no arguments may be written without parentheses. Null receivers propagate null/error according to the operator tables below; use the null/error-handling methods to guard.
- Blocks (lambda form): `var | expression`, `var1, var2 | expression`. The variable names are chosen by the author; `this` inside a block still denotes the component on which the formula is defined.
- Result rendering (value fields, logs, tests): collections in square brackets, components in guillemets, map pairs as `key»value`, pairs separated by `||` (see ECF-006).
- Failures: a failed evaluation (type error, missing reference, recursion) does not abort the whole project calculation; the offending parameter shows an error text (highlighted, e.g. yellow background) instead of a value, and the message is written to the console/log.

### Operator precedence (highest to lowest)
1. unary minus, `not`
2. `*`, `/`
3. `+`, `-`
4. comparison: `=`, `<`, `>`, `<=`, `>=`, `<>`
5. logical `and`, `or`, `implies`
6. conditional `cond ? a : b`

Parentheses override.

### Notation used below
`receiver.method(args) -> Result`. All index positions are zero-based unless stated otherwise.

## Requirements

### ECF-001 Configurator object model and type system `[ext]`
**Shall:** Seized Schematic shall provide a typed object model consisting of components (discipline, mechatronic, library, project), basic types and collections on which formulas operate.
**Details:**
- Component taxonomy: discipline components are bound to exactly one discipline; mechatronic components may contain both mechatronic and discipline components; library components are reusable definitions stored in libraries; project components are instances of library components (instantiation) and every project component references exactly one library component.
- Basic types: String, Boolean, Integer (32-bit signed, range -2^31 .. 2^31-1), Double (64-bit floating point).
- Collections hold components, basic values and other collections (arbitrary nesting).
- The model is shown to the author in a classification (type hierarchy) view; the user may extend the model by creating library components.
- The set of types usable as parameter types equals all object types (components, basic types, collections).
- A short landing description of the formula language: it exists to calculate configurations and parameters.
**Acceptance:** Create a library component with parameters of type Integer, String, List and Component; instantiate it in a project; all four parameters accept values of their type and reject others.

### ECF-002 Component interface, disabler, inheritance and polymorphism `[ext]`
**Shall:** Seized Schematic shall let library components expose a parameter interface, a disabler, single inheritance from a parent class, and overriding of inherited parameter formulas.
**Details:**
- Interface: the interface of a component is the list of its parameters; each parameter has a declared type.
- Disabler: every component that is nested inside another carries a disabler formula returning Boolean; it decides whether the component is visible in the project. A disabled component is hidden and ignored by default navigation.
- Inheritance: creating a library component requires choosing a parent class; the new component inherits all methods and parameters of the parent.
- Polymorphism: a derived library component may redefine a parameter formula that the parent already defines; evaluation on an instance of the derived class uses the redefinition.
**Acceptance:** Parent class defines `Size = 5`; child redefines `Size = 7`; an instance of the child evaluates `Size` to 7, an instance of the parent to 5.

### ECF-003 Method-call syntax and operator support per type `[ext]`
**Shall:** Seized Schematic shall support method invocation by name and argument list, optional empty parentheses, and a fixed set of operators per basic type.
**Details:**
- A method is identified by its signature (name + ordered argument types); overloads with different argument lists may share a name (e.g. `mos()`, `mos(Boolean)`, `mos(String)`).
- Zero-argument methods can be called without parentheses (`'abcd'.size`).
- Operators per type:

| Type | Operators |
|---|---|
| String | `+` (concatenate), `=`, `<>`, `<`, `>`, `<=`, `>=` |
| Boolean | `and`, `or`, `implies`, `not`, `=`, `<>` (no ordering operators) |
| Integer | `+ - * /`, `= <> < > <= >=` |
| Double | `+ - * /`, `= <> < > <= >=` |
| Component | `=`, `<>` (identity by absolute name) |

- Literal examples: `'text'`, `true`, `false`, `null`, `12`, `-5`, `1.5`, `0.0213`, `2e-3`.
- Precedence as in the shared rules above; parentheses change the order. A negative literal that receives a method call must be wrapped in parentheses (`(-2.3).ceil()`), otherwise the method binds to the absolute value before negation.
**Acceptance:** `=2+3*4` yields 14; `=(2+3)*4` yields 20; `=(-2.3).floor()` yields -3.

### ECF-004 Comments inside formulas `[ext]`
**Shall:** Seized Schematic shall ignore comments in formula text.
**Details:**
- Line comment: from `//` to end of line.
- Block comment: from `/*` to the matching `*/`.
- Block comments nest: `/* outer /* inner */ still comment */` is one comment.
- Comments may appear anywhere whitespace may appear (e.g. between `if` and its condition).
**Acceptance:** `=1 /* a /* b */ c */ + 2 // x` yields 3.

### ECF-005 Text literals and escape sequences `[ext]`
**Shall:** Seized Schematic shall delimit text literals with apostrophes and interpret a backslash escape syntax inside them.
**Details:**
- Escapes: `\'` apostrophe, `\\` backslash, `\n` line feed, `\t` tab, `\r` carriage return, `\f` form feed.
- Escapes are needed to put the delimiter or control characters into text (e.g. when building parts-list text).
- Numeric literals: integer digits; floating point may use a decimal point and optional exponent (`3.4534e2`, `34.534E1` are the same value as 345.34).
- The language uses the decimal point, whatever the display language.
**Acceptance:** `='a\'b'` yields `a'b`; `='a\nb'` yields two lines; `='a\\b'` yields `a\b`.

### ECF-006 Result rendering and XML entity limitation `[ext]`
**Shall:** Seized Schematic shall render non-scalar formula results using a defined bracket/separator notation and shall not interpret XML character entities inside formulas.
**Details:**
- Scalars (String, Integer, Double, Boolean) are shown plainly.
- Collections (List, Set, Bag): elements comma-separated inside `[ ]`.
- Components (complex objects) inside a collection or standing alone: name inside `« »`.
- Maps: each pair as `key»value`; pairs separated by `||` in the long form; values may themselves be scalars, collections or maps (so maps nest).
- XML entities (`&amp; &lt; &gt; &quot;` and numeric forms for CR, LF, TAB) are NOT decoded inside formulas. To obtain such a character, store the character sequence in a String parameter whose text does not begin with `=` and reference it (`=$Title + $lineBreak + $Description` with `$lineBreak` holding the break).
**Acceptance:** `=List{1,2}` renders `[1, 2]`; a Map with one pair renders `[Sensor1»0245]`.

### ECF-007 Circular reference detection `[ext]`
**Shall:** Seized Schematic shall detect circular parameter dependencies and report them without crashing.
**Details:**
- A cycle occurs when a parameter's value depends, directly or via intermediate parameters, on itself (including through the branch of a condition).
- The console/log message lists the dependency chain (e.g. `Result -> B -> Result` with component name), identifying the parameter whose value closes the cycle.
- Every parameter in the cycle shows an error text instead of a value in the project component.
**Acceptance:** A model where `Result` multiplies `$A` by `$B`, and `B` picks 3 or 4 depending on whether `$Result` exceeds 21, produces a recursion message and error text on both `B` and `Result`.

### ECF-008 Formula basis, blocks, expressions, conditions `[ext]`
**Shall:** Seized Schematic shall define formulas with an OCL-derived syntax usable for parameter values and disablers.
**Details:**
- Syntax family: Object Constraint Language style (UML 1.5) with small adaptations for configuration.
- Block: a group of expressions or conditions passed to collection/map methods as `x | body`. Expression = any language construct. Condition = a formula that must return Boolean.
- Examples: sorting by a block expression (`sortedBy(x|x.size)`), filtering a map with a block condition (`select(x|x.key='A')`).
- Formulas can be used for parameter values and disablers.
**Acceptance:** `=List{'abc','c','bf'}.sortedBy(x|x.size)` yields `[c, bf, abc]`.

### ECF-009 Three-valued Boolean logic `[ext]`
**Shall:** Seized Schematic shall implement Boolean operators with true / false / null semantics and defined error behaviour.
**Details:**
- General rule: an expression depending on several values yields null if any operand is null, except where the table below decides the result without it. Use null-handling methods (ECF-015) to resolve null. Ordering operators (`< > <= >=`) are not defined for Boolean.
- Truth tables (T=true, F=false, N=null):

| a | b | a and b | a or b | a implies b | a = b | a <> b |
|---|---|---|---|---|---|---|
| T | T | T | T | T | T | F |
| T | F | F | T | F | F | T |
| F | T | F | T | T | F | T |
| F | F | F | F | T | T | F |
| T | N | N | T | N | N | N |
| F | N | F | N | T | N | N |

- `not true` = false, `not false` = true, `not null` = null. `implies` is shorthand for `(not a) or b`.
- Error operands (an operand that raises an error, e.g. via `error('text')`): an operand that by itself fixes the result wins regardless of its side, otherwise the error propagates. Observed cases: `error and false` -> false; `error and true` -> error; `error and null` -> error; `true or error` -> true; `error or false` -> error; `error or null` -> error; `false implies error` -> true; `error implies true` -> true; `true implies error` -> error; `error implies false` -> error; `null implies error` -> error; `error implies null` -> error. Deciding operands are: `false` for and, `true` for or, `false` on the left or `true` on the right for implies.
**Acceptance:** `=true and null` null; `=false and null` false; `=true or null` true; `=false implies null` true.

### ECF-010 Integer operators `[ext]`
**Shall:** Seized Schematic shall provide Integer arithmetic and comparison operators.
**Details:**
- `a + b`, `a - b`, `a * b`: Integer results (32-bit).
- `a / b`: integer division truncating toward zero (`8/3` = 2, `-7/2` = -3). To get a fractional result convert one operand with `asDouble` first (`asDouble(8)/3` = 2.6666666666666665).
- Comparisons `=`, `<>`, `<`, `<=`, `>`, `>=` return Boolean; any comparison with null returns null.
**Acceptance:** `=-7/2` is -3; `=2 = null` is null.

### ECF-011 Integer methods `[ext]`
**Shall:** Seized Schematic shall provide the following Integer methods.
**Details:**

| Method | Result | Semantics |
|---|---|---|
| `asString(radix)` | String | Digits of the value in the given base (lowercase letters for digits above 9). |
| `asString(radix, length)` | String | Same, left-padded with `0` to at least `length`; longer results unchanged. |
| `asBinaryString()` / `asBinaryString(length)` | String | Shortcut for radix 2, optional padding. `12` -> `1100`; `12` len 5 -> `01100`. |
| `asOctalString()` / `(length)` | String | Radix 8. `12` -> `14`; len 5 -> `00014`. |
| `asHexString()` / `(length)` | String | Radix 16, lowercase. `12` -> `c`; len 5 -> `0000c`. |
| `ceil()` | Integer | Next higher whole number of a floating value; negative literals need parentheses. |
| `floor()` | Integer | Next lower whole number. `(-2.3).floor()` = -3. |
| `round()` | Integer | Round half up. |
| `isMaxValue()` / `isMinValue()` | Boolean | True for 2147483647 / -2147483648. |
| `max(x)` / `min(x)` | Integer | Larger / smaller of receiver and `x`. |
| `mod(x)` | Integer | Remainder of receiver divided by `x` (`5.mod(3)` = 2). |

**Acceptance:** `=12.asHexString(5)` is `0000c`; `=5.mod(3)` is 2; `='7fffffff'.asInteger(16).isMaxValue` is true.

### ECF-012 Double operators and methods `[ext]`
**Shall:** Seized Schematic shall provide Double arithmetic, comparison and utility methods.
**Details:**
- Operators `+ - * /` return Double (division follows IEEE rules, e.g. `1.0/0.0` is infinite); comparisons as for Integer, null yields null.
- Notations: decimal point, exponent form (`2e-3`).
- Methods: `ceil()` -> Double (next higher whole value as a double); `floor()` -> Integer; `round()` -> Integer, half up; `round(places)` -> Double rounded half up to `places` decimals (`PI().round(2)` = 3.14); `max(x)`, `min(x)` -> Double; `isInfinite()` -> Boolean (positive or negative infinity); `isNaN()` -> Boolean.
**Acceptance:** `=1.414213562373095.round(3)` is 1.414; `=(1.0/0.0).isInfinite` is true.

### ECF-013 String operators and methods `[ext]`
**Shall:** Seized Schematic shall provide String operators and methods with the semantics below.
**Details:**
- `+` concatenates. `=` and `<>` are case-sensitive. `< > <= >=` exist but compare Unicode code values and are rarely meaningful.
- Index positions are zero-based.

| Method | Result | Semantics |
|---|---|---|
| `size()` | Integer | Number of characters. |
| `left(n)` / `right(n)` | String | First / last `n` characters. |
| `substring(start, end)` | String | Characters from position `start` to position `end` (zero-based, `start` must be less than `end`). The documented example `'abcde'.substring(2,4)` = `cde` shows the end position is inclusive; Seized Schematic follows that example. |
| `indexOf(sub)` / `lastIndexOf(sub)` | Integer | First / last position, -1 if absent. |
| `startsWith(sub)` / `endsWith(sub)` | Boolean | Prefix / suffix test. |
| `toLower()` / `toUpper()` | String | Case conversion. |
| `trim()` | String | Remove blanks at both ends. |
| `matches(regex)` | Boolean | True only if the whole text matches the regular expression (ECF-042). |
| `replaceAll(regex, new)` | String | Replace every match; if none, original returned. |
| `replaceFirst(regex, new)` / `replaceLast(regex, new)` | String | Replace first / last match only. |
| `split(regex)` | List<String> | Split at separator matches. |
| `split(regex, n)` | List<String> | Split with a result-size limit `n`. |
| `asInteger(radix)` | Integer | Parse text as a number in `radix`; `asInteger()` means radix 10. |
| `hash()` | String (32 hex chars) | Hash of the UTF-8 bytes of the text (the default algorithm yields 32 hex characters, which corresponds to MD5). |
| `hash(algorithm)` | String (hex) | Same with a chosen algorithm: MD2, MD5, SHA-1, or the SHA-2 variants with 256, 384 or 512 bits. |

- In `replace*`, metacharacters of `regex` must be escaped with backslash; in the replacement text `$` introduces a group reference (`$1`) and both `$` and `\` must be escaped to be literal. Example: `'123'.replaceAll('(\\d)','a$1b')`.
- Because the formula string literal already treats backslash specially, regular expression backslashes are doubled (see ECF-042).
**Acceptance:** `='bacad'.split('a')` is `[b, c, d]`; `='abad'.replaceLast('a','xyz')` is `abxyzd`; `'abcd'.indexOf('cd')` is 2.

### ECF-014 General numeric methods `[ext]`
**Shall:** Seized Schematic shall provide math methods callable on Integer and Double receivers.
**Details:**

| Method | Result | Semantics |
|---|---|---|
| `abs()` | Number | Absolute value. |
| `sqrt()` | Double | Square root. |
| `pow(e)` | Double | Receiver raised to `e`. |
| `ln()` | Double | Natural log. |
| `lg()` | Double | Log base 10. |
| `log(base)` | Double | Log with given base (`4.0.log(2)` = 2). |
| `sin() cos() tan()` | Double | Argument in radians. |
| `asin() acos() atan()` | Double | Results in radians. |
| `atan2(y, x)` | Double | Angle of the point (x,y) in range -pi..pi, standard special-case handling for zeros/infinities (result within the usual two-unit-in-last-place accuracy, semi-monotonic). |
| `degrees()` / `radians()` | Double | Convert radians to degrees / degrees to radians. |

- Global constants as functions: `PI()`, `E()` (ECF-040).
**Acceptance:** `=PI().degrees` is 180.0; `=9.0.sqrt()` is 3.0.

### ECF-015 Conditional expressions and null tests `[ext]`
**Shall:** Seized Schematic shall provide if/else, ternary, switch and null-handling constructs; every conditional must yield a value.
**Details:**
- `if C then A else B endif` - the else branch is mandatory because a value is always required. Compact form `C ? A : B`. May nest. A null condition takes the else branch (`if null then 'a' else 'b' endif` = `b`).
- `x.isNull()` -> Boolean; `notNULL(x)` function (ECF-036); `x.ifNull(expr)` returns `expr` when `x` is null, otherwise `x`.
- `switch E { case V1: R1 case V2: R2 ... else: D }`: compares `E` to each case value for equality; several labels can share a result (`case 1: case 2: R`); numeric ranges `case a..b:` match `a <= E <= b` (also mixable with single labels). The `else` default is mandatory, case labels must be unique. A null subject or null label/bound never matches (goes to `else`). Only one result expression is evaluated.
**Acceptance:** `switch 3 {case 0: case 2..4: 'x' else: 'y'}` yields `x`; `switch null {case 3:'a' else:'b'}` yields `b`.

### ECF-016 Local variables `[ext]`
**Shall:** Seized Schematic shall support local variable definitions in formulas.
**Details:**
- Syntax `let v1 = expr1 [let v2 = expr2 ...] in body`. Later definitions may use earlier ones. Variables are visible only in the body.
- Purpose: readability of long formulas.
**Acceptance:** `let a = 4 in a+a.sqrt` yields 6 (method binds tighter than `+`).

### ECF-017 Type conversion `[ext]`
**Shall:** Seized Schematic shall convert basic types automatically along Integer -> Double -> String and offer explicit conversion methods.
**Details:**
- Implicit: `'a'+1` -> `a1`, `'a'+1.0` -> `a1.0`, `1.2+1` -> `2.2`.
- Explicit: `asBoolean()`, `asDouble()`, `asInteger()` (radix variant for strings), `asString()` (radix variants for Integer). E.g. `'false'.asBoolean` -> false, `'4.5'.asDouble` -> 4.5, `'5'.asInteger` -> 5, `true.asString` -> `true`.
**Acceptance:** `='a'+1.0` is `a1.0`; `='4.5'.asDouble` is 4.5.

### ECF-018 Component operators and generic component methods `[ext]`
**Shall:** Seized Schematic shall compare components by identity and expose name, absolute name and comment of any component.
**Details:**
- `c1 = c2` is true when both have the same absolute name; `c1 <> c2` is the negation. (`this = this` true; `this = mos.first` false.)
- `name()` -> String: name without path. `absoluteName()` -> String: name including the full path (dot-separated, e.g. `Machine.Structure.Part`). `comment()` -> String: the comment stored on the component.
**Acceptance:** On component `Feeder.Mechatronic.Feeder`, `name()` is `Feeder` and `absoluteName()` is `Feeder.Mechatronic.Feeder`.

### ECF-019 Library component methods `[ext]`
**Shall:** Seized Schematic shall allow querying the type hierarchy of library components.
**Details:**
- `superType()` -> library component: the parent class.
- `isAssignableTo(typeName)` -> Boolean: true if the library component is the named library component or derives from it (or implements it as an interface). `typeName` may be simple or absolute; absolute names are recommended because they are unique.
- Library components are obtained with the `type('<absolute name>')` function (see ECF-020).
**Acceptance:** For a pressure-sensor class derived from `Sensor`, `type('...Pressuresensor').superType` returns `Sensor`.

### ECF-020 General project-component methods `[ext]`
**Shall:** Seized Schematic shall provide parameter access, type tests and type lookup on project components.
**Details:**
- `$<name>` - value of the parameter called `name` on the component (`Feeder.$Option_Inspect_available`). Without a receiver it refers to `this`.
- `parameter(name)` -> parameter object, or null if the parameter does not exist (see ECF-024).
- `hasParameter(name)` -> Boolean.
- `isInstanceOf(typeName)` -> Boolean: true when the component's library component is `typeName`, derives from it, or implements it as interface; simple or absolute name.
- `type()` -> library component of the project component; the function form `type('<absolute library component name>')` returns a library component by name (used to reach static helpers such as the util, system and data-source objects).
- `project()` -> project containing the component (if the component lives in an embedded unit, that unit).
- `this` -> the component itself (needed e.g. to find its position in a collection).
**Acceptance:** `Feeder.hasParameter('Option_Inspect_available')` is true; `Feeder.isInstanceOf('<lib>.Stations.Feeder')` is true.

### ECF-021 Reference and existence methods for components and documents `[ext]`
**Shall:** Seized Schematic shall resolve components and documents by absolute or relative name with optional inclusion of disabled components.
**Details:**

| Method | Result | Semantics |
|---|---|---|
| `ref(absName)` | Component | Component by absolute name; disabled components cannot be referenced. |
| `ref(absName, alsoDisabled)` | Component | `alsoDisabled=true` also resolves disabled components. |
| `absRef(absName)` | Component | As `ref`, but usable only in batch job definition files (non-interactive batch runner). |
| `relRef(relName)` / `relRef(relName, alsoDisabled)` | Component | Resolves a path relative to the receiver; error (reference-not-found) when absent. |
| `existsRef(absName[, alsoDisabled])` | Boolean | True if `ref` would succeed. |
| `existsRelRef(relName[, alsoDisabled])` | Boolean | True if `relRef` would succeed. |
| `documentRef(absName[, alsoDisabled])` | Document | Document (e.g. a diagram) by absolute name; documents of a disabled parent are unreachable unless `alsoDisabled`. |
| `existsDocumentRef(absName[, alsoDisabled])` | Boolean | Existence test; false when the owning parent is disabled (unless `alsoDisabled=true`). |

- Default for `alsoDisabled` is false.
**Acceptance:** `existsRef('A.B')` returns false while `A` is disabled and true with `existsRef('A.B', true)`.

### ECF-022 Mechatronic-structure navigation `[ext]`
**Shall:** Seized Schematic shall provide navigation methods over the mechatronic structure.
**Details:**
- Naming scheme of navigation methods: optional prefix `r` = recursive; then structure marker `m` (mechatronic) or `d` (discipline); then name. Methods usable in both structures carry no structure marker (e.g. `name`).
- `mroot` - root component of the mechatronic structure.
- `mc` - parent mechatronic component.
- `rmc()` - all ancestors, nearest parent first, root last. `rmc(typeName)` - ancestors that are instances of the type.
- `mos()` - enabled direct children; `mos(alsoDisabled)`; `mos(typeName)`; `mos(typeName, alsoDisabled)`; `mos(depth)` - the children exactly at the given level below (1 = direct children); `mos(typeName, depth)`.
- `rmos()` - all enabled descendants (depth-first order, parents before their children); variants `rmos(alsoDisabled)`, `rmos(typeName)`, `rmos(typeName, alsoDisabled)`, `rmos(depth)` - descendants down to and including that depth, `rmos(typeName, depth)`. The type name may be given with or without library prefix.
- `mosWithPlaceholders()` and `mosWithPlaceholders(typeName)` - enabled children plus placeholders (with a type filter: placeholders whose accepted type is compatible).
- `§Name` - child by name (short form); `mo('Name')` - same, required when the name contains blanks or special characters other than underscore.
**Acceptance:** `mos(2)` of a station returns grandchildren only; `rmos('<Axis type>')` returns every axis anywhere below.

### ECF-023 Discipline-structure navigation `[ext]`
**Shall:** Seized Schematic shall provide navigation over the generated discipline structure and between the two structures.
**Details:**
- `droot`, `dc` (parent), `rdc()` (all ancestors, parent first), `rdc(typeName)`, `dos()` (direct discipline children), `dos(typeName)`, `rdos()` (all descendants), `rdos(typeName)`.
- `origin` (from a discipline object to its mechatronic counterpart) and `derived` (reverse; null while the discipline structure is not yet created).
- Without a generated discipline structure these methods raise an error that is not logged; the value field shows the message text instead (yellow highlight). Guard pattern: `if not(origin.isNull()) then <discipline navigation> else '<text>' endif` - a null `origin` means the formula runs in the mechatronic structure.
- Deprecated electrical-CAD helpers `chapter`, `diagram`, `page` (chapter / schematic / page of fragment, fragment-group and page macros) remain only for old formulas; they equal `rdc` with the chapter-macro, wiring-diagram or chapter-element types respectively.
**Acceptance:** In the mechatronic structure `dc` yields the guard text; after generating the discipline structure it returns the parent discipline component.

### ECF-024 Parameter object methods `[ext]`
**Shall:** Seized Schematic shall expose metadata and values of a parameter object.
**Details:**

| Method | Result | Semantics |
|---|---|---|
| `comment()` | String | Parameter comment. |
| `default()` | value | Evaluated default; null if none. |
| `defaultValue()` | String | Raw default expression text (empty if none). |
| `calculatedValue()` / `value()` | value | Evaluated value. |
| `getValue()` | value | Value as expression text with annotations. |
| `prettyValue()` | value | Value as expression text. |
| `hasValue()` | Boolean | True if a value was entered (i.e. not empty); distinguishes manual entry from computed. |
| `selectionValues()` | List | Allowed values defined in the library component, null if none. |
| `parameter.name` | String | Name of the parameter whose formula is being evaluated (usable for lookups keyed by parameter name). |

**Acceptance:** With `Total` default `=L1+L1`, `L1=400`, `this.parameter('Total').default` returns 800 and `.defaultValue` returns the text.

### ECF-025 Utility methods `[ext]`
**Shall:** Seized Schematic shall provide project/library enumeration and output-folder helpers through a utility library object.
**Details:**
- `getAllLibraryNames` -> collection of all library names.
- `getAllMechatronicTopLevelComponents(libraryNames)` -> list of absolute names of top-level mechatronic components in the given libraries.
- `getAllProjectNames` -> list of project names.
- `getImportedLibraryNames(projectName)` -> libraries directly imported by that project.
- `getOutputDirectoryForProject(project, createFolder)` and `(projectName, createFolder)` -> absolute path of the output folder for generated files; optionally creates it. In multi-session (server) operation the folder is session specific. Typical use: composing the file path of a generated document for an "open" action in a form UI.
**Acceptance:** `getOutputDirectoryForProject('P1', true)` returns an existing directory path.

### ECF-026 System methods `[ext]`
**Shall:** Seized Schematic shall provide environment information through a system library object.
**Details:**

| Method | Result | Semantics |
|---|---|---|
| `buildId` | String | Hash identifying the running build. |
| `version` | String | Application version. |
| `globalResourcePath` | String | Global resource folder, native notation with trailing separator; overridable by a start-up setting. |
| `installLocation` | String | Installation folder (trailing separator). |
| `workspaceLocation` | String | Workspace folder. |
| `tempLocation` | String | Temporary folder; overridable by a startup setting. |
| `hasRole(role)` | Boolean | Current user holds the role. |
| `isUser(name)` | Boolean | Current user equals name. |
| `osUser` | String | Operating-system login name. |
| `sessionID` | String | Identifier of the user session (stable for the process in stand-alone use). |
| `systemProperty(name)` | String | Runtime/system property, null when unset. |
| `property(key)` | String | Value of a query parameter passed in the URL of the web-hosted configurator, e.g. `...?orderno=996633&type=N36M45`; lets an upstream system pass data into the model. |

- For model development, web calls are simulated by startup-file entries that map `-D<prefix>.<name>=<value>` to the same keys.
**Acceptance:** Starting with simulated parameter `orderno=996633` makes `property('orderno')` return `996633`.

### ECF-027 Placeholder and extension-point methods `[ext]`
**Shall:** Seized Schematic shall let formulas query placeholders and extension points of mechatronic components.
**Details:**
- `freePlaces()` -> Integer: how many more objects fit; maximum Integer if multiplicity is unlimited (`freePlaces.isMaxValue` true).
- `isExtension()` -> Boolean: placeholder is an extension point.
- `isExtensionPlaced()` -> Boolean: extension point has been filled.
- `isPlaceholder()` -> Boolean: object is a placeholder.
- `isPlaceholderPlaced()` -> Boolean: true if the component was inserted into a placeholder, false when permanently built into its parent.
- `placeholderName()` -> String: name of the placeholder holding the component, null for fixed/top-level components.
- `placeholders()` -> List: placeholders available on the component.
**Acceptance:** A fixed child returns null for `placeholderName` and false for `isPlaceholderPlaced`.

### ECF-028 Data source objects `[ext]`
**Shall:** Seized Schematic shall allow formulas to read rows from external data sources registered as library objects.
**Details:**
- `content()` - list of row objects of the default table; `content(table)` for a named table. Row objects expose column values as methods named like the column; for computed or special column names use `row.property('column')`. Rows can be filtered with `select`. For large tables prefer `perform`.
- `perform(sql)` - runs an SQL query against the source, returns row objects exposing the requested columns. String literals in the statement are quoted with escaped apostrophes.
- `propertyNames(sql)` / `row.propertyNames` - column names of a query/row; usable to convert tables into maps (e.g. with `intoInject`).
- `isAvailable()` -> Boolean: connection to the source could be established.
- Typical use cases: look up customer/commission data by project name (first matching row via `select(...).Column.first`, guarded by a size test); translate UI texts via a table with columns `key`, `deDE`, `enUS` and a selection parameter naming the active language column (`...select(x|x.property('key')='K').collect(x|x.value($Language)).first`).
- Rows from a spreadsheet/CSV source also answer `x.value('column')`.
**Acceptance:** Given a CSV with columns Name, Customer and one row `P1,ACME`, `content().select(x|x.Name='P1').Customer.first` yields `ACME`.

### ECF-029 Collections: types and construction `[ext]`
**Shall:** Seized Schematic shall provide List, Set and Bag with literal construction.
**Details:**
- `Collection` is an abstract supertype and cannot be constructed.
- List: ordered, duplicates allowed. Set: unordered, unique. Bag: unordered, duplicates allowed.
- Literal syntax: `List{a,b,...}`, `Set{...}`, `Bag{...}`; elements may be collections (`List{1,List{4,5}}`). Sets drop duplicates; set/bag iteration order is unspecified. A list literal may use a range form `List{0..10}`.
- Collections usually come from navigation methods (`mos`, `rmos`, `dos`, `rdos`).
**Acceptance:** `List{1,2,3,3}` has size 4, `Set{1,2,3,3}` size 3.

### ECF-030 General collection methods `[ext]`
**Shall:** Seized Schematic shall provide the following methods on all collections.
**Details:**

| Method | Result | Semantics |
|---|---|---|
| `size()` | Integer | Number of elements. |
| `isEmpty()` / `notEmpty()` | Boolean | Emptiness tests. |
| `ifEmpty(block)` | any | Returns block result when empty, else the collection. |
| `includes(o)` / `excludes(o)` | Boolean | Membership tests. |
| `includesAll(c)` / `excludesAll(c)` | Boolean | All / none of `c` are members. |
| `including(o)` / `includingAll(c)` | Collection | Copy with element(s) added. |
| `excluding(o)` / `excludingAll(c)` | Collection | Copy with all occurrences removed. |
| `union(c)` | Collection | Concatenate; argument must be a collection. |
| `count(o)` | Integer | Occurrences of `o`. |
| `flatten()` | Collection | Remove nesting levels. |
| `asList()` / `asSet()` / `asBag()` | converted | `asSet` drops duplicates; `asList` of an unordered collection has arbitrary order. |
| `select(cond)` / `reject(cond)` | same kind | Keep / drop elements satisfying the block condition. |
| `collect(expr)` | same kind | Map each element through the expression. |
| `any(cond)` | element | One element satisfying the condition (undefined if none). |
| `exists(cond)` / `forAll(cond)` / `one(cond)` | Boolean | At least one / all / exactly one satisfy. |
| `isUnique(expr)` | Boolean | Expression yields distinct values for all elements. |
| `sortedBy(expr)` | same kind | Sort ascending by key expression. |
| `sum()` | number or String | Sum with `+` of elements. |
| `max()` / `min()` | element | Largest / smallest; elements must be comparable; pairs are not (error). |

**Acceptance:** `List{1,1,2}.reject(x|x=1)` is `[2]`; `List{'abc','bc','c'}.collect(x|x.size)` is `[3, 2, 1]`.

### ECF-031 Accumulating iteration (intoInject) `[ext]`
**Shall:** Seized Schematic shall provide a fold method `intoInject(item, acc | expr, start)`.
**Details:**
- Semantics: for each element in order, the body is evaluated with `item` bound to the element and `acc` to the running value (initially `start`); the body's value becomes the next `acc`; the final `acc` is the result.
- Typical uses: sum; maximum (start with a safe value, not 0, when negatives are possible); counting elements meeting a condition; string concatenation (start `''` or a prefix); skipping an element by returning the unchanged `acc` (e.g. `acc + if item=11 then '' else item endif`); building a list of pairs (start `List{}`, body `acc.appendAll(List{Pair{item,item}})`); building a map (start `Map{}`, body `map.add(Pair{...})`); sequential lettering of active siblings in slot order.
- Pitfalls to document and detect: a missing `else` leaves the accumulator undefined; the type of the start value fixes the accumulator type (mixed types cause errors); `this` inside the body is still the owning component, so element properties must be accessed through the item variable.
**Acceptance:** `List{10,11,12}.intoInject(i,s|i+s,0)` is 33; a maximum fold over `List{4,9,2,17,8}` gives 17.

### ECF-032 List-specific methods `[ext]`
**Shall:** Seized Schematic shall provide the following List methods.
**Details:**
- `at(i)` element at zero-based index; `first()` / `last()` (null if empty); `indexOf(o)` (-1 if absent); `indexMap()` -> Map element->index (`['a'»0,'b'»1]`).
- `append(o)`, `appendAll(c)`, `prepend(o)`, `prependAll(c)` - return new list with element(s) at end / start.
- `pre(o)` / `post(o)` - element before / after `o`; null if `o` is first/last or not in the list.
- `reverse()`; `subList(start, end)` - elements from index `start` to `end` inclusive (example: sublist 2..4 of a six-element list `1,3,4,3,5,10` is `[4,3,5]`).
**Acceptance:** `List{1,2,3,4}.pre(3)` is 2.

### ECF-033 Set and Bag methods `[ext]`
**Shall:** Seized Schematic shall provide `intersection(c)` on Set and Bag.
**Details:**
- Returns the elements common to both collections; `Set{1,2,3,4}.intersection(Set{2,3})` gives two and three.
**Acceptance:** As above.

### ECF-034 Maps and pairs `[ext]`
**Shall:** Seized Schematic shall provide Map, OrderedMap, BidiMap and Pair types.
**Details:**
- Pair: `Pair{key,value}` with `key()` and `value()`; key and value may be any object.
- Map: unique keys, hashed access independent of size; values need not be unique. OrderedMap keeps insertion order of keys. BidiMap enforces unique values and allows lookup both ways. Cost (insert time and memory) increases Map < OrderedMap < BidiMap, so use the richer types only where needed. No sorted map: use `m.keys.sortedBy(...)`.
- Literals `Map{Pair{..},..}`, `OrderedMap{..}`, `BidiMap{..}`.
- Shorthand: `m.SomeKey` is equivalent to `m.value('SomeKey')` unless the key equals the name of a method (`keys, isEmpty, notEmpty, size, values`), in which case the method wins.
- Rendering: `[A»1, B»2]` (see ECF-006).
**Acceptance:** `Map{Pair{'Hallo','hello'}}.Hallo` returns `hello`.

### ECF-035 Map, OrderedMap and BidiMap methods `[ext]`
**Shall:** Seized Schematic shall provide the following map methods.
**Details:**

| Method | Result | Semantics |
|---|---|---|
| `add(pair)` / `add(key,value)` | Map | Insert; existing key overwritten. |
| `addAll(map)` | Map | Merge, incoming entries win. |
| `excluding(key)` | Map | Remove entry. |
| `containsKey(k)` | Boolean | Key present. |
| `value(k)` | Object | Value, null if absent. |
| `keys()` | Set | All keys (List for OrderedMap). |
| `values()` | Bag | All values (List for OrderedMap). |
| `size()`, `isEmpty()`, `notEmpty()` | | As collections. |
| `ifEmpty(block)` | | Alternative when empty. |
| `select(cond)` / `reject(cond)` | Map | Filter pairs; the block variable exposes `.key` and `.value`. |
| `collect(expr)` | Bag (List for OrderedMap) | Map pairs through expression. |
| BidiMap `key(v)` | Object | Key for value, null if absent; with duplicate values one is returned. |
| BidiMap `inverse()` | BidiMap | Swap keys and values (duplicates lost). |

- Methods returning a Map return the same map flavour as the receiver.
**Acceptance:** excluding key `B` from a three-entry map A=1, B=2, C=3 leaves `[A»1, C»3]`.

### ECF-036 Error handling methods and functions `[ext]`
**Shall:** Seized Schematic shall provide functions for raising and recovering from errors and null.
**Details:**
- `error(text)` - aborts evaluation of the formula with the message (used e.g. as the `else` of a `switch`).
- `x.ifError(block)` - result of block when evaluating `x` raised an error.
- `x.ifEmptyNullOrError(block)` - block result when `x` is null, an empty collection/map, or errored.
- `notNULL(x)` -> Boolean; `x.isNull()`; `x.ifNull(block)` (ECF-015).
- Note: `List{null,1,2}.first.ifError('...')` returns null, not the alternative, because no error occurred.
**Acceptance:** `List{}.ifEmptyNullOrError(List{'default'})` is `[default]`.

### ECF-037 Electrical CAD discipline methods `[later]`
**Shall:** Seized Schematic shall provide formula access to the electrical CAD installation and its part database.
**Details:**
- CAD system object `version()` -> String: version of the CAD executable configured in settings; "0.0.0" when none configured.
- `partQuery(partNumber, variant, propertyNumber)`: returns one numeric property of the given part variant from the parts database; error if the part is absent. Querying the parts database is much slower than SQL access; for bulk lookups the part data should first be transferred to an SQL database (see the parts-data area).
- Callable from scripts via an evaluate call on a component.
**Acceptance:** A known part and property id returns its numeric value; an unknown part number returns an error.

### ECF-038 PLC address arithmetic `[later]`
**Shall:** Seized Schematic shall provide helper functions to compute PLC addresses in `byte.bit` notation.
**Details:**
- `addressAdd(address, increment, startBit, bitSize)` -> String: starting from `address` (bit part >= startBit), advance by `increment` positions, where each byte exposes only `bitSize` usable bits beginning at `startBit`; overflow carries into the next byte. Examples (prefix `I`): `('0.0',3,0,8)` -> `0.3`; `('0.0',11,0,8)` -> `1.3`; `('0.0',11,0,16)` -> `0.11`; `('0.0',20,0,16)` -> `1.4`; first half only `('0.0',5,0,4)` -> `1.1`; upper half only `('0.5',5,4,4)` -> `1.6`.
- `address.byteAddressAdd(bits)` / `address.wordAddressAdd(bits)` - add bits assuming byte-wise / word-wise addressing starting at `0.0` (example `'0.0'.byteAddressAdd(3)` = `0.3`).
- `address.getByte()` -> byte part; `address.nextEvenByte()` -> next even byte number (`'0.0'` -> `2`).
**Acceptance:** `='I'+addressAdd('0.4',2,4,4)` is `I0.6`.

### ECF-039 Image values and transformations `[later]`
**Shall:** Seized Schematic shall provide image objects for use in configurator user interfaces.
**Details:**
- `libraryObject.image` -> image from a media library component. Via an image register: `register.image(context, key)` or `register.image(key)` (key also acts as context) returns the image mapped to the key object's type.
- Transform methods (return image): `rotate90`, `rotate180`, `rotate270` (clockwise), `scale(factor)` (Integer or Double), `flipH`, `flipV`, `disable` (render as inactive; shorthand `disabledimage`).
- Methods can be chained.
**Acceptance:** `img.rotate90.scale(2)` yields an image rotated clockwise and doubled in size.

### ECF-040 Date, constants and misc functions `[ext]`
**Shall:** Seized Schematic shall provide `date(format)`, `E()` and `PI()`.
**Details:**
- Functions (as opposed to methods) are called without a receiver.
- `PI()` = 3.141592653589793, `E()` = 2.718281828459045.
- `date(format)` -> String with the current date/time. Pattern letters: `h` hour 1-12, `H` hour 0-23, `a` AM/PM, `m` minute, `s` second, `S` millisecond, `d` day of month, `D` day of year, `E` weekday, `w` week of year, `W` week of month, `M` month, `y` year, `z` zone name, `Z` zone offset (+0100). Repetition changes style: `E` short weekday, `EEEE` full weekday; `M`/`MM` numeric one/two digits, `MMM` short name, `MMMM` full name; `yy` two-digit, `yyyy` four-digit year; `zzzz` full zone name. Literal text must be quoted with apostrophes (`'\'CW\' w'`). Omitted format gives the default `dd.MM.yyyy hh:mm:s:S`.
**Acceptance:** `date('dd.MM.yyyy - HH:mm')` returns the current time in that form.

### ECF-041 Recurring formula patterns `[later]`
**Shall:** Seized Schematic shall support (and document as library recipes) common formula idioms.
**Details:**
- Position within siblings: `mc.mos.indexOf(this)` (zero-based; add 1 for one-based).
- Previous sibling name, guarded for the first element: test that the index is above zero, then take `pre(this).name` of the sibling list, otherwise the component's own name.
- Per-group page numbering via maps: (1) build `ChapterPagesMap` (key = chapter, value = list of page objects) with `intoInject` over all page-type descendants of the root; (2) optionally build `PagesPagenumbersMap` (page -> index+1 within its chapter list); (3) page number = `mroot.$ChapterPagesMap.value($Chapter).indexOf(origin.ifNull(this))+1`. The intermediate page->number map gives no speed benefit (one lookup per page); the direct form is preferred. Numbering restarts at 1 in every chapter.
**Acceptance:** Pages A..F with chapters 1,2,1,3,2,1 get numbers 1,1,2,1,2,3.

### ECF-042 Regular expression dialect `[ext]`
**Shall:** Seized Schematic shall use Java-compatible regular expressions in all formula methods that take a pattern (`matches`, `split`, `replace*`).
**Details:**
- Only the commonly used subset is documented; behaviour otherwise follows the Java pattern syntax.
- Because pattern strings are formula string literals, every backslash of the pattern must be doubled: the pattern `\d` is written `'\\d'`; a literal backslash is `'\\\\'`.
- Single characters and escapes: a plain character matches itself; `\\` backslash; `\t` tab; `\n` line feed.
- Character classes: `[abc]` any listed char; `[^abc]` any char except; `[a-z]` range; `[a-zA-Z]` union of ranges; `[a-d[x-z]]` union; `[a-z&&[^bp]]` intersection/subtraction. (The documented examples list the comma inside brackets as a member character.)
- Predefined classes: `.` any char except line terminator; `\d` digit `[0-9]`; `\D` non-digit; `\s` whitespace; `\S` non-whitespace; `\w` word char `[a-zA-Z_0-9]`; `\W` non-word char.
- Quantifiers: `?` zero or one; `+` one or more; `*` zero or more; `{n}` exactly n; `{n,}` at least n; `{n,m}` between n and m.
- `matches` requires the whole string to match (`'abcaaefgaac'.matches('abc.*')` true; `matches('[a]{2}')` false).
- Replacement text may reference groups with `$1`.
**Acceptance:** `'8'.matches('\\d')` true; `'aaa'.matches('a{2}')` false; `'abcaaefgaac'.matches('\\w*')` true.

### ECF-043 Text generator language: syntax, IF, LOOP, comments, nesting, formulas `[later]`
**Shall:** Seized Schematic shall generate text documents and PLC source files from templates that embed control structures and formulas.
**Details:**
- Purpose: documents of the text discipline and the PLC discipline are produced from templates by evaluating embedded language elements and substituting the results. Control structures conditionally create or repeat text (e.g. add or remove code fragments of a PLC program); methods serve PLC generators; formulas create variable text; replace parameters do search-and-replace.
- Elements (except replace parameters and comments) are enclosed in `(*{` ... `}*)`. Keywords are case-sensitive and uppercase. Elements are removed from the output and replaced by their result; no extra line breaks or tabs are added - the template layout is preserved around them.
- Formula element: `(*{ formula }*)` evaluates any formula from the formula language (e.g. `(*{1+1}*)`, `(*{name}*)`). `this` is the object for which the text is being generated; inside a LOOP without index variable it is the current list element.
- LOOP: `(*{LOOP:listFormula}*) ... (*{END_LOOP}*)` repeats the body for every object returned by the list formula (e.g. `dos`). Method/property references inside the body are sent to the current element. With an index variable `(*{LOOP:x|listFormula}*)`, `this` stays the outer object and the element is reached through `x` (e.g. `x+1` for a counter, `dc.dos.at(x).name`; a range list `List{0..10}` iterates numbers).
- IF: `(*{IF condition}*) ... [(*{ELSE}*) ...] (*{END_IF}*)`. The condition is a formula yielding Boolean (e.g. `$Group="Cyclic"`). The ELSE branch is optional. Branch text not selected is omitted. (The prose mentions ENDIF but the examples use END_IF; accept both.)
- Comments: `(*[ comment ]*)`, removed during generation.
- Nesting: IF and LOOP may be nested in any combination.
**Acceptance:** Template `(*{LOOP:dos}*)(*{name}*);(*{END_LOOP}*)` over three children `a,b,c` produces `a;b;c;`.

### ECF-044 Text generator: PLC discipline methods and replace parameters `[later]`
**Shall:** Seized Schematic shall support PLC-specific generator methods and search-and-replace parameters in templates.
**Details:**
- Context-sensitive methods available in PLC templates (examples in a STEP 7 style syntax):
  - `Comment` - comment text of the current object (`//Clamps the workpiece`).
  - `Call` - block call for the current program organisation unit with its parameter assignments (`CALL "Axis","XAxis"(Release:="KoRelease")`).
  - `<Type>VariableDeclaration` - emits a complete declaration section for variables of the given type; used when the template does not itself declare variables of that type. Types: Temp, Input, Output, InOut, Local, Global, External.
  - `<Type>Variables` - emits only the variable lines of that type; used when the template already contains the section frame.
- Replace parameters: text between a configured opening token and closing token (e.g. `M8B_` ... `_M8E`) is treated as a parameter and replaced by its value when generating. Tokens are set in the text discipline configuration or the PLC discipline settings; they must not collide with text of the target format (a bare `<` is a poor choice for XML). In the interface the replaced text is listed as parameter; for PLC disciplines the parameter is declared with variable type REPLACE. Example template line: `CALL "Axis","M8B_Name_M8E"(Release:="KoRelease");`.
**Acceptance:** Replace token `M8B_Name_M8E` becomes the configured value `XAxis` in the generated code.

### ECF-045 IMX file structure, header, comments, root and mapping `[ext]`
**Shall:** Seized Schematic shall import projects described by an XML based configurator interchange file (IMX).
**Details:**
- Purpose: create projects from a modular system; started from an import wizard or equivalent command; the XML must be well-formed and follow the IMX nesting rules (stored in a schema file).
- XML conventions: elements in angle brackets, attributes `name="value"`, self-closing form for empty elements; header `<?xml version="1.0" encoding="UTF-8"?>`; comments `<!-- ... -->` (single line or whole commented-out blocks).
- `<imx>`: root element. Attributes: `version` (required), `xmlns` (optional). Sub-elements: `<mapping>` (exactly 1), `<project>` (any number).
- `<mapping>`: no attributes; contains any number of `<moTypeClass alias realName>` (alias for a library component's absolute name) and `<parameterName alias realName>` (alias for a parameter's absolute name); aliases are replaced by the real names while reading. Both attributes required, no sub-elements.
**Acceptance:** A file using alias `Valve` for a library path imports identically to the same file with the full path.

### ECF-046 IMX project, library, component and parameter elements `[ext]`
**Shall:** Seized Schematic shall create or update projects, load libraries, instantiate components and set parameters from IMX.
**Details:**
- `<project>` attributes: `mroot` (name of the mechatronic root; must equal the existing one when importing into an existing project; default is the language-specific default name), `name` (project name; ignored when a start object is supplied at import), `delete` (true/false, default false: delete an existing project of that name first), `save` (true/false, default true). Sub-elements: `<libraries>` (1..n), `<mo>` (any).
- `<libraries>`: contains 1..n `<add type="String" value="LibraryName"/>` elements naming libraries to import into the project.
- `<mo>`: addresses an existing component or creates one; `name` (required, relative to the parent component), `typeClass` (required, absolute name of the library component to instantiate), `save` (true/false default true), `calcExtensions` = off | oneLevel | allLevels (default off): off = extension points not updated; oneLevel = update extension points of this component only; allLevels = also update extension points of the resulting child components. Sub-elements: nested `<mo>`, `<parameter>`.
- `<parameter>`: `name` required (relative to parent component); `type` one of String, Boolean, Integer, Double, Object, Formula (default String; untyped values converted to String); `value` optional; sub-element `<value>`. For a component-valued parameter the parameter type must be Component (or derived), else null is stored; paths start with a period (`.Feeder.Move`) relative to the mechatronic root.
- `<value>`: `type` (as above), `value` required when used as leaf; or contains `<hashMap>` / `<arrayList>`.
**Acceptance:** Importing `<mo name="F2" typeClass="X"><parameter name="Opt" type="Boolean" value="true"/></mo>` creates F2 with Opt true.

### ECF-047 IMX collections: hashMap, put, key, arrayList, add `[ext]`
**Shall:** Seized Schematic shall load Map and List parameter values from IMX.
**Details:**
- `<hashMap>` (no attributes) contains any number of `<put>`.
- `<put>` supplies one pair: attributes `key`, `value` (both optional), or child elements `<key>` and `<value>` (several key/value children allow several pairs in one put). Values may be nested hashMaps/arrayLists to build nested maps.
- `<key>`: attributes `type` (String, Boolean, Integer, Double, Object, Formula; default String) and `value`. No sub-elements.
- `<arrayList>` (no attributes) contains 1..n `<add>`.
- `<add>`: inside `<libraries>` names a library; inside `<arrayList>` appends the value (`value` required; `type` optional, default String). May contain one nested `<hashMap>` or `<arrayList>`.
**Acceptance:** A hashMap with keys Height/Width/Depth of Integer type results in a map parameter with those pairs.

### ECF-048 IMX template fragments and file inclusion `[ext]`
**Shall:** Seized Schematic shall support import templates with a fragment insertion point and inclusion of other IMX files.
**Details:**
- `<importFragment/>` (template files only; no attributes or children): replaced at import time by the content of an IMX fragment so that fixed template content can be combined with variable data. The fragment must be well-formed and, merged with the template, valid. A fragment may contain anything a template can except another `<importFragment>`; it may contain `<parameter>` only if the import is started with an object argument (project or component) as in a command taking template path, target object and fragment path.
- `<xi:include href="..."/>`: inserts another IMX file; `href` relative (resolved against the including file's directory, `..` allowed) or absolute `file:///` URI (three slashes). The namespace `xmlns:xi="http://www.w3.org/2001/XInclude"` is required unless declared elsewhere (e.g. in the job definition). The included file must be well-formed; the element has no children. Typical use: share one mapping file across many imports.
**Acceptance:** A template with `<importFragment/>` inside a `<mo>` receives the fragment's parameters as children of that component.

### ECF-049 XML transformation (XSLT) import `[later]`
**Shall:** Seized Schematic shall convert third-party XML into IMX by applying an XSLT stylesheet during import.
**Details:**
- Input XML must be well-formed; output must be IMX; started via the import wizard or equivalent command.
- Supported stylesheet patterns (standard XSLT, documented as building blocks):
  - `xsl:template match=...` - rules over source-tree nodes.
  - `xsl:apply-templates select=XPath [mode=name]` - process the node set; without `select` all child nodes (`child::*`); implicit rules apply when no template matches; `mode` restricts to templates of that mode.
  - Root rule `match="/"`; rule for all elements and root `match="*|/"`; same within a named `mode`; rule for text and attributes `match="text()|@*"`.
  - Output construction: `xsl:element name=...`, `xsl:attribute name=...` (content literal or `xsl:value-of select=...`), nesting of elements and attributes (e.g. an `mo` element containing `mo2` with attribute `name='Hello_World'`).
**Acceptance:** A stylesheet mapping source element `Station/@NAME` to an `mo name` attribute yields an IMX component per station.

### ECF-050 Excel import via schema file `[later]`
**Shall:** Seized Schematic shall convert spreadsheet worksheets to IMX using an XML schema (mapping) file.
**Details:**
- Excel is not read directly: a schema file (XML, or alternatively XSLT) describes how rows become components; one schema file plus one mapping file (ECF-045) are required per import.
- `<schema>`: attributes `tableName` (required: worksheet name) and `columnKeySeparator` (optional: character that delimits key parts in column headers of multi-dimensional maps, e.g. `_`). One child `<node>`.
- `<node>`: attributes `id` (required, unique code), `name` (required, may be a `${ColumnHeader}` placeholder referring to a column), `typeClass` (required, absolute type name or `${Column}`); children `<node>` (any) and `<properties>` (any). Nodes mirror the mechatronic hierarchy; each worksheet row creates the described hierarchy. The top-level component can be added to a project only once; in the documented example all rows name the same machine and yield a single station.
- `${Name}` substitution takes the cell of that column in the current row. Rows whose cells for a sub-node are blank (as in the multi-dimensional example) are expected to create only the levels that have content (inferred; the source does not state it).
- Header and comment conventions as in ECF-045.
- Result example: station `Feeder_2` with child groups per row; the standard built-in children of the library component are retained alongside the new ones.
**Acceptance:** A worksheet with columns Machine_Name, Machine_Type, Functiongroup_Name, Functiongroup_Type (5 data rows with the same machine) creates one station with five added function groups.

### ECF-051 Excel properties: parameters and maps `[later]`
**Shall:** Seized Schematic shall fill parameters and one- to multi-dimensional map parameters from worksheet columns.
**Details:**
- `<property key value/>` (both required, no children): writes `value` into the parameter named by `key` on the parent node's component; both may use `${Column}` placeholders (e.g. a two-column sheet of parameter names and values sets many parameters).
- `<properties name multiRowKey multiRowEntryKey>`: fills a Map parameter named `name` on the parent. Without the two optional attributes a one-dimensional map is made from the node's columns: header part after the separator becomes the key and cell content the value (e.g. `Name` -> `Axis_2`, `Type` -> library path of the node).
- With `multiRowKey="Key"` and `multiRowEntryKey="<column>"` a nested map is built: the outer map contains the node-level keys plus a key `Key` whose value is a map from the entry-key column's cell values (e.g. position numbers 1..4) to inner maps built from all columns whose header is `<nodeId>_Key_<field>`; the inner keys are the `<field>` parts.
- Rows with blank key cells contribute no entry (inferred from the documented example).
- `<property>` is a child of `<properties>`.
**Acceptance:** Four rows with Key_Position 1..4 produce a `Key` map with four entries each holding Function and Position.

### ECF-052 CSV import `[later]`
**Shall:** Seized Schematic shall import CSV files by converting them to a neutral XML table and then applying the XML transformation.
**Details:**
- Started with the IMX import command given a CSV source; the schema for converting to IMX is XML/XSLT as in ECF-049/050.
- Separator: semicolon by default; any single character can be specified as a command argument.
- Conversion rule: root `<xmlTable>`; one `<row number="n">` per line (1-based); one `<col number="m">` per value (1-based); empty values yield empty `<col>`; spreadsheets use the same structure with an extra `<sheet name>` level.
- A mapping file with `moTypeClass` aliases is required as for Excel.
**Acceptance:** Lines `A;1` and `B;2` after a header line produce rows 2 and 3 with cols `A`,`1` and `B`,`2`.

### ECF-053 CSV/Excel key-value lookup scenario `[later]`
**Shall:** Seized Schematic shall support importing tabular selection data into a map parameter and deriving dependent parameters in a form-based UI.
**Details:**
- Scenario: a CSV (columns Make, Drive, MotorProtectiveCircuitBreaker, Relay, Cable, Power; one row per product size) is imported while creating a new project through the import wizard: source file name, schema type "Custom schema" with a stylesheet file, template file with `<importFragment/>`, optional new project name; after finishing, the project appears in the catalog.
- Stylesheet pattern (customisable header section): a variable for the target map parameter name; for spreadsheets the sheet name (default first sheet); the end-of-header row either a keyword cell content or a fixed row number (0 when no header); rows after the header produce one `put` whose key is the first column and whose value is a `hashMap` with the column-name/cell pairs.
- Model side: a Map parameter receives the imported data; a selection parameter `Make` is set from the UI; `ParameterMap = $ParameterMap1.select(x|x.key=$Make)`, `ParameterBag = $ParameterMap.select(x|x.key=$Make).values`; each dependent field `Power`, `Relay`, ... = `$ParameterBag.value('Field').asList.first`.
- UI: a form with a radio input bound to `Make` with value/label pairs (`List{Pair{'Short Belt','C1'},...}`) and read-only text inputs bound to the dependent parameters.
- Alternative: a CSV imported during configuration to keep a map consistent with the current step.
**Acceptance:** Selecting C2 shows drive K21R71K4 and relay DILM7 in the read-only fields.
