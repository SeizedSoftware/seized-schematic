# Property Model: Parts and Part References

## Overview

This section defines the property model for the parts catalogue and for part references in Seized Schematic. A part is a catalogue record (commercial data, technical data, graphics, connection and logistics data); a part reference is the use of a part inside a project. Auxiliary records resolved from the parts database (connection point patterns, drilling patterns, accessory lists and placements, function templates, assemblies, outlines, address records) are modelled as small object classes of their own.

Other areas use this model as follows:

- **Dialogs and parts management:** property pages, the parts browser and the part editor read and write these keys; grouping in the UI follows the requirement grouping below.
- **Reports and forms:** bills of materials, parts lists, order lists and labels select properties by key; computed properties are available in reports but never stored.
- **Scripting and API:** every key is addressable by name and (for indexed properties) by slot number; type and unit group define the allowed conversions.
- **Import/export:** parts database exchange, ERP/PDM connectors and the online parts portal import map external columns to these keys.
- **Filters and search:** the parts browser and project filters build conditions from key, type and unit group.

## Conventions

- **Keys** are lower_snake_case and carry an object-class prefix: `part.` (catalogue part), `part_ref.` (project part reference), `part_ref_sum.` (summarized reference), `part_source.` (data resolved from the parts database for a referenced part), `parts_db.`, `func_tpl.`, `cpp_point.`, `cutout.`, `drill_frame.`, `asm_item.`, `panel_pos.`, `acc_item.`, `part_base.`, `rail_pos.`, `part_acc.`, `mount_pt.`, `acc_list_entry.`, `acc_list.`, `place3d.`, `outline_pt.`, `outline.`. In tables the full key is written; the display name is derived from the key and is localisable.
- **Value types:** `text` (single language), `text_ml` (multilingual, one value per project language), `integer`, `decimal` (plain number without unit conversion), `boolean`, `quantity` (decimal stored in a base unit together with a unit group, displayed in the user's or project's unit), `coordinate` (a single axis position or vector component), `date_time`.
- **Unit group:** a quantity property names the physical dimension (power, pressure, flow_rate, length, ...) so that the UI converts between compatible units. `-` means no unit group. `work_torque` is the dimension used for torque and mechanical work.
- **Indexed properties** hold N numbered slots addressed as `key[i]`. The column shows N. Where the source model offered separate numbered properties (for example ERP numbers 1 to 10), Seized Schematic merges them into one indexed property and marks the entry "×N (merged)"; the key contains `_n` for the slot number.
- **Read-only / computed:** values derived from other data (totals, display forms with unit, look-ups) are marked `computed`; they can be read, filtered and reported on but not written. Display-form properties named "full" or "in displayed unit" combine value and unit as text.
- **Coded integers:** several integer properties carry a coded choice (record type, mounting surface, routing direction, ...); the allowed values are defined by the enumerations of the owning feature, not in this section.
- **Naming:** vendor- or product-specific wording from the reference material is replaced by neutral wording (for example the 3D panel layout module, the online parts portal).

## Requirements

### PRPA-001 Part identity, manufacturer, supplier and descriptions `[core]`

