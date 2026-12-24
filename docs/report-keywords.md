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
| `name` | Name |
| `host` | Host |
| `amount` | Amount |
| `category` | Category |
| `project` | Project |
| `document` | Document |
| `harness` | Wire harness |
| `harness_description` | Wire harness description |
| `harness_erp_number` | Wire harness ERP number |
| `harness_part_number` | Wire harness part number |
| `cable_unit` | Cable unit |
| `cable_unit_description` | Cable unit description |
| `cable_unit_erp_number` | Cable unit ERP number |
| `cable_unit_part_number` | Cable unit part number |
| `part_number` | Part number |
| `variant` | Variant |
| `variant_name` | Variant name |
| `type` | Type |
| `part_description` | Description |
| `designation_1` | Designation 1 |
| `designation_2` | Designation 2 |
| `designation_3` | Designation 3 |
| `erp_number` | ERP number |
| `internal_number` | Internal number |
| `manufacturer` | Manufacturer |
| `manufacturer_number` | Manufacturer number |
| `supplier` | Supplier |
| `supplier_number` | Supplier number |
| `library_version` | Library version |
| `part_status` | Part status |
| `lead_time` | Lead time |
| `temperature_min` | Minimum temperature |
| `temperature_max` | Maximum temperature |
| `quantity_per_package` | Quantity per package |
| `product_color` | Product color |
| `fixed_length` | Fixed length |
| `quantity_length` | Quantity/length |
| `order_quantity` | Order quantity |
| `cost_per_item` | Cost per item |
| `cost_per_unit` | Cost per unit |
| `currency` | Currency |
| `raw_total_cost` | Raw total cost |
| `total_cost` | Total cost |
| `weight_per_item` | Weight per item |
| `weight_per_unit` | Weight per unit |
| `total_weight` | Total weight |
| `bending_radius_factor` | Minimum bending radius factor |
| `alternative_parts` | Alternative parts |
| `displayed_device_tag` | Displayed device tag |
| `full_device_tag` | Full device tag |
| `function_text` | Function text |
| `electrical_options` | Electrical options |
| `bom_id` | Project BOM ID |

## Assembly/device (`assembly_device`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `assembly_name` | Assembly name |
| `part_of` | Part of |
| `composition` | Composition |
| `quantity` | Quantity |
| `project` | Project |
| `document` | Document |
| `harness` | Wire harness |
| `harness_description` | Wire harness description |
| `harness_erp_number` | Wire harness ERP number |
| `harness_part_number` | Wire harness part number |
| `cable_unit` | Cable unit |
| `cable_unit_description` | Cable unit description |
| `cable_unit_erp_number` | Cable unit ERP number |
| `cable_unit_part_number` | Cable unit part number |
| `part_number` | Part number |
| `variant` | Variant |
| `variant_name` | Variant name |
| `type` | Type |
| `part_description` | Description |
| `designation_1` | Designation 1 |
| `designation_2` | Designation 2 |
| `designation_3` | Designation 3 |
| `erp_number` | ERP number |
| `internal_number` | Internal number |
| `manufacturer` | Manufacturer |
| `manufacturer_number` | Manufacturer number |
| `supplier` | Supplier |
| `supplier_number` | Supplier number |
| `library_version` | Library version |
| `part_status` | Part status |
| `lead_time` | Lead time |
| `temperature_min` | Minimum temperature |
| `temperature_max` | Maximum temperature |
| `quantity_per_package` | Quantity per package |
| `product_color` | Product color |
| `fixed_length` | Fixed length |
| `quantity_length` | Quantity/length |
| `order_quantity` | Order quantity |
| `cost_per_item` | Cost per item |
| `cost_per_unit` | Cost per unit |
| `currency` | Currency |
| `raw_total_cost` | Raw total cost |
| `total_cost` | Total cost |
| `weight_per_item` | Weight per item |
| `weight_per_unit` | Weight per unit |
| `total_weight` | Total weight |
| `bending_radius_factor` | Minimum bending radius factor |
| `alternative_parts` | Alternative parts |
| `displayed_device_tag` | Displayed device tag |
| `full_device_tag` | Full device tag |
| `function_text` | Function text |
| `electrical_options` | Electrical options |
| `bom_id` | Project BOM ID |

