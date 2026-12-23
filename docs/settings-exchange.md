# The settings exchange file

The settings actions `ExportSettings` and `ImportSettings` exchange settings as XML (ADR-0100; spec API-026,
API-029, AUTO-049). This page is the published format; `crates/seized-store/src/settings_xml.rs` reads and writes it,
and a round-trip test checks that a re-import reproduces the exported settings.

## Structure

* The root is `Settings`, with `version` (the format version, now `1`) and `product`. A newer version than the
  program reads is refused.
* Zero to five category elements: `company`, `install` (read as `station`), `project`, `station`, `user`.
* In a category: `module` elements (a namespace for a group of settings), and settings without a module.
* In a module: nested `level` elements, up to ten deep, then the leaves. `module` and `level` carry a `name`.
* A leaf is `setting` with
  * `name` (unique within its node),
  * `type`: `bool`, `int`, `double` or `string` (`multilanguage string` is reserved: no setting holds
    multilingual text yet),
  * optional `range`: for a choice the allowed keys separated by `/`, for an integer `from/to`,
  * optional `info`: the setting's description,
  * one `value` child per index, in index order (indexed settings, API-025).
* A setting's path is its category, module, levels and name joined by dots: `user` / `graphics` / `input_box_transparency`
  is the setting `user.graphics.input_box_transparency`. Project settings are named in the actions without their
  category (`numbering.online.new_mode`).
* Booleans are `true` or `false`, numbers use a decimal point.

## Importing

`ImportSettings` applies the settings under `Node` with `Option`:

* `INSERT`: only settings without a value of their own take the file's;
* `UPDATE` (the default): the file's values replace the settings' values;
* `OVERWRITE`: the settings become the file's, values of an indexed setting beyond the file's removed.

Project settings are imported only into a project, by block (`Node:numbering`), never as the whole category.

## Examples

A simple user setting:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<Settings version="1" product="Seized Schematic">
  <user>
    <module name="gui">
      <setting name="command_bar" type="string" range="ribbon/menu"><value>menu</value></setting>
    </module>
  </user>
</Settings>
```

A workstation module with numbers and ranges (the print module's margins, scale and position):

```xml
<Settings version="1" product="Seized Schematic">
  <station>
    <module name="print">
      <level name="margins">
        <setting name="left" type="double"><value>10</value></setting>
        <setting name="top" type="double"><value>5</value></setting>
      </level>
      <setting name="scale" type="int" range="1/1000"><value>100</value></setting>
      <setting name="position" type="string" range="centre/top_left"><value>centre</value></setting>
    </module>
  </station>
</Settings>
```

A company font list, an indexed setting with several values:

```xml
<Settings version="1" product="Seized Schematic">
  <company>
    <module name="fonts">
      <setting name="families" type="string"><value>Arial</value><value>Courier New</value><value>Verdana</value></setting>
    </module>
  </company>
</Settings>
```

The second and third examples show the structure; their settings are illustrations, not settings the program
declares.