**Shall:** Seized Schematic shall provide the following properties on part (45 source properties, 25 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.description` | Multilingual description of the part | text_ml | - | - | no |
| `part.discontinued_part` | Whether the manufacturer has withdrawn the part | boolean | - | - | no |
| `part.erp_pdm_number_n` | ERP or PDM system number, slot N | text | - | ×10 (merged) | no |
| `part.erp_pdm_number_n_description` | Description of ERP or PDM number N | text_ml | - | ×10 (merged) | no |
| `part.erp_pdm_numbers` | Combined text of all ERP or PDM numbers | text | - | - | no |
| `part.generic_product_group` | Discipline the part is classified under, such as electrical engineering or fluid power | text | - | - | no |
| `part.global_asset_id` | Worldwide unique asset identifier | text | - | - | no |
| `part.manufacturer` | Manufacturer code | text | - | - | no |
| `part.manufacturer_name` | Manufacturer's full name, looked up from the code | text | - | - | computed |
| `part.order_number` | Number used to order the part | text | - | - | no |
| `part.part_number` | Primary identifying number of the part | text | - | - | no |
| `part.part_variant_description` | Description of the selected variant | text_ml | - | - | no |
| `part.part_designation_n` | Designation line N of the part, multilingual | text_ml | - | ×3 (merged) | no |
| `part.product_group` | Product group within the discipline, such as cables or terminals | text | - | - | no |
| `part.product_grouping` | Free product grouping text | text | - | - | no |
| `part.product_subgroup` | Subdivision of the product group, such as power cables | text | - | - | no |
| `part.record_type` | What the record stands for: a single component, an assembly, a module or a supplemental part | integer | - | - | no |
| `part.replacement_part_date` | Date the replacement took effect | date_time | - | - | no |
| `part.replacement_part_description` | Description of the replacement part | text_ml | - | - | no |
| `part.replacement_part_number` | Number of the replacement part | text | - | - | no |
| `part.replacement_part_original_part` | Description of the part being replaced | text_ml | - | - | no |
| `part.supplier` | Supplier code | text | - | - | no |
| `part.supplier_name` | Supplier's full name, looked up from the code | text | - | - | computed |
| `part.type_number` | Manufacturer's type designation | text | - | - | no |
| `part.variant` | Variant code of the part | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-002 Part classification, listing behaviour, service and user-defined data `[core]`

**Shall:** Seized Schematic shall provide the following properties on part (44 source properties, 44 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.accessory_code` | Code identifying accessories that belong to the part | text | - | - | no |
| `part.alignable` | Whether placed copies may be aligned to each other | boolean | - | - | no |
| `part.attributes` | Free attribute strings, one per slot | text | - | 100 | no |
| `part.bending_radius` | Bend radius text from the data sheet | text | - | - | computed |
| `part.break_up_assembly_during_part_selection` | Whether an assembly is expanded into components when picked | boolean | - | - | no |
| `part.break_up_in_parts_list` | Rule for expanding the part in the parts list | integer | - | - | no |
| `part.break_up_in_parts_list_manufacturing_data` | Same rule for the manufacturing parts list | integer | - | - | no |
| `part.break_up_in_summarized_parts_list` | Rule for expanding the part in the summarized parts list | integer | - | - | no |
| `part.break_up_in_summarized_parts_list_manufacturing_data` | Same rule for the summarized manufacturing list | integer | - | - | no |
| `part.connection_point_pattern_offset_x_direction` | Horizontal shift of the connection point pattern on the part | decimal | - | - | no |
| `part.connection_point_pattern_offset_y_direction` | Vertical shift of the connection point pattern on the part | decimal | - | - | no |
| `part.control_range_full` | Control range with its unit, display form | text | - | - | computed |
| `part.drilling_pattern` | Name of the drilling pattern assigned to the part | text | - | - | no |
| `part.family` | Product family the part belongs to | text | - | - | no |
| `part.favorite` | Whether the part is on the user's favorites list | boolean | - | - | computed |
| `part.flow_full` | Flow with its unit, display form | text | - | - | computed |
| `part.free_properties_displayed_name` | Caption of each user-defined property | text_ml | - | 1000 | no |
| `part.free_properties_unit` | Unit text of each user-defined property | text | - | 1000 | no |
| `part.free_properties_value` | Value of each user-defined property | text_ml | - | 1000 | no |
| `part.free_properties_value_and_unit_full` | Value joined with unit for each user-defined property | text_ml | - | 1000 | computed |
| `part.function_group` | Function group the part is assigned to | text | - | - | no |
| `part.group_number` | Number of the grouping the part falls in | text | - | - | no |
| `part.include_supplemental_parts_parts_list_manufacturing_data` | Whether supplemental parts appear in the manufacturing parts list | integer | - | - | no |
| `part.include_supplemental_parts_parts_list` | Whether supplemental parts appear in the parts list | integer | - | - | no |
| `part.include_supplemental_parts_summarized_parts_list_manufacturing_data` | Whether supplemental parts appear in the summarized manufacturing list | integer | - | - | no |
| `part.include_supplemental_parts_summarized_parts_list` | Whether supplemental parts appear in the summarized parts list | integer | - | - | no |
| `part.lubrication_maintenance` | Lubrication and upkeep notes | text | - | - | no |
| `part.max_working_pressure_full` | Maximum working pressure with unit, display form | text | - | - | computed |
| `part.part_does_not_require_a_connection_point_pattern` | Exempts the part from needing a connection point pattern | boolean | - | - | no |
| `part.part_does_not_require_a_drilling_pattern` | Exempts the part from needing a drilling pattern | boolean | - | - | no |
| `part.part_group` | Group the part is filed under | text | - | - | no |
| `part.part_is_accessory` | Whether the part is meant to be used as an accessory | boolean | - | - | no |
| `part.procurement` | How the part is obtained | text | - | - | no |
| `part.replacement_part_replaced_parts` | Parts that this part supersedes | text | - | - | computed |
| `part.service_time` | Expected service life or time between services | text | - | - | no |
| `part.spare_part` | Spare-part classification text | text | - | - | no |
| `part.stress` | Mechanical or operating stress category | text | - | - | no |
| `part.suppress_in_bill_of_materials` | Never list this part in bills of materials | boolean | - | - | no |
| `part.tags` | Search tags assigned to the part | text | - | - | computed |
| `part.unique_external_part_id` | Identifier of the part in an external system | text | - | - | no |
| `part.up_to_level` | Deepest assembly level included when expanding | integer | - | - | no |
| `part.wearing_part` | Wear-part classification text | text | - | - | no |
| `part.identifier_for_reports` | Key used to pick the part in report templates | text | - | - | no |
| `part.symbol_for_reports` | Symbol shown for the part in reports | text | - | 20 | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-003 Part documents `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (4 source properties, 4 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.external_document` | Document entry per slot (combined display) | text | - | 20 | no |
| `part.external_document_designation` | Title of each linked document | text_ml | - | 20 | no |
| `part.external_document_file_hyperlink` | File path or web link of each linked document | text | - | 20 | no |
| `part.external_documents` | Combined text listing all linked documents | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-004 Part certifications `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (6 source properties, 6 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.certification_atex_identifier` | Explosion-protection identifier granted to the part | text | - | - | no |
| `part.certification_ce` | Whether the part carries the European conformity mark | boolean | - | - | no |
| `part.certification_general` | Free-text list of other certifications held | text | - | - | no |
| `part.certification_ul_category_control_number` | North American listing category control number | text | - | - | no |
| `part.certification_ul_file_number` | North American listing file number | text | - | - | no |
| `part.certification_vde` | German electrotechnical testing certificate reference | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-005 Part trades and sub-trades `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (21 source properties, 21 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.subtrade_cooling_lubricant` | Specialised fields the part serves within cooling lubricant systems, one per entry | text_ml | - | 20 | no |
| `part.subtrade_cooling` | Specialised fields the part serves within cooling systems, one per entry | text_ml | - | 20 | no |
| `part.subtrade_electrical_engineering` | Specialised fields the part serves within electrical engineering, one per entry | text_ml | - | 20 | no |
| `part.subtrade_fluid_power_undefined` | Specialised fields the part serves in fluid power when the medium is not decided, one per entry | text_ml | - | 20 | no |
| `part.subtrade_gas_engineering` | Specialised fields the part serves within gas engineering, one per entry | text_ml | - | 20 | no |
| `part.subtrade_hydraulics` | Specialised fields the part serves within hydraulics, one per entry | text_ml | - | 20 | no |
| `part.subtrade_lubrication` | Specialised fields the part serves within lubrication systems, one per entry | text_ml | - | 20 | no |
| `part.subtrade_mechanics` | Specialised fields the part serves within mechanics, one per entry | text_ml | - | 20 | no |
| `part.subtrade_pneumatics` | Specialised fields the part serves within pneumatics, one per entry | text_ml | - | 20 | no |
| `part.subtrade_process_engineering` | Specialised fields the part serves within process engineering, one per entry | text_ml | - | 20 | no |
| `part.trade_cooling_lubricant` | The part is offered for cooling lubricant circuits | boolean | - | - | no |
| `part.trade_cooling` | The part is offered for cooling circuits | boolean | - | - | no |
| `part.trade_electrical_engineering` | The part is offered for electrical functions | boolean | - | - | no |
| `part.trade_fluid_power_undefined` | The part is offered for fluid functions whose medium is not decided yet | boolean | - | - | no |
| `part.trade_fluid_power` | The part is offered for fluid functions of every medium | boolean | - | - | no |
| `part.trade_gas_engineering` | The part is offered for gas installations | boolean | - | - | no |
| `part.trade_hydraulics` | The part is offered for hydraulic functions | boolean | - | - | no |
| `part.trade_lubrication` | The part is offered for lubrication circuits | boolean | - | - | no |
| `part.trade_mechanics` | The part is offered for mechanical items | boolean | - | - | no |
| `part.trade_pneumatics` | The part is offered for pneumatic functions | boolean | - | - | no |
| `part.trade_process_engineering` | The part is offered for process engineering functions | boolean | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-006 Part macros (schematic symbols and 3D requirements) `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (17 source properties, 17 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.part_does_not_require_a_3d_macro` | Exempts the part from needing a 3D model macro | boolean | - | - | no |
| `part.schematic_macro` | Default macro for drawing the part in schematics | text | - | - | no |
| `part.schematic_macro_gb_ccc` | Schematic macro for the Chinese standard | text | - | - | no |
| `part.schematic_macro_gost` | Schematic macro for the Russian standard | text | - | - | no |
| `part.schematic_macro_iec` | Schematic macro for the IEC standard | text | - | - | no |
| `part.schematic_macro_macro_for_company_standard` | Schematic macro per in-house standard slot | text | - | 10 | no |
| `part.schematic_macro_nfpa_inch` | Schematic macro for the US standard, inch units | text | - | - | no |
| `part.schematic_macro_nfpa_mm` | Schematic macro for the US standard, metric units | text | - | - | no |
| `part.schematic_macro_name_for_company_standard` | Name of each in-house standard slot | text | - | 10 | no |
| `part.schematic_macro_preset_variant` | Default variant of the schematic macro | integer | - | - | no |
| `part.schematic_macro_preset_variant_for_gb_ccc` | Default macro variant, Chinese standard | integer | - | - | no |
| `part.schematic_macro_preset_variant_for_gost` | Default macro variant, Russian standard | integer | - | - | no |
| `part.schematic_macro_preset_variant_for_iec` | Default macro variant, IEC standard | integer | - | - | no |
| `part.schematic_macro_preset_variant_for_nfpa_inch` | Default macro variant, US inch standard | integer | - | - | no |
| `part.schematic_macro_preset_variant_for_nfpa_mm` | Default macro variant, US metric standard | integer | - | - | no |
| `part.schematic_macro_preset_variant_for_company_standard` | Default macro variant per in-house standard slot | integer | - | 10 | no |
| `part.schematic_macros_for_company_standard` | Combined text of all in-house standard macros | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-007 Part mounting data, dimensions and graphics `[core]`

**Shall:** Seized Schematic shall provide the following properties on part (20 source properties, 20 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.center_mismatch` | Offset between geometric centre and mounting centre | decimal | - | - | no |
| `part.clip_on_height` | Height of the part when clipped onto a rail | decimal | - | - | no |
| `part.depth` | Part depth | decimal | - | - | no |
| `part.external_placement` | Whether the part is mounted outside the enclosure | boolean | - | - | no |
| `part.height` | Part height | decimal | - | - | no |
| `part.image_file` | Picture file showing the part | text | - | - | no |
| `part.mounting_clearance_depth_front` | Free space needed in front | decimal | - | - | no |
| `part.mounting_clearance_depth_rear` | Free space needed behind | decimal | - | - | no |
| `part.mounting_clearance_height_above` | Free space needed above | decimal | - | - | no |
| `part.mounting_clearance_height_below` | Free space needed below | decimal | - | - | no |
| `part.mounting_clearance_width_left` | Free space needed to the left | decimal | - | - | no |
| `part.mounting_clearance_width_right` | Free space needed to the right | decimal | - | - | no |
| `part.mounting_depth` | Depth the part occupies once mounted | decimal | - | - | no |
| `part.mounting_surface` | Surface the part may be mounted on, such as panel, door or side wall | integer | - | - | no |
| `part.space_requirement` | Footprint reserved around the part | decimal | - | - | no |
| `part.texture` | Surface texture file for 3D display | text | - | - | no |
| `part.weight` | Part weight, plain number | decimal | - | - | no |
| `part.weight_full` | Weight with unit, display form | text | - | - | computed |
| `part.weight_in_displayed_unit` | Weight converted to the unit shown to the user | quantity | mass | - | computed |
| `part.width` | Part width | decimal | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-008 Part prices, packaging and barcodes `[core]`

**Shall:** Seized Schematic shall provide the following properties on part (10 source properties, 10 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.barcode_number` | Barcode content | text | - | - | no |
| `part.barcode_type` | Barcode symbology | text | - | - | no |
| `part.discount` | Discount applied to list price | decimal | - | - | no |
| `part.price_unit` | Quantity that a price refers to | integer | - | - | no |
| `part.purchase_price_packaging_currency_1` | Purchase price per packaging, primary currency | decimal | - | - | no |
| `part.purchase_price_packaging_currency_2` | Purchase price per packaging, secondary currency | decimal | - | - | no |
| `part.purchase_price_price_unit_currency_1` | Purchase price per price unit, primary currency | decimal | - | - | no |
| `part.purchase_price_price_unit_currency_2` | Purchase price per price unit, secondary currency | decimal | - | - | no |
| `part.quantity_unit` | Unit of measure for ordering | text_ml | - | - | no |
| `part.quantity_packaging` | Units contained in one package | decimal | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-009 Part PLC and automation device data `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (89 source properties, 23 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.address_range_siemens_step_7_classic` | Address range text for the classic vendor engineering tool | text | - | - | no |
| `part.address_range_2_siemens_step_7_classic` | Second address range for the classic vendor engineering tool | text | - | - | no |
| `part.bus_coupler_head_station` | Whether the device is a bus coupler or head station | boolean | - | - | no |
| `part.bus_distribution_device` | Whether the device distributes the bus | boolean | - | - | no |
| `part.cpu` | Whether the device is a central processing unit | boolean | - | - | no |
| `part.device_description_file_name` | Device description file for the PLC device | text | - | - | no |
| `part.device_description_index_in_file` | Entry number inside the device description file | text | - | - | no |
| `part.drive_device_type` | Device type of the drive as its configuration software names it | text | - | - | no |
| `part.object_description` | Short description of the PLC object | text | - | - | no |
| `part.plc_card_is_placed_on_head_station` | Whether the card plugs into a head station | boolean | - | - | no |
| `part.plc_device_data_length_inputs` | Input data length of the device | text | - | - | no |
| `part.plc_device_data_length_outputs` | Output data length of the device | text | - | - | no |
| `part.plc_device_template_identifier` | Identifier of the device template | text | - | - | no |
| `part.plc_station_type` | Station kind | text | - | - | no |
| `part.plc_subdevice_n_data_length_inputs` | Input data length of sub-module N | text | - | ×12 (merged) | no |
| `part.plc_subdevice_n_data_length_outputs` | Output data length of sub-module N | text | - | ×12 (merged) | no |
| `part.plc_subdevice_n_device_description_index_in_file` | Entry number of sub-module N in the description file | text | - | ×12 (merged) | no |
| `part.plc_subdevice_n_name` | Name of sub-module N | text | - | ×12 (merged) | no |
| `part.plc_subdevice_n_plc_type_designation` | PLC type designation of sub-module N | text | - | ×12 (merged) | no |
| `part.plc_subdevice_n_position_slot_module` | Slot or module position of sub-module N | text | - | ×12 (merged) | no |
| `part.plc_type_designation` | Type designation as used by the PLC tool | text | - | - | no |
| `part.power_supply` | Whether the PLC device supplies power to others | boolean | - | - | no |
| `part.version` | Version of the PLC device data | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-010 Part extension and miscellaneous data `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (26 source properties, 7 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.api_parts_management_extension_name_of_add_in` | Name of each plug-in contributing data | text | - | 100 | no |
| `part.api_parts_management_extension_value_from_add_in` | Value each plug-in contributed | text | - | 100 | no |
| `part.external_document_n` | Path or link of linked document, slot N | text | - | ×20 (merged) | no |
| `part.number_of_pe_conductors` | Count of protective-earth conductors | integer | - | - | computed |
| `part.unique_part_id` | Internal identifier unique across the database | text | - | - | no |
| `part.user_defined_properties_identifying_name` | Internal name of each user-defined property | text | - | 1000 | no |
| `part.user_defined_properties_value` | Value of each user-defined property | text_ml | - | 1000 | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-011 Technical data: electrical ratings and supply `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (104 source properties, 104 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.active_power` | Active power the device converts in normal operation | quantity | power | - | no |
| `part.active_power_general_power_supply_max` | Highest active power drawn from the general mains supply | quantity | power | - | no |
| `part.active_power_uninterruptible_power_supply_max` | Highest active power drawn from the uninterruptible power supply | quantity | power | - | no |
| `part.active_power_loss` | Active power the device turns into heat | quantity | power | - | no |
| `part.amperage_fuse_on_site` | Rated current of the fuse the customer provides upstream on site | quantity | amperage | - | no |
| `part.apparent_power` | Apparent power at the supply terminals, active and reactive power together | quantity | power | - | no |
| `part.capacitance` | Capacitance between the terminals | quantity | electrical_capacity | - | no |
| `part.capacitive_load` | Highest capacitance that may be connected to the output | quantity | electrical_capacity | - | no |
| `part.characteristic_of_backup_fuse` | Tripping class the upstream fuse must have, such as gG or C | text | - | - | no |
| `part.circuit_type` | Circuit the device is built for or contains, such as star-delta or bridge | text_ml | - | - | no |
| `part.contact_potential` | Voltage that may be present across the open contact | quantity | voltage | - | no |
| `part.current` | Current through the device in normal operation | quantity | amperage | - | no |
| `part.current_carrying_capacity` | Continuous current the part carries without exceeding its temperature limit | quantity | amperage | - | no |
| `part.current_carrying_capacity_per_i_o_signal_max` | Highest continuous current of one input or output signal | quantity | amperage | - | no |
| `part.current_carrying_capacity_resistive_load_dc_max` | Highest direct current the contact carries into a resistive load | quantity | amperage | - | no |
| `part.current_consumption` | Current the device draws from its supply in normal operation | quantity | amperage | - | no |
| `part.current_consumption_max` | Highest current the device draws from its supply | quantity | amperage | - | no |
| `part.duty_cycle` | Time the device may stay switched on within one operating cycle | quantity | time | - | no |
| `part.efficiency` | Share of the input power that is available at the output | quantity | percentage | - | no |
| `part.frequency` | Frequency the device works at | quantity | frequency | - | no |
| `part.frequency_input_voltage` | Frequency of the supply voltage at the input | quantity | frequency | - | no |
| `part.frequency_range` | Span of frequencies the device works in | quantity | frequency | - | no |
| `part.frequency_range_max` | Highest frequency the device works at | quantity | frequency | - | no |
| `part.frequency_range_min` | Lowest frequency the device works at | quantity | frequency | - | no |
| `part.holding_power` | Power a coil needs to stay energised after pull-in | quantity | power | - | no |
| `part.impedance` | AC resistance between the terminals at rated frequency | quantity | electrical_resistance | - | no |
| `part.inrush_current` | Current peak when the device is switched on | quantity | amperage | - | no |
| `part.inrush_current_max` | Highest current peak to expect when the device is switched on | quantity | amperage | - | no |
| `part.inrush_current_min` | Lowest current the source must deliver for the device to switch on | quantity | amperage | - | no |
| `part.max_power_dissipation` | Highest heat loss of the part; the thermal design adds it to its air-conditioning field | quantity | power | - | no |
| `part.motor_nominal_power` | Shaft power of the motor at its rated operating point | quantity | power | - | no |
| `part.nominal_current` | Current the device is designed for | quantity | amperage | - | no |
| `part.nominal_current_consumption` | Current drawn from the supply at the rated operating point | quantity | amperage | - | no |
| `part.nominal_current_max` | Upper end of the rated current range, for example of an adjustable release | quantity | amperage | - | no |
| `part.nominal_current_min` | Lower end of the rated current range, for example of an adjustable release | quantity | amperage | - | no |
| `part.nominal_inductance` | Inductance the choke or coil is designed for | quantity | inductance | - | no |
| `part.nominal_power` | Power the device is designed for | quantity | power | - | no |
| `part.nominal_power_in_k_w_max` | Upper end of the range of rated powers the device suits | quantity | power | - | no |
| `part.nominal_power_in_k_w_min` | Lower end of the range of rated powers the device suits | quantity | power | - | no |
| `part.nominal_power_consumption` | Power drawn from the supply at the rated operating point | quantity | power | - | no |
| `part.nominal_power_requirement` | Power the supply must be able to provide for rated operation | quantity | power | - | no |
| `part.nominal_voltage` | Voltage the part is designed for | quantity | voltage | - | no |
| `part.nominal_voltage_ac_50_hz` | Rated AC voltage at 50 Hz | quantity | voltage | - | no |
| `part.nominal_voltage_ac` | Rated voltage for operation on alternating current | quantity | voltage | - | no |
| `part.nominal_voltage_dc` | Rated voltage for operation on direct current | quantity | voltage | - | no |
| `part.nominal_voltage_load_circuit` | Rated voltage of the switched load circuit, apart from the control circuit | quantity | voltage | - | no |
| `part.number_of_inputs` | Count of inputs | integer | - | - | no |
| `part.number_of_outputs` | Count of outputs | integer | - | - | no |
| `part.number_of_poles` | Count of poles | integer | - | - | no |
| `part.ohmic_resistance` | DC resistance between the terminals | quantity | electrical_resistance | - | no |
| `part.output_voltage` | Voltage the device delivers at its output | quantity | voltage | - | no |
| `part.output_voltage_with_ac` | AC voltage the device delivers at its output | quantity | voltage | - | no |
| `part.output_voltage_adjustable` | Voltage up to which the output can be set | quantity | voltage | - | no |
| `part.overcurrent_protection_device_fuse` | Rated current of the fuse that protects the device | quantity | amperage | - | no |
| `part.overcurrent_protection_device_fuse_max` | Highest rated current allowed for the upstream fuse | quantity | amperage | - | no |
| `part.overcurrent_protection_device_fuse_v_wiring_max` | Highest upstream fuse rating when the conductors loop through the terminals (V-wiring) | quantity | amperage | - | no |
| `part.overcurrent_protection_device_fuse_stub_wiring_max` | Highest upstream fuse rating when the device is connected by a stub | quantity | amperage | - | no |
| `part.overload_capability_overcurrent` | Current above the rated current the device withstands for a short time | quantity | amperage | - | no |
| `part.power_circuit_breaker_test_available` | Whether, and how, the circuit breaker can be tested while installed | text_ml | - | - | no |
| `part.power_consumption` | Power the device draws from its supply in normal operation | quantity | power | - | no |
| `part.power_consumption_max` | Highest power the device draws from its supply | quantity | power | - | no |
| `part.power_dissipation_per_pole_current_dependent` | Heat loss of one pole at rated current; it grows with the square of the current | quantity | power | - | no |
| `part.power_dissipation_static_current_independent` | Heat loss that occurs whenever the device is energised, whatever the load | quantity | power | - | no |
| `part.power_factor_cos_phi` | Ratio of active to apparent power at the rated operating point | decimal | - | - | no |
| `part.power_requirement_max` | Highest power the supply has to provide | quantity | power | - | no |
| `part.power_requirement_min` | Lowest power the supply has to provide for the device to work | quantity | power | - | no |
| `part.power_supply_voltage` | Whether the PLC device supplies power to others | quantity | voltage | - | no |
| `part.power_supply_available_internal` | The device has a power supply of its own built in | boolean | - | - | no |
| `part.power_supply_required_external` | The device needs a separate power supply unit | boolean | - | - | no |
| `part.power_supply_type` | Kind of supply the device needs, such as 24 V DC or mains | text_ml | - | - | no |
| `part.rated_apparent_power` | Apparent power the transformer or supply unit is designed for | quantity | power | - | no |
| `part.rated_breaking_capacity_ac` | Highest alternating current the switching device can interrupt | quantity | amperage | - | no |
| `part.rated_breaking_capacity_dc` | Highest direct current the switching device can interrupt | quantity | amperage | - | no |
| `part.rated_current_ln_for_power_dissipation_specification` | Rated current (In) the stated power dissipation refers to | quantity | amperage | - | no |
| `part.rated_ultimate_short_circuit_breaking_capacity_icu` | Short-circuit current (Icu) the breaker interrupts once; it may need replacing afterwards | quantity | amperage | - | no |
| `part.rated_ultimate_short_circuit_making_capacity_icm` | Peak short-circuit current (Icm) the breaker can be closed onto | quantity | amperage | - | no |
| `part.service_short_circuit_breaking_capacity_ics_as_pct_of_icu` | Service breaking capacity (Ics) as a share of the ultimate breaking capacity (Icu) | quantity | percentage | - | no |
| `part.service_short_circuit_breaking_capacity_ics` | Short-circuit current (Ics) the breaker interrupts repeatedly and stays in service | quantity | amperage | - | no |
| `part.shock_load` | Current surge the device withstands without damage | quantity | amperage | - | no |
| `part.short_circuit_proof` | The output or conductor withstands a short circuit without damage | boolean | - | - | no |
| `part.start_up_time` | Time from switching on until the device is ready | quantity | time | - | no |
| `part.starting_current_max` | Highest current of the motor or device while it starts | quantity | amperage | - | no |
| `part.supply_voltage` | Voltage the device has to be supplied with | quantity | voltage | - | no |
| `part.supply_voltage_ac_50_hz` | Supply voltage for operation on 50 Hz mains | quantity | voltage | - | no |
| `part.supply_voltage_ac_50_hz_max` | Highest supply voltage allowed on 50 Hz mains | quantity | voltage | - | no |
| `part.supply_voltage_ac_50_hz_min` | Lowest supply voltage allowed on 50 Hz mains | quantity | voltage | - | no |
| `part.supply_voltage_ac_60_hz` | Supply voltage for operation on 60 Hz mains | quantity | voltage | - | no |
| `part.supply_voltage_ac_60_hz_max` | Highest supply voltage allowed on 60 Hz mains | quantity | voltage | - | no |
| `part.supply_voltage_ac_60_hz_min` | Lowest supply voltage allowed on 60 Hz mains | quantity | voltage | - | no |
| `part.supply_voltage_dc` | Supply voltage for operation on direct current | quantity | voltage | - | no |
| `part.supply_voltage_dc_max` | Highest supply voltage allowed on direct current | quantity | voltage | - | no |
| `part.supply_voltage_dc_min` | Lowest supply voltage allowed on direct current | quantity | voltage | - | no |
| `part.supply_voltage_adjustable` | Supply voltage up to which the device can be set | quantity | voltage | - | no |
| `part.supply_voltage_range` | Span of supply voltages the device tolerates | quantity | voltage | - | no |
| `part.supply_voltage_max` | Highest supply voltage allowed | quantity | voltage | - | no |
| `part.supply_voltage_min` | Lowest supply voltage at which the device still works | quantity | voltage | - | no |
| `part.switch_on_time` | Time between the control command and the closed contact or active output | quantity | time | - | no |
| `part.switching_capacity` | Highest load the contact may switch | quantity | power | - | no |
| `part.switching_capacity_power` | Power the contact switches at its rated voltage | quantity | power | - | no |
| `part.switching_current_resistive_load` | Highest current the contact switches into a resistive load | quantity | amperage | - | no |
| `part.test_voltage` | Voltage applied in the insulation test | quantity | voltage | - | no |
| `part.voltage` | Voltage at the device in normal operation | quantity | voltage | - | no |
| `part.voltage_load_resistive_load_dc_max` | Highest DC voltage the contact may switch into a resistive load | quantity | voltage | - | no |
| `part.voltage_type` | Kind of voltage: AC, DC or both | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-012 Technical data: fluid power, process, mechanical and measuring data `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (218 source properties, 218 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.active_power_emergency_power_system_max` | Highest active power drawn from the emergency power system | quantity | power | - | no |
| `part.actual_power_hydraulic` | Hydraulic power the drive delivers in the application | quantity | power | - | no |
| `part.actual_power_hydraulic_max` | Highest hydraulic power delivered in the application | quantity | power | - | no |
| `part.actual_power_hydraulic_min` | Lowest hydraulic power delivered in the application | quantity | power | - | no |
| `part.actual_power_pneumatic` | Pneumatic power the drive delivers in the application | quantity | power | - | no |
| `part.actual_power_pneumatic_max` | Highest pneumatic power delivered in the application | quantity | power | - | no |
| `part.actual_power_pneumatic_min` | Lowest pneumatic power delivered in the application | quantity | power | - | no |
| `part.actual_total_flow_rate` | Total flow through the device in the application | quantity | flow_rate | - | no |
| `part.actual_total_flow_rate_max` | Highest total flow in the application | quantity | flow_rate | - | no |
| `part.actual_total_flow_rate_min` | Lowest total flow in the application | quantity | flow_rate | - | no |
| `part.actual_volume_flow_accuracy` | Deviation to expect when the volume flow is measured | quantity | flow_rate | - | no |
| `part.bolt_thread_dimension_metric` | Metric thread size of the fixing bolts: 8 stands for M8 | integer | - | - | no |
| `part.cable_torsional_shear_stress` | Shear stress the cable withstands when it is twisted | quantity | pressure | - | no |
| `part.closing_pressure` | Pressure at which the valve closes | quantity | pressure | - | no |
| `part.coil_voltage` | Rated voltage of the solenoid coil | quantity | voltage | - | no |
| `part.control_characteristic` | How the output follows the setpoint, such as linear or equal percentage | integer | - | - | no |
| `part.control_flow_rate` | Flow the pilot stage needs | quantity | flow_rate | - | no |
| `part.control_range` | Span over which the controlled value can be set, as a number in the unit of the data sheet | decimal | - | - | no |
| `part.control_signal_type` | Signal the device is controlled with, such as 4 to 20 mA or a fieldbus | text_ml | - | - | no |
| `part.copper_weight` | Copper contained in the part, in kg per km for cables | quantity | - | - | no |
| `part.delivery_length` | Length the material is supplied in | decimal | - | - | no |
| `part.density` | Mass per volume of the medium or material | quantity | mass_per_volume | - | no |
| `part.design_temperature` | Temperature the strength calculation is based on | quantity | temperature | - | no |
| `part.designation_of_the_measurement_method` | Method the value is measured by, such as Coriolis or ultrasonic | text_ml | - | - | no |
| `part.drive_torque` | Torque needed at the input shaft | quantity | work_torque | - | no |
| `part.drive_torque_specified_max` | Highest torque the drive has to deliver by specification | quantity | work_torque | - | no |
| `part.drive_torque_specified_min` | Lowest torque the drive has to deliver by specification | quantity | work_torque | - | no |
| `part.dynamic_viscosity_range_end_value` | Upper end of the viscosities of the medium the device handles | quantity | dynamic_viscosity | - | no |
| `part.dynamic_viscosity_range_start_value` | Lower end of the viscosities of the medium the device handles | quantity | dynamic_viscosity | - | no |
| `part.dynamic_viscosity_accuracy` | Deviation to expect when the dynamic viscosity is measured | quantity | dynamic_viscosity | - | no |
| `part.effective_delivery_amount` | Units actually delivered per cycle, after losses | quantity | quantity | - | no |
| `part.electronic_control_available` | Whether, and how, the device can be controlled electronically | text_ml | - | - | no |
| `part.emergency_control_function` | What the valve does when power or signal fails | text_ml | - | - | no |
| `part.emergency_control_function_closed` | Equipment that closes the valve when power or signal fails | text_ml | - | - | no |
| `part.emergency_control_function_open` | Equipment that opens the valve when power or signal fails | text_ml | - | - | no |
| `part.fill_capacity` | Volume of medium the container can hold | quantity | volume | - | no |
| `part.fill_volume` | Volume of medium the device is filled with for operation | quantity | volume | - | no |
| `part.final_pressure_max` | Highest pressure the compressor or pump reaches at its outlet | quantity | pressure | - | no |
| `part.final_pressure_min` | Lowest pressure at the outlet of the compressor or pump | quantity | pressure | - | no |
| `part.final_pressure_preset` | Outlet pressure set at the factory | quantity | pressure | - | no |
| `part.flow` | Flow coefficient or flow through the valve, as a number in the unit of the data sheet | decimal | - | - | no |
| `part.flow_direction_operating_flow_direction` | Direction the medium may flow through the device | text_ml | - | - | no |
| `part.flow_rate` | Volume of medium passing through per time | quantity | flow_rate | - | no |
| `part.flow_rate_flow_rate` | Volume flow through the fully opened device | quantity | flow_rate | - | no |
| `part.flow_rate_free_blowing` | Volume flow with the outlet open to the atmosphere | quantity | flow_rate | - | no |
| `part.flow_rate_m3_h_max` | Highest volume flow, stated in m³/h on the data sheet | quantity | flow_rate | - | no |
| `part.flow_rate_operating_standard_volume_flow` | Volume flow converted to standard temperature and pressure | quantity | flow_rate | - | no |
| `part.frequency_signal_processing` | Frequency at which measured signals are processed | quantity | frequency | - | no |
| `part.frequency_signal_processing_set` | Processing frequency the device is set to | quantity | frequency | - | no |
| `part.grade_of_filtration` | Size of the smallest particles the filter holds back | quantity | length | - | no |
| `part.hydraulic_efficiency` | Share of the shaft power that reaches the fluid | quantity | percentage | - | no |
| `part.hydraulic_power` | Power carried by the fluid: pressure times flow | quantity | power | - | no |
| `part.inductance_per_length` | Inductance of the cable per unit of length | quantity | inductance_per_length | - | no |
| `part.inlet_flow_rate` | Volume flow at the inlet | quantity | flow_rate | - | no |
| `part.inner_diameter` | Clear diameter of the pipe, hose or bore | quantity | length | - | no |
| `part.intake_capacity` | Volume per time the pump or compressor can draw in | quantity | flow_rate | - | no |
| `part.intake_flow_rate_max` | Highest volume flow drawn in | quantity | flow_rate | - | no |
| `part.intake_flow_rate_min` | Lowest volume flow drawn in | quantity | flow_rate | - | no |
| `part.intake_pressure` | Pressure at the suction side | quantity | pressure | - | no |
| `part.intake_pressure_max` | Highest pressure allowed at the suction side | quantity | pressure | - | no |
| `part.intake_pressure_min` | Lowest pressure at the suction side without cavitation | quantity | pressure | - | no |
| `part.intake_temperature` | Temperature of the medium at the suction side | quantity | temperature | - | no |
| `part.intake_volume` | Volume drawn in per time under intake conditions | quantity | flow_rate | - | no |
| `part.length_prefabricated` | Length of the ready-made cable or hose | decimal | - | - | no |
| `part.length_of_stroke` | Distance the piston or valve stem travels | quantity | length | - | no |
| `part.length_max` | Longest length the part is available in or adjustable to | quantity | length | - | no |
| `part.length_min` | Shortest length the part is available in or adjustable to | quantity | length | - | no |
| `part.manual_control_devices` | Levers, buttons or handwheels for operating by hand | text_ml | - | - | no |
| `part.mass` | Mass of the part without packaging | quantity | mass | - | no |
| `part.mass_flow` | Mass of medium passing through per time | quantity | mass_flow | - | no |
| `part.mass_moment_of_inertia_of_the_load` | Moment of inertia of the load the drive accelerates | quantity | inertia_moment | - | no |
| `part.material` | Material the part is made of, in words | text_ml | - | - | no |
| `part.material_selection_list` | Material chosen from the list; it sets how the part is drawn in 3D | integer | - | - | no |
| `part.material_thickness` | Thickness of the sheet or wall | quantity | length | - | no |
| `part.max_working_pressure` | Highest pressure allowed in continuous operation, as a number in the unit of the data sheet | decimal | - | - | no |
| `part.measurand` | Quantity the device measures, such as pressure or level | text_ml | - | - | no |
| `part.measurement_accuracy` | Accuracy class or tolerance of the measurement | text_ml | - | - | no |
| `part.measuring_range` | Span of values the device can measure, as a number | quantity | - | - | no |
| `part.measuring_range_scale_length` | Length of the scale or display | quantity | - | - | no |
| `part.measuring_range_max` | Upper end of the measuring range as a share of full scale | quantity | percentage | - | no |
| `part.measuring_range_min` | Lower end of the measuring range as a share of full scale | quantity | percentage | - | no |
| `part.measuring_range_actual_volume_flow` | Volume flow up to which the device measures, at operating conditions | quantity | flow_rate | - | no |
| `part.measuring_range_concentration_measurement` | Concentration up to which the device measures | quantity | percentage | - | no |
| `part.measuring_range_density` | Density up to which the device measures | quantity | mass_per_volume | - | no |
| `part.measuring_range_dynamic_viscosity` | Dynamic viscosity up to which the device measures | quantity | dynamic_viscosity | - | no |
| `part.measuring_range_humidity_in_pct_r_h` | Relative humidity up to which the device measures | quantity | relative_humidity | - | no |
| `part.measuring_range_level` | Fill level up to which the device measures | quantity | - | - | no |
| `part.measuring_range_lower_limit` | Lowest value that is measured with the stated accuracy | quantity | percentage | - | no |
| `part.measuring_range_mass_flow` | Mass flow up to which the device measures | quantity | mass_flow | - | no |
| `part.measuring_range_normalized_volume_flow` | Volume flow up to which the device measures, at standard conditions | quantity | flow_rate | - | no |
| `part.measuring_range_pressure` | Pressure up to which the device measures | quantity | pressure | - | no |
| `part.measuring_range_quantity` | Number of pieces or pulses up to which the device counts | quantity | - | - | no |
| `part.measuring_range_ratio_measurement` | Ratio between two flows up to which the device measures | quantity | percentage | - | no |
| `part.measuring_range_switching_distance` | Distance at which the proximity sensor detects its target | quantity | length | - | no |
| `part.measuring_range_temperature` | Temperature up to which the device measures | quantity | temperature | - | no |
| `part.measuring_range_upper_limit` | Highest value that is measured with the stated accuracy | quantity | percentage | - | no |
| `part.measuring_range_volume_measurement` | Volume per time up to which the device totals | quantity | flow_rate | - | no |
| `part.measuring_range_weight` | Weight up to which the device weighs | quantity | mass | - | no |
| `part.nominal_drive_torque` | Input torque at the rated operating point | quantity | work_torque | - | no |
| `part.nominal_flow_rate` | Flow the device is designed for | quantity | flow_rate | - | no |
| `part.nominal_flow_rate_compressed_air` | Compressed air flow the device is designed for | quantity | flow_rate | - | no |
| `part.nominal_flow_rate_intake_side` | Flow at the suction side at the rated operating point | quantity | flow_rate | - | no |
| `part.nominal_intake_pressure` | Suction pressure the pump or compressor is designed for | quantity | pressure | - | no |
| `part.nominal_output_torque` | Torque at the output shaft at the rated operating point | quantity | work_torque | - | no |
| `part.nominal_power_hydraulic` | Hydraulic power the device is designed for | quantity | power | - | no |
| `part.nominal_power_pneumatic` | Pneumatic power the device is designed for | quantity | power | - | no |
| `part.nominal_pressure` | Pressure the device is designed for | quantity | pressure | - | no |
| `part.nominal_pressure_level` | Pressure rating by standard, such as PN 16 | text | - | - | no |
| `part.nominal_pressure_series` | Number of the pressure series: 16 stands for PN 16 | quantity | - | - | no |
| `part.nominal_rotation_speed` | Rotation speed at the rated operating point | quantity | rated_speed | - | no |
| `part.nominal_size` | Nominal size by standard, such as DN 50 or size 6 | text | - | - | no |
| `part.nominal_size_diameter` | Nominal bore of the pipe connection | quantity | length | - | no |
| `part.nominal_total_flow_rate` | Total flow the device is designed for | quantity | flow_rate | - | no |
| `part.nominal_voltage_control_circuit` | Rated voltage of the control circuit of the valve or drive | quantity | voltage | - | no |
| `part.number_of_auxiliary_powers_specifically_pneumatic` | Count of auxiliary powers (specifically pneumatic) | integer | - | - | no |
| `part.number_of_pneumatic_ports` | Count of pneumatic ports | integer | - | - | no |
| `part.number_of_pneumatic_ports_control_ports` | Count of pneumatic ports (control ports) | integer | - | - | no |
| `part.number_of_pneumatic_ports_exhaust` | Count of pneumatic ports (exhaust) | integer | - | - | no |
| `part.number_of_pneumatic_ports_inputs` | Count of pneumatic ports (inputs) | integer | - | - | no |
| `part.number_of_pneumatic_ports_outputs` | Count of pneumatic ports (outputs) | integer | - | - | no |
| `part.opening_pressure` | Pressure at which the valve opens | quantity | pressure | - | no |
| `part.operating_area` | Working range or field of use the manufacturer states | text_ml | - | - | no |
| `part.operating_location` | Where the device may be used, such as indoors or in the hazardous area | text_ml | - | - | no |
| `part.operating_mode` | How the device works, such as continuous or intermittent duty | text_ml | - | - | no |
| `part.operating_temperature` | Temperature at which the device normally works | quantity | temperature | - | no |
| `part.operating_temperature_max` | Highest temperature at which the device may be operated | quantity | temperature | - | no |
| `part.operating_temperature_min` | Lowest temperature at which the device may be operated | quantity | temperature | - | no |
| `part.operating_voltage_ac_50_hz_max` | Highest operating voltage on 50 Hz mains | quantity | voltage | - | no |
| `part.operating_voltage_ac_50_hz_min` | Lowest operating voltage on 50 Hz mains | quantity | voltage | - | no |
| `part.operating_voltage_ac_60_hz_max` | Highest operating voltage on 60 Hz mains | quantity | voltage | - | no |
| `part.operating_voltage_ac_60_hz_min` | Lowest operating voltage on 60 Hz mains | quantity | voltage | - | no |
| `part.operating_voltage_dc_max` | Highest operating voltage on direct current | quantity | voltage | - | no |
| `part.operating_voltage_dc_min` | Lowest operating voltage on direct current | quantity | voltage | - | no |
| `part.output_speed_max` | Highest rotation speed at the output shaft | quantity | rated_speed | - | no |
| `part.output_speed_min` | Lowest rotation speed at the output shaft | quantity | rated_speed | - | no |
| `part.outside_diameter` | Outer diameter of the pipe, hose or shaft | quantity | length | - | no |
| `part.permissible_surface_temperature_with_open_not_stationary_lines_max` | Highest surface temperature allowed for lines that move freely | quantity | temperature | - | no |
| `part.permissible_surface_temperature_with_stationary_lines_max` | Highest surface temperature allowed for lines that are fixed | quantity | temperature | - | no |
| `part.pilot_pressure_max` | Highest pilot pressure allowed | quantity | pressure | - | no |
| `part.pilot_pressure_min` | Lowest pilot pressure that operates the valve | quantity | pressure | - | no |
| `part.pipe_class` | Pipe class the part belongs to; parts are offered by it for a pipeline | text | - | - | no |
| `part.pneumatically_operated` | Whether, and how, the device is operated by compressed air | text_ml | - | - | no |
| `part.power_control` | How the power is controlled, such as by throttle or variable displacement | text_ml | - | - | no |
| `part.pressure_level` | Pressure rating of the housing | quantity | pressure | - | no |
| `part.pressure_level_of_secondary_housing` | Pressure rating of the second, surrounding housing | quantity | pressure | - | no |
| `part.pressure_range` | Span of pressures the device can be set to, as a number in the unit of the data sheet | quantity | - | - | no |
| `part.process_pressure_absolute_pressure_max` | Highest process pressure, measured against vacuum | quantity | pressure | - | no |
| `part.process_pressure_overpressure_max` | Highest process pressure, measured against the atmosphere | quantity | pressure | - | no |
| `part.purity_class_of_the_control_oil` | Cleanliness the control oil must have, such as ISO 4406 18/16/13 | text_ml | - | - | no |
| `part.purity_class_of_the_pressurized_fluid` | Cleanliness the working fluid must have, such as ISO 4406 20/18/15 | text_ml | - | - | no |
| `part.reception_volume` | Volume the vessel can take up | quantity | volume | - | no |
| `part.remote_control_function` | Functions that can be operated remotely | text_ml | - | - | no |
| `part.retention_volume` | Volume the tray or bund retains when something leaks | quantity | volume | - | no |
| `part.rotation_speed_max` | Highest rotation speed allowed | quantity | rated_speed | - | no |
| `part.rotation_speed_min` | Lowest rotation speed for steady running | quantity | rated_speed | - | no |
| `part.sealing` | How the device is sealed | text_ml | - | - | no |
| `part.sealing_material` | Material of the seals, such as NBR or FKM | text_ml | - | - | no |
| `part.setpoint` | Value the controller or switch is set to | quantity | - | - | no |
| `part.switching_frequency` | Switching operations allowed per time | quantity | frequency | - | no |
| `part.target_power_hydraulic` | Hydraulic power the design calls for | quantity | power | - | no |
| `part.target_power_hydraulic_max` | Highest hydraulic power the design calls for | quantity | power | - | no |
| `part.target_power_hydraulic_min` | Lowest hydraulic power the design calls for | quantity | power | - | no |
| `part.target_power_pneumatic` | Pneumatic power the design calls for | quantity | power | - | no |
| `part.target_power_pneumatic_max` | Highest pneumatic power the design calls for | quantity | power | - | no |
| `part.target_power_pneumatic_min` | Lowest pneumatic power the design calls for | quantity | power | - | no |
| `part.target_total_flow_rate` | Total flow the design calls for | quantity | flow_rate | - | no |
| `part.target_total_flow_rate_max` | Highest total flow the design calls for | quantity | flow_rate | - | no |
| `part.target_total_flow_rate_min` | Lowest total flow the design calls for | quantity | flow_rate | - | no |
| `part.temperature_medium_max` | Highest temperature of the medium in operation | quantity | temperature | - | no |
| `part.temperature_medium_min` | Lowest temperature of the medium in operation | quantity | temperature | - | no |
| `part.temperature_coefficient` | Change of electrical resistance per kelvin; the busbar heat loss is calculated with it | text | - | - | no |
| `part.temperature_range_medium_max` | Upper end of the medium temperatures the device allows | quantity | temperature | - | no |
| `part.temperature_range_medium_min` | Lower end of the medium temperatures the device allows | quantity | temperature | - | no |
| `part.temperature_max` | Highest temperature the part withstands | quantity | temperature | - | no |
| `part.temperature_min` | Lowest temperature the part withstands | quantity | temperature | - | no |
| `part.thread` | Thread by its standard designation, such as G 1/4 or M12x1 | text | - | - | no |
| `part.thread_dimension` | Outer diameter of the thread | quantity | length | - | no |
| `part.thread_dimension_fitting` | Outer diameter of the thread on the fitting | quantity | length | - | no |
| `part.thread_size_metric` | Outer diameter of the metric thread | quantity | length | - | no |
| `part.throughput` | Volume the device passes per time at full opening | quantity | flow_rate | - | no |
| `part.tightening_torque` | Torque the screws are tightened with | quantity | work_torque | - | no |
| `part.tightening_torque_max` | Highest torque the screws may be tightened with | quantity | work_torque | - | no |
| `part.tightening_torque_min` | Lowest torque for a safe screw connection | quantity | work_torque | - | no |
| `part.torque` | Torque at the shaft in normal operation | quantity | work_torque | - | no |
| `part.torque_at_max_rotation_speed` | Torque still available at the highest rotation speed | quantity | work_torque | - | no |
| `part.torque_at_min_rotation_speed` | Torque available at the lowest rotation speed | quantity | work_torque | - | no |
| `part.torque_max` | Highest torque the shaft may transmit | quantity | work_torque | - | no |
| `part.total_flow_rate` | Sum of the flows of all outlets | quantity | flow_rate | - | no |
| `part.total_pressure_difference_max` | Highest pressure difference between inlet and outlet | quantity | pressure | - | no |
| `part.total_pressure_difference_min` | Lowest pressure difference between inlet and outlet at which the device works | quantity | pressure | - | no |
| `part.total_weight_part` | Weight of the part with everything fitted to it | quantity | mass | - | no |
| `part.transport_capacity` | Volume the pump or fan moves per time | quantity | flow_rate | - | no |
| `part.transport_capacity_of_the_operating_fluid` | Volume of operating fluid the pump moves per time | quantity | flow_rate | - | no |
| `part.transport_volume` | Volume moved per time at the rated operating point | quantity | flow_rate | - | no |
| `part.travel_speed` | Speed of the moving part along its axis | quantity | speed | - | no |
| `part.travel_speed_max` | Highest speed of the moving part along its axis | quantity | speed | - | no |
| `part.type_of_construction_dynamic_seal` | Design of the seal between moving parts, such as a lip seal | text_ml | - | - | no |
| `part.type_of_construction_measuring_transducer` | Design of the measuring transducer | text_ml | - | - | no |
| `part.type_of_construction_sensor` | Design of the sensor, such as cylindrical M18 | text_ml | - | - | no |
| `part.type_of_construction_static_seal` | Design of the seal between fixed parts, such as an O-ring | text_ml | - | - | no |
| `part.type_of_control` | How the device is operated, such as by solenoid, pilot or hand | text_ml | - | - | no |
| `part.type_of_control_command_transmission` | How control commands reach the device, such as hard-wired or by fieldbus | text_ml | - | - | no |
| `part.type_of_control_technology` | Technology of the control, such as relay, PLC or pneumatic | text_ml | - | - | no |
| `part.type_of_flow` | Whether the medium flows in a laminar, turbulent or pulsating way | text_ml | - | - | no |
| `part.type_of_seal_ex` | Seal required for use in explosive atmospheres | text_ml | - | - | no |
| `part.type_of_sealing` | Sealing principle, such as soft or metal seated | text_ml | - | - | no |
| `part.type_of_sensor` | Sensing principle, such as inductive or capacitive | text_ml | - | - | no |
| `part.viscosity` | Dynamic viscosity of the medium | quantity | dynamic_viscosity | - | no |
| `part.viscosity_class_acc_to_din_51519` | ISO viscosity class (VG) of the oil according to DIN 51519 | quantity | - | - | no |
| `part.viscosity_index_acc_to_din_iso_2909` | How little the viscosity changes with temperature, according to DIN ISO 2909 | quantity | - | - | no |
| `part.volume` | Volume the part encloses | quantity | volume | - | no |
| `part.volume_capacity` | Usable volume of the tank or accumulator | quantity | volume | - | no |
| `part.wall_thickness` | Thickness of the pipe or housing wall | decimal | - | - | no |
| `part.weight_in_kg_1000_m` | Weight of the cable per length, stated in kg per 1000 m on the data sheet | quantity | mass_per_length | - | no |
| `part.weight_individual_packaging` | Weight of one piece with its own packaging | quantity | mass | - | no |
| `part.weight_packaging` | Weight of the packaging alone | quantity | mass | - | no |
| `part.weight_part` | Weight of the part without packaging | quantity | mass | - | no |
| `part.weight_length` | Weight per unit of length, for profiles and cables | quantity | mass_per_length | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-013 Technical data: cables, conductors, plugs and terminals `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (111 source properties, 111 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.cable_conduit_designation_in_graphic` | Name of the cable or conduit as printed beside its symbol | text_ml | - | - | no |
| `part.cable_assignment_diagram_form` | Form used for the assignment diagram of this cable | text | - | - | no |
| `part.cable_data` | Further data of the cable that has no property of its own | text_ml | - | - | no |
| `part.cable_diameter` | Diameter of the cable over its jacket | quantity | length | - | no |
| `part.cable_entry_available` | Whether, and which, cable entries the housing has | text_ml | - | - | no |
| `part.cable_entry_into_device` | Side or way the cable enters the device | text_ml | - | - | no |
| `part.cable_jacket_color` | Color of the cable jacket | text_ml | - | - | no |
| `part.cable_length_max` | Longest cable that may be connected | quantity | length | - | no |
| `part.cable_length_routed` | Length of the cable once it is routed | quantity | length | - | no |
| `part.cable_outer_diameter` | Outer diameter of the cable; routing and gland selection use it | quantity | length | - | no |
| `part.cable_outer_diameter_max` | Largest outer diameter within the manufacturing tolerance | quantity | length | - | no |
| `part.cable_outer_diameter_min` | Smallest outer diameter within the manufacturing tolerance | quantity | length | - | no |
| `part.cable_reel` | Reel the cable is supplied on | text_ml | - | - | no |
| `part.cable_reel_available` | Whether, and which, cable reel belongs to the device | text_ml | - | - | no |
| `part.cable_type_type_designation` | Type designation of the cable by standard, such as H07RN-F | text | - | - | no |
| `part.cable_cross_section` | Cross-section of one conductor of the cable | quantity | area | - | no |
| `part.cable_drag_chain_suitable` | The cable may be used in a drag chain | boolean | - | - | no |
| `part.cable_drag_chain_suitability_of_the_fixed_cable_version` | The version meant for fixed installation may also be used in a drag chain | boolean | - | - | no |
| `part.cable_torsion_angle` | Angle the cable may be twisted by per metre | quantity | angle | - | no |
| `part.cable_torsion_protected` | The cable is protected against twisting | boolean | - | - | no |
| `part.cable_torsion_resistant` | The cable withstands repeated twisting, as on a robot arm | boolean | - | - | no |
| `part.cable_voltage_level` | Voltage level of the cable, such as low or medium voltage | text_ml | - | - | no |
| `part.cables_included` | Cables supplied with the device | text_ml | - | - | no |
| `part.conductor_class` | Fineness of the strands by IEC 60228: 1 is solid, 5 is fine-stranded, 6 is extra fine | integer | - | - | no |
| `part.conductor_cross_section` | Cross-section of the conductor | quantity | area | - | no |
| `part.conductor_cross_section_awg` | Conductor size as an American wire gauge | text | - | - | no |
| `part.conductor_cross_section_awg_max` | Thickest conductor that fits, as an American wire gauge | text | - | - | no |
| `part.conductor_cross_section_max` | Largest conductor cross-section that fits | quantity | area | - | no |
| `part.conductor_cross_section_min` | Smallest conductor cross-section that is held safely | quantity | area | - | no |
| `part.conductor_design_cable` | How the conductors are built, such as solid or stranded | text_ml | - | - | no |
| `part.conductor_end_sleeve_flag_marker_exists` | The end sleeve carries a flag for a marking | boolean | - | - | no |
| `part.conductor_end_sleeve_sleeve_length` | Length of the metal sleeve that is crimped | quantity | length | - | no |
| `part.conductor_end_sleeve_suitable_for_short_circuit_proof_conductors` | The end sleeve fits the thicker insulation of short-circuit-proof conductors | boolean | - | - | no |
| `part.conductor_end_sleeve_total_length` | Length of the end sleeve with its plastic collar | quantity | - | - | no |
| `part.connectable_cable_type` | Cable types that may be connected | text_ml | - | - | no |
| `part.connecting_cable_application_area` | Where the connecting cable may be used | text_ml | - | - | no |
| `part.connecting_cable_color` | Color of the connecting cable | text_ml | - | - | no |
| `part.connecting_cable_length` | Length of the connecting cable supplied with the device | quantity | length | - | no |
| `part.connection_cable_cross_section` | Conductor cross-section of the connecting cable | quantity | area | - | no |
| `part.connection_dimension_source` | Size of the connection at the source end, such as a bolt diameter | quantity | - | - | no |
| `part.connection_dimension_target` | Size of the connection at the target end, such as a bolt diameter | quantity | - | - | no |
| `part.connection_point` | Designation of the connection point the data applies to | text | - | - | no |
| `part.connection_point_cross_section` | Cross-section the connection point is made for | quantity | - | - | no |
| `part.connection_point_type` | Kind of connection point, such as screw, spring or push-in | text_ml | - | - | no |
| `part.connection_type` | How conductors are connected, such as screwed or soldered | text | - | - | no |
| `part.connection_cross_section_diameter` | Cross-section of a wire or diameter of a tube, as assigned to connections with this part | quantity | length | - | no |
| `part.connection_unit_for_connection_cross_section_diameter` | Unit of the cross-section or diameter assigned to connections | integer | - | - | no |
| `part.crimp_contact_contact_type` | Kind of crimp contact: pin or socket | integer | - | - | no |
| `part.crimp_contact_contact_version` | Version of the crimp contact, such as turned or stamped | integer | - | - | no |
| `part.crimp_contact_diameter_plug` | Diameter of the contact at the mating side | quantity | - | - | no |
| `part.current_carrying_capacity_per_connection_socket_max` | Highest continuous current of one socket contact | quantity | amperage | - | no |
| `part.designed_as_outdoor_cable` | Whether, and how, the cable is made for outdoor use | text_ml | - | - | no |
| `part.diameter_cable_entry` | Clear diameter of the cable entry | quantity | length | - | no |
| `part.disconnection_characteristic` | Tripping characteristic of the disconnecting device | text | - | - | no |
| `part.fluid_process_engineering_wall_thickness_of_the_connection` | Wall thickness of the pipe connection | quantity | length | - | no |
| `part.fuse_type_tripping_characteristic` | Tripping characteristic of the fuse, such as gG or aM | text | - | - | no |
| `part.jacket_cable_stripping_length` | Length the jacket is removed at the cable end | quantity | length | - | no |
| `part.load_capacity_of_the_cable` | Continuous current each conductor of the cable carries | quantity | amperage | - | no |
| `part.material_of_the_cable_jacket` | Material of the jacket, such as PVC or PUR | text_ml | - | - | no |
| `part.material_of_the_inner_conductor` | Material of the inner conductor, such as copper | text_ml | - | - | no |
| `part.measuring_transducer_line_connection_cable_pipe` | How the line to the measuring transducer is connected | text_ml | - | - | no |
| `part.min_bending_radius` | Smallest radius the cable or hose may be bent to; routing checks it | quantity | length | - | no |
| `part.no_of_connections_and_cross_section_diameter` | Number of conductors with their cross-section, as in 4G1.5 | quantity | - | - | no |
| `part.nominal_size_connection_size` | Nominal size of the connection | quantity | - | - | no |
| `part.number_of_connectable_valves` | Count of connectable valves | integer | - | - | no |
| `part.number_of_connections` | Count of connections | text | - | - | no |
| `part.number_of_process_connections_points` | Count of process connections points | integer | - | - | no |
| `part.operating_area_cable` | Where the cable may be used, such as in dry rooms | text_ml | - | - | no |
| `part.permissible_cable_outer_temperature_fixed_installation_max` | Highest temperature at the jacket when the cable is fixed | quantity | temperature | - | no |
| `part.permissible_cable_outer_temperature_when_moving_max` | Highest temperature at the jacket when the cable moves | quantity | temperature | - | no |
| `part.permitted_bending_radius_moving_application_free_movement_min` | Smallest bending radius when the cable moves freely | quantity | length | - | no |
| `part.permitted_bending_radius_moving_application_with_forced_guidance_min` | Smallest bending radius when the cable is guided over rollers or in a drag chain | quantity | length | - | no |
| `part.permitted_bending_radius_stationary_application_permanent_installation_min` | Smallest bending radius when the cable is fixed | quantity | length | - | no |
| `part.plug_type` | Type of the plug, such as M12 or RJ45 | text_ml | - | - | no |
| `part.plug_in_connector_connection_1` | Plug-in connector at the first end of the cable | text_ml | - | - | no |
| `part.plug_in_connector_connection_2` | Plug-in connector at the second end of the cable | text_ml | - | - | no |
| `part.plug_in_connector_design` | Design of the plug-in connector, straight or angled | text_ml | - | - | no |
| `part.plug_in_connector_housing_connection_1` | Housing of the connector at the first end | text_ml | - | - | no |
| `part.plug_in_connector_housing_connection_2` | Housing of the connector at the second end | text_ml | - | - | no |
| `part.plugs_clearance` | Shortest distance through air between two contacts | quantity | length | - | no |
| `part.plugs_coding` | Mechanical coding that prevents wrong mating | text | - | - | no |
| `part.plugs_connecting_technique` | How conductors are fixed to the contacts, such as crimped | text_ml | - | - | no |
| `part.plugs_creepage_distance` | Shortest distance along the insulation between two contacts | quantity | length | - | no |
| `part.plugs_leading_pins` | Contacts that mate first and part last, usually the protective conductor | text | - | - | no |
| `part.plugs_number_of_pins` | Number of contacts, as in 4+PE | text | - | - | no |
| `part.plugs_pin_arrangement` | Layout of the contacts in the insert | text | - | - | no |
| `part.plugs_pin_type` | Kind of contacts, such as pin or socket | text_ml | - | - | no |
| `part.plugs_standard_inverse` | Whether the insert is in the standard position or reversed in its housing | text | - | - | no |
| `part.plugs_type_of_construction` | Construction of the plug, such as rectangular or circular | text_ml | - | - | no |
| `part.provision_of_cable` | Who supplies the cable | text_ml | - | - | no |
| `part.provision_of_cable_gland` | Who supplies the cable gland | text_ml | - | - | no |
| `part.recommended_cable_diameter` | Cable diameter the gland or entry is made for | quantity | length | - | no |
| `part.suitable_for_cable_diameter` | Range of cable diameters that fit | text_ml | - | - | no |
| `part.terminal_potential` | Voltage of the potential the terminal carries | quantity | voltage | - | no |
| `part.terminal_color` | Color of the terminal housing | text_ml | - | - | no |
| `part.terminals_awg_from` | Thinnest conductor the terminal holds, as an American wire gauge | text | - | - | no |
| `part.terminals_awg_to` | Thickest conductor the terminal holds, as an American wire gauge | text | - | - | no |
| `part.terminals_cross_section_from` | Smallest conductor cross-section the terminal holds | quantity | area | - | no |
| `part.terminals_cross_section_to` | Largest conductor cross-section the terminal holds | quantity | area | - | no |
| `part.terminals_current_csa` | Rated current of the terminal under its CSA approval | quantity | amperage | - | no |
| `part.terminals_current_iec` | Rated current of the terminal according to IEC | quantity | amperage | - | no |
| `part.terminals_current_ul` | Rated current of the terminal under its UL approval | quantity | amperage | - | no |
| `part.terminals_voltage_csa` | Rated voltage of the terminal under its CSA approval | quantity | voltage | - | no |
| `part.terminals_voltage_iec` | Rated voltage of the terminal according to IEC | quantity | voltage | - | no |
| `part.terminals_voltage_ul` | Rated voltage of the terminal under its UL approval | quantity | voltage | - | no |
| `part.torsion_cycles_number` | Number of twisting cycles the cable withstands | integer | - | - | no |
| `part.torsional_load` | Angle per metre the cable may be twisted by in operation | quantity | angle | - | no |
| `part.torsional_speed` | Speed at which the cable may be twisted | quantity | rated_speed | - | no |
| `part.tripping_characteristic` | Tripping characteristic of the protective device, such as B, C or D | text | - | - | no |
| `part.tripping_current` | Current at which the protective device trips | quantity | amperage | - | no |
| `part.unit_for_connection_cross_section_diameter` | Unit of the cross-section or diameter the part is stated in | integer | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-014 Technical data: enclosure geometry, busbars and thermal management `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (83 source properties, 83 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.adjoining_distance` | Free distance to keep to the neighbouring part | decimal | - | - | no |
| `part.base_depth` | Material depth of the enclosure base | decimal | - | - | no |
| `part.blower_air_flow` | Volume of air the blower moves per time | quantity | flow_rate | - | no |
| `part.blower_available` | A blower is built in | boolean | - | - | no |
| `part.busbar_support_part_number` | Part number of the busbar support used with the system | text | - | - | no |
| `part.busbar_support_part_variant` | Variant of the busbar support used with the system | text | - | - | no |
| `part.busbar_support_vertical_offset` | Vertical distance between the support's handle and the first rail | decimal | - | - | no |
| `part.busbars_distance_between_rails_and_mounting_panel` | Distance from the mounting panel to the rear side of the rails | decimal | - | - | no |
| `part.busbars_number_of_rails` | Number of rails in the busbar system | integer | - | - | no |
| `part.busbars_part_number` | Part number of the rails used with the system | text | - | - | no |
| `part.busbars_part_variant` | Variant of the rails used with the system | text | - | - | no |
| `part.busbars_profile_geometry_d_x_h_only_3d_panel_layout` | Depth and height of a rail, as in 10 x 30; the 3D layout draws the rail with it | text | - | - | no |
| `part.busbars_rail_spacing` | Centre distance between two neighbouring rails | decimal | - | - | no |
| `part.continuous_heating_power_at_10c` | Heating power the heater delivers continuously at 10 °C ambient temperature | quantity | power | - | no |
| `part.continuous_heating_power_at_20c` | Heating power the heater delivers continuously at 20 °C ambient temperature | quantity | power | - | no |
| `part.cover_depth` | Material depth of the enclosure cover | decimal | - | - | no |
| `part.design_of_attachment_point` | How the point is made that fixes the part, such as a slot or keyhole | text_ml | - | - | no |
| `part.distance_base` | Distance between the enclosure body and its base | decimal | - | - | no |
| `part.distance_cover` | Distance between the enclosure body and its cover | decimal | - | - | no |
| `part.distance_of_the_pinch_point` | Distance from the hinge to the point where cables would be pinched | decimal | - | - | no |
| `part.distance_rear_panel` | Distance between the enclosure body and its rear panel | decimal | - | - | no |
| `part.distance_side_panel` | Distance between the enclosure body and its side panels | decimal | - | - | no |
| `part.door_fold` | Depth of the folded edge of the door | decimal | - | - | no |
| `part.door_opening_offset_right` | Distance of the door opening from the right edge of the body | decimal | - | - | no |
| `part.door_opening_offset_top` | Distance of the door opening from the top edge of the body | decimal | - | - | no |
| `part.door_hinge` | Side the door is hinged on | integer | - | - | no |
| `part.door_max_mounting_depth` | Deepest component that fits on the inside of the door | decimal | - | - | no |
| `part.door_mounting_space` | Free depth behind the closed door | decimal | - | - | no |
| `part.door_type` | Kind of door, such as sheet steel or glazed | text | - | - | no |
| `part.door_usable_height` | Height on the door that is free for components | decimal | - | - | no |
| `part.door_usable_width` | Width on the door that is free for components | decimal | - | - | no |
| `part.door_wall_thickness` | Sheet thickness of the door | decimal | - | - | no |
| `part.finger_width` | Width of one finger of the wire duct | decimal | - | - | no |
| `part.hole_pattern` | Hole pattern of the part, such as 25 mm grid | text_ml | - | - | no |
| `part.maximum_bundle_diameter` | Thickest wire bundle the clip or tie holds | decimal | - | - | no |
| `part.minimum_bundle_diameter` | Thinnest wire bundle the clip or tie holds | decimal | - | - | no |
| `part.mounting_configuration` | How the part is arranged when mounted, such as side by side | text_ml | - | - | no |
| `part.mounting_length` | Length the part takes up when it is installed | quantity | length | - | no |
| `part.mounting_length_protective_tube` | Length of the protective tube below the process connection | quantity | length | - | no |
| `part.mounting_panel_max_mounting_depth` | Deepest component that fits on the mounting panel with the door closed | decimal | - | - | no |
| `part.mounting_panel_mounting_space` | Free depth in front of the mounting panel | decimal | - | - | no |
| `part.mounting_panel_usable_height` | Height of the mounting panel that is free for components | decimal | - | - | no |
| `part.mounting_panel_usable_width` | Width of the mounting panel that is free for components | decimal | - | - | no |
| `part.mounting_position` | Orientation the device may be mounted in, such as vertical | text_ml | - | - | no |
| `part.mounting_type` | How the part is fixed, such as on a mounting rail or with screws | integer | - | - | no |
| `part.nominal_cooling_capacity_l35w10_200_l_h` | Cooling capacity at 35 °C air, 10 °C water and 200 l/h water flow | quantity | power | - | no |
| `part.nominal_cooling_capacity_l35w10_400_l_h` | Cooling capacity at 35 °C air, 10 °C water and 400 l/h water flow | quantity | power | - | no |
| `part.number_of_attachment_point_types` | Count of attachment point types | quantity | quantity | - | no |
| `part.number_of_attachment_points` | Count of attachment points | quantity | quantity | - | no |
| `part.overhang_base_back` | How far the base stands out at the back of the body | decimal | - | - | no |
| `part.overhang_base_front` | How far the base stands out at the front of the body | decimal | - | - | no |
| `part.overhang_base_left` | How far the base stands out at the left of the body | decimal | - | - | no |
| `part.overhang_base_right` | How far the base stands out at the right of the body | decimal | - | - | no |
| `part.overhang_cover_back` | How far the cover stands out at the back of the body | decimal | - | - | no |
| `part.overhang_cover_front` | How far the cover stands out at the front of the body | decimal | - | - | no |
| `part.overhang_cover_left` | How far the cover stands out at the left of the body | decimal | - | - | no |
| `part.overhang_cover_right` | How far the cover stands out at the right of the body | decimal | - | - | no |
| `part.overhang_rear_panel_bottom` | How far the rear panel stands out below the body | decimal | - | - | no |
| `part.overhang_rear_panel_left` | How far the rear panel stands out at the left of the body | decimal | - | - | no |
| `part.overhang_rear_panel_right` | How far the rear panel stands out at the right of the body | decimal | - | - | no |
| `part.overhang_rear_panel_top` | How far the rear panel stands out above the body | decimal | - | - | no |
| `part.overhang_side_panel_back` | How far the side panels stand out at the back of the body | decimal | - | - | no |
| `part.overhang_side_panel_bottom` | How far the side panels stand out below the body | decimal | - | - | no |
| `part.overhang_side_panel_front` | How far the side panels stand out at the front of the body | decimal | - | - | no |
| `part.overhang_side_panel_top` | How far the side panels stand out above the body | decimal | - | - | no |
| `part.pressure_area_dimension` | Area the pressure acts on | quantity | area | - | no |
| `part.profile_horizontal_depth` | Depth of the horizontal frame profile | decimal | - | - | no |
| `part.profile_horizontal_height` | Height of the horizontal frame profile | decimal | - | - | no |
| `part.profile_vertical_depth` | Depth of the vertical frame profile | decimal | - | - | no |
| `part.profile_vertical_width` | Width of the vertical frame profile | decimal | - | - | no |
| `part.rail_cross_section` | Conducting cross-section of the rail; its heat loss is calculated with it | decimal | - | - | no |
| `part.rail_material` | Material of the rail, such as copper or aluminium | integer | - | - | no |
| `part.rear_panel_depth` | Material depth of the rear panel | decimal | - | - | no |
| `part.side_panel_depth` | Material depth of the side panels | decimal | - | - | no |
| `part.slot_width` | Width of the slot between two fingers of the wire duct | decimal | - | - | no |
| `part.specific_heat_output` | Heat the enclosure gives off per kelvin of temperature difference | quantity | thermal_conductivity | - | no |
| `part.total_cooling_capacity_at_35_35c` | Cooling capacity at 35 °C inside and 35 °C outside the enclosure | quantity | power | - | no |
| `part.type_of_attachment_point` | Kind of point that fixes the part, such as screw or snap-on | text_ml | - | - | no |
| `part.type_of_cooling` | How the device is cooled, such as by convection or fan | text_ml | - | - | no |
| `part.type_of_cooling_medium` | Medium that carries the heat away, such as air or water | text_ml | - | - | no |
| `part.type_of_heating_cooling` | How the climate control unit heats or cools | text_ml | - | - | no |
| `part.width_bottom` | Width at the lower edge of a tapered part | decimal | - | - | no |
| `part.width_top` | Width at the upper edge of a tapered part | decimal | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-015 Technical data: compliance, safety, cyber-security and sustainability `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (80 source properties, 80 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.atex_ii_dust_approval_present` | The part is approved for dust atmospheres, ATEX equipment group II | boolean | - | - | no |
| `part.atex_ii_gas_approval_present` | The part is approved for gas atmospheres, ATEX equipment group II | boolean | - | - | no |
| `part.atex_marking` | Complete ATEX marking as on the nameplate | text | - | - | no |
| `part.ambient_temperature_during_operation_max` | Highest ambient temperature allowed in operation | quantity | temperature | - | no |
| `part.ambient_temperature_during_operation_min` | Lowest ambient temperature allowed in operation | quantity | temperature | - | no |
| `part.co2_emission` | Carbon dioxide emitted over the use of the part | quantity | emission | - | no |
| `part.cra_security_by_design_concept` | How the manufacturer builds in security from the start (Cyber Resilience Act) | text_ml | - | - | no |
| `part.cra_authentication_method` | How users prove who they are to the device, such as by password or certificate | text | - | - | no |
| `part.cra_ce_marking` | The CE marking covers the requirements of the Cyber Resilience Act | boolean | - | - | no |
| `part.cra_compliance` | The manufacturer declares conformity with the Cyber Resilience Act | boolean | - | - | no |
| `part.cra_default_password_available` | The device is delivered with a preset password that has to be changed | boolean | - | - | no |
| `part.cra_end_of_support_cyber_security` | Date until which the manufacturer provides security updates | date_time | - | - | no |
| `part.cra_firmware_signing` | The device accepts only firmware signed by the manufacturer | boolean | - | - | no |
| `part.cra_manufacturer_contact_for_security_messages` | Address where vulnerabilities are reported to the manufacturer | text | - | - | no |
| `part.cra_network_connectivity` | Networks the device can be connected to, such as Ethernet or WLAN | text | - | - | no |
| `part.cra_product_class` | Class of the product under the Cyber Resilience Act, such as important class I | text | - | - | no |
| `part.cra_reset_function_to_a_secure_state` | The device can be reset to a secure state | boolean | - | - | no |
| `part.cra_sbom_availability` | The manufacturer provides a software bill of materials (SBOM) | boolean | - | - | no |
| `part.cra_update_capability` | How the software of the device can be updated | text_ml | - | - | no |
| `part.cra_use_in_critical_infrastructure` | The device is meant for use in critical infrastructure | boolean | - | - | no |
| `part.cra_vulnerability_management_available` | The manufacturer handles reported vulnerabilities in a defined process | boolean | - | - | no |
| `part.calibration_approval` | Approval for calibrated measurement, such as MID | text_ml | - | - | no |
| `part.capacitance_ca_max` | Highest capacitance (Ca) that may be connected to the intrinsically safe output | quantity | electrical_capacity | - | no |
| `part.classification_number` | Class code of the part in its classification system, such as ECLASS | text | - | - | no |
| `part.classification_version` | Version of the classification system the code is from | text | - | - | no |
| `part.climate_class` | Climate class by standard, such as 3K3 | text_ml | - | - | no |
| `part.data_portal_import_date` | Date and time of parts catalog portal import date | date_time | - | - | no |
| `part.degree_of_protection_ip` | Degree of protection of the housing, such as IP65 | text | - | - | no |
| `part.degree_of_protection_ip_evaluation_electronics` | Degree of protection of the evaluation electronics | text | - | - | no |
| `part.degree_of_protection_ip_front_side` | Degree of protection at the front once the device is installed | text | - | - | no |
| `part.degree_of_protection_ip_measuring_head` | Degree of protection of the measuring head | text | - | - | no |
| `part.degree_of_protection_ip_mounted` | Degree of protection reached when the device is mounted as instructed | text | - | - | no |
| `part.degree_of_protection_ip_rear_side` | Degree of protection at the rear, inside the enclosure | text | - | - | no |
| `part.emc_version_available` | A version with improved electromagnetic compatibility is available | boolean | - | - | no |
| `part.energy_efficiency_class` | Energy efficiency class by EU label | text_ml | - | - | no |
| `part.energy_efficiency_class_motor` | Efficiency class of the motor, such as IE3 | text_ml | - | - | no |
| `part.energy_efficiency_class_cn` | Energy efficiency class by the Chinese label | text_ml | - | - | no |
| `part.energy_efficiency_class_us` | Energy efficiency class by the US rating | text_ml | - | - | no |
| `part.external_capacitance_co_max` | Highest external capacitance (Co) allowed in the intrinsically safe circuit | quantity | electrical_capacity | - | no |
| `part.external_capacitance_max` | Highest capacitance that may be connected from outside | quantity | electrical_capacity | - | no |
| `part.external_inductance_lo_max` | Highest external inductance (Lo) allowed in the intrinsically safe circuit | quantity | inductance | - | no |
| `part.external_inductance_max` | Highest inductance that may be connected from outside | quantity | inductance | - | no |
| `part.fire_protection_properties` | Behaviour in fire, such as halogen-free or low smoke | text_ml | - | - | no |
| `part.flame_resistance_according_to_standard` | Standard and class of the flame resistance, such as UL 94 V-0 | text_ml | - | - | no |
| `part.inductance_la_max` | Highest inductance (La) that may be connected to the intrinsically safe output | quantity | inductance | - | no |
| `part.input_current_li_max` | Highest input current (Ii) of the intrinsically safe circuit | quantity | amperage | - | no |
| `part.input_voltage_ui_max` | Highest input voltage (Ui) of the intrinsically safe circuit | quantity | voltage | - | no |
| `part.internal_capacitance` | Capacitance effective at the terminals of the device | quantity | electrical_capacity | - | no |
| `part.internal_capacitance_ci_max` | Highest internal capacitance (Ci) to count in the intrinsically safe circuit | quantity | electrical_capacity | - | no |
| `part.internal_capacitance_max` | Highest capacitance effective at the terminals of the device | quantity | electrical_capacity | - | no |
| `part.internal_inductance` | Inductance effective at the terminals of the device | quantity | inductance | - | no |
| `part.internal_inductance_li_max` | Highest internal inductance (Li) to count in the intrinsically safe circuit | quantity | inductance | - | no |
| `part.internal_inductance_max` | Highest inductance effective at the terminals of the device | quantity | inductance | - | no |
| `part.intrinsically_safe` | The part is approved for intrinsically safe circuits | boolean | - | - | no |
| `part.pcf_address_for_delivery_of_goods` | Place up to which the product carbon footprint is counted: the delivery address | text | - | - | no |
| `part.pcf_co2_eq` | Product carbon footprint in kg CO2 equivalent | quantity | - | - | no |
| `part.pcf_calculation` | Product carbon footprint of the quantity it was calculated for | quantity | - | - | no |
| `part.pcf_calculation_method` | Method the product carbon footprint was calculated by, such as ISO 14067 | text | - | - | no |
| `part.pcf_life_cycle_phase` | Life cycle phases the product carbon footprint covers, such as raw material to production | text | - | - | no |
| `part.pcf_number_of_calculation_methods` | Number of methods the product carbon footprint was calculated by | quantity | quantity | - | no |
| `part.pcf_quantity_for_the_calculation` | Quantity the product carbon footprint applies to | quantity | - | - | no |
| `part.pcf_reference_value_for_the_calculation` | Unit of the quantity the product carbon footprint applies to, such as piece or kg | text | - | - | no |
| `part.self_capacitance` | Capacitance the part has itself, for cables per unit of length | quantity | electrical_capacity | - | no |
| `part.self_inductance` | Inductance the part has itself | quantity | inductance | - | no |
| `part.sound_insulation` | How much the part reduces sound | quantity | sound_pressure | - | no |
| `part.sound_pressure_level_acc_to_iso_20145` | Sound pressure level measured according to ISO 20145 | quantity | sound_pressure | - | no |
| `part.storage_transport_and_packaging_requirement` | What to observe when the part is stored, transported and packed | text_ml | - | - | no |
| `part.suitable_for_degree_of_protection_ip` | Highest degree of protection the part may be used for: 65 stands for IP65 | integer | - | - | no |
| `part.tcf_address_for_acceptance_of_goods` | Place the transport carbon footprint is counted from | text | - | - | no |
| `part.tcf_address_for_delivery_of_goods` | Place the transport carbon footprint is counted up to | text | - | - | no |
| `part.tcf_co2_eq` | Transport carbon footprint in kg CO2 equivalent | quantity | - | - | no |
| `part.tcf_calculation` | Transport carbon footprint of the quantity it was calculated for | quantity | - | - | no |
| `part.tcf_calculation_method` | Method the transport carbon footprint was calculated by, such as ISO 14083 | text | - | - | no |
| `part.tcf_number_of_calculation_methods` | Number of methods the transport carbon footprint was calculated by | quantity | quantity | - | no |
| `part.tcf_emission_processes` | Emission-producing steps counted in the transport footprint | quantity | - | - | no |
| `part.tcf_quantity_for_the_calculation` | Quantity the transport carbon footprint applies to | quantity | - | - | no |
| `part.tcf_reference_value_for_the_calculation` | Unit of the quantity the transport carbon footprint applies to, such as piece or kg | text | - | - | no |
| `part.terminals_degree_of_protection` | Degree of protection of the terminals, such as finger-safe IP20 | text_ml | - | - | no |
| `part.type_examination_certificate` | Number of the EU type examination certificate | text_ml | - | - | no |
| `part.type_of_certificate` | Kind of certificate supplied, such as a 3.1 inspection certificate | text_ml | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-016 Technical data: building-automation and bus capabilities `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (18 source properties, 18 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.bacnet` | Whether, and how, the device supports BACnet | text_ml | - | - | no |
| `part.bacnet_character_set_acc_to_bacnet_specification` | Character sets the device supports in BACnet | text_ml | - | - | no |
| `part.bacnet_device_profile_according_to_bacnet_specification` | BACnet device profile, such as B-BC or B-AAC | text_ml | - | - | no |
| `part.bacnet_number_of_i_o_objects` | Number of BACnet objects for inputs and outputs | integer | - | - | no |
| `part.bacnet_number_of_hardware_interfaces` | Number of BACnet interfaces the device has | integer | - | - | no |
| `part.bacnet_product_function` | Function of the device within a BACnet system | text_ml | - | - | no |
| `part.bacnet_protocol` | BACnet transport used, such as BACnet/IP or MS/TP | text_ml | - | - | no |
| `part.bacnet_service_in_accord_with_bacnet_specification` | BACnet services (BIBBs) the device supports | text_ml | - | - | no |
| `part.bacnet_standard` | Edition of the BACnet standard the device follows | text_ml | - | - | no |
| `part.bacnet_total_number_of_objects` | Highest number of BACnet objects the device handles | integer | - | - | no |
| `part.knx_compatible` | Whether, and how, the device works on a KNX system | text_ml | - | - | no |
| `part.knx_knx_rf_compatible` | Whether, and how, the device works with KNX radio (KNX-RF) | text_ml | - | - | no |
| `part.knx_supports_eib_protocol` | How far the device supports the older EIB protocol | text_ml | - | - | no |
| `part.knx_supports_eib_protocol_incoming` | EIB telegrams the device understands | text_ml | - | - | no |
| `part.knx_supports_eib_protocol_outgoing` | EIB telegrams the device sends | text_ml | - | - | no |
| `part.number_of_i_pcf_compatible_wireless_modules` | Count of iPCF compatible wireless modules | quantity | quantity | - | no |
| `part.suitable_for_knx` | Whether, and for what, the part may be used in KNX installations | text_ml | - | - | no |
| `part.suitable_for_pcf_hcs_fiber_230_um` | Longest PCF/HCS fibre of 230 µm the interface drives | quantity | length | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-017 Technical data: construction, operation and miscellaneous attributes `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part (50 source properties, 50 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part.bill_of_quantities_identifier` | Number of the item in the bill of quantities | integer | - | - | no |
| `part.characteristic_curve` | Course of the characteristic curve, or where it is documented | text_ml | - | - | no |
| `part.color` | Color of the part, such as RAL 7035 | text_ml | - | - | no |
| `part.conductivity_at_plus_20_c` | Electrical conductivity of the material at +20 °C; the busbar heat loss is calculated with it | text | - | - | no |
| `part.configurator` | Address of the manufacturer's configurator for the part | text | - | 10 | no |
| `part.contains_assemblies` | At least one component of the part is an assembly | boolean | - | - | computed |
| `part.contains_modules` | At least one component of the part is a module | boolean | - | - | computed |
| `part.contains_supplemental_parts` | At least one component of the part is a supplemental part | boolean | - | - | computed |
| `part.cross_section` | Conducting cross-section of the part | quantity | area | - | no |
| `part.cross_section_max` | Largest cross-section the part is available in or accepts | quantity | area | - | no |
| `part.design` | Design of the part in words | text_ml | - | - | no |
| `part.designed_as_maintenance_repair_switch` | The switch may be used as a maintenance and repair switch | boolean | - | - | no |
| `part.device_class` | Class the device belongs to within its product family | text_ml | - | - | no |
| `part.directional_characteristic` | How sensitivity or radiation depends on direction | text | - | - | no |
| `part.distributed_placement_of_assembly` | The components of the assembly are placed one by one instead of together | boolean | - | - | no |
| `part.distributed_placement_of_module` | How the components of the module are placed: together or one by one | integer | - | - | no |
| `part.electrical_interface` | Electrical interface of the device, such as IO-Link or RS-485 | text_ml | - | - | no |
| `part.feedback_contact_available` | Whether, and which, contact reports the switching state | text_ml | - | - | no |
| `part.feedback_signal_available` | Whether, and which, signal reports the state of the device | text_ml | - | - | no |
| `part.function_in_rest_position` | State of the device when it is not actuated, such as normally closed | text_ml | - | - | no |
| `part.identification` | Marking by which the part is recognised | text_ml | - | - | no |
| `part.insulation` | Kind of insulation around the conductor | integer | - | - | no |
| `part.insulation_exists` | The part is insulated | boolean | - | - | no |
| `part.item_number_manufacturer` | Item number the manufacturer uses beside the order number | text_ml | - | - | no |
| `part.maintenance_cycle` | Number of operations after which maintenance is due | text_ml | - | - | no |
| `part.maintenance_interval` | Time after which maintenance is due | text_ml | - | - | no |
| `part.method` | Working principle or manufacturing process of the part | text_ml | - | - | no |
| `part.method_name` | Name of the method stated for the part | text_ml | - | - | no |
| `part.part_must_be_configured_before_use` | The part cannot be ordered before its options are chosen in the configurator | boolean | - | - | no |
| `part.performance_description_item_device` | Text of the device's item in a performance description | text_ml | - | - | no |
| `part.performance_description_standardized_description_device_utility_service` | Standard text describing the device or service in a tender | text_ml | - | - | no |
| `part.performance_description_standardized_item_keyword_device_utility_service` | Short standard text of the tender item | text_ml | - | - | no |
| `part.performance_description_standardized_item_number_device_utility_service` | Number of the item in the standard tender text book | text_ml | - | - | no |
| `part.performance_description_standardized_performance_group_item_number` | Number of the standard performance group the item belongs to | text_ml | - | - | no |
| `part.performance_unit_bill_of_quantities` | Unit the item is counted in within the bill of quantities, such as piece or metre | text_ml | - | - | no |
| `part.possible_uses` | Applications the part is meant for | text_ml | - | - | no |
| `part.product_type` | Product type as the manufacturer names it | text_ml | - | - | no |
| `part.protection_type_class_motor` | Type of protection of the motor, such as Ex db or class F insulation | text | - | - | no |
| `part.standard` | Standard the part complies with | text | - | - | no |
| `part.suitable_as_monitoring_device` | Whether, and for what, the device may be used for monitoring | text_ml | - | - | no |
| `part.supplier_batch_number` | Batch the supplier delivered the part from | text_ml | - | - | no |
| `part.surface_coating` | Coating of the surface, such as powder-coated or zinc-plated | text_ml | - | - | no |
| `part.technical_characteristics` | Characteristic data shown beside the symbol, such as 10 A or 24 V DC | text | - | - | no |
| `part.type_of_construction` | Construction style | text_ml | - | - | no |
| `part.type_of_construction_device` | Construction of the device, such as compact or modular | text_ml | - | - | no |
| `part.type_of_construction_housing` | Construction of the housing, such as moulded plastic | text_ml | - | - | no |
| `part.type_of_operation` | How the device is operated, such as by push button or key | text_ml | - | - | no |
| `part.type_of_surface` | Surface of the part; it sets how the part is drawn in 3D | integer | - | - | no |
| `part.unit` | Unit the part is counted in | text_ml | - | - | no |
| `part.usage_for_labeling_type` | Label types the part can be marked with | text_ml | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-018 Part reference: placement, quantities and assignment `[core]`

**Shall:** Seized Schematic shall provide the following properties on part reference (35 source properties, 35 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part_ref.assembly` | Assembly this part reference belongs to | text | - | - | no |
| `part_ref.assembly_structure` | Position of the reference in the assembly hierarchy | text | - | - | no |
| `part_ref.assembly_variant` | Variant of the owning assembly | text | - | - | no |
| `part_ref.automation_ml_guid_accessories` | Exchange-format GUID of the accessory data | text | - | - | no |
| `part_ref.bill_of_materials_group` | Group under which the part is listed in the bill of materials | text | - | - | no |
| `part_ref.dt` | Device tag of the referenced device | text | - | - | computed |
| `part_ref.function_group` | Function group the part is assigned to | text | - | - | no |
| `part_ref.wire_harness_guid` | GUID used to exchange the part with wire-harness design | text | - | - | computed |
| `part_ref.item_number` | Item number of the reference in lists | text | - | - | no |
| `part_ref.mounting_site_describing_common` | Readable mounting location shared across references | text_ml | - | - | computed |
| `part_ref.number_of_units_quantity_placed` | Count of units already placed in the project | integer | - | - | computed |
| `part_ref.number_of_units_quantity_unplaced` | Count of units still waiting to be placed | integer | - | - | computed |
| `part_ref.number_of_units_quantity_unplaced_3d` | Count of units not yet placed in 3D panel layout | integer | - | - | computed |
| `part_ref.part_allocation` | How the part came to the device: entered by hand, by part selection or by a macro | integer | - | - | no |
| `part_ref.part_group` | Group of the referenced part | text | - | - | no |
| `part_ref.part_is_included_in_a_module` | Whether the reference is a member of a module | boolean | - | - | computed |
| `part_ref.part_number` | Part number of the referenced part | text | - | - | computed |
| `part_ref.part_of_a_part_definition` | Whether the reference is a component of a part definition | boolean | - | - | computed |
| `part_ref.part_variant` | Selected variant of the part | text | - | - | no |
| `part_ref.project_part` | Why the project added the part itself, such as cable length planning | text | - | - | computed |
| `part_ref.quantity_subset_in_unit_of_project` | Quantity text using the project's unit | text | - | - | computed |
| `part_ref.record_type` | Whether the referenced part is a component, an assembly, a module or a supplemental part | integer | - | - | no |
| `part_ref.sorting_of_part_on_terminal_strip` | Sort key for ordering the part on a strip | text | - | - | no |
| `part_ref.subset_length_full` | Partial quantity or length, with unit, complete display form | text | - | - | computed |
| `part_ref.subset_length_in_unit_of_project` | Partial quantity or length converted to the project unit | quantity | - | - | computed |
| `part_ref.subset_length_with_unit_of_project` | Partial quantity or length followed by the project unit | text | - | - | computed |
| `part_ref.subset_length_value` | Plain numeric partial quantity or length | decimal | - | - | no |
| `part_ref.subtrade_of_part_reference` | Engineering sub-discipline of the reference | text_ml | - | - | computed |
| `part_ref.suppl_field_text` | Free supplementary text field | text | - | - | no |
| `part_ref.suppl_field_yes_no` | Free supplementary yes/no field | boolean | - | - | no |
| `part_ref.suppress_in_bill_of_materials_if_filtered` | Hide this reference in bills of materials when filtering applies | boolean | - | - | no |
| `part_ref.trade_of_part_reference` | Engineering discipline of the reference (coded) | integer | - | - | computed |
| `part_ref.unit_for_subset_length` | Unit the partial quantity or length is entered in | integer | - | - | no |
| `part_ref.used_drilling_pattern_name` | Name of the drilling pattern actually in use | text | - | - | computed |
| `part_ref.subset_length` | Partial quantity or length with unit | quantity | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part reference through dialog, report, script and import/export with the stated type and unit group.

### PRPA-019 Part reference: graphics, naming and pricing `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part reference (17 source properties, 17 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part_ref.angle` | Rotation of the placed part | decimal | - | - | no |
| `part_ref.x_coordinate_handle` | Horizontal handle coordinate | coordinate | - | - | no |
| `part_ref.y_coordinate_handle` | Vertical handle coordinate | coordinate | - | - | no |
| `part_ref.higher_level_function_number_sub_identifier_complete` | Full identifier of the parent function including its sub-part | text | - | - | computed |
| `part_ref.graphical_macro` | Macro file used to draw the part | text | - | - | no |
| `part_ref.graphical_macro_without_macro_directory_name` | Macro file name without its folder | text | - | - | computed |
| `part_ref.graphical_macro_preset_variant` | Variant preselected in the macro | integer | - | - | no |
| `part_ref.handle_from_macro_x_coordinate` | Horizontal handle position read from macro | coordinate | - | - | no |
| `part_ref.handle_from_macro_y_coordinate` | Vertical handle position read from macro | coordinate | - | - | no |
| `part_ref.name_without_project_structures` | Device name stripped of structure identifiers | text | - | - | computed |
| `part_ref.name_without_project_structures_with_preceding_sign` | Same, but keeping the leading sign character | text | - | - | computed |
| `part_ref.subordinate_product_designation_incl_name_supplement` | Lower-level product designation with its name addition | text | - | - | computed |
| `part_ref.superior_product_designation_incl_name_supplement` | Higher-level product designation with its name addition | text | - | - | computed |
| `part_ref.use_handle_from_macro` | Whether the macro's own handle position is used | boolean | - | - | no |
| `part_ref.mounting_panel` | Mounting panel on which the part sits | text | - | - | computed |
| `part_ref.sales_price_currency_2` | Selling price in the secondary currency | decimal | - | - | no |
| `part_ref.conductor_cross_section_awg_min` | Smallest supported wire gauge (AWG) | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part reference through dialog, report, script and import/export with the stated type and unit group.

### PRPA-020 Part reference: functional-safety values `[ext]`

**Shall:** Seized Schematic shall provide the following properties on part reference (21 source properties, 17 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part_ref.safety_related_values_b10` | Operating cycles until 10 percent of units fail | decimal | - | - | no |
| `part_ref.safety_related_values_b10_d` | Cycles until 10 percent of units fail dangerously | decimal | - | - | no |
| `part_ref.safety_related_values_hierarchy_level_n` | Label of safety hierarchy level N | text_ml | - | ×5 (merged) | no |
| `part_ref.safety_related_values_input_collect` | Whether the part acts as safety input to be collected | boolean | - | - | no |
| `part_ref.safety_related_values_lambda_d` | Dangerous failure rate | decimal | - | - | no |
| `part_ref.safety_related_values_logic_generate_report` | Whether the part acts as safety logic for reporting | boolean | - | - | no |
| `part_ref.safety_related_values_mtbf` | Mean time between failures | decimal | - | - | no |
| `part_ref.safety_related_values_mttf` | Mean time to failure | decimal | - | - | no |
| `part_ref.safety_related_values_mttfd` | Mean time to dangerous failure | decimal | - | - | no |
| `part_ref.safety_related_values_output_react` | Whether the part acts as safety output that reacts | boolean | - | - | no |
| `part_ref.safety_related_values_pfhd` | Probability of dangerous failure per hour | decimal | - | - | no |
| `part_ref.safety_related_values_pl` | Performance level achieved | text | - | - | no |
| `part_ref.safety_related_values_rdf` | Fraction of failures that are dangerous | decimal | - | - | no |
| `part_ref.safety_related_values_sil_cl` | Claim limit of the safety integrity level | text | - | - | no |
| `part_ref.safety_related_values_tmt1` | Mission time of the part | decimal | - | - | no |
| `part_ref.safety_related_values_use_case_in_use` | Number of the safety use case currently active | integer | - | - | computed |
| `part_ref.safety_related_values_use_case_in_use_name` | Name of the active safety use case | text_ml | - | - | computed |

**Acceptance:** Every listed key can be read (writable ones also set) on the part reference through dialog, report, script and import/export with the stated type and unit group.

### PRPA-021 Part reference in summarized listings `[ext]`

**Shall:** Seized Schematic shall provide the following properties on summarized part reference (8 source properties, 8 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part_ref_sum.number_of_units_quantity` | Item count in the summarized listing | integer | - | - | computed |
| `part_ref_sum.total_amount_number_of_units` | Summed item count | integer | - | - | computed |
| `part_ref_sum.total_cable_length` | Summed cable length | decimal | - | - | computed |
| `part_ref_sum.total_length_with_unit_of_the_project` | Summed length in the project's length unit | quantity | - | - | computed |
| `part_ref_sum.total_number_of_packagings` | Summed count of packaging units | integer | - | - | computed |
| `part_ref_sum.total_purchase_price_currency_1` | Summed purchase price, primary currency | decimal | - | - | computed |
| `part_ref_sum.total_purchase_price_currency_2` | Summed purchase price, secondary currency | decimal | - | - | computed |
| `part_ref_sum.sales_price_currency_1` | Selling price in the primary currency | decimal | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the summarized part reference through dialog, report, script and import/export with the stated type and unit group.

### PRPA-022 Referenced part data (patterns, lists and address records resolved from the parts database) `[core]`

**Shall:** Seized Schematic shall provide the following properties on referenced part data (46 source properties, 44 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part_source.additional_length_default` | Default extra wire length from the connection point pattern | decimal | - | - | no |
| `part_source.city` | City of the supplier or customer address | text | - | - | no |
| `part_source.connection_category_default` | Default connection class from the pattern | integer | - | - | no |
| `part_source.connection_dimension_default` | Default conductor size from the pattern, with unit | quantity | - | - | no |
| `part_source.connection_point_pattern` | Name of the connection point pattern attached to the part | text | - | - | no |
| `part_source.country` | Country of the address | text | - | - | no |
| `part_source.customer_number` | Customer's number at the supplier | text | - | - | no |
| `part_source.description_accessory_list` | Description of the part's accessory list | text_ml | - | - | no |
| `part_source.description_connection_point_pattern` | Description of the connection point pattern | text_ml | - | - | no |
| `part_source.description_drilling_pattern` | Description of the drilling pattern | text_ml | - | - | no |
| `part_source.description_accessory_placement` | Description of the accessory placement rule | text_ml | - | - | no |
| `part_source.description_address` | Description of the address entry | text_ml | - | - | no |
| `part_source.e_mail` | E-mail address | text | - | - | no |
| `part_source.fax` | Fax number | text | - | - | no |
| `part_source.full_name` | Complete name of the address entry | text | - | - | no |
| `part_source.name` | Name of the address entry | text | - | - | no |
| `part_source.name_accessory_list` | Name of the accessory list | text | - | - | no |
| `part_source.name_accessory_placement` | Name of the accessory placement rule | text | - | - | no |
| `part_source.name_connection_point_pattern` | Name of the connection point pattern | text | - | - | no |
| `part_source.name_n` | Name line N of the address entry | text | - | ×3 (merged) | no |
| `part_source.p_o_box` | Post office box | text | - | - | no |
| `part_source.phone` | Telephone number | text | - | - | no |
| `part_source.routing_direction_default` | Default wire exit direction from the pattern | integer | - | - | no |
| `part_source.short_name` | Abbreviated name of the address entry | text | - | - | no |
| `part_source.street` | Street and house number | text | - | - | no |
| `part_source.title` | Salutation or title | text | - | - | no |
| `part_source.wire_termination_processing_3d_panel_layout_default` | Default end treatment used by the 3D panel layout module | integer | - | - | no |
| `part_source.zip_code_city` | Postal code of the city address | text | - | - | no |
| `part_source.zip_code_p_o_box` | Postal code of the P.O. box | text | - | - | no |
| `part_source.part_number_in_accessory` | Part number as it appears when used as accessory | text | - | - | computed |
| `part_source.part_number_in_assembly` | Part number as it appears inside an assembly | text | - | - | computed |
| `part_source.part_number_in_module` | Part number as it appears inside a module | text | - | - | computed |
| `part_source.creator_creation_date` | Who created the part record, and when | text | - | - | no |
| `part_source.creator_creation_date_accessory_list` | Who created the accessory list, and when | text | - | - | no |
| `part_source.creator_creation_date_accessory_placement` | Who created the accessory placement, and when | text | - | - | no |
| `part_source.creator_creation_date_connection_point_pattern` | Who created the connection point pattern, and when | text | - | - | no |
| `part_source.creator_creation_date_drilling_pattern` | Who created the drilling pattern, and when | text | - | - | no |
| `part_source.last_editor_modification_date` | Who last changed the part record, and when | text | - | - | no |
| `part_source.last_editor_modification_date_accessory_list` | Who last changed the accessory list, and when | text | - | - | no |
| `part_source.last_editor_modification_date_accessory_placement` | Who last changed the accessory placement, and when | text | - | - | no |
| `part_source.last_editor_modification_date_address` | Who last changed the address record, and when | text | - | - | no |
| `part_source.last_editor_modification_date_connection_point_pattern` | Who last changed the connection point pattern, and when | text | - | - | no |
| `part_source.last_editor_modification_date_drilling_pattern` | Who last changed the drilling pattern, and when | text | - | - | no |
| `part_source.origin_database` | Parts database the referenced data came from | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the referenced part data through dialog, report, script and import/export with the stated type and unit group.

### PRPA-023 Part base object audit data `[core]`

**Shall:** Seized Schematic shall provide the following properties on part base audit data (6 source properties, 6 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part_base.creation_date` | When the part was first created (local time) | date_time | - | - | no |
| `part_base.creation_date_utc` | When the part was first created (UTC) | date_time | - | - | no |
| `part_base.creator` | User who created the part | text | - | - | no |
| `part_base.last_editor` | User who last changed the part | text | - | - | no |
| `part_base.modification_date` | When the part was last changed (local time) | date_time | - | - | no |
| `part_base.modification_date_utc` | When the part was last changed (UTC) | date_time | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the part base audit data through dialog, report, script and import/export with the stated type and unit group.

### PRPA-024 Parts database `[core]`

**Shall:** Seized Schematic shall provide the following properties on parts database (18 source properties, 18 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `parts_db.database_name` | Short name of the parts database | text | - | - | computed |
| `parts_db.database_name_complete` | Full name including location of the parts database | text | - | - | computed |
| `parts_db.database_version` | Schema or content version of the database | text | - | - | computed |
| `parts_db.name_of_the_configured_tree_node` | Display name of each configured classification node | text_ml | - | 1000 | computed |
| `parts_db.number_of_accessory_lists` | Count of accessory lists stored | integer | - | - | computed |
| `parts_db.number_of_accessory_placements` | Count of accessory placement rules stored | integer | - | - | computed |
| `parts_db.number_of_connection_point_patterns` | Count of connection point patterns stored | integer | - | - | computed |
| `parts_db.number_of_customers` | Count of customer records stored | integer | - | - | computed |
| `parts_db.number_of_drilling_patterns` | Count of drilling patterns stored | integer | - | - | computed |
| `parts_db.number_of_manufacturers_suppliers` | Count of manufacturer and supplier records stored | integer | - | - | computed |
| `parts_db.number_of_part_variants` | Count of part variants stored | integer | - | - | computed |
| `parts_db.number_of_parts` | Count of parts stored | integer | - | - | computed |
| `parts_db.quantity_in_the_configured_tree_node` | Number of parts below each configured node | integer | - | 1000 | computed |
| `parts_db.type_of_the_configured_tree_node` | What the parts tree groups by at this node, one entry per node | text | - | 1000 | computed |
| `parts_db.parts_portal_version` | Version of the online parts portal content last imported | text | - | - | no |
| `parts_db.configurable_connection_point_end_treatment` | Selectable end-treatment choices offered to users | text_ml | - | 64 | no |
| `parts_db.currency_1` | Primary currency code for prices | text | - | - | no |
| `parts_db.currency_2` | Secondary currency code for prices | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the parts database through dialog, report, script and import/export with the stated type and unit group.

### PRPA-025 Function template `[ext]`

**Shall:** Seized Schematic shall provide the following properties on function template (17 source properties, 17 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `func_tpl.conductor_end` | Where a conductor on this function ends | text | - | - | no |
| `func_tpl.conductor_start` | Where a conductor on this function begins | text | - | - | no |
| `func_tpl.description` | Multilingual explanation of the function template | text_ml | - | - | no |
| `func_tpl.function_definition` | Function type the template stands for | text | - | - | no |
| `func_tpl.function_definition_category_group_definition` | Full path of the function type in the function catalog | text | - | - | no |
| `func_tpl.intrinsically_safe` | Whether the function is of an intrinsically safe design | boolean | - | - | no |
| `func_tpl.item` | Sequence number of the template within the part | integer | - | - | no |
| `func_tpl.plugs_assignment_to_male_pin_female_pin_end` | Whether the function sits on the pin or socket side | integer | - | - | no |
| `func_tpl.safety_function` | Whether the function takes part in a safety circuit | boolean | - | - | no |
| `func_tpl.subordinate_dt_dt_id` | Device tag of the lower-level device | text | - | - | no |
| `func_tpl.symbol` | Symbol used to draw the function | text | - | - | no |
| `func_tpl.symbol_macro` | Macro file that holds the function's symbol | text | - | - | no |
| `func_tpl.template_group_multi_line` | Group tying multi-line templates into one device | text | - | - | no |
| `func_tpl.connection_point_cross_section_diameter` | Cross-section or diameter per connection slot, with unit | quantity | - | 1000 | no |
| `func_tpl.connection_point_descriptions` | Description text per connection slot | text | - | 1000 | no |
| `func_tpl.connection_point_designations` | Label per connection slot | text | - | 1000 | no |
| `func_tpl.index_for_additional_data` | Slot selector for extra function data | text | - | 2 | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the function template through dialog, report, script and import/export with the stated type and unit group.

### PRPA-026 Connection point pattern point `[ext]`

**Shall:** Seized Schematic shall provide the following properties on connection point pattern point (44 source properties, 44 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `cpp_point.additional_length` | Extra wire length reserved at this connection point | coordinate | - | - | no |
| `cpp_point.bus_interface_name` | Name of the bus interface the point belongs to | text | - | - | no |
| `cpp_point.clamping_space_offset` | Shift of the clamping area relative to the point | decimal | - | - | no |
| `cpp_point.connection_category` | What the point connects, such as conductors, a busbar or a hose | integer | - | - | no |
| `cpp_point.connection_dimension` | Cross-section or diameter the point is designed for, with unit | quantity | - | - | no |
| `cpp_point.connection_point_designation` | Label of the connection point on the part | text | - | - | no |
| `cpp_point.dual_sleeve_prescribed` | Whether a twin ferrule must be used here | boolean | - | - | no |
| `cpp_point.internal_external_index` | Index separating inner from outer connections | integer | - | - | no |
| `cpp_point.level` | Terminal level on which the point lies | integer | - | - | no |
| `cpp_point.max_awg` | Largest permitted wire gauge (AWG) | text | - | - | no |
| `cpp_point.max_cross_section` | Largest permitted conductor cross-section | coordinate | - | - | no |
| `cpp_point.max_number_of_connections` | Number of conductors that may be attached | integer | - | - | no |
| `cpp_point.max_tightening_torque` | Upper tightening torque for the screw | decimal | - | - | no |
| `cpp_point.min_awg` | Smallest permitted wire gauge (AWG) | text | - | - | no |
| `cpp_point.min_cross_section` | Smallest permitted conductor cross-section | coordinate | - | - | no |
| `cpp_point.min_tightening_torque` | Lower tightening torque for the screw | decimal | - | - | no |
| `cpp_point.permissible_conductor_types` | Conductors the point accepts, such as solid, stranded or with end sleeve | integer | - | - | no |
| `cpp_point.plug_designation` | Label of the plug the point belongs to | text | - | - | no |
| `cpp_point.routing_direction` | Direction in which wires leave the point | integer | - | - | no |
| `cpp_point.shaft_diameter` | Diameter of the terminal screw shaft or pin | decimal | - | - | no |
| `cpp_point.socket_size` | Size designation of the socket | text | - | - | no |
| `cpp_point.stripping_length` | Insulation length to remove from the conductor end | decimal | - | - | no |
| `cpp_point.wire_termination_processing` | How the wire end is prepared for this point, such as stripped or with end sleeve | integer | - | - | no |
| `cpp_point.wire_termination_processing_3d_panel_layout` | How the wire end is prepared for this point when wires are routed in 3D | integer | - | - | no |
| `cpp_point.wire_termination_processing_part_number` | Part number of the end-treatment item (ferrule, lug) | text | - | - | no |
| `cpp_point.x_end_point_clamping_space` | Horizontal end of the clamping area | coordinate | - | - | no |
| `cpp_point.x_position` | Horizontal location of the point | coordinate | - | - | no |
| `cpp_point.x_position_tool` | Horizontal location of the tool access position | coordinate | - | - | no |
| `cpp_point.x_starting_point_clamping_space` | Horizontal start of the clamping area | coordinate | - | - | no |
| `cpp_point.x_vector` | Horizontal component of the wire approach direction | coordinate | - | - | no |
| `cpp_point.x_vector_tool` | Horizontal component of the tool approach direction | coordinate | - | - | no |
| `cpp_point.y_end_point_clamping_space` | Vertical end of the clamping area | coordinate | - | - | no |
| `cpp_point.y_position` | Vertical location of the point | coordinate | - | - | no |
| `cpp_point.y_position_tool` | Vertical location of the tool access position | coordinate | - | - | no |
| `cpp_point.y_starting_point_clamping_space` | Vertical start of the clamping area | coordinate | - | - | no |
| `cpp_point.y_vector` | Vertical component of the wire approach direction | coordinate | - | - | no |
| `cpp_point.y_vector_tool` | Vertical component of the tool approach direction | coordinate | - | - | no |
| `cpp_point.z_end_point_clamping_space` | Depth end of the clamping area | coordinate | - | - | no |
| `cpp_point.z_position` | Depth location of the point | coordinate | - | - | no |
| `cpp_point.z_position_tool` | Depth location of the tool access position | coordinate | - | - | no |
| `cpp_point.z_starting_point_clamping_space` | Depth start of the clamping area | coordinate | - | - | no |
| `cpp_point.z_vector` | Depth component of the wire approach direction | coordinate | - | - | no |
| `cpp_point.z_vector_tool` | Depth component of the tool approach direction | coordinate | - | - | no |
| `cpp_point.terminal_designation` | Terminal label shown for the point | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the connection point pattern point through dialog, report, script and import/export with the stated type and unit group.

### PRPA-027 Drilling pattern cut-out `[ext]`

**Shall:** Seized Schematic shall provide the following properties on drilling pattern cut-out (13 source properties, 13 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `cutout.1st_dimension` | First size parameter of the cut-out shape | decimal | - | - | no |
| `cutout.2nd_dimension` | Second size parameter of the cut-out shape | decimal | - | - | no |
| `cutout.3rd_dimension` | Third size parameter of the cut-out shape | decimal | - | - | no |
| `cutout.always_make` | Whether the cut-out is created regardless of other conditions | boolean | - | - | no |
| `cutout.angle` | Rotation of the cut-out | decimal | - | - | no |
| `cutout.drill_every_n_th_hole` | Step for repeating the cut-out across a series | integer | - | - | no |
| `cutout.drill_type` | Shape of the cut-out, such as drill hole, thread, rectangle or outline | integer | - | - | no |
| `cutout.end_spacing` | Gap between the last repeat and the series end | decimal | - | - | no |
| `cutout.outline_name` | Name of the outline that describes the cut-out contour | text | - | - | no |
| `cutout.repetitive_spacing` | Distance between repeated cut-outs | decimal | - | - | no |
| `cutout.subtype` | Corners of a rectangular cut-out: square, chamfered or rounded | integer | - | - | no |
| `cutout.x_position` | Horizontal location of the cut-out | decimal | - | - | no |
| `cutout.y_position` | Vertical location of the cut-out | decimal | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the drilling pattern cut-out through dialog, report, script and import/export with the stated type and unit group.

### PRPA-028 Drilling pattern header `[ext]`

**Shall:** Seized Schematic shall provide the following properties on drilling pattern header (3 source properties, 3 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `drill_frame.drilling_pattern_name` | Unique name of the drilling pattern | text | - | - | no |
| `drill_frame.drilling_pattern_subdirectory_for_outline_nc_data` | Folder holding the machine-control outline files | text | - | - | no |
| `drill_frame.drilling_pattern_description` | Multilingual description of the drilling pattern | text_ml | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the drilling pattern header through dialog, report, script and import/export with the stated type and unit group.

### PRPA-029 Outline definition `[ext]`

**Shall:** Seized Schematic shall provide the following properties on outline definition (2 source properties, 2 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `outline.outline_type_form_type` | Shape family of the outline | text | - | - | computed |
| `outline.outline_variant` | Number of the variant of the outline | integer | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the outline definition through dialog, report, script and import/export with the stated type and unit group.

### PRPA-030 Outline definition point `[ext]`

**Shall:** Seized Schematic shall provide the following properties on outline definition point (2 source properties, 2 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `outline_pt.outline_definition_point_name` | Name of a point on the outline | text | - | - | computed |
| `outline_pt.outline_definition_point_type` | Role of the outline point (corner, arc centre, ...) | text | - | - | computed |

**Acceptance:** Every listed key can be read (writable ones also set) on the outline definition point through dialog, report, script and import/export with the stated type and unit group.

### PRPA-031 Mounting panel position `[ext]`

**Shall:** Seized Schematic shall provide the following properties on mounting panel position (7 source properties, 7 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `panel_pos.angle` | Rotation of the panel placement | decimal | - | - | no |
| `panel_pos.mounting_location` | Where in the enclosure the panel is mounted, such as rear, door or side | integer | - | - | no |
| `panel_pos.mounting_panel_part_number` | Part number of the mounting panel | text | - | - | no |
| `panel_pos.mounting_panel_variant` | Variant of the mounting panel | text | - | - | no |
| `panel_pos.x_position` | Horizontal panel location | decimal | - | - | no |
| `panel_pos.y_position` | Vertical panel location | decimal | - | - | no |
| `panel_pos.z_position` | Depth panel location | decimal | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the mounting panel position through dialog, report, script and import/export with the stated type and unit group.

### PRPA-032 Mounting rail position on busbar adapters `[ext]`

**Shall:** Seized Schematic shall provide the following properties on mounting rail position (6 source properties, 6 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `rail_pos.length` | Rail length | decimal | - | - | no |
| `rail_pos.mounting_rail_part_number` | Part number of the rail | text | - | - | no |
| `rail_pos.mounting_rail_variant` | Variant of the rail | text | - | - | no |
| `rail_pos.x_position` | Horizontal rail location | decimal | - | - | no |
| `rail_pos.y_position` | Vertical rail location | decimal | - | - | no |
| `rail_pos.z_position` | Depth rail location | decimal | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the mounting rail position through dialog, report, script and import/export with the stated type and unit group.

### PRPA-033 Mounting point `[ext]`

**Shall:** Seized Schematic shall provide the following properties on mounting point (3 source properties, 3 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `mount_pt.name_drilling_pattern` | Drilling pattern used at this mounting point | text | - | - | no |
| `mount_pt.offset_x_direction_drilling_pattern` | Horizontal shift of the pattern at this point | decimal | - | - | no |
| `mount_pt.offset_y_direction_drilling_pattern` | Vertical shift of the pattern at this point | decimal | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the mounting point through dialog, report, script and import/export with the stated type and unit group.

### PRPA-034 Assembly and module component `[ext]`

**Shall:** Seized Schematic shall provide the following properties on assembly / module component (8 source properties, 8 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `asm_item.dt` | Device tag of the component | text | - | - | no |
| `asm_item.dt_id` | Identifier suffix completing the component's device tag | text | - | - | no |
| `asm_item.item_number` | Position of the component inside the assembly | text | - | - | no |
| `asm_item.length` | Cut length of the component, for length-based items | decimal | - | - | no |
| `asm_item.part_number` | Part number of the component | text | - | - | no |
| `asm_item.quantity` | How many of the component the assembly contains | integer | - | - | no |
| `asm_item.supplementary_text` | Free note attached to the component | text | - | - | no |
| `asm_item.variant` | Variant of the component part | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the assembly / module component through dialog, report, script and import/export with the stated type and unit group.

### PRPA-035 Accessory entry stored at the part `[ext]`

**Shall:** Seized Schematic shall provide the following properties on accessory entered at part (5 source properties, 5 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `part_acc.accessory_placement` | Name of the placement rule used when the accessory is inserted | text | - | - | no |
| `part_acc.part_number_name` | Part number or database name of the accessory | text | - | - | no |
| `part_acc.record_type` | What the accessory entry refers to: a single part or an accessory list | integer | - | - | no |
| `part_acc.required` | Whether the accessory is always added with the part | boolean | - | - | no |
| `part_acc.variant` | Selected variant of the accessory part | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the accessory entered at part through dialog, report, script and import/export with the stated type and unit group.

### PRPA-036 Accessory list `[ext]`

**Shall:** Seized Schematic shall provide the following properties on accessory list (1 source properties, 1 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `acc_list.insert_complete_accessory_list` | Whether every entry of the list is inserted together with the part | boolean | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the accessory list through dialog, report, script and import/export with the stated type and unit group.

### PRPA-037 Accessory list entry `[ext]`

**Shall:** Seized Schematic shall provide the following properties on accessory list entry (3 source properties, 3 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `acc_list_entry.accessory_placement` | Placement rule applied to this list entry | text | - | - | no |
| `acc_list_entry.part_number` | Part number of the listed accessory | text | - | - | no |
| `acc_list_entry.variant` | Variant of the listed accessory | text | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the accessory list entry through dialog, report, script and import/export with the stated type and unit group.

### PRPA-038 Accessory part in an accessory placement `[ext]`

**Shall:** Seized Schematic shall provide the following properties on accessory in a placement (7 source properties, 7 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `acc_item.base_point` | Which anchor point of the part the offsets are measured from | integer | - | - | no |
| `acc_item.can_be_moved` | Whether the user may relocate the accessory after insertion | boolean | - | - | no |
| `acc_item.installation_variant` | Installation variant used for this accessory placement | text | - | - | no |
| `acc_item.offset_in_x_direction` | Horizontal shift of the accessory from its anchor | decimal | - | - | no |
| `acc_item.offset_in_y_direction` | Vertical shift of the accessory from its anchor | decimal | - | - | no |
| `acc_item.offset_in_z_direction` | Depth shift of the accessory from its anchor | decimal | - | - | no |
| `acc_item.rotation` | Rotation applied to the accessory when placed | decimal | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the accessory in a placement through dialog, report, script and import/export with the stated type and unit group.

### PRPA-039 3D part placement (thermal design) `[ext]`

**Shall:** Seized Schematic shall provide the following properties on 3d part placement (3 source properties, 3 model entries).

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `place3d.thermal_design_discharge_angle` | Direction in which warm air leaves the device, as an angle | decimal | - | - | no |
| `place3d.thermal_design_intake_angle` | Direction from which cooling air enters the device, as an angle | decimal | - | - | no |
| `place3d.thermal_design_maximum_reach` | Greatest distance the discharged air stream travels from the device | coordinate | - | - | no |

**Acceptance:** Every listed key can be read (writable ones also set) on the 3d part placement through dialog, report, script and import/export with the stated type and unit group.