## BOM aggregated (`bom_aggregated`)

| Keyword | Column |
|---|---|
| `quantity` | Quantity |
| `length` | Length |
| `object_names` | Object names |
| `count` | Count |
| `project` | Project |
| `document` | Document |
| `harness` | Wire harness |
| `harness_description` | Wire harness description |
| `harness_erp_number` | Wire harness ERP number |
| `harness_part_number` | Wire harness part number |
| `cable_unit` | Cable unit |
| `cable_unit_description` | Cable unit description |
| `cable_unit_erp_number` | Cable unit ERP number |
| `cable_unit_part_number` | Cable unit part number |
| `part_number` | Part number |
| `variant` | Variant |
| `variant_name` | Variant name |
| `type` | Type |
| `part_description` | Description |
| `designation_1` | Designation 1 |
| `designation_2` | Designation 2 |
| `designation_3` | Designation 3 |
| `erp_number` | ERP number |
| `internal_number` | Internal number |
| `manufacturer` | Manufacturer |
| `manufacturer_number` | Manufacturer number |
| `supplier` | Supplier |
| `supplier_number` | Supplier number |
| `library_version` | Library version |
| `part_status` | Part status |
| `lead_time` | Lead time |
| `temperature_min` | Minimum temperature |
| `temperature_max` | Maximum temperature |
| `quantity_per_package` | Quantity per package |
| `product_color` | Product color |
| `fixed_length` | Fixed length |
| `quantity_length` | Quantity/length |
| `order_quantity` | Order quantity |
| `cost_per_item` | Cost per item |
| `cost_per_unit` | Cost per unit |
| `currency` | Currency |
| `raw_total_cost` | Raw total cost |
| `total_cost` | Total cost |
| `weight_per_item` | Weight per item |
| `weight_per_unit` | Weight per unit |
| `total_weight` | Total weight |
| `bending_radius_factor` | Minimum bending radius factor |
| `alternative_parts` | Alternative parts |
| `displayed_device_tag` | Displayed device tag |
| `full_device_tag` | Full device tag |
| `function_text` | Function text |
| `electrical_options` | Electrical options |
| `bom_id` | Project BOM ID |

## BOM single-line (`bom_single_line`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `quantity` | Quantity |
| `length` | Length |
| `project` | Project |
| `document` | Document |
| `harness` | Wire harness |
| `harness_description` | Wire harness description |
| `harness_erp_number` | Wire harness ERP number |
| `harness_part_number` | Wire harness part number |
| `cable_unit` | Cable unit |
| `cable_unit_description` | Cable unit description |
| `cable_unit_erp_number` | Cable unit ERP number |
| `cable_unit_part_number` | Cable unit part number |
| `part_number` | Part number |
| `variant` | Variant |
| `variant_name` | Variant name |
| `type` | Type |
| `part_description` | Description |
| `designation_1` | Designation 1 |
| `designation_2` | Designation 2 |
| `designation_3` | Designation 3 |
| `erp_number` | ERP number |
| `internal_number` | Internal number |
| `manufacturer` | Manufacturer |
| `manufacturer_number` | Manufacturer number |
| `supplier` | Supplier |
| `supplier_number` | Supplier number |
| `library_version` | Library version |
| `part_status` | Part status |
| `lead_time` | Lead time |
| `temperature_min` | Minimum temperature |
| `temperature_max` | Maximum temperature |
| `quantity_per_package` | Quantity per package |
| `product_color` | Product color |
| `fixed_length` | Fixed length |
| `quantity_length` | Quantity/length |
| `order_quantity` | Order quantity |
| `cost_per_item` | Cost per item |
| `cost_per_unit` | Cost per unit |
| `currency` | Currency |
| `raw_total_cost` | Raw total cost |
| `total_cost` | Total cost |
| `weight_per_item` | Weight per item |
| `weight_per_unit` | Weight per unit |
| `total_weight` | Total weight |
| `bending_radius_factor` | Minimum bending radius factor |
| `alternative_parts` | Alternative parts |
| `displayed_device_tag` | Displayed device tag |
| `full_device_tag` | Full device tag |
| `function_text` | Function text |
| `electrical_options` | Electrical options |
| `bom_id` | Project BOM ID |

