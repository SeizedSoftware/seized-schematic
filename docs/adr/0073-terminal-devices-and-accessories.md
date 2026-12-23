# ADR-0073: Terminal devices and accessories

**Status:** accepted (2026-11-14) · **Spec:** TRM-001, TRM-003, TRM-005, TRM-006, TRM-007, TRM-010, TRM-029…031,
TRM-033, TRM-038 · **Builds on:** ADR-0039 (terminals and strips), ADR-0054 (strip editing), ADR-0065 (part references), ADR-0071 (accessories,
assemblies and modules)

## Context

Terminals are functions of one DT, so for most purposes the whole strip is a single device (`function::device_of`).
Parts on terminals work differently:
* a part on a main terminal describes the terminals of its *independent area*, which runs from that main terminal
  up to the next one (TRM-005);
* the strip definition owns the first area, and the whole strip when "Do not use main terminals" is set;
* device selection, Generate part and the check of devices beyond their definition must see only that area.

Terminal parts also carry accessories (TRM-010):
* **non-alignable** ones (covers, labels, locks) have no position on the strip;
* **alignable** ones (end clamps, partitions, mounting rails) take their own row before or after terminals, in the
  strip editor and in reports.

The spec stores an alignable accessory's place in the strip as "Sorting of part on terminal strip", a property of
its part entry (TRM-031).

Generate terminals (devices) builds devices from a part's terminal templates and a numbering pattern (TRM-033). Its
patterns continue a cycle of suffixes, as in `1,1+,1-,1PE,2-5PE`.

## Decision

* **The device a part describes** is `terminal_devices::part_device`:
  * for a terminal, the terminals of its area;
  * for a strip definition, the first area while it starts before any main terminal (the whole strip when main
    terminals are unused);
  * for any other function, `function::device_of`.

  Parts-related code calls `part_device`. DT-related code (cross-references, renaming, protection) keeps
  `device_of`, because the strip remains one device for those.
* **Parts at every main terminal.** `Function::takes_parts` answers as `terminal::is_main` does: an unset main
  terminal flag means main. Before this change it also required the device's main-function flag, which only the
  strip's first terminal carries. Pins take parts too (TRM-038). FUN-001 lists pins among the functions without
  parts; TRM-038 is the more specific requirement.
* **Accessories are part references** on the area's owner (the main terminal, or the strip definition), after its
  own part. On a main terminal, row 1 is the terminal's part unless that part is an accessory itself. Every other
  row is an accessory.
  * A row's part is **alignable** when the part has `part.alignable` set and its product subgroup is one of the
    sixteen subgroups TRM-010 names.
  * Non-alignable accessories show only in the Preview accessories column.
* **The place of an alignable accessory** is the integer `k` in `part_ref.sorting_of_part_on_terminal_strip`. The
  accessory sits after the area's k-th terminal (0 means before the first). Empty means after the area's last
  terminal. Accessories at the same place keep their row order.
  * Moving an accessory changes only its own `k`. The terminals' device positions and sort codes (ADR-0054) stay as
    they are, so no terminal moves.
  * `terminal_devices::strip_rows` interleaves terminals and accessory rows for the strip editor and reports.
* **Generate terminals (devices)** builds every function, its template data, the part reference on the first
  terminal, and the project copy of the part in one step. Each device gets the next device position after the
  strip's last one, and its members take sort codes 1…n in template order. Levels come from the templates, so a
  part whose top level is main generates descending levels, as TRM-007 requires. Pattern ranges such as
  `from-to<suffix>` continue the suffix cycle of the designations before them. Every other item goes to the
  numbering pattern (FUN-017).

## Alternatives considered

* **Accessory rows as functions or objects of their own:** these would need placement, numbering and reporting rules
  that the spec never asks of them. Part references already carry everything an accessory has (part, quantity,
  data). Rejected.
* **The accessory's place as a global strip index:** inserting a terminal would shift every accessory after it. An
  index within the area moves with the area. Rejected.
* **Making `device_of` area-aware:** cross-references, DT changes and device protection rightly treat the strip as
  one device. Rejected.

## Consequences

* A terminal that becomes auxiliary loses its parts' role as the area's head. Setting its parts is refused from
  then on. The parts it already carries stay until they are removed.
* Moving terminals between areas can leave an accessory's `k` past the area's end. It then sits after the last
  terminal of the area.
* Reports and the strip editor read accessory rows from `strip_rows` only.
