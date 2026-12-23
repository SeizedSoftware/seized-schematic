# ADR-0273: ECLASS dictionaries, and what a catalog's values become

**Status:** accepted (2026-12-23) · **Spec:** PART-039, PART-036 (T14.20) · **Builds on:** ADR-0072 (parts exchange)

## Context

Classes and properties of an ECLASS scheme were typed as text, by identifiers no one knows by heart. Catalogs of the
Advanced kind, with properties inside blocks, lost the blocks. Texts arrived under BMEcat's three-letter language codes and
never showed. Units were attached to a value, not converted.

## Decision

* **The user brings the dictionary.** ECLASS licenses its releases, so none is delivered. The dialog reads the files of a
  release, ECLASS XML as a stream (a segment has hundreds of megabytes) or the Basic CSV tables, and keeps names, definitions
  and structure in one file in the user's configuration folder. Files add up.
* **Classes are application classes** of segments 19, 23, 27 and 37. Deleting one takes the properties with it that no other
  class of the scheme has.
* **A property is named by its path** (`AAC001/AAB123`): its code after the blocks it lies in. A code alone still means the
  property wherever it is, so existing schemes work.
* **A condition is read beside the value.** In a repeated block, "path where the document type is 2D" means the type of the
  same document.
* **Values are converted to what the property holds.** A quantity keeps its unit, a coordinate becomes millimetres. The
  plain numbers of the parts data are millimetres, kilograms and square millimetres by convention, so lengths, masses and
  areas are converted to those. Units in UN/ECE codes (`MMT`) are understood. A unit that does not fit is reported.
* **One target list per property:** part properties in the order they are filled, or one user-defined property.
* **Patterns come from names, not codes.** The CAx guide names the properties of connections and mounting points, but their
  codes are only in the licensed dictionary. The names are preset in English and German and can be changed in the scheme,
  also to codes. A pattern has the manufacturer's prefix, or name, and the part number.
* **One file type per ECLASS release** refuses a catalog of another; "by content" takes any.
* **The names in parts packages stay as they are** (ADR-0072): ERP systems write them.

## Consequences

* `quick-xml`, already in the build through other crates, is a direct dependency of `seized-io`.
* **Not tested with a real release or a manufacturer's Advanced catalog**; both need a licence. The tests use small files
  built after the published descriptions of the formats.