## Cable (`cable`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `color` | Color |
| `stripe_color` | Stripe color |
| `cross_section` | Cross-section |
| `wire_strands` | Wire strands |
| `outside_diameter` | Outside diameter |
| `insulation` | Insulation |
| `imprint` | Imprint |
| `material_code` | Material code |
| `raw_length` | Raw length |
| `global_extra_length` | Global extra length |
| `extra_length` | Extra length |
| `embedded_length` | Embedded length |
| `length` | Length |
| `manufactured_length` | Manufactured length |
| `twisted_group` | Twisted group |
| `twisted_length` | Twisted length |
| `twisted_with` | Twisted with |
| `label_name` | Label name |
| `label_text` | Label text |
| `parent_bundles` | Parent bundles |
| `parent_cables` | Parent cables |
| `from_object` | From object |
| `from_object_structureless` | From object without structure |
| `from_object_part_number` | From object part number |
| `from_object_erp_number` | From object ERP number |
| `from_object_internal_number` | From object internal number |
| `from_object_manufacturer` | From object manufacturer |
| `from_object_supplier` | From object supplier |
| `from_displayed_device_tag` | From displayed device tag |
| `from_full_device_tag` | From full device tag |
| `from_pin` | From pin |
| `from_pin_level` | From pin level |
| `from_plug` | From plug |
| `from_connection_point` | From connection point designation |
| `from_function_text` | From function text |
| `from_terminal` | From terminal |
| `from_wire_terminal` | From wire terminal |
| `from_wire_terminal_variant` | From wire terminal variant |
| `from_cavity_seal` | From cavity seal |
| `from_crimp_applicator` | From crimp applicator |
| `from_crimp_applicator_variant` | From crimp applicator variant |
| `from_crimp_applicator_id` | From crimp applicator ID |
| `from_crimp_force` | From crimp force |
| `from_tool_options` | From tool options |
| `from_contact_index` | From contact index |
| `from_device_position` | From device position |
| `stripping_length_from` | Stripping length from |
| `residual_length_from` | Residual length from |
| `exposed_length_from` | Exposed length from |
| `untwisted_length_from` | Untwisted length from |
| `exposed_twisted_length_from` | Exposed twisted length from |
| `residual_twisted_length_from` | Residual twisted length from |
| `residual_insulation_length_from` | Residual insulation length from |
| `fixed_extra_length_from` | Fixed extra length from |
| `coating_from` | Coating from |
| `coating_length_from` | Coating length from |
| `coating_material_from` | Coating material from |
| `to_object` | To object |
| `to_object_structureless` | To object without structure |
| `to_object_part_number` | To object part number |
| `to_object_erp_number` | To object ERP number |
| `to_object_internal_number` | To object internal number |
| `to_object_manufacturer` | To object manufacturer |
| `to_object_supplier` | To object supplier |
| `to_displayed_device_tag` | To displayed device tag |
| `to_full_device_tag` | To full device tag |
| `to_pin` | To pin |
| `to_pin_level` | To pin level |
| `to_plug` | To plug |
| `to_connection_point` | To connection point designation |
| `to_function_text` | To function text |
| `to_terminal` | To terminal |
| `to_wire_terminal` | To wire terminal |
| `to_wire_terminal_variant` | To wire terminal variant |
| `to_cavity_seal` | To cavity seal |
| `to_crimp_applicator` | To crimp applicator |
| `to_crimp_applicator_variant` | To crimp applicator variant |
| `to_crimp_applicator_id` | To crimp applicator ID |
| `to_crimp_force` | To crimp force |
| `to_tool_options` | To tool options |
| `to_contact_index` | To contact index |
| `to_device_position` | To device position |
| `stripping_length_to` | Stripping length to |
| `residual_length_to` | Residual length to |
| `exposed_length_to` | Exposed length to |
| `untwisted_length_to` | Untwisted length to |
| `exposed_twisted_length_to` | Exposed twisted length to |
| `residual_twisted_length_to` | Residual twisted length to |
| `residual_insulation_length_to` | Residual insulation length to |
| `fixed_extra_length_to` | Fixed extra length to |
| `coating_to` | Coating to |
| `coating_length_to` | Coating length to |
| `coating_material_to` | Coating material to |
| `project` | Project |
| `document` | Document |
| `harness` | Wire harness |
| `harness_description` | Wire harness description |
| `harness_erp_number` | Wire harness ERP number |
| `harness_part_number` | Wire harness part number |
| `cable_unit` | Cable unit |
| `cable_unit_description` | Cable unit description |
| `cable_unit_erp_number` | Cable unit ERP number |
| `cable_unit_part_number` | Cable unit part number |
| `part_number` | Part number |
| `variant` | Variant |
| `variant_name` | Variant name |
| `type` | Type |
| `part_description` | Description |
| `designation_1` | Designation 1 |
| `designation_2` | Designation 2 |
| `designation_3` | Designation 3 |
| `erp_number` | ERP number |
| `internal_number` | Internal number |
| `manufacturer` | Manufacturer |
| `manufacturer_number` | Manufacturer number |
| `supplier` | Supplier |
| `supplier_number` | Supplier number |
| `library_version` | Library version |
| `part_status` | Part status |
| `lead_time` | Lead time |
| `temperature_min` | Minimum temperature |
| `temperature_max` | Maximum temperature |
| `quantity_per_package` | Quantity per package |
| `product_color` | Product color |
| `fixed_length` | Fixed length |
| `quantity_length` | Quantity/length |
| `order_quantity` | Order quantity |
| `cost_per_item` | Cost per item |
| `cost_per_unit` | Cost per unit |
| `currency` | Currency |
| `raw_total_cost` | Raw total cost |
| `total_cost` | Total cost |
| `weight_per_item` | Weight per item |
| `weight_per_unit` | Weight per unit |
| `total_weight` | Total weight |
| `bending_radius_factor` | Minimum bending radius factor |
| `alternative_parts` | Alternative parts |
| `displayed_device_tag` | Displayed device tag |
| `full_device_tag` | Full device tag |
| `function_text` | Function text |
| `electrical_options` | Electrical options |
| `bom_id` | Project BOM ID |

