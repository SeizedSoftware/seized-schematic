# Configurator formula recipes

Recurring idioms of the configurator's formula language (ECF-041). Each one is a test in
`crates/seized-core/src/config_formula.rs`, so these examples keep working.

## Position among siblings

```
=mc.mos.indexOf(this) + 1
```

`indexOf` is zero-based, so add 1 for a one-based position.

## The previous sibling's name

```
=let siblings = mc.mos in
 if siblings.indexOf(this) > 0 then siblings.pre(this).name else name() endif
```

The first sibling has no predecessor, so it falls back to its own name.

## Page numbers that restart in every chapter

On the root component, a map from each chapter to its pages, in structure order:

```
ChapterPagesMap (Map) =
  rmos('Page').intoInject(p, m |
    m.add(p.$Chapter, m.value(p.$Chapter).ifNull(List{}).append(p)), Map{})
```

On each page, its position in its chapter's list:

```
Number (Integer) = mroot.$ChapterPagesMap.value($Chapter).indexOf(origin.ifNull(this)) + 1
```

`origin.ifNull(this)` lets the same formula run on a discipline page, where it uses the page's mechatronic
counterpart, and on a mechatronic page, where `origin` is null. An extra map from page to number gives no speed:
every page looks its number up once either way.

## A short path below the root

```
=absoluteName().substring(mroot.absoluteName().size + 1, absoluteName().size - 1)
```

## Discipline navigation that tolerates the mechatronic tree

```
=if not(origin.isNull()) then dc.name else 'no discipline structure here' endif
```
