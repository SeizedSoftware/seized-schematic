# ADR-0036: The Seized family, and the rename of OpenPlan to Seized Schematic

**Status:** accepted by the owner (2026-11-05) · **Organisation:** SeizedSoftware · **Amends:** ADR-0033

## Context

"OpenPlan" was the name of one product, and later of a product family: OpenPlan Schematic and OpenPlan Draft
(ADR-0033). SeizedSoftware's site is a directory: every category of paid software, with its open-source
alternatives, one numbered case per category. Its own products are listed there as one alternative among others. The
owner wants one family name for those products, recognisable the way a suite's shared name is, and a GitHub
organisation where each repository shows what it is. The first product is electrical CAD.

## Decision

* **Seized** is the family: products are named "Seized <Name>", and the shared libraries carry the family's name
  (`seized-*`).
* **One repository per product.** This one is `SeizedSoftware/seized-schematic`. Libraries several products share
  get a repository of their own (for the CAD family: `seized-geom`, `-core`, `-io`, `-store` and the later `-ui`),
  which the products depend on by git tag.
* **Case #001: Seized Schematic** is the electrical and fluid schematic application built so far. **Seized Draft**
  (general 2D CAD) follows when the split of ADR-0033 is resumed. Products of other categories join as later cases,
  numbered in the order work on them starts.
* **Names, mechanical:**

  | Was | Now |
  |---|---|
  | `openplan-geom`, `-core`, `-io`, `-store` (`openplan_*` in Rust) | `seized-geom`, `-core`, `-io`, `-store` (`seized_*`) |
  | `openplan-app`, binary `openplan` | `seized-schematic`, binary `seized-schematic` |
  | `openplan-cli` | `seized-schematic-cli` |
  | `OpenPlanApp` | `SeizedSchematicApp` |
  | `APP_NAME` "OpenPlan", window title, About, i18n | "Seized Schematic" |

  The library crates take the family's name now, although they still hold the schematic layer. ADR-0033 moves that
  layer out into product crates; naming the libraries for their final role means they are renamed once.
* **Names, stored (behaviour):**

  | Was | Now | Scope |
  |---|---|---|
  | `.opl`, `.oplb`, `.oplbak`, `.opldata`, `.oplsym`, `.oplsymx` | `.ssch`, `.sschb`, `.sschbak`, `.sschdata`, `.sschsym`, `.sschsymx` | product |
  | `$(DOCUMENTS)/OpenPlan Projects`, `… Symbols`, `… Templates` | `$(DOCUMENTS)/Seized Schematic Projects`, `… Symbols`, `… Templates` | product |
  | `<config>/openplan`, `OPENPLAN_CONFIG_DIR` | `<config>/seized`, `SEIZED_CONFIG_DIR` | shared |
  | standard layers `OPENPLAN<n>` | `SEIZED<n>` | shared |
  | reserved vendor prefix for identifying names (EDT-057) "OpenPlan" | "SeizedSoftware" | vendor |
  | `export-json` format tag `openplan-project` | `seized-schematic-project` | product |

  Names the CAD family shares (ADR-0033: company and user settings, the layer prefix) carry the family's name, so
  Seized Draft can use them without saying "Schematic". Names that say what a file or folder holds carry the
  product's; `.ssch` stands for Seized SCHematic, and Seized Draft gets its own stem. The vendor prefix is the
  vendor's name.
* **Clean break.** Nothing reads the old names. There has been no release, so no one outside the project holds old
  files. The project format itself is unchanged: an old project opens after renaming `X.opl` to `X.ssch` and
  `X.opldata` to `X.sschdata`, and setting `data_dir` in the project file to match. Projects store standard layers
  by id, not by name, so none needs migrating; layer exchange files are matched by id as well.
* **When the shared crates move.** Today `seized-core` still holds the schematic layer, so a shared repository would
  not be shared, and every change would need two pull requests and a tag. The shared crates therefore stay in this
  repository until Seized Draft starts. Then the ADR-0033 split takes the schematic layer out of them, and they move,
  with their history, to a shared CAD repository. No empty repositories are created for products not yet started.
* **Repository.** `SeizedSoftware/openplan` was renamed to `SeizedSoftware/seized-schematic` (2026-11-05). GitHub
  redirects the old URLs.
* **Earlier ADRs keep their wording.** ADR-0001 to ADR-0035 use the old names; this ADR is their key. Only crate paths
  were updated in them, so their links keep working.

## Consequences

* The site's rule for our product names changes from `Open<Name>` to `Seized <Name>` (a change in the site's
  repository), and the register lists Electrical CAD as case 1 with the product Seized Schematic.
* The parody stays in the name only: no agency names, seals or official wording anywhere in the products.