## Cable units (`cable_units`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `content` | Content |
| `quantity` | Quantity |
| `count` | Count |
| `document_description` | Document description |
| `document_revision` | Document revision |
| `project` | Project |
| `document` | Document |
| `harness` | Wire harness |
| `harness_description` | Wire harness description |
| `harness_erp_number` | Wire harness ERP number |
| `harness_part_number` | Wire harness part number |
| `cable_unit` | Cable unit |
| `cable_unit_description` | Cable unit description |
| `cable_unit_erp_number` | Cable unit ERP number |
| `cable_unit_part_number` | Cable unit part number |
| `part_number` | Part number |
| `variant` | Variant |
| `variant_name` | Variant name |
| `type` | Type |
| `part_description` | Description |
| `designation_1` | Designation 1 |
| `designation_2` | Designation 2 |
| `designation_3` | Designation 3 |
| `erp_number` | ERP number |
| `internal_number` | Internal number |
| `manufacturer` | Manufacturer |
| `manufacturer_number` | Manufacturer number |
| `supplier` | Supplier |
| `supplier_number` | Supplier number |
| `library_version` | Library version |
| `part_status` | Part status |
| `lead_time` | Lead time |
| `temperature_min` | Minimum temperature |
| `temperature_max` | Maximum temperature |
| `quantity_per_package` | Quantity per package |
| `product_color` | Product color |
| `fixed_length` | Fixed length |
| `quantity_length` | Quantity/length |
| `order_quantity` | Order quantity |
| `cost_per_item` | Cost per item |
| `cost_per_unit` | Cost per unit |
| `currency` | Currency |
| `raw_total_cost` | Raw total cost |
| `total_cost` | Total cost |
| `weight_per_item` | Weight per item |
| `weight_per_unit` | Weight per unit |
| `total_weight` | Total weight |
| `bending_radius_factor` | Minimum bending radius factor |
| `alternative_parts` | Alternative parts |
| `displayed_device_tag` | Displayed device tag |
| `full_device_tag` | Full device tag |
| `function_text` | Function text |
| `electrical_options` | Electrical options |
| `bom_id` | Project BOM ID |

