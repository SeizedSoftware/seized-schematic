# Harness report keywords

Generated from the report column registries (ADR-0159, ADR-0170; spec HDOC-052). Do not edit:
`SEIZED_BLESS=1 cargo test -p seized-core --lib harness_report_keywords` rewrites it.

External report processing (HDOC-051) hands a program an XML file. Its `report` element has the
attributes `type`, `name`, `project`, `date` and `time`. Each `row` element has a `kind` (`main`,
`sub` or `totals`) and one child element per keyword. A spreadsheet template of the sample processor
`seized-report-xlsx` names a keyword between dollar signs: `$length$`.

Every type also has, for rows of an object that uses a part:

- `userdef_<name>`: the part's free properties;
- `master_<key>`: the part's master data, its property key without `part.`, with a slot past
  the first appended as `_<n>`.

In both, characters other than ASCII letters, digits and `_` are written `_xHHHH_`: a space is `_x0020_`.

Templates may also use `$project$`, `$date$` and `$time$` anywhere.

## Accessory (`accessory`)

| Keyword | Column |
|---|---|
| `host` | Host |
| `part_number` | Part number |
| `variant` | Variant |
| `amount` | Amount |

## Assembly/device (`assembly_device`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `part_number` | Part number |
| `variant` | Variant |
| `type` | Type |

## BOM aggregated (`bom_aggregated`)

| Keyword | Column |
|---|---|
| `part_number` | Part number |
| `variant` | Variant |
| `quantity` | Quantity |
| `supplier` | Supplier |

## BOM single-line (`bom_single_line`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `part_number` | Part number |
| `variant` | Variant |
| `length` | Length |

## Cable (`cable`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `harness` | Wire harness |
| `part_number` | Part number |
| `color` | Color |
| `cross_section` | Cross-section |
| `length` | Length |

## Cable units (`cable_units`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `document` | Document |
| `part_number` | Part number |
| `content` | Content |
| `quantity` | Quantity |

## Connectable object (`connectable_object`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `part_number` | Part number |
| `variant` | Variant |
| `type` | Type |
| `pins` | Pins |
| `pin` | Pin |

## Special components (`special_components`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `part_number` | Part number |
| `variant` | Variant |
| `type` | Type |
| `pins` | Pins |
| `pin` | Pin |

## Surface protection (`surface_protection`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `part_number` | Part number |
| `variant` | Variant |
| `length` | Length |

## Wire harnesses (`wire_harnesses`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `document` | Document |
| `members` | Members |
| `quantity` | Quantity |

## Wire list (`wire_list`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `harness` | Wire harness |
| `part_number` | Part number |
| `from_object` | From object |
| `from_pin` | From pin |
| `to_object` | To object |
| `to_pin` | To pin |
| `cross_section` | Cross-section |
| `raw_length` | Raw length |
| `global_extra_length` | Global extra length |
| `extra_length` | Extra length |
| `embedded_length` | Embedded length |
| `length` | Length |
| `stripping_length_from` | Stripping length from |
| `stripping_length_to` | Stripping length to |
| `coating_from` | Coating from |
| `coating_length_from` | Coating length from |
| `coating_material_from` | Coating material from |
| `coating_to` | Coating to |
| `coating_length_to` | Coating length to |
| `coating_material_to` | Coating material to |