## Connectable object (`connectable_object`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `pins` | Pins |
| `pin` | Pin |
| `pin_level` | Pin level |
| `connection_point` | Connection point designation |
| `wire` | Wire |
| `cavity_size` | Pin cavity size |
| `cavity_plug` | Cavity plug |
| `cavity_seal` | Cavity seal |
| `wire_terminal` | Wire terminal |
| `terminal_core_size` | Terminal core size |
| `terminal_material` | Terminal material |
| `terminal_outside_diameter` | Terminal outside diameter |
| `coating` | Coating |
| `coating_length` | Coating length |
| `coating_material` | Coating material |
| `parent_assembly` | Parent assembly |
| `parent_cable` | Parent cable |
| `position_x` | Position X |
| `position_y` | Position Y |
| `position_z` | Position Z |
| `rotation_x` | Rotation X |
| `rotation_y` | Rotation Y |
| `rotation_z` | Rotation Z |
| `project` | Project |
| `document` | Document |
| `harness` | Wire harness |
| `harness_description` | Wire harness description |
| `harness_erp_number` | Wire harness ERP number |
| `harness_part_number` | Wire harness part number |
| `cable_unit` | Cable unit |
| `cable_unit_description` | Cable unit description |
| `cable_unit_erp_number` | Cable unit ERP number |
| `cable_unit_part_number` | Cable unit part number |
| `part_number` | Part number |
| `variant` | Variant |
| `variant_name` | Variant name |
| `type` | Type |
| `part_description` | Description |
| `designation_1` | Designation 1 |
| `designation_2` | Designation 2 |
| `designation_3` | Designation 3 |
| `erp_number` | ERP number |
| `internal_number` | Internal number |
| `manufacturer` | Manufacturer |
| `manufacturer_number` | Manufacturer number |
| `supplier` | Supplier |
| `supplier_number` | Supplier number |
| `library_version` | Library version |
| `part_status` | Part status |
| `lead_time` | Lead time |
| `temperature_min` | Minimum temperature |
| `temperature_max` | Maximum temperature |
| `quantity_per_package` | Quantity per package |
| `product_color` | Product color |
| `fixed_length` | Fixed length |
| `quantity_length` | Quantity/length |
| `order_quantity` | Order quantity |
| `cost_per_item` | Cost per item |
| `cost_per_unit` | Cost per unit |
| `currency` | Currency |
| `raw_total_cost` | Raw total cost |
| `total_cost` | Total cost |
| `weight_per_item` | Weight per item |
| `weight_per_unit` | Weight per unit |
| `total_weight` | Total weight |
| `bending_radius_factor` | Minimum bending radius factor |
| `alternative_parts` | Alternative parts |
| `displayed_device_tag` | Displayed device tag |
| `full_device_tag` | Full device tag |
| `function_text` | Function text |
| `electrical_options` | Electrical options |
| `bom_id` | Project BOM ID |

## Special components (`special_components`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `pins` | Pins |
| `pin` | Pin |
| `pin_level` | Pin level |
| `connection_point` | Connection point designation |
| `wire` | Wire |
| `cavity_size` | Pin cavity size |
| `cavity_plug` | Cavity plug |
| `cavity_seal` | Cavity seal |
| `wire_terminal` | Wire terminal |
| `terminal_core_size` | Terminal core size |
| `terminal_material` | Terminal material |
| `terminal_outside_diameter` | Terminal outside diameter |
| `coating` | Coating |
| `coating_length` | Coating length |
| `coating_material` | Coating material |
| `parent_assembly` | Parent assembly |
| `parent_cable` | Parent cable |
| `position_x` | Position X |
| `position_y` | Position Y |
| `position_z` | Position Z |
| `crimp_applicator` | Crimp applicator |
| `crimp_applicator_variant` | Crimp applicator variant |
| `crimp_applicator_id` | Crimp applicator ID |
| `crimp_force` | Crimp force |
| `tool_options` | Tool options |
| `capacity` | Capacity |
| `rated_current` | Rated current |
| `resistance` | Resistance |
| `max_voltage` | Maximum voltage |
| `power_consumption` | Power consumption |
| `power_dissipation` | Power dissipation |
| `response_time` | Time to respond |
| `project` | Project |
| `document` | Document |
| `harness` | Wire harness |
| `harness_description` | Wire harness description |
| `harness_erp_number` | Wire harness ERP number |
| `harness_part_number` | Wire harness part number |
| `cable_unit` | Cable unit |
| `cable_unit_description` | Cable unit description |
| `cable_unit_erp_number` | Cable unit ERP number |
| `cable_unit_part_number` | Cable unit part number |
| `part_number` | Part number |
| `variant` | Variant |
| `variant_name` | Variant name |
| `type` | Type |
| `part_description` | Description |
| `designation_1` | Designation 1 |
| `designation_2` | Designation 2 |
| `designation_3` | Designation 3 |
| `erp_number` | ERP number |
| `internal_number` | Internal number |
| `manufacturer` | Manufacturer |
| `manufacturer_number` | Manufacturer number |
| `supplier` | Supplier |
| `supplier_number` | Supplier number |
| `library_version` | Library version |
| `part_status` | Part status |
| `lead_time` | Lead time |
| `temperature_min` | Minimum temperature |
| `temperature_max` | Maximum temperature |
| `quantity_per_package` | Quantity per package |
| `product_color` | Product color |
| `fixed_length` | Fixed length |
| `quantity_length` | Quantity/length |
| `order_quantity` | Order quantity |
| `cost_per_item` | Cost per item |
| `cost_per_unit` | Cost per unit |
| `currency` | Currency |
| `raw_total_cost` | Raw total cost |
| `total_cost` | Total cost |
| `weight_per_item` | Weight per item |
| `weight_per_unit` | Weight per unit |
| `total_weight` | Total weight |
| `bending_radius_factor` | Minimum bending radius factor |
| `alternative_parts` | Alternative parts |
| `displayed_device_tag` | Displayed device tag |
| `full_device_tag` | Full device tag |
| `function_text` | Function text |
| `electrical_options` | Electrical options |
| `bom_id` | Project BOM ID |

## Surface protection (`surface_protection`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `passes_through` | Passes through |
| `length` | Length |
| `length_correction` | Length correction |
| `crossing` | Crossing |
| `density` | Density |
| `diameter` | Diameter |
| `diameter_min` | Minimum diameter |
| `diameter_max` | Maximum diameter |
| `max_bundle_diameter` | Maximum bundle diameter |
| `fill_ratio` | Fill ratio |
| `overlap_length` | Overlap length |
| `overlap_ratio` | Overlap ratio |
| `shrink_diameter` | Shrink diameter |
| `thickness` | Thickness |
| `width` | Width |
| `project` | Project |
| `document` | Document |
| `harness` | Wire harness |
| `harness_description` | Wire harness description |
| `harness_erp_number` | Wire harness ERP number |
| `harness_part_number` | Wire harness part number |
| `cable_unit` | Cable unit |
| `cable_unit_description` | Cable unit description |
| `cable_unit_erp_number` | Cable unit ERP number |
| `cable_unit_part_number` | Cable unit part number |
| `part_number` | Part number |
| `variant` | Variant |
| `variant_name` | Variant name |
| `type` | Type |
| `part_description` | Description |
| `designation_1` | Designation 1 |
| `designation_2` | Designation 2 |
| `designation_3` | Designation 3 |
| `erp_number` | ERP number |
| `internal_number` | Internal number |
| `manufacturer` | Manufacturer |
| `manufacturer_number` | Manufacturer number |
| `supplier` | Supplier |
| `supplier_number` | Supplier number |
| `library_version` | Library version |
| `part_status` | Part status |
| `lead_time` | Lead time |
| `temperature_min` | Minimum temperature |
| `temperature_max` | Maximum temperature |
| `quantity_per_package` | Quantity per package |
| `product_color` | Product color |
| `fixed_length` | Fixed length |
| `quantity_length` | Quantity/length |
| `order_quantity` | Order quantity |
| `cost_per_item` | Cost per item |
| `cost_per_unit` | Cost per unit |
| `currency` | Currency |
| `raw_total_cost` | Raw total cost |
| `total_cost` | Total cost |
| `weight_per_item` | Weight per item |
| `weight_per_unit` | Weight per unit |
| `total_weight` | Total weight |
| `bending_radius_factor` | Minimum bending radius factor |
| `alternative_parts` | Alternative parts |
| `displayed_device_tag` | Displayed device tag |
| `full_device_tag` | Full device tag |
| `function_text` | Function text |
| `electrical_options` | Electrical options |
| `bom_id` | Project BOM ID |

## Wire harnesses (`wire_harnesses`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `members` | Members |
| `quantity` | Quantity |
| `count` | Count |
| `document_description` | Document description |
| `document_revision` | Document revision |
| `project` | Project |
| `document` | Document |
| `harness` | Wire harness |
| `harness_description` | Wire harness description |
| `harness_erp_number` | Wire harness ERP number |
| `harness_part_number` | Wire harness part number |
| `cable_unit` | Cable unit |
| `cable_unit_description` | Cable unit description |
| `cable_unit_erp_number` | Cable unit ERP number |
| `cable_unit_part_number` | Cable unit part number |
| `part_number` | Part number |
| `variant` | Variant |
| `variant_name` | Variant name |
| `type` | Type |
| `part_description` | Description |
| `designation_1` | Designation 1 |
| `designation_2` | Designation 2 |
| `designation_3` | Designation 3 |
| `erp_number` | ERP number |
| `internal_number` | Internal number |
| `manufacturer` | Manufacturer |
| `manufacturer_number` | Manufacturer number |
| `supplier` | Supplier |
| `supplier_number` | Supplier number |
| `library_version` | Library version |
| `part_status` | Part status |
| `lead_time` | Lead time |
| `temperature_min` | Minimum temperature |
| `temperature_max` | Maximum temperature |
| `quantity_per_package` | Quantity per package |
| `product_color` | Product color |
| `fixed_length` | Fixed length |
| `quantity_length` | Quantity/length |
| `order_quantity` | Order quantity |
| `cost_per_item` | Cost per item |
| `cost_per_unit` | Cost per unit |
| `currency` | Currency |
| `raw_total_cost` | Raw total cost |
| `total_cost` | Total cost |
| `weight_per_item` | Weight per item |
| `weight_per_unit` | Weight per unit |
| `total_weight` | Total weight |
| `bending_radius_factor` | Minimum bending radius factor |
| `alternative_parts` | Alternative parts |
| `displayed_device_tag` | Displayed device tag |
| `full_device_tag` | Full device tag |
| `function_text` | Function text |
| `electrical_options` | Electrical options |
| `bom_id` | Project BOM ID |

## Wire list (`wire_list`)

| Keyword | Column |
|---|---|
| `name` | Name |
| `color` | Color |
| `stripe_color` | Stripe color |
| `cross_section` | Cross-section |
| `wire_strands` | Wire strands |
| `outside_diameter` | Outside diameter |
| `insulation` | Insulation |
| `imprint` | Imprint |
| `material_code` | Material code |
| `raw_length` | Raw length |
| `global_extra_length` | Global extra length |
| `extra_length` | Extra length |
| `embedded_length` | Embedded length |
| `length` | Length |
| `manufactured_length` | Manufactured length |
| `twisted_group` | Twisted group |
| `twisted_length` | Twisted length |
| `twisted_with` | Twisted with |
| `label_name` | Label name |
| `label_text` | Label text |
| `parent_bundles` | Parent bundles |
| `parent_cables` | Parent cables |
| `electrical_class` | Electrical class |
| `separation_code` | Separation code |
| `from_object` | From object |
| `from_object_structureless` | From object without structure |
| `from_object_part_number` | From object part number |
| `from_object_erp_number` | From object ERP number |
| `from_object_internal_number` | From object internal number |
| `from_object_manufacturer` | From object manufacturer |
| `from_object_supplier` | From object supplier |
| `from_displayed_device_tag` | From displayed device tag |
| `from_full_device_tag` | From full device tag |
| `from_pin` | From pin |
| `from_pin_level` | From pin level |
| `from_plug` | From plug |
| `from_connection_point` | From connection point designation |
| `from_function_text` | From function text |
| `from_terminal` | From terminal |
| `from_wire_terminal` | From wire terminal |
| `from_wire_terminal_variant` | From wire terminal variant |
| `from_cavity_seal` | From cavity seal |
| `from_crimp_applicator` | From crimp applicator |
| `from_crimp_applicator_variant` | From crimp applicator variant |
| `from_crimp_applicator_id` | From crimp applicator ID |
| `from_crimp_force` | From crimp force |
| `from_tool_options` | From tool options |
| `from_contact_index` | From contact index |
| `from_device_position` | From device position |
| `stripping_length_from` | Stripping length from |
| `residual_length_from` | Residual length from |
| `exposed_length_from` | Exposed length from |
| `untwisted_length_from` | Untwisted length from |
| `exposed_twisted_length_from` | Exposed twisted length from |
| `residual_twisted_length_from` | Residual twisted length from |
| `residual_insulation_length_from` | Residual insulation length from |
| `fixed_extra_length_from` | Fixed extra length from |
| `coating_from` | Coating from |
| `coating_length_from` | Coating length from |
| `coating_material_from` | Coating material from |
| `to_object` | To object |
| `to_object_structureless` | To object without structure |
| `to_object_part_number` | To object part number |
| `to_object_erp_number` | To object ERP number |
| `to_object_internal_number` | To object internal number |
| `to_object_manufacturer` | To object manufacturer |
| `to_object_supplier` | To object supplier |
| `to_displayed_device_tag` | To displayed device tag |
| `to_full_device_tag` | To full device tag |
| `to_pin` | To pin |
| `to_pin_level` | To pin level |
| `to_plug` | To plug |
| `to_connection_point` | To connection point designation |
| `to_function_text` | To function text |
| `to_terminal` | To terminal |
| `to_wire_terminal` | To wire terminal |
| `to_wire_terminal_variant` | To wire terminal variant |
| `to_cavity_seal` | To cavity seal |
| `to_crimp_applicator` | To crimp applicator |
| `to_crimp_applicator_variant` | To crimp applicator variant |
| `to_crimp_applicator_id` | To crimp applicator ID |
| `to_crimp_force` | To crimp force |
| `to_tool_options` | To tool options |
| `to_contact_index` | To contact index |
| `to_device_position` | To device position |
| `stripping_length_to` | Stripping length to |
| `residual_length_to` | Residual length to |
| `exposed_length_to` | Exposed length to |
| `untwisted_length_to` | Untwisted length to |
| `exposed_twisted_length_to` | Exposed twisted length to |
| `residual_twisted_length_to` | Residual twisted length to |
| `residual_insulation_length_to` | Residual insulation length to |
| `fixed_extra_length_to` | Fixed extra length to |
| `coating_to` | Coating to |
| `coating_length_to` | Coating length to |
| `coating_material_to` | Coating material to |
| `project` | Project |
| `document` | Document |
| `harness` | Wire harness |
| `harness_description` | Wire harness description |
| `harness_erp_number` | Wire harness ERP number |
| `harness_part_number` | Wire harness part number |
| `cable_unit` | Cable unit |
| `cable_unit_description` | Cable unit description |
| `cable_unit_erp_number` | Cable unit ERP number |
| `cable_unit_part_number` | Cable unit part number |
| `part_number` | Part number |
| `variant` | Variant |
| `variant_name` | Variant name |
| `type` | Type |
| `part_description` | Description |
| `designation_1` | Designation 1 |
| `designation_2` | Designation 2 |
| `designation_3` | Designation 3 |
| `erp_number` | ERP number |
| `internal_number` | Internal number |
| `manufacturer` | Manufacturer |
| `manufacturer_number` | Manufacturer number |
| `supplier` | Supplier |
| `supplier_number` | Supplier number |
| `library_version` | Library version |
| `part_status` | Part status |
| `lead_time` | Lead time |
| `temperature_min` | Minimum temperature |
| `temperature_max` | Maximum temperature |
| `quantity_per_package` | Quantity per package |
| `product_color` | Product color |
| `fixed_length` | Fixed length |
| `quantity_length` | Quantity/length |
| `order_quantity` | Order quantity |
| `cost_per_item` | Cost per item |
| `cost_per_unit` | Cost per unit |
| `currency` | Currency |
| `raw_total_cost` | Raw total cost |
| `total_cost` | Total cost |
| `weight_per_item` | Weight per item |
| `weight_per_unit` | Weight per unit |
| `total_weight` | Total weight |
| `bending_radius_factor` | Minimum bending radius factor |
| `alternative_parts` | Alternative parts |
| `displayed_device_tag` | Displayed device tag |
| `full_device_tag` | Full device tag |
| `function_text` | Function text |
| `electrical_options` | Electrical options |
| `bom_id` | Project BOM ID |
