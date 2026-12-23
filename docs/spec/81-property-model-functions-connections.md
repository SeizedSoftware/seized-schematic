# Property Model: Functions, Connections, Symbols and Layout Objects

## Overview

This section defines the property model for the structural, electrical and layout object classes of Seized Schematic: functions, connections and their points, symbols and symbol libraries, macros, layout spaces and placements, 3D panel-layout functions, mechanical objects, pre-planning and report-side entities (terminal strips, plugs, cables, device list entries), routing topology objects and text-like helper objects.

Every class exposes a flat set of named properties. The same keys are consumed by property dialogs (grouping by category), report and form generators (placeholders and filters), the scripting API (get/set by key), import/export mappings and selection filters. A property is declared once per object class; the registry stores key, value type, unit group, slot count and a computed flag.

## Conventions

- **Keys** are lower_snake_case, derived from the engineering term, unique within an object class. Where the same term occurs both as an editable and as a computed variant, the computed key carries the suffix `_computed` and the editable one `_editable`.
- **Value types:** `text` (single-language), `ml_text` (multilingual text, one value per project language), `integer`, `decimal`, `boolean`, `quantity` (decimal plus unit, tied to a unit group), `coordinate_1d` (single-axis length), `coordinate_xy` (point), `datetime`, `bus_data` (structured bus parameters).
- **Unit groups** (shown as lower-case names such as power, voltage, length) define the allowed units and the conversion to the base unit; a dash means no unit group.
- **Indexed properties** hold N numbered slots (written `x50` and so on). "numbered xK" means the source table lists K numbered variants (for example subdevice 1..12); Seized Schematic models them as one key with K slots addressed by index, so each listed variant is covered.
- **Computed properties** are read-only; their values derive from other properties, from references to other objects ("via reference" in a meaning) or from automatic generation.
- Properties whose names mention an "auto-generated" form hold the system-produced value; the unqualified key holds the user-entered override.
- Meanings are short descriptions; the leading word states the value type in plain language.

## Requirements

### PRPB-001 Function: Data `[core]`

**Shall:** Seized Schematic shall provide the following properties on the function object class (data group), each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `engineering_exchange_guid` | Identifiers other engineering tools know the function by, one per tool | text | - | x12 | - |
| `auxiliary_terminal` | The terminal is an auxiliary one: it adds a placement to its main terminal and is not ordered | boolean | - | - | - |
| `block_property` | Texts composed from other properties by the formats below, one per format | text | - | x100 | computed |
| `bus_interface_name_with_plug_designation` | Bus interface and plug designation in one text, as in X1:P2 | text | - | - | computed |
| `cable_conduit_alternative_cross_section_diameter` | Second cross-section or diameter of the cable, for reduced protective conductors | text | - | - | - |
| `cable_conduit_alternative_cross_section_diameter_with_unit` | Second cross-section or diameter with its unit | text | - | - | computed |
| `cable_conduit_cross_section_diameter` | Cross-section of the conductors, or diameter of the conduit | text | - | - | - |
| `cable_conduit_cross_section_diameter_with_unit` | Cross-section or diameter with its unit | text | - | - | computed |
| `cable_conduit_designation_in_graphic` | Name printed beside the cable line instead of the device tag | ml_text | - | - | - |
| `cable_conduit_length_full` | Length with the unit it was entered in | text | - | - | computed |
| `cable_conduit_length_in_unit_of_the_project` | Length converted to the project's length unit, as a number | quantity | - | - | computed |
| `cable_conduit_length_with_unit` | Length and unit as entered | text | - | - | - |
| `cable_conduit_length_with_unit_of_project` | Length converted to the project's length unit, with the unit | text | - | - | computed |
| `cable_conduit_number_of_connections` | Number of conductors, as in 5 or 4+PE | text | - | - | - |
| `cable_conduit_number_of_connections_and_cross_section` | Number of conductors and cross-section, as in 5x1.5 mm² | text | - | - | computed |
| `cable_conduit_number_of_connections_cross_section_diameter` | Number of conductors, cross-section and length as one text | text | - | - | computed |
| `cable_conduit_screw_connection_size` | Size of the cable gland or screw fitting | quantity | - | - | - |
| `cable_conduit_source_stripping_length` | Length the jacket is removed at the source end | quantity | - | - | - |
| `cable_conduit_target_stripping_length` | Length the jacket is removed at the target end | quantity | - | - | - |
| `cable_conduit_type` | Type designation of the cable, such as NYM-J | text | - | - | - |
| `cable_conduit_type_number_of_connections_cross_section` | Type, number of conductors and cross-section in one text, as in NYM-J 5x1.5 | text | - | - | computed |
| `cable_conduit_type_number_of_connections_cross_section_computed` | The same text as put together from the single values, even when another was entered | text | - | - | computed |
| `cable_conduit_unit_for_alternative_cross_section_diameter` | Unit of the second cross-section or diameter | integer | - | - | - |
| `cable_conduit_unit_for_cross_section_diameter` | Unit of the cross-section or diameter | integer | - | - | - |
| `cable_conduit_unit_for_cross_section_diameter_automatic` | Unit in effect: the one chosen, else the project's | text | - | - | computed |
| `cables_connection_point_length_source` | Extra length needed inside the source device | quantity | - | - | - |
| `cables_connection_point_length_target` | Extra length needed inside the target device | quantity | - | - | - |
| `cables_source` | Device the cable comes from | text | - | - | computed |
| `cables_source_with_plug_designation` | Device the cable comes from, with the plug it is connected to | text | - | - | computed |
| `cables_target` | Device the cable goes to | text | - | - | computed |
| `cables_target_with_plug_designation` | Device the cable goes to, with the plug it is connected to | text | - | - | computed |
| `cables_voltage` | Voltage the cable is used at | quantity | voltage | - | - |
| `change_protection` | The object itself is locked against changes | boolean | - | - | computed |
| `change_protection_hierarchical` | The object is locked, itself or by something above it | boolean | - | - | computed |
| `check_run_messages_available` | The last check run found something to report here | boolean | - | - | computed |
| `coil_voltage` | Voltage the coil is operated at | quantity | voltage | - | - |
| `connection_dimension_all` | Connection sizes of all connection points | text | - | - | - |
| `connection_point_cross_section` | Conductor cross-section the connection points take | quantity | - | - | - |
| `connection_point_designation_with_plug_designation_automatic` | Connection point designations, each behind the plug designation found on the page | text | - | - | computed |
| `connection_point_designation_with_plug_designation` | Connection point designations, each behind the plug designation entered | text | - | - | computed |
| `contact_coil_index` | Number that ties a contact to one of several coils of the device | text | - | - | - |
| `contact_switching_capacity` | Highest load the contact may switch | quantity | power | - | - |
| `cross_reference_external` | Reference to a device in another project or document, entered by hand | text | - | - | - |
| `cross_reference_only_main_functions` | Cross-reference that lists main functions only | text | - | - | computed |
| `cross_reference_to_plug_counterpiece` | Where the mating plug or pin is placed | text | - | - | computed |
| `dt_id` | Fixed number of the device tag, for numbering that must survive renaming | text | - | - | - |
| `device_group` | Group of devices this function belongs to | integer | - | - | - |
| `distributed_terminal` | The terminal is drawn in several places but is one terminal | boolean | - | - | - |
| `distributed_terminals_cross_reference` | Where the other placements of the distributed terminal are | text | - | - | computed |
| `engraving_text` | Text engraved on the label of the device | ml_text | - | - | - |
| `online_parts_portal_configurator` | Configuration the device was put together with in the manufacturer's portal | text | - | - | - |
| `online_parts_portal_configurator_supplementary_field` | Further data the manufacturer's portal returned | text | - | - | - |
| `function_definition_of_main_function` | Function definition of the device's main function | ml_text | - | - | computed |
| `function_template_description` | Description of the function template of the part this function fills | ml_text | - | - | computed |
| `function_template_template_group_multi_line` | Group of the function template the function was placed from | text | - | - | computed |
| `function_text` | What the function does in the plant, such as "Pump on" | ml_text | - | - | - |
| `function_text_automatic` | Own function text, else the path function text above or below it | ml_text | - | - | computed |
| `function_text_common` | Function text shared by all functions of the device; empty when they differ | ml_text | - | - | computed |
| `function_text_of_main_function` | Function text of the device's main function | ml_text | - | - | computed |
| `grouped_by_device` | The device consists of more than one function | boolean | - | - | computed |
| `hose_line_identification` | Identification of the hose line for inspections | text | - | - | - |
| `hose_line_length` | Length of the hose line including its fittings | quantity | - | - | - |
| `ids_for_net_based_connections` | Net the function's connections belong to | text | - | - | - |
| `item_number_list` | Bill of materials item numbers of the function's parts | text | - | - | computed |
| `legend_item` | Number of the device in the enclosure legend | integer | - | - | - |
| `level` | Level of a multi-level terminal the function stands for | integer | - | - | - |
| `macro_id` | Identifier that ties the function to its planning object when a macro is inserted | text | - | - | - |
| `main_terminal` | The terminal represents its place on the strip and carries the part | boolean | - | - | - |
| `manual_cross_reference` | Cross-reference entered by hand | text | - | - | - |
| `manual_saddle_jumpers_external` | Terminals bridged by hand on the external side | text | - | x1 | - |
| `manual_saddle_jumpers_internal` | Terminals bridged by hand on the internal side | text | - | x1 | - |
| `manufacturing_date` | Date the device was made | datetime | - | - | - |
| `material` | Material of the item | ml_text | - | - | - |
| `max_working_pressure` | Highest pressure the device may be operated at | quantity | - | - | - |
| `message_text` | Messages of the last check run for this object | text | - | - | computed |
| `mounting_panel_identifying` | Mounting panel the device is placed on | text | - | - | computed |
| `mounting_site_of_mounting_panel` | Mounting location of the panel the device is placed on | ml_text | - | - | computed |
| `nominal_pressure_level` | Pressure rating of the line or device, such as PN 16 | text | - | - | - |
| `number_of_connections_used_single_line_cables` | Number of conductors a single-line cable uses | integer | - | - | computed |
| `output_group` | Group reports sort or split their output by | text | - | - | - |
| `overview_cross_reference` | Where the device appears on overview pages | text | - | - | computed |
| `pipe_class` | Pipe class the line has to comply with | text | - | - | - |
| `plug_designation` | Plug or connector the connection points belong to, such as X2 | text | - | - | - |
| `plug_designation_automatic` | Own plug designation, else the nearest one on the page | text | - | - | computed |
| `plugs_coding` | Mechanical coding that prevents wrong mating | text | - | - | - |
| `plugs_number_of_pins` | Number of contacts of the plug | text | - | - | - |
| `potential_type_of_connection_points` | Potential type all connection points share; empty when they differ | integer | - | - | computed |
| `pressure_level` | Pressure rating the device is used at | quantity | - | - | - |
| `state` | States of the device, such as spare or existing, one per entry | ml_text | - | x10 | - |
| `subtrade_of_part_reference` | Specialised field of each part, one per part row | ml_text | - | x50 | - |
| `supplementary_field` | Free fields for your own data | ml_text | - | x1000 | - |
| `technical_characteristics` | Characteristic data shown at the symbol, such as 10 A | text | - | - | - |
| `technical_characteristics_of_main_function` | Technical characteristics of the device's main function | text | - | - | computed |
| `topology_connection_point_extra_length` | Length added where the cable enters the device in the topology | quantity | - | - | - |
| `topology_routing_length` | Length of the routing path, entered by hand | quantity | - | - | - |
| `topology_routing_path_types` | Kinds of routing path the cable or connection runs through | ml_text | - | - | computed |
| `topology_routing_track` | Routing paths the cable or connection runs through, in order | text | - | - | - |
| `topology_structure` | Structure the routing point leads to | text | - | - | - |
| `torsion_angle` | Angle between the two fittings of the hose line | text | - | - | - |
| `trade` | Trade the function belongs to, such as electrical engineering or hydraulics | integer | - | - | - |
| `width` | Width of the item | coordinate_1d | - | - | - |
| `x_extension_of_part` | Width of the function's first part | decimal | - | - | computed |
| `y_extension_of_part` | Height of the function's first part | decimal | - | - | computed |

**Acceptance:** Each of the 103 keys exists on the function object class (data group) with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-002 Function: PLC data `[core]`

**Shall:** Seized Schematic shall provide the following properties on the function object class (plc data group), each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `address_range_vendor_step_classic` | Address range of the card as STEP 7 Classic writes it | text | - | - | - |
| `address_range_vendor_step_classic_editable` | Address range for STEP 7 Classic when it differs from the computed one | text | - | - | - |
| `bus_coupler_head_station` | The box is the bus coupler or head station of its rack | boolean | - | - | - |
| `bus_distribution_device` | The device passes the bus on, such as a switch or hub | boolean | - | - | - |
| `bus_system` | Bus system of the card or port, such as PROFINET | integer | - | - | - |
| `cpu` | The PLC box is a CPU | boolean | - | - | - |
| `cpu_indirect` | CPU the card belongs to, taken from its rack | text | - | - | computed |
| `cpu_name` | Name of the CPU, one per CPU of the device | text | - | x128 | - |
| `cpu_name_computed` | Name of the CPU with its station, as addresses use it | text | - | - | computed |
| `channel_designation` | Channel the connection point belongs to | text | - | - | - |
| `channel_designation_automatic` | Own channel designation, else that of the neighbouring connection point | text | - | - | computed |
| `channel_designation_automatic_suppress_search` | No channel designation is taken from neighbouring connection points | boolean | - | - | - |
| `configuration_project_at_plc_boxes_and_bus_ports` | PLC project the card is configured in | text | - | - | - |
| `configuration_project_indirect` | PLC project, taken from the card the function belongs to | text | - | - | computed |
| `connected_plc_address` | PLC address the function is wired to, entered by hand | text | - | - | - |
| `connected_plc_address_automatic` | PLC address found by following the wiring | text | - | - | computed |
| `data_type` | Data type of the PLC signal, such as BOOL or INT | text | - | - | - |
| `deactivated_i_o_connection_point` | The input or output is switched off in the PLC configuration | boolean | - | - | - |
| `device_description_file_name` | Device description file, such as a GSDML file | text | - | - | - |
| `device_description_index_in_file` | Entry of the device within its description file | text | - | - | - |
| `do_not_include_in_addressing` | Automatic addressing skips this connection point | boolean | - | - | - |
| `drive` | Drive objects of the device, one per drive | text | - | x64 | - |
| `drive_device_type` | Type of the drive as its configuration software names it | text | - | - | - |
| `integrated_module` | The module is built into its device and has no slot of its own | boolean | - | - | - |
| `logical_network_name_indirect` | Logical network, taken from the card when none is entered | text | - | - | computed |
| `manage_bus_ports_at_the_superior_device` | The bus ports are exchanged with the PLC software at the superior device | boolean | - | - | - |
| `object_description` | Description of the object in the PLC project | text | - | - | - |
| `plc_address` | Address of the input or output, such as I0.3 | text | - | - | - |
| `plc_card_is_placed_on_head_station` | The card is plugged in at the head station itself | boolean | - | - | - |
| `plc_card_is_placed_on_rack_id` | Rack the card is plugged into | text | - | - | - |
| `plc_card_is_placed_on_rack_id_indirect` | Rack, taken from the card the function belongs to | text | - | - | computed |
| `plc_card_name` | Name of the card in the PLC project | text | - | - | - |
| `plc_device_data_length_inputs` | Input data the device exchanges, in bytes | text | - | - | - |
| `plc_device_data_length_outputs` | Output data the device exchanges, in bytes | text | - | - | - |
| `plc_device_templateidentifier` | Identifier of the device template in the PLC software | text | - | - | - |
| `plc_object_id_at_functions` | Identifier of the object in the PLC project | text | - | - | - |
| `plc_station_id` | Identifier of the station | text | - | - | - |
| `plc_station_id_indirect` | Identifier of the station, taken from the card's rack | text | - | - | computed |
| `plc_station_templateidentifier` | Identifier of the station template in the PLC software | text | - | - | - |
| `plc_station_type` | Type of the station | text | - | - | - |
| `plc_subdevice_data_length_inputs` | Input data of each subdevice, in bytes | text | - | numbered x12 | - |
| `plc_subdevice_data_length_outputs` | Output data of each subdevice, in bytes | text | - | numbered x12 | - |
| `plc_subdevice_device_description_index_in_file` | Entry of each subdevice within the device description file | text | - | numbered x12 | - |
| `plc_subdevice_name` | Name of each subdevice | text | - | numbered x12 | - |
| `plc_subdevice_plc_type_designation` | Type designation of each subdevice | text | - | numbered x12 | - |
| `plc_subdevice_position_slot_module` | Slot of each subdevice | text | - | numbered x12 | - |
| `plc_subdevice_safety_address_lower_value` | Lowest safety address of each subdevice | text | - | numbered x12 | - |
| `plc_subdevice_safety_address_source` | Source address (F-source) of each subdevice | text | - | numbered x12 | - |
| `plc_subdevice_safety_address_target` | Target address (F-destination) of each subdevice | text | - | numbered x12 | - |
| `plc_subdevice_safety_address_upper_value` | Highest safety address of each subdevice | text | - | numbered x12 | - |
| `plc_subdevice_start_address_inputs` | First input address of each subdevice | text | - | numbered x12 | - |
| `plc_subdevice_start_address_outputs` | First output address of each subdevice | text | - | numbered x12 | - |
| `plc_subdevice_index` | Subdevice the connection point belongs to | integer | - | - | - |
| `plc_type_designation` | Type designation of the card, as the PLC software expects it | text | - | - | - |
| `plc_specific_settings` | Settings only one PLC manufacturer uses | text | - | - | - |
| `physical_network_bus_id_item_number` | Address of the port on the bus, such as a node number | text | - | - | - |
| `physical_network_bus_id_item_number_indirect` | Bus address, taken from the card when none is entered | text | - | - | computed |
| `physical_network_name` | Bus line the port is connected to | text | - | - | - |
| `physical_network_name_indirect` | Bus line, taken from the card when none is entered | text | - | - | computed |
| `plug_designation_automatic_suppress_search` | No plug designation is taken from neighbouring connection points | boolean | - | - | - |
| `position_slot_module` | Slot the card is plugged into | text | - | - | - |
| `position_slot_module_indirect` | Slot, taken from the card the function belongs to | text | - | - | computed |
| `power_supply` | The PLC box is a power supply module | boolean | - | - | - |
| `process_object` | Object of the process the signal belongs to | text | - | - | - |
| `rack` | Number of the rack | text | - | - | - |
| `safety_address_lower_value` | Lowest safety address of the card | text | - | - | - |
| `safety_address_source` | Source address (F-source) of the fail-safe card | text | - | - | - |
| `safety_address_target` | Target address (F-destination) of the fail-safe card | text | - | - | - |
| `safety_address_upper_value` | Highest safety address of the card | text | - | - | - |
| `signal_range` | Range of the analog signal, such as 4..20 mA | text | - | - | - |
| `start_address_of_plc_card` | First address of the card | text | - | - | - |
| `start_address_of_plc_card_indirect` | First address, taken from the card the function belongs to | text | - | - | computed |
| `start_address_of_plc_card_editable` | First address when it differs from the assigned one | text | - | - | - |
| `start_address_of_plc_card_indirect_computed` | First address that counts for the function: its subdevice's, else its card's | text | - | - | computed |
| `subslot` | Subslot within the slot | text | - | - | - |
| `symbolic_address` | Name of the signal in the PLC program | text | - | - | - |
| `symbolic_address_automatic` | Own symbolic address, else the one built by the project's format | text | - | - | computed |
| `symbolic_address_determined` | Symbolic address built by the project's format from the connected sensor or actuator | text | - | - | computed |
| `symbolic_address_group` | Tag table the symbolic address is kept in | text | - | - | - |
| `symbolic_address_udt_data_type` | User-defined data type (UDT) the address belongs to | text | - | - | - |
| `symbolic_address_udt_name` | Name of the variable of that user-defined type | text | - | - | - |
| `version` | Firmware version of the card | text | - | - | - |
| `without_sensor_actuator_search_for_symbolic_address` | The symbolic address is built without looking for the connected sensor or actuator | boolean | - | - | - |

**Acceptance:** Each of the 83 keys exists on the function object class (plc data group) with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-003 Function: Settings `[core]`

**Shall:** Seized Schematic shall provide the following properties on the function object class (settings group), each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `allow_manual_cable_selection_only` | Automatic cable selection leaves this cable alone | boolean | - | - | - |
| `allow_multiple_pe_conductors` | Checks accept more than one protective conductor in the cable | boolean | - | - | - |
| `allow_same_designations` | Checks accept the same designation twice on this strip or plug | boolean | - | - | - |
| `allow_shields_connected_on_both_sides` | Checks accept a shield that is earthed at both ends | boolean | - | - | - |
| `automatically_generated` | The program created the function; generating again replaces it | boolean | - | - | - |
| `cable_assignment_diagram_form` | Form for this cable's assignment diagram, instead of the project's | text | - | - | - |
| `cable_diagram_form` | Form for this cable's cable diagram, instead of the project's | text | - | - | - |
| `cable_name_includes_source_target` | The cable's name is numbered with its source and target | boolean | - | - | - |
| `cable_connection_diagram_form` | Form for this cable's connection diagram, instead of the project's | text | - | - | - |
| `cables_exchange_source_and_target` | Source and target of the cable are swapped | boolean | - | - | - |
| `continue_numbering_with_plc_data_beyond_this_function` | Numbering by PLC address goes on through this device | boolean | - | - | - |
| `continuous_connection_between_the_connection_points` | Which connection points count as connected through the device | integer | - | - | - |
| `cross_reference_display` | Where the cross-reference is shown: at the main function, at each function or not at all | integer | - | - | - |
| `cross_reference_display_auxiliary_function_as_main_function` | The auxiliary function shows its cross-reference like a main function | boolean | - | - | - |
| `cross_reference_display_display` | Form of the cross-reference: as text, as contact image or as a table | integer | - | - | - |
| `cross_reference_display_max_number_of_cross_references` | Number of references after which the rest are left out | integer | - | - | - |
| `cross_reference_display_number_of_rows_columns` | Number of references per row or column | integer | - | - | - |
| `dt_adoption_search_direction` | Direction in which an empty device tag is looked for on the page | integer | - | - | - |
| `disable_resizing` | The box keeps its size when its content changes | boolean | - | - | - |
| `distributed_terminal_index` | Number that keeps placements of the same distributed terminal together | text | - | - | - |
| `do_not_use_cable_when_adding_up_cable` | The cable is left out when cable lengths are added up | boolean | - | - | - |
| `do_not_use_main_terminals` | Reports count each terminal function instead of main terminals only | boolean | - | - | - |
| `enclosure_legend_form` | Form for this enclosure's legend, instead of the project's | text | - | - | - |
| `form_for_wiring_diagram` | Form for this device's connection diagram, instead of the project's | text | - | - | - |
| `graphical_display_in_reports` | Symbols reports draw for the function, one per report column | text | - | x10 | - |
| `insert_from_macro_as_unplaced` | The function stays unplaced when its macro is inserted | boolean | - | - | - |
| `labeling_type` | Label the device is marked with | text | - | - | - |
| `manage_unplaced_auxiliary_functions_at_the_main_function` | Unplaced auxiliary functions are edited at the main function | boolean | - | - | - |
| `no_output_to_cable_diagram` | The cable is left out of cable diagrams | boolean | - | - | - |
| `no_output_to_cable_overview` | The cable is left out of the cable overview | boolean | - | - | - |
| `no_output_to_cable_connection_diagram` | The cable is left out of cable connection diagrams | boolean | - | - | - |
| `no_output_to_terminal_plug_diagram` | The strip or plug is left out of terminal and plug diagrams | boolean | - | - | - |
| `no_output_to_terminal_line_up_diagram` | The strip is left out of terminal line-up diagrams | boolean | - | - | - |
| `no_output_to_terminal_connection_pin_connection_diagram` | The strip or plug is left out of terminal and pin connection diagrams | boolean | - | - | - |
| `no_output_to_terminal_strip_plug_overview` | The strip or plug is left out of the overview | boolean | - | - | - |
| `numbered_using_plc_data` | Connections at this device are numbered by their PLC address | boolean | - | - | - |
| `plc_diagram_form` | Form for this card's PLC diagram, instead of the project's | text | - | - | - |
| `part_is_included_in_a_module` | The part comes with a module and is not ordered by itself, one entry per part row | boolean | - | x50 | - |
| `prevent_numbering_with_plc_data` | Connections at this device are not numbered by a PLC address | boolean | - | - | - |
| `saddle_jumper_option` | How the terminal may be bridged with saddle jumpers | integer | - | - | - |
| `sort_code_terminal_pin` | Place of the terminal or pin in its strip or plug | text | - | - | - |
| `sorting_graphical` | The strip is ordered by the placements on the pages instead of sort codes | boolean | - | - | - |
| `special_cable` | The cable is made to order and is not picked from the parts list | boolean | - | - | - |
| `suppress_generation_of_the_enclosure_legend` | No legend is generated for this enclosure | boolean | - | - | - |
| `suppress_in_device_tag_list_if_filtered` | The device is left out of device tag lists that filter by this mark | boolean | - | - | - |
| `switching_jumper_external` | Switching jumper on the external side: none, open or closed | integer | - | - | - |
| `switching_jumper_internal` | Switching jumper on the internal side: none, open or closed | integer | - | - | - |
| `switching_lock` | The device has a latching mechanism | boolean | - | - | - |
| `terminal_plug_connection_diagram_form` | Form for this strip's or plug's connection diagram, instead of the project's | text | - | - | - |
| `terminal_plug_diagram_form` | Form for this strip's or plug's diagram, instead of the project's | text | - | - | - |
| `terminal_category` | Category of the terminal, such as feed-through or fuse terminal | integer | - | - | - |
| `terminal_opened` | The disconnect terminal is drawn and reported open | boolean | - | - | - |
| `terminal_strips_allow_same_designations_within_multi_level` | Checks accept the same designation on the levels of one terminal | boolean | - | - | - |
| `terminal_with_led` | The terminal has a built-in LED | boolean | - | - | - |
| `terminal_with_plug_in_adapter` | The terminal takes a plug-in adapter | boolean | - | - | - |
| `terminal_device_position` | Position of the terminal's housing on the strip; levels of one terminal share it | text | - | - | - |
| `use_connected_devices_as_source_and_target` | Source and target are the devices at the cable's ends, not what the project's rules find | boolean | - | - | - |

**Acceptance:** Each of the 57 keys exists on the function object class (settings group) with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-004 Function: Function data / uncategorized / Part / Bus data / Status / Devices `[core]`

**Shall:** Seized Schematic shall provide the following properties on the function object class (function data/no category/part/bus data/status/devices group), each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `connection_dimension_source` | Size of the connection at the source end, such as G3/4 | text | - | - | - |
| `connection_dimension_target` | Size of the connection at the target end, such as G3/4 | text | - | - | - |
| `connection_point_cross_section_diameter_all` | Cross-section or diameter of every connection point in one text | quantity | - | - | - |
| `connection_point_cross_section_diameter_all_depending_on` | Cross-sections or diameters of the connection points of the part in use | quantity | - | - | - |
| `connection_point_descriptions_all` | Descriptions of every connection point in one text | text | - | - | - |
| `connection_point_designations_all` | Designations of every connection point in one text | text | - | - | - |
| `connection_point_logic_allow_identical_connection_point` | Checks accept another point with the same designation, per connection point | boolean | - | x1000 | - |
| `connection_point_logic_cable_connection_point` | Connections at the point are cable connections, per connection point | boolean | - | x1000 | - |
| `connection_point_logic_connection_point_type` | What is connected at the point, such as a conductor or a fluid line, per connection point | integer | - | x1000 | - |
| `connection_point_logic_consumer_source_to` | Points the connection point feeds or is fed from, per connection point | text | - | x1000 | - |
| `connection_point_logic_external` | The point faces the outside of the enclosure, per connection point | boolean | - | x1000 | - |
| `connection_point_logic_intrinsic_safety_possible` | The point may be part of an intrinsically safe circuit, per connection point | boolean | - | x1000 | - |
| `connection_point_logic_number_of_saddle_jumpers_allowed` | Saddle jumpers the point takes, per connection point | integer | - | x1000 | - |
| `connection_point_logic_number_of_targets_allowed` | Connections the point takes, per connection point | integer | - | x1000 | - |
| `connection_point_logic_potential_type` | Potential the point carries, such as L, N or PE, per connection point | integer | - | x1000 | - |
| `connection_point_logic_pressure_control_port` | Role of the port in a valve: pressure, control or working port, per connection point | integer | - | x1000 | - |
| `connection_point_logic_source_target` | Whether the point is a source or a target, per connection point | integer | - | x1000 | - |
| `connection_point_logic_symbol_connection_point` | Point of the symbol that stands for this connection point, per connection point | integer | - | x1000 | - |
| `connection_point_logic_target_tracking_plc_to` | Points a search for the connected PLC address goes on to, per connection point | text | - | x1000 | - |
| `connection_point_logic_transfer_potential_to` | Points that carry the same potential, per connection point | text | - | x1000 | - |
| `connection_point_logic_type_of_signal` | Kind of signal at the point, such as sensor or actuator, per connection point | integer | - | x1000 | - |
| `device_protection` | The function is locked against deletion | boolean | - | - | computed |
| `function_definition` | Kind of function, such as NO contact or three-phase motor | ml_text | - | - | computed |
| `function_definition_area` | Field within the discipline the function definition belongs to | ml_text | - | - | computed |
| `function_definition_category` | Category of the function definition, such as Coils and contacts | ml_text | - | - | computed |
| `function_definition_category_group_definition` | Category, group and definition by their numbers | text | - | - | - |
| `function_definition_description` | Full path of the function definition, from the discipline down | ml_text | - | - | computed |
| `function_definition_group` | Group of the function definition, such as Relays and contactors | ml_text | - | - | computed |
| `main_function` | The function represents its device and carries the parts | boolean | - | - | - |
| `net_connecting` | The function joins the nets at its connection points into one | boolean | - | - | - |
| `safety_function` | The function is part of a safety circuit | boolean | - | - | - |
| `with_signal_isolation` | Input and output of the function are electrically isolated | boolean | - | - | - |
| `all_placements` | Every place the device is drawn, in page order | text | - | x50 | computed |
| `alternative_ring_bus_fieldbus` | Second path of a ring bus, one per communication unit | text | - | x10 | - |
| `assembly_structure` | Place of the part in its assembly, one entry per part row | text | - | x50 | - |
| `cable_conduit_length` | Length of the cable or conduit, in the unit beside it | decimal | - | - | - |
| `cable_conduit_unit_of_length` | Unit of the length | integer | - | - | - |
| `can_have_parts_data` | Parts can be entered at this function | boolean | - | - | computed |
| `channel_designation_determined` | Channel designation found by following the wiring | text | - | - | - |
| `communication_unit_at_plc_connection_points` | Communication unit the connection point belongs to | text | - | - | - |
| `communication_unit_at_communication_units` | Name of each communication unit | text | - | x10 | - |
| `configuration_project_at_communication_units` | PLC project of each communication unit | text | - | x10 | - |
| `connection_dimension` | Size of each connection point, such as a bolt or tube diameter | quantity | - | x1000 | - |
| `connection_point_designation` | Designations of the connection points, such as 13 and 14 | text | - | open | - |
| `contact_image_display` | Whether, and where, the contact image is shown | integer | - | - | - |
| `domain_postfix` | Domain of each communication unit | text | - | x10 | - |
| `end_ip_address` | Last IP address of each address range | text | - | x10 | - |
| `id_for_net_based_connections` | Net each connection point belongs to | text | - | x100 | - |
| `identifier_for_reports` | Identifier reports use for each part, one entry per part row | text | - | x50 | computed |
| `mac_address` | MAC address of each communication unit | text | - | x10 | - |
| `name_of_target_connection_point` | What each connection point is connected to, with displayed device tags | text | - | x1000 | computed |
| `name_of_target_connection_point_full` | What each connection point is connected to, with full device tags | text | - | x1000 | computed |
| `node_group_ring_bus_fieldbus` | Group of ring nodes each communication unit belongs to | text | - | x10 | - |
| `object_id_of_communication_unit` | Identifier of each communication unit | text | - | x10 | - |
| `plc_object_id_at_communication_units` | Identifier of each communication unit in the PLC project | text | - | x10 | - |
| `service_info_ring_bus_fieldbus` | Service data of each node on the ring bus | text | - | x10 | - |
| `start_ip_address` | First IP address of each address range | text | - | x10 | - |
| `suppl_field_for_terminal_vendor_project_export_data` | Further data for the terminal manufacturer's planning software | text | - | x1000 | - |
| `supplementary_field` | Free field of each communication unit | text | - | x10; numbered x10 | - |
| `use_dhcp` | The communication unit gets its IP address from a DHCP server | boolean | - | x10 | - |
| `assembly` | Assembly each part belongs to, one entry per part row | text | - | x50 | - |
| `assembly_variant` | Variant of that assembly, one entry per part row | text | - | x50 | - |
| `engineering_exchange_guid_accessories` | Identifiers other engineering tools know the accessories by, one per part row | text | - | x50 | - |
| `function_group` | Functions each part serves, one entry per part row | text | - | x50 | - |
| `harness_tool_guid` | Identifiers the wire harness tool knows the parts by, one per part row | text | - | x50 | - |
| `image_file_part` | Image of each part | text | - | x50 | computed |
| `item_number` | Bill of materials item number of each part | text | - | x50 | - |
| `part_allocation` | How each part came to the device: by hand, by part selection or by a macro | integer | - | x50 | - |
| `part_group` | Group of each part in the bill of materials | text | - | x50 | - |
| `part_number` | Part numbers of the device, one entry per part row | text | - | x50 | - |
| `part_variant` | Variant of each part | text | - | x50 | - |
| `part_designation` | Designation of each part, from the parts data | ml_text | - | x50; numbered x3 | computed |
| `part_external_document` | Documents linked to the first part | text | - | x50; numbered x20 | computed |
| `record_type` | Whether each part is a component, an assembly or a module | integer | - | x50 | - |
| `safety_related_values_use_case_in_use` | Which of the part's safety use cases applies, one entry per part row | integer | - | x50 | - |
| `sorting_of_part_on_terminal_strip` | Place of each accessory part on the terminal strip | text | - | x50 | - |
| `type_designation_of_part` | Type number of each part, from the parts data | text | - | x50 | computed |
| `used_drilling_pattern` | Drilling pattern used for each part | integer | - | x50 | - |
| `bus_interface_main_bus_port` | The bus port carries the data of its interface; the others only repeat it | boolean | - | - | - |
| `bus_interface_main_bus_port_indirect` | Main bus port, taken from the card when nothing is entered | boolean | - | - | computed |
| `bus_interface_name` | Name of the bus interface, such as X1 | text | - | - | - |
| `bus_interface_name_indirect` | Bus interface, taken from the card when none is entered | text | - | - | computed |
| `bus_system_indirect` | Bus system, taken from the card when none is entered | integer | - | - | computed |
| `configuration_project_automatic_at_bus_ports` | PLC project, taken from the card the bus port belongs to | text | - | - | computed |
| `dns_industrial_ethernet_device_name` | Device name on the Ethernet network | text | - | - | - |
| `data_transfer_rate` | Transfer rate of the bus, such as 100 Mbit/s | text | - | - | - |
| `ignore_missing_bus_id` | Checks accept that the port has no bus address | boolean | - | - | - |
| `logical_network_bus_port_is_master` | The port is the master or controller of its network | boolean | - | - | - |
| `logical_network_name` | Logical network the port takes part in, such as the PROFINET IO system | text | - | - | - |
| `mastersystemid` | Number of the master system in the PLC project | text | - | - | - |
| `other_bus_system_name` | Name of the bus system when it is not in the list | text | - | - | - |
| `physical_network_bus_id_item_number` | Second address of the port on the bus | text | - | - | - |
| `physical_network_bus_id_item_number_indirect` | Second bus address, taken from the card when none is entered | text | - | - | computed |
| `standard_gateway` | IP address of the router | text | - | - | - |
| `subnet_mask` | Subnet mask of the network | text | - | - | - |
| `function_exists_with_additional_representation_fluid_power` | The device is also drawn in an additional fluid power representation | boolean | - | - | computed |
| `function_exists_with_additional_representation_multi_line` | The device is also drawn in an additional multi-line representation | boolean | - | - | computed |
| `function_exists_with_additional_representation_p_and_i` | The device is also drawn in an additional P&I representation | boolean | - | - | computed |
| `function_exists_with_function_overview_fluid_power` | The device is drawn in a fluid power function overview | boolean | - | - | computed |
| `function_exists_with_functional_representation_type` | The device is drawn in a functional representation | boolean | - | - | computed |
| `function_exists_with_multi_line_representation_type` | The device is drawn on a multi-line schematic | boolean | - | - | computed |
| `function_exists_with_overview_representation_type` | The device is drawn on an overview page | boolean | - | - | computed |
| `function_exists_with_p_and_i_diagram_representation` | The device is drawn on a P&I diagram | boolean | - | - | computed |
| `function_exists_with_pair_cross_reference_representation_type` | The device has a pair cross-reference beside its coil | boolean | - | - | computed |
| `function_exists_with_single_line_representation_type` | The device is drawn on a single-line schematic | boolean | - | - | computed |
| `function_exists_with_topology_representation_type` | The device is placed in the topology | boolean | - | - | computed |
| `marked_for_deletion` | The function is removed at the next clean-up | boolean | - | - | - |
| `additional_identifying_name_element` | What tells the function apart from others with the same device tag | text | - | - | computed |
| `connection_point_designation_with_displayed_dt` | Displayed device tag before each connection point designation | text | - | - | computed |
| `name_complete_with_connection_point_designations` | Full device tag and the designations of all connection points | text | - | - | computed |
| `plc_address_with_displayed_dt` | Displayed device tag and PLC address | text | - | - | computed |
| `terminal_pin_designation` | Designation of the terminal or pin, such as 1 or PE | text | - | - | - |
| `terminal_pin_description` | Remark on the terminal or pin | text | - | - | - |

**Acceptance:** Each of the 113 keys exists on the function object class (function data/no category/part/bus data/status/devices group) with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-005 Function: Formats / General / Revision `[core]`

**Shall:** Seized Schematic shall provide the following properties on the function object class (formats/general/revision group), each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `block_property_format` | Formats the block properties are composed by, one per block property | text | - | x100 | - |
| `block_property_format_function_text_automatic` | Format that composes the automatic function text | text | - | - | - |
| `format_of_displayed_dt` | Format the displayed device tag is written in, instead of the standard one | text | - | - | - |
| `format_of_full_dt` | Format the full device tag is written in, instead of the standard one | text | - | - | - |
| `separator_for_terminal_strip_and_plug_definitions` | Sign between the strip's or plug's device tag and a designation in it | text | - | - | computed |
| `dt_identifying_of_device_group_main_function` | Device tag of the main device of its group | text | - | - | computed |
| `device_group_main_function` | The device is a main device of its group | boolean | - | - | computed |
| `revision_contact_image_text_for_property_comparison` | Contact image as text, so that a project comparison notices changes in it | text | - | - | computed |

**Acceptance:** Each of the 8 keys exists on the function object class (formats/general/revision group) with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-006 Function (base object) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the function (base object) object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `circuit_number` | Circuit part of a fluid device tag: the 1 in V1.5 | text | - | - | computed |
| `dt_displayed` | Device tag as shown at the symbol, shortened to what the surroundings do not say | text | - | - | computed |
| `dt_full` | Complete device tag with all structure identifiers | text | - | - | computed |
| `dt_identifying` | Device tag with the structure identifiers that make it unique | text | - | - | computed |
| `dt_project_structures_only` | Structure identifiers of the device tag without the device itself | text | - | - | computed |
| `dt_subordinate_identifier` | Letters of a nested device: the K in A1-K2 | text | - | - | computed |
| `dt_subordinate_prefix` | Prefix of a nested device | text | - | - | computed |
| `dt_subordinate_subcounter` | Second number of a nested device: the 3 in A1-K2.3 | text | - | - | computed |
| `dt_subordinate_counter` | Number of a nested device: the 2 in A1-K2 | text | - | - | computed |
| `dt_subordinate_without_project_structures` | Nested device alone: K2 of A1-K2 | text | - | - | computed |
| `dt_subordinate_without_project_structures_with_preceding_sign` | Nested device alone with its sign: -K2 of A1-K2 | text | - | - | computed |
| `dt_superior_without_project_structures` | Device around a nested device: A1 of A1-K2 | text | - | - | computed |
| `dt_superior_without_project_structures_with_preceding_sign` | Device around a nested device with its sign: -A1 of A1-K2 | text | - | - | computed |
| `dt_counter` | Number of the device: the 2 in K2 | text | - | - | computed |
| `dt_identifier` | Letters of the device: the K in K2 | text | - | - | computed |
| `dt_prefix` | What stands before the letters of the device: the 1 in 1K2 | text | - | - | computed |
| `dt_subcounter` | Second number of the device: the 3 in K2.3 | text | - | - | computed |
| `function_designation_main_identifier_description` | Description of the function designation's first level | ml_text | - | - | computed |
| `function_designation_visible` | Function designation when the surroundings do not already state it | text | - | - | computed |
| `functional_assignment_visible` | Functional assignment when the surroundings do not already state it | text | - | - | computed |
| `higher_level_function_number_main_identifier` | First level of the higher-level function number | text | - | - | computed |
| `higher_level_function_number_visible` | Higher-level function number when the surroundings do not already state it | text | - | - | computed |
| `installation_site_sub_identifier_complete` | Installation site without its first level | text | - | - | computed |
| `installation_site_visible` | Installation site when the surroundings do not already state it | text | - | - | computed |
| `item_number` | Component part of a fluid device tag: the 5 in V1.5 | text | - | - | computed |
| `location_designation_visible` | Mounting location when the surroundings do not already state it | text | - | - | computed |
| `media_code` | Medium part of a fluid device tag, such as P for pneumatics | text | - | - | computed |
| `name_full` | Full device tag, for terminals and pins with their designation | text | - | - | computed |
| `name_identifying` | Unique device tag, for terminals and pins with their designation | text | - | - | computed |
| `name_visible` | Displayed device tag, for terminals and pins with their designation | text | - | - | computed |
| `product_main_identifier_description` | Description of the product aspect's first level | ml_text | - | - | computed |
| `product_visible` | Product aspect when the surroundings do not already state it | text | - | - | computed |
| `user_defined_structure` | User-defined structure identifier of the function | text | - | - | - |
| `user_defined_structure_main_identifier` | First level of the user-defined structure | text | - | - | computed |
| `user_defined_structure_sub_identifier_complete` | User-defined structure without its first level | text | - | - | computed |
| `user_defined_structure_visible` | User-defined structure when the surroundings do not already state it | text | - | - | computed |
| `representation_type` | Diagram the function is drawn for, such as multi-line, single-line or overview | integer | - | - | - |
| `dt_full_without_project_structures` | Device alone, nested devices included: A1-K2 | text | - | - | computed |
| `dt_full_without_project_structures_with_preceding_sign` | Device alone with its sign, nested devices included: -A1-K2 | text | - | - | computed |
| `dt_identifying_without_subordinate_dt` | Unique device tag of the device around a nested device | text | - | - | computed |
| `dt_subordinate_application` | Application number within a nested device's tag | text | - | - | computed |
| `dt_subordinate_column` | Column number within a nested device's tag, for page-based numbering | text | - | - | computed |
| `dt_subordinate_page` | Page number within a nested device's tag, for page-based numbering | text | - | - | computed |
| `dt_subordinate_row` | Row within a nested device's tag, for page-based numbering | text | - | - | computed |
| `dt_subordinate_section` | Section number within a nested device's tag | text | - | - | computed |
| `dt_subordinate_subpage` | Subpage within a nested device's tag, for page-based numbering | text | - | - | computed |
| `dt_subordinate_supplementary_field` | Free parts of a nested device's tag | text | - | numbered x5 | computed |
| `dt_application` | Application number within the device tag | text | - | - | computed |
| `dt_column` | Column number within the device tag, for page-based numbering | text | - | - | computed |
| `dt_page` | Page number within the device tag, for page-based numbering | text | - | - | computed |
| `dt_row` | Row within the device tag, for page-based numbering | text | - | - | computed |
| `dt_section` | Section number within the device tag | text | - | - | computed |
| `dt_subpage` | Subpage within the device tag, for page-based numbering | text | - | - | computed |
| `dt_supplementary_field` | Free parts of the device tag | text | - | numbered x5 | computed |
| `identifying_dt_elements` | Structure levels that make this device tag unique | text | - | - | computed |
| `identifying_name_elements` | Structure levels and designation that make this function's name unique | text | - | - | computed |
| `use_displayed_dt_as_full_dt` | The device tag is taken as typed; no structure identifiers are added | boolean | - | - | - |

**Acceptance:** Each of the 57 keys exists on the function (base object) object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-007 Connection: Part (part 1) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the connection object class (part group), each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `active_power` | Active power the device draws or delivers | quantity | power | x50 | - |
| `active_power_emergency_power_system_max` | Highest active power drawn from the emergency supply | quantity | power | x50 | - |
| `active_power_general_power_supply_max` | Highest active power drawn from the general supply | quantity | power | x50 | - |
| `active_power_uninterruptible_power_supply_max` | Highest active power drawn from the uninterruptible supply | quantity | power | x50 | - |
| `active_power_loss` | Active power turned into heat in the device | quantity | power | x50 | - |
| `actual_power_hydraulic` | Hydraulic power at the operating point | quantity | power | x50 | - |
| `actual_power_hydraulic_max` | Highest hydraulic power in operation | quantity | power | x50 | - |
| `actual_power_hydraulic_min` | Lowest hydraulic power in operation | quantity | power | x50 | - |
| `actual_power_pneumatic` | Pneumatic power at the operating point | quantity | power | x50 | - |
| `actual_power_pneumatic_max` | Highest pneumatic power in operation | quantity | power | x50 | - |
| `actual_power_pneumatic_min` | Lowest pneumatic power in operation | quantity | power | x50 | - |
| `actual_volume_flow_accuracy` | Accuracy the volume flow is measured or held with | quantity | flow rate | x50 | - |
| `apparent_power` | Apparent power of the device | quantity | power | x50 | - |
| `bacnet` | BACnet data of the device in general | ml_text | - | x50 | - |
| `bacnet_character_set_acc_to_bacnet_specification` | Character set the device uses on BACnet, such as UTF-8 | ml_text | - | x50 | - |
| `bacnet_device_profile_according_to_bacnet_specification` | BACnet device profile, such as B-ASC or B-BC | ml_text | - | x50 | - |
| `bacnet_number_of_i_o_objects` | Number of BACnet objects that stand for inputs and outputs | integer | - | x50 | - |
| `bacnet_number_of_hardware_interfaces` | Number of ports the device has for BACnet | integer | - | x50 | - |
| `bacnet_product_function` | What the device does on the BACnet network | ml_text | - | x50 | - |
| `bacnet_protocol` | BACnet variant, such as BACnet/IP or MS/TP | ml_text | - | x50 | - |
| `bacnet_standard` | Edition of the BACnet standard the device follows | ml_text | - | x50 | - |
| `bacnet_total_number_of_objects` | Number of all BACnet objects of the device | integer | - | x50 | - |
| `bill_of_materials_group` | Group the part is listed under in the bill of materials | text | - | x50 | - |
| `bill_of_quantities_identifier` | Number of the item in the bill of quantities | integer | - | x50 | - |
| `blower_air_flow` | Air the blower moves per unit of time | quantity | flow rate | x50 | - |
| `co2_emission` | CO2 the device emits | quantity | emission | x50 | - |
| `cable_entry_into_device` | How and where the cable enters the device | ml_text | - | x50 | - |
| `cable_length_max` | Longest cable that may be connected | quantity | length | x50 | - |
| `cable_length_routed` | Length of cable actually routed to the device | quantity | length | x50 | - |
| `cable_reel` | Cable reel the cable is wound on | ml_text | - | x50 | - |
| `cable_voltage_level` | Voltage level of the cable, such as low or medium voltage | ml_text | - | x50 | - |
| `characteristic_curve` | Trip or performance curve, such as B or C | ml_text | - | x50 | - |
| `circuit_type` | Kind of circuit, such as main or control circuit | ml_text | - | x50 | - |
| `climate_class` | Climate class the device is built for | ml_text | - | x50 | - |
| `closing_pressure` | Pressure at which the valve closes | quantity | pressure | x50 | - |
| `connectable_cable_type` | Kinds of cable that may be connected | ml_text | - | x50 | - |
| `connecting_cable_application_area` | Where the connecting cable may be used, such as indoors or in drag chains | ml_text | - | x50 | - |
| `connecting_cable_length` | Length of the cable supplied with the device | quantity | length | x50 | - |
| `connection_point_type` | Kind of connection, such as screw or spring terminal | ml_text | - | x50 | - |
| `current_consumption` | Current the device draws in operation | quantity | amperage | x50 | - |
| `current_consumption_max` | Highest current the device draws | quantity | amperage | x50 | - |
| `degree_of_protection_ip` | IP protection rating of the device, such as IP65 | text | - | x50 | - |
| `degree_of_protection_ip_evaluation_electronics` | IP rating of the evaluation electronics | text | - | x50 | - |
| `degree_of_protection_ip_front_side` | IP rating of the front when built in | text | - | x50 | - |
| `degree_of_protection_ip_measuring_head` | IP rating of the measuring head | text | - | x50 | - |
| `degree_of_protection_ip_mounted` | IP rating once the device is mounted | text | - | x50 | - |
| `degree_of_protection_ip_rear_side` | IP rating of the rear when built in | text | - | x50 | - |
| `design_as_maintenance_repair_switch` | The switch may be used as a maintenance or repair switch | boolean | - | x50 | - |
| `device_class` | Class of the device, such as its protection or accuracy class | ml_text | - | x50 | - |
| `drive_torque_specified_max` | Highest drive torque allowed | quantity | work | x50 | - |
| `drive_torque_specified_min` | Lowest drive torque needed | quantity | work | x50 | - |
| `duty_cycle` | Time the device may stay switched on | quantity | time | x50 | - |
| `dynamic_viscosity_range_end_value` | Highest viscosity the device works with | quantity | dynamic viscosity | x50 | - |
| `dynamic_viscosity_range_start_value` | Lowest viscosity the device works with | quantity | dynamic viscosity | x50 | - |
| `dynamic_viscosity_accuracy` | Accuracy the viscosity is measured with | quantity | dynamic viscosity | x50 | - |
| `erp_pdm_number` | Number of the part in the ERP or PDM system, from the parts data | text | - | x50; numbered x10 | computed |
| `effective_delivery_amount` | Quantity actually delivered | quantity | quantity | x50 | - |
| `efficiency` | Share of the input power that is put to use | quantity | percentage | x50 | - |
| `energy_efficiency_class` | Energy efficiency class of the device | ml_text | - | x50 | - |
| `energy_efficiency_class_motor` | Efficiency class of the motor, such as IE3 | ml_text | - | x50 | - |
| `energy_efficiency_class_cn` | Energy efficiency class by the Chinese standard | ml_text | - | x50 | - |
| `energy_efficiency_class_us` | Energy efficiency class by the US standard | ml_text | - | x50 | - |
| `external_placement` | The part is mounted outside the enclosure | boolean | - | x50 | - |
| `fill_capacity` | Volume the container can hold | quantity | volume | x50 | - |
| `fill_volume` | Volume the container is filled with | quantity | volume | x50 | - |
| `fire_protection_properties` | Behaviour in fire, such as flame-retardant or halogen-free | ml_text | - | x50 | - |
| `flow_direction_operating_flow_direction` | Direction the medium flows in during operation | ml_text | - | x50 | - |
| `flow_rate` | Volume that passes per unit of time | quantity | flow rate | x50; numbered x2 | - |
| `flow_rate_operating_standard_volume_flow` | Volume flow in operation, converted to standard conditions | quantity | flow rate | x50 | - |
| `frequency` | Frequency of the potential the connection carries | text | - | - | computed |
| `frequency_input_voltage` | Frequency of the input voltage | quantity | frequency | x50 | - |
| `frequency_signal_processing` | Frequency signals can be processed at | quantity | frequency | x50 | - |
| `frequency_signal_processing_set` | Frequency signal processing is set to | quantity | frequency | x50 | - |
| `frequency_range` | Width of the frequency range | quantity | frequency | x50 | - |
| `frequency_range_max` | Upper end of the frequency range | quantity | frequency | x50 | - |
| `frequency_range_min` | Lower end of the frequency range | quantity | frequency | x50 | - |
| `function_in_rest_position` | State the device takes when it is not actuated | ml_text | - | x50 | - |
| `identification` | Marking or approval on the device, such as an Ex marking | ml_text | - | x50 | - |
| `inlet_flow_rate` | Volume flow at the inlet | quantity | flow rate | x50 | - |
| `inrush_current` | Current peak at the moment of switching on | quantity | amperage | x50 | - |
| `intake_capacity` | Volume flow the device is able to take in | quantity | flow rate | x50 | - |
| `intake_flow_rate_max` | Highest volume flow on the intake side | quantity | flow rate | x50 | - |
| `intake_flow_rate_min` | Lowest volume flow on the intake side | quantity | flow rate | x50 | - |
| `intake_volume` | Volume flow taken in during operation | quantity | flow rate | x50 | - |
| `item_number_manufacturer` | Article number the manufacturer uses | ml_text | - | x50 | - |
| `jacket_cable_stripping_length` | Length the cable jacket is removed for this device | quantity | length | x50 | - |
| `length_max` | Longest length available or allowed | quantity | length | x50 | - |
| `length_min` | Shortest length available or allowed | quantity | length | x50 | - |
| `lubrication_maintenance` | Whether and how the part has to be lubricated | text | - | x50 | - |
| `maintenance_cycle` | Operations or hours after which maintenance is due | ml_text | - | x50 | - |
| `maintenance_interval` | Time between two maintenance dates | ml_text | - | x50 | - |
| `manufacturer` | Manufacturer of the part | text | - | x50 | - |
| `mass` | Mass of the item | quantity | mass | x50 | - |
| `mass_moment_of_inertia_of_the_load` | Moment of inertia of the load at the drive | quantity | inertia moment | x50 | - |
| `max_power_dissipation` | Highest heat loss, in watts | quantity | - | x50 | - |
| `measurand` | Quantity the device measures, such as pressure or level | ml_text | - | x50 | - |
| `measurement_accuracy` | Accuracy of the measurement, such as ±0.5 % | ml_text | - | x50 | - |
| `measuring_transducer_line_connection_cable_pipe` | How the transducer is connected to its cable or pipe | ml_text | - | x50 | - |
| `motor_nominal_power` | Rated power of the motor | quantity | power | x50 | - |
| `mounting_configuration` | How the device is mounted, such as on a rail or in a panel | ml_text | - | x50 | - |
| `mounting_length` | Length the device needs or reaches in when mounted | quantity | length | x50 | - |
| `mounting_length_protective_tube` | Length the protective tube reaches into the process | quantity | length | x50 | - |
| `nominal_current` | Rated current | quantity | amperage | x50 | - |
| `nominal_current_consumption` | Current drawn at rated load | quantity | amperage | x50 | - |
| `nominal_current_max` | Upper end of the rated current range | quantity | amperage | x50 | - |
| `nominal_current_min` | Lower end of the rated current range | quantity | amperage | x50 | - |
| `nominal_drive_torque` | Rated torque at the drive shaft | quantity | work | x50 | - |
| `nominal_flow_rate` | Rated volume flow | quantity | flow rate | x50 | - |
| `nominal_flow_rate_compressed_air` | Rated volume flow of compressed air | quantity | flow rate | x50 | - |
| `nominal_flow_rate_intake_side` | Rated volume flow on the intake side | quantity | flow rate | x50 | - |
| `nominal_output_torque` | Rated torque at the output shaft | quantity | work | x50 | - |
| `nominal_power` | Rated power | quantity | power | x50 | - |
| `nominal_power_in_kw_max` | Upper end of the rated power range | quantity | power | x50 | - |
| `nominal_power_in_kw_min` | Lower end of the rated power range | quantity | power | x50 | - |
| `nominal_power_consumption` | Power drawn at rated load | quantity | power | x50 | - |
| `nominal_power_requirement` | Rated power the supply has to provide | quantity | power | x50 | - |
| `nominal_pressure` | Pressure the device is rated for | quantity | pressure | x50 | - |
| `nominal_pressure_series` | Number of the pressure series: the 16 in PN 16 | quantity | - | x50 | - |
| `nominal_rotation_speed` | Rated rotation speed | quantity | rated speed | x50 | - |
| `nominal_size_connection_size` | Nominal size of the connection: the 50 in DN 50 | quantity | - | x50 | - |
| `nominal_size_diameter` | Nominal diameter | quantity | length | x50 | - |
| `nominal_voltage` | Rated voltage | quantity | voltage | x50 | - |
| `nominal_voltage_ac_hz` | Rated AC voltage at the frequency stated | quantity | voltage | x50 | - |
| `nominal_voltage_ac` | Rated AC voltage | quantity | voltage | x50 | - |
| `nominal_voltage_dc` | Rated DC voltage | quantity | voltage | x50 | - |
| `nominal_voltage_control_circuit` | Rated voltage of the control circuit | quantity | voltage | x50 | - |
| `nominal_voltage_load_circuit` | Rated voltage of the load circuit | quantity | voltage | x50 | - |
| `number_of_inputs` | Number of inputs | integer | - | x50 | - |
| `number_of_outputs` | Number of outputs | integer | - | x50 | - |
| `opening_pressure` | Pressure at which the valve opens | quantity | pressure | x50 | - |
| `operating_area` | Area or range the device is used in | ml_text | - | x50 | - |
| `operating_area_cable` | Where the cable may be used, such as indoors or underground | ml_text | - | x50 | - |
| `operating_location` | Place the device is operated at | ml_text | - | x50 | - |
| `operating_mode` | Way the device is operated, such as continuous or intermittent | ml_text | - | x50 | - |
| `operating_temperature` | Temperature in operation | quantity | temperature | x50 | - |
| `operating_temperature_max` | Highest temperature allowed in operation | quantity | temperature | x50 | - |
| `operating_temperature_min` | Lowest temperature allowed in operation | quantity | temperature | x50 | - |
| `order_number` | Number the part is ordered by | text | - | x50 | - |
| `output_speed_max` | Highest rotation speed at the output shaft | quantity | rated speed | x50 | - |
| `output_speed_min` | Lowest rotation speed at the output shaft | quantity | rated speed | x50 | - |
| `output_voltage_adjustable` | Output voltage that can be set | quantity | voltage | x50 | - |
| `overload_capability_overcurrent` | Overcurrent the device withstands for a short time | quantity | amperage | x50 | - |
| `part_description` | Description of the part | ml_text | - | x50 | - |
| `part_mounting_surface` | Side of the enclosure the part is mounted on | integer | - | x50 | - |
| `performance_description_item_device` | Description of the device as an item of the bill of quantities | ml_text | - | x50 | - |
| `performance_description_standardized_description_device_utility` | Standard description text for the device, from the standardised catalogue of works | ml_text | - | x50 | - |
| `performance_description_standardized_item_keyword_device_utility` | Keyword of the standard item for the device | ml_text | - | x50 | - |
| `performance_description_standardized_item_number_device_utility` | Number of the standard item for the device | ml_text | - | x50 | - |
| `performance_description_standardized_performance_group_item` | Group of works the standard item belongs to | ml_text | - | x50 | - |
| `performance_unit_bill_of_quantities` | Unit the item is billed in, such as piece or metre | ml_text | - | x50 | - |
| `plug_in_connector_connection` | Plug-in connector on the connecting side | ml_text | - | x50; numbered x2 | - |
| `plug_in_connector_housing_connection` | Plug-in connector on the housing side | ml_text | - | x50; numbered x2 | - |
| `possible_uses` | What the device may be used for | ml_text | - | x50 | - |
| `power_circuit_breaker_test_available` | Test report available for the circuit breaker | ml_text | - | x50 | - |
| `power_consumption` | Power the device draws in operation | quantity | power | x50 | - |
| `power_consumption_max` | Highest power the device draws | quantity | power | x50 | - |
| `power_requirement_max` | Highest power the supply has to provide | quantity | power | x50 | - |
| `power_requirement_min` | Lowest power the supply has to provide | quantity | power | x50 | - |
| `pressure_level` | Pressure rating the device is used at | quantity | pressure | x50 | - |
| `pressure_level_of_secondary_housing` | Pressure rating of the second containment | quantity | pressure | x50 | - |
| `pressure_range` | Width of the pressure range, in bar | quantity | - | x50 | - |
| `process_pressure_absolute_pressure_max` | Highest process pressure, measured against vacuum | quantity | pressure | x50 | - |
| `process_pressure_overpressure_max` | Highest process pressure, measured against the surroundings | quantity | pressure | x50 | - |
| `procurement` | Who procures the part, or how | text | - | x50 | - |
| `protection_type_class_motor` | Protection type of the motor, such as Ex d | text | - | x50 | - |
| `provision_of_cable` | Who supplies the cable | ml_text | - | x50 | - |
| `provision_of_cable_gland` | Who supplies the cable gland | ml_text | - | x50 | - |
| `quantity_subset_in_unit_of_project` | Quantity or partial length in the project's unit | text | - | x50 | computed |
| `rated_apparent_power` | Rated apparent power | quantity | power | x50 | - |
| `reception_volume` | Volume the container takes up in operation | quantity | volume | x50 | - |
| `replacement_part_original_part` | Original part this one replaces | ml_text | - | x50 | - |
| `retention_volume` | Volume held back when a leak occurs | quantity | volume | x50 | - |
| `rotation_speed_max` | Highest rotation speed allowed | quantity | rated_speed | x50 | - |
| `rotation_speed_min` | Lowest rotation speed allowed | quantity | rated_speed | x50 | - |
| `service_time` | Service life or time in use | text | - | x50 | - |
| `setpoint` | Value the device is set to | quantity | - | x50 | - |
| `shock_load` | Peak current the device withstands | quantity | amperage | x50 | - |
| `spare_part` | Whether the part is kept as a spare part | text | - | x50 | - |
| `start_up_time` | Time the drive needs to reach its speed | quantity | time | x50 | - |
| `starting_current_max` | Highest current while starting | quantity | amperage | x50 | - |
| `storage_transport_and_packaging_requirement` | Requirements on storage, transport and packaging | ml_text | - | x50 | - |
| `stress` | Load the part is exposed to | text | - | x50 | - |
| `subset_length` | Length used of a part that is sold by length | quantity | length | x50 | - |
| `subset_length_full` | Partial length with the unit it was entered in | text | - | x50 | computed |
| `subset_length_in_unit_of_project` | Partial length converted to the project's length unit, as a number | quantity | - | x50 | computed |
| `subset_length_with_unit_of_project` | Partial length converted to the project's length unit, with the unit | text | - | x50 | computed |
| `suitable_as_monitoring_device` | Whether the device may be used for monitoring | ml_text | - | x50 | - |
| `suitable_for_cable_diameter` | Cable diameters the part fits | ml_text | - | x50 | - |
| `suitable_for_degree_of_protection_ip` | Highest IP rating the part can be used for, as its two digits | integer | - | x50 | - |
| `suppl_field_text` | Free text about the part | text | - | x50 | - |
| `supplementary_field_yes_no` | Free yes/no mark for the part | boolean | - | x50 | - |
| `supplier` | Supplier of the part | text | - | x50 | - |
| `supplier_batch_number` | Batch the supplier delivered the part from | ml_text | - | x50 | - |
| `supply_voltage_range` | Supply voltage range the device accepts | quantity | voltage | x50 | - |
| `suppress_in_bill_of_materials_if_filtered` | The part is left out of bills of materials that filter by this mark | boolean | - | x50 | - |
| `switch_on_time` | Time from the command until the device has switched | quantity | time | x50 | - |
| `switching_capacity` | Highest power the device can switch | quantity | power | x50 | - |
| `temperature_medium_max` | Highest temperature the medium reaches | quantity | temperature | x50 | - |
| `temperature_medium_min` | Lowest temperature the medium reaches | quantity | temperature | x50 | - |
| `temperature_range_medium_max` | Upper end of the medium temperature the device withstands | quantity | temperature | x50 | - |
| `temperature_range_medium_min` | Lower end of the medium temperature the device withstands | quantity | temperature | x50 | - |
| `temperature_max` | Highest temperature the device withstands | quantity | temperature | x50 | - |
| `temperature_min` | Lowest temperature the device withstands | quantity | temperature | x50 | - |
| `throughput` | Quantity of medium that passes through | quantity | flow rate | x50 | - |
| `torque` | Torque of the drive | quantity | work | x50 | - |
| `torque_at_max_rotation_speed` | Torque available at the highest rotation speed | quantity | work | x50 | - |
| `torque_at_min_rotation_speed` | Torque available at the lowest rotation speed | quantity | work | x50 | - |
| `torque_max` | Highest torque | quantity | work | x50 | - |
| `torsion_cycles_number` | Number of torsion cycles the cable withstands | integer | - | x50 | - |
| `torsional_speed` | Highest speed the cable may be twisted at | quantity | rated speed | x50 | - |
| `total_weight_part` | Weight of all pieces of the part together | quantity | mass | x50 | - |
| `transport_capacity` | Volume the pump can move per unit of time | quantity | flow rate | x50 | - |
| `transport_capacity_of_the_operating_fluid` | Volume of operating fluid moved per unit of time | quantity | flow rate | x50 | - |
| `transport_volume` | Volume flow moved in operation | quantity | flow rate | x50 | - |
| `travel_speed` | Speed of travel | quantity | speed | x50 | - |
| `type_of_construction_device` | Construction of the device, such as compact or modular | ml_text | - | x50 | - |
| `type_of_flow` | Kind of flow, such as laminar or turbulent | text_ml | - | x50 | - |
| `unit` | Unit the part is counted in | ml_text | - | x50 | - |
| `usage_for_labeling_type` | Label type the part is used for | ml_text | - | x50 | - |
| `viscosity` | Viscosity of the medium | quantity | dynamic viscosity | x50 | - |

**Acceptance:** Each of the 220 keys exists on the connection object class (part group) with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-008 Connection: Part (part 2) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the connection object class (part group), each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `viscosity_class_acc_to_din` | Viscosity class (ISO VG) of the oil | quantity | - | x50 | - |
| `viscosity_index_acc_to_din_iso` | Viscosity index of the oil by DIN ISO 2909 | quantity | - | x50 | - |
| `volume_capacity` | Volume the container holds | quantity | volume | x50 | - |
| `wearing_part` | Whether the part wears and has to be replaced | text | - | x50 | - |
| `weight_in_kg_m` | Weight per metre | quantity | mass_per_length | x50 | - |
| `weight_individual_packaging` | Weight of one piece in its packaging | quantity | mass | x50 | - |
| `weight_packaging` | Weight of the packaging alone | quantity | mass | x50 | - |
| `weight_part` | Weight of one piece | quantity | mass | x50 | - |

**Acceptance:** Each of the 8 keys exists on the connection object class (part group) with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-009 Connection: Data `[core]`

**Shall:** Seized Schematic shall provide the following properties on the connection object class (data group), each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `alternative_connection_cross_section_diameter` | Second cross-section or diameter, used where the first does not apply | text | - | - | - |
| `alternative_connection_cross_section_diameter_with_unit` | Second cross-section or diameter with its unit | text | - | - | computed |
| `engineering_exchange_guid` | Identifier other engineering tools know the connection by | text | - | - | - |
| `bundle` | Bundle the connection is routed in | text | - | - | - |
| `bundle_group` | Group the bundle belongs to | text | - | - | - |
| `cable_unit_name` | Pair or shielded unit of the cable the conductor belongs to | text | - | - | - |
| `connection_color_number` | Colour or number of the conductor, such as BU or 3 | text | - | - | - |
| `connection_definition_point_exists` | The connection has a definition point on a page | boolean | - | - | computed |
| `connection_description` | Remark on the connection | ml_text | - | - | - |
| `connection_designation` | Number of the wire | text | - | - | - |
| `connection_dimension_source` | Size of the connection at the source end, such as G3/4 | text | - | - | - |
| `connection_dimension_target` | Size of the connection at the target end, such as G3/4 | text | - | - | - |
| `connection_splicers_exist` | The connection passes through a connection splicer | boolean | - | - | computed |
| `connection_splicers_passed_through` | Connection splicers the connection passes through, in order | text | - | - | computed |
| `connection_color_multilingual` | Colour written out in the display languages | ml_text | - | - | computed |
| `connection_connection_point_length_source` | Extra length needed inside the source device | quantity | - | - | - |
| `connection_connection_point_length_target` | Extra length needed inside the target device | quantity | - | - | - |
| `connection_cross_section_diameter` | Cross-section or diameter of the connection | text | - | - | - |
| `connection_cross_section_diameter_with_unit` | Cross-section or diameter with its unit | text | - | - | computed |
| `connection_length_full` | Length converted to the project's length unit | decimal | - | - | computed |
| `connection_length_with_unit` | Length and unit as entered | text | - | - | - |
| `connection_type_designation` | Type designation of the wire or line, such as H07V-K | text | - | - | - |
| `dual_sleeve_prescribed_at_targets_at_the_source` | The wire shares a twin ferrule at the source | boolean | - | - | - |
| `dual_sleeve_prescribed_at_targets_at_the_target` | The wire shares a twin ferrule at the target | boolean | - | - | - |
| `exchange_source_and_target` | Source and target of the connection are swapped | boolean | - | - | computed |
| `flow` | Volume flow through the line | quantity | - | - | - |
| `function_designation_automatic` | Function designation, taken from source and target when they agree | text | - | - | computed |
| `function_designation_main_identifier_automatic` | First level of that function designation | text | - | - | computed |
| `functional_assignment_automatic` | Functional assignment, taken from source and target when they agree | text | - | - | computed |
| `functional_assignment_main_identifier_automatic` | First level of that functional assignment | text | - | - | computed |
| `grouping` | Group the connection is put into for manufacturing | text | - | - | - |
| `higher_level_function_number_automatic` | Higher-level function number, taken from source and target when they agree | text | - | - | computed |
| `higher_level_function_number_main_identifier_automatic` | First level of that higher-level function number | text | - | - | computed |
| `installation_site_automatic` | Installation site, taken from source and target when they agree | text | - | - | computed |
| `installation_site_main_identifier_automatic` | First level of that installation site | text | - | - | computed |
| `internal_external_index_source` | Whether the connection leaves the source device inwards or outwards | integer | - | - | computed |
| `internal_external_index_target` | Whether the connection leaves the target device inwards or outwards | integer | - | - | computed |
| `layout_space_routing_track` | Wire ducts and routing ranges the connection runs through | text | - | - | - |
| `layout_space_routing_track_specification` | Ducts the routed path has to pass through | text | - | - | - |
| `layout_space_specification_for_entry_into_routing_path` | Side the connection has to enter the duct from | text | - | - | - |
| `layout_space_specification_for_entry_into_routing_path_editable` | Entry side set for this one connection | text | - | - | - |
| `location_designation_automatic` | Mounting location, taken from source and target when they agree | text | - | - | computed |
| `location_designation_main_identifier_automatic` | First level of that mounting location | text | - | - | computed |
| `macro` | Macro the connection is drawn with | text | - | - | - |
| `mechanical_feedthroughs_available` | The connection passes through a mechanical feed-through | boolean | - | - | computed |
| `name_of_potential` | Potential the connection carries, such as L1 | text | - | - | computed |
| `net_name` | Name of the net the connection belongs to | text | - | - | - |
| `number_of_functions` | Number of functions the line serves | text | - | - | - |
| `pair_index` | Number of the wire pair in the cable | text | - | - | - |
| `piping_name` | Name of the pipeline | text | - | - | - |
| `potential_type` | Kind of potential, such as L, N or PE | integer | - | - | computed |
| `pressure` | Pressure in the line | quantity | - | - | - |
| `product_automatic` | Product aspect, taken from source and target when they agree | text | - | - | computed |
| `product_main_identifier_automatic` | First level of that product aspect | text | - | - | computed |
| `protected_routing` | The connection is routed so that it is protected against short circuits | boolean | - | - | - |
| `routed_mechanical_feedthroughs` | Mechanical feed-throughs the connection passes, in order | text | - | - | computed |
| `routing_direction_source` | Direction the wire leaves the source in | integer | - | - | - |
| `routing_direction_target` | Direction the wire arrives at the target in | integer | - | - | - |
| `routing_track_source_x_coordinate` | X coordinate of the routed path's start | coordinate_1d | - | - | computed |
| `routing_track_source_y_coordinate` | Y coordinate of the routed path's start | coordinate_1d | - | - | computed |
| `routing_track_source_z_coordinate` | Z coordinate of the routed path's start | coordinate_1d | - | - | computed |
| `routing_track_target_x_coordinate` | X coordinate of the routed path's end | coordinate_1d | - | - | computed |
| `routing_track_target_y_coordinate` | Y coordinate of the routed path's end | coordinate_1d | - | - | computed |
| `routing_track_target_z_coordinate` | Z coordinate of the routed path's end | coordinate_1d | - | - | computed |
| `shielded_by` | Shield around the conductor | text | - | - | - |
| `source` | Device and connection point the connection starts at | text | - | - | - |
| `source_placement` | Where the source is placed | text | - | - | computed |
| `source_sleeve_cross_section` | Cross-section of the ferrule at the source | quantity | - | - | - |
| `source_target_number` | Which of the targets at the source's connection point this connection is | integer | - | - | - |
| `state_substance` | State of the medium: liquid, gas or solid | text | - | - | - |
| `stripping_length_source` | Length the insulation is removed at the source | quantity | - | - | - |
| `stripping_length_target` | Length the insulation is removed at the target | quantity | - | - | - |
| `substance` | Medium in the line | text | - | - | - |
| `subtrade` | Specialised field within the trade | ml_text | - | - | - |
| `target` | Device and connection point the connection ends at | text | - | - | - |
| `target_placement` | Where the target is placed | text | - | - | computed |
| `target_sleeve_cross_section` | Cross-section of the ferrule at the target | quantity | - | - | - |
| `target_target_number` | Which of the targets at the target's connection point this connection is | integer | - | - | - |
| `temperature` | Temperature of the medium | text | - | - | - |
| `topology_connection_splicers_passed_through_sorted` | Splicers of the topology the connection passes, from source to target | text | - | x20 | - |
| `topology_distance_between_connection_splicers_and_source` | Distance of each of those splicers from the source | text | - | x20 | - |
| `topology_routing_track_specification` | Routing paths of the topology the connection has to use | text | - | - | - |
| `unit_for_alternative_connection_cross_section_diameter` | Unit of the second cross-section or diameter | integer | - | - | - |
| `unit_for_connection_cross_section_diameter` | Unit of the cross-section or diameter | integer | - | - | - |
| `unit_for_connection_cross_section_diameter_automatic` | Unit in effect: the one chosen, else the project's | text | - | - | computed |
| `user_defined_structure_automatic` | User-defined structure, taken from source and target when they agree | text | - | - | computed |
| `user_defined_structure_main_identifier_automatic` | First level of that user-defined structure | text | - | - | computed |
| `wire_harness_name` | Wire harness the connection belongs to | text | - | - | - |
| `wire_termination_processing_source` | Treatment of the wire end at the source, such as a ferrule or ring lug | text | - | - | - |
| `wire_termination_processing_target` | Treatment of the wire end at the target, such as a ferrule or ring lug | text | - | - | - |

**Acceptance:** Each of the 90 keys exists on the connection object class (data group) with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-010 Connection: Devices / uncategorized / Settings / Function data `[core]`

**Shall:** Seized Schematic shall provide the following properties on the connection object class (devices/no category/settings/function data group), each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `dt_identifying_without_project_structures` | Unique device tag without its structure identifiers | text | - | - | computed |
| `dt_identifying_without_project_structures_with_preceding_sign` | Unique device tag without structure identifiers, with its sign | text | - | - | computed |
| `function_designation_sub_identifier_description` | Description of each further level of the function designation | ml_text | - | numbered x9 | computed |
| `function_designation_with_preceding_sign` | Function designation with its sign | text | - | - | computed |
| `function_designation_description` | Descriptions of all levels of the function designation | ml_text | - | - | computed |
| `functional_assignment_main_identifier_description` | Description of the functional assignment's first level | ml_text | - | - | computed |
| `functional_assignment_sub_identifier_description` | Description of each further level of the functional assignment | ml_text | - | numbered x9 | computed |
| `functional_assignment_with_preceding_sign` | Functional assignment with its sign | text | - | - | computed |
| `functional_assignment_description` | Descriptions of all levels of the functional assignment | ml_text | - | - | computed |
| `higher_level_function_number` | Higher-level function number of the function | text | - | - | computed |
| `higher_level_function_number_main_identifier_description` | Description of the higher-level function number's first level | ml_text | - | - | computed |
| `higher_level_function_number_with_preceding_sign` | Higher-level function number with its sign | text | - | - | computed |
| `higher_level_function_number_description` | Descriptions of all levels of the higher-level function number | ml_text | - | - | computed |
| `installation_site_main_identifier_description` | Description of the installation site's first level | ml_text | - | - | computed |
| `installation_site_sub_identifier_description` | Description of each further level of the installation site | ml_text | - | numbered x9 | computed |
| `installation_site_with_preceding_sign` | Installation site with its sign | text | - | - | computed |
| `installation_site_description` | Descriptions of all levels of the installation site | ml_text | - | - | computed |
| `location_designation_main_identifier_description` | Description of the mounting location's first level | ml_text | - | - | computed |
| `location_designation_sub_identifier_description` | Description of each further level of the mounting location | ml_text | - | numbered x9 | computed |
| `location_designation_with_preceding_sign` | Mounting location with its sign | text | - | - | computed |
| `location_designation_description` | Descriptions of all levels of the mounting location | ml_text | - | - | computed |
| `product_sub_identifier_description` | Description of each further level of the product aspect | ml_text | - | numbered x9 | computed |
| `product_with_preceding_sign` | Product aspect with its sign | text | - | - | computed |
| `product_description` | Descriptions of all levels of the product aspect | ml_text | - | - | computed |
| `user_defined_structure_main_identifier_description` | Description of the user-defined structure's first level | ml_text | - | - | computed |
| `user_defined_structure_sub_identifier_description` | Description of each further level of the user-defined structure | ml_text | - | numbered x9 | computed |
| `user_defined_structure_with_preceding_sign` | User-defined structure with its sign | text | - | - | computed |
| `user_defined_structure_description` | Descriptions of all levels of the user-defined structure | ml_text | - | - | computed |
| `cable_connection` | The connection is a conductor of a cable | boolean | - | - | computed |
| `conduit_connection` | The connection runs in a conduit | boolean | - | - | computed |
| `connection_index` | Place of the conductor in its cable | text | - | - | - |
| `connection_associated_terminal_connection_point_connection_point` | Terminal and connection point the connection is made at | text | - | - | computed |
| `connection_length` | Length of the connection, in the unit beside it | decimal | - | - | - |
| `connection_unit_of_length` | Unit of the length | integer | - | - | - |
| `daisy_chain_index` | Place of the connection in its daisy chain | text | - | - | - |
| `line` | The connection is a line for a fluid | boolean | - | - | computed |
| `name_of_page_containing_connection` | Page the connection is drawn on | text | - | - | - |
| `net_index` | Number that tells connections of the same net apart | text | - | - | - |
| `object_identification_source` | Unique name of the object at the source | text | - | - | computed |
| `object_identification_target` | Unique name of the object at the target | text | - | - | computed |
| `phase_busbar_connection` | The connection is made by a phase busbar | boolean | - | - | computed |
| `subset_length_value` | Length used of each part that is sold by length | decimal | - | x50 | - |
| `trade_defined_working_sections` | Trade the connection counts to when working sections are set up | integer | - | - | computed |
| `type_of_administration` | Whether the connection was drawn, came from device logic or was entered by hand | integer | - | - | computed |
| `unit_for_subset_length` | Unit of each partial length | integer | - | x50 | - |
| `autoconnecting_line_color_compatibility` | Colour the connection line is drawn in | integer | - | - | - |
| `autoconnecting_line_layer` | Layer the connection line is drawn on | integer | - | - | - |
| `autoconnecting_line_line_thickness` | Thickness of the connection line | coordinate_1d | - | - | - |
| `autoconnecting_line_line_type` | Pattern of the connection line, such as solid or dashed | integer | - | - | - |
| `autoconnecting_line_pattern_length` | Length of one repeat of the line pattern | coordinate_1d | - | - | - |
| `connection_association` | What the connection belongs to, such as a cable or a busbar | integer | - | - | - |
| `pressure_line_control_line` | Whether the line carries working pressure or control pressure | integer | - | - | - |
| `saddle_jumper_slot` | Slot of the terminal the saddle jumper is put into | integer | - | - | - |
| `intrinsically_safe` | The connection is part of an intrinsically safe circuit | boolean | - | - | - |

**Acceptance:** Each of the 54 keys exists on the connection object class (devices/no category/settings/function data group) with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-011 Connection point `[core]`

**Shall:** Seized Schematic shall provide the following properties on the connection point object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `connection_point_cross_section_diameter` | Cross-section or diameter of each connection point | quantity | - | x1000 | - |
| `connection_point_description` | Description of each connection point of the symbol | text | - | x100 | computed |
| `connection_point_designation` | Designation of each connection point of the symbol | text | - | x100 | computed |
| `function_connection_point_description` | Description of each connection point of the function | text | - | x1000 | - |
| `function_connection_point_designation` | Designation of each connection point of the function | text | - | x1000 | - |

**Acceptance:** Each of the 5 keys exists on the connection point object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-012 Connection definition point `[core]`

**Shall:** Seized Schematic shall provide the following properties on the connection definition point object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `associated_connections_connection_cross_section_diameter` | Cross-section or diameter of the connections at the point | text | - | - | computed |
| `associated_connections_connection_description` | Remarks on the connections at the point | ml_text | - | - | computed |
| `associated_connections_connection_designation` | Numbers of the wires at the point | text | - | - | computed |
| `associated_connections_connection_color_number` | Colours or numbers of the wires at the point | text | - | - | computed |
| `associated_connections_device_tag_identifying` | Cables the connections at the point belong to | text | - | - | computed |
| `associated_connections_exchange_source_and_target` | Source and target of the connections at the point are swapped | boolean | - | - | computed |
| `associated_connections_function_definition` | Function definition of the connections at the point | ml_text | - | - | computed |
| `associated_connections_length` | Length of the connections at the point | quantity | - | - | computed |
| `associated_connections_potential_type` | Potential the connections at the point carry | integer | - | - | computed |
| `associated_connections_remark` | Remark entered at the connections at the point | ml_text | - | - | computed |
| `associated_connections_subtrade` | Specialised field of the connections at the point | ml_text | - | - | computed |
| `associated_connections_trade` | Trade of the connections at the point | integer | - | - | computed |
| `associated_connections_unit_of_connection_cross_section_diameter` | Unit of the cross-section or diameter of the connections at the point | text | - | - | computed |
| `associated_connections_color_of_autoconnecting_line` | Colour the connections at the point are drawn in | text | - | - | computed |
| `associated_connections_layer_for_autoconnecting_line` | Layer the connections at the point are drawn on | text | - | - | computed |
| `associated_connections_line_thickness_of_autoconnecting_line` | Line thickness of the connections at the point | text | - | - | computed |
| `associated_connections_line_type_of_autoconnecting_line` | Line pattern of the connections at the point | text | - | - | computed |
| `associated_connections_pattern_length_for_autoconnecting_line` | Pattern length of the connections at the point | text | - | - | computed |
| `manually_set` | The point was placed by hand, not by numbering | boolean | - | - | - |
| `valid_data` | Whether the data at the point is valid for its connections | integer | - | - | - |

**Acceptance:** Each of the 20 keys exists on the connection definition point object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-013 Bundle connection point `[core]`

**Shall:** Seized Schematic shall provide the following properties on the bundle connection point object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `bundle_connection_point_data` | Data of the connections that enter the bundle at this point | text | - | - | computed |
| `bundle_connection_point_description` | Description of the bundle connection point | text | - | - | - |
| `bundle_connection_point_designation` | Designation of the bundle connection point | text | - | - | - |

**Acceptance:** Each of the 3 keys exists on the bundle connection point object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-014 Potential definition point `[core]`

**Shall:** Seized Schematic shall provide the following properties on the potential definition point object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `frequency` | Frequency of the potential | text | - | - | - |
| `possible_counter_potentials` | Potentials this one may form a circuit with, such as N for L1 | text | - | - | - |
| `potential_value` | Voltage or pressure of the potential | text | - | - | - |
| `remark` | Remark on the potential | ml_text | - | - | - |
| `signal_name` | Name of the signal the potential carries | text | - | - | - |
| `superior_potential` | Potential this one is derived from | text | - | - | - |

**Acceptance:** Each of the 6 keys exists on the potential definition point object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-015 Interruption point `[core]`

**Shall:** Seized Schematic shall provide the following properties on the interruption point object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `interruption_point_description` | Description of the interruption point | ml_text | - | - | - |
| `interruption_point_description_automatic` | Own description, else that of the other interruption points of the same name | ml_text | - | - | computed |
| `counter_target_in_cross_reference` | Mate that the cross-reference points to | text | - | - | computed |
| `cross_reference` | Where the wire goes on | text | - | - | computed |
| `cross_reference_configurable` | Cross-reference in the format set for interruption points | text | - | - | computed |
| `cross_reference_for_nfpa_standard` | Cross-reference by line number, as NFPA 79 drawings use it | text | - | - | computed |
| `automatically_generated` | The program created the interruption point; generating again replaces it | boolean | - | - | - |
| `target_of_interruption_point` | Device and connection point the wire reaches | text | - | - | computed |
| `display_all_cross_references` | All interruption points of a star are listed, not only the next one | boolean | - | - | - |
| `display_of_all_counter_targets` | All targets behind the mates are listed | boolean | - | - | - |
| `separator_between_interruption_point_and_cross_reference` | Sign shown between the name and the cross-reference | text | - | - | computed |
| `sort_code_interruption_point` | Place of the interruption point in its chain | integer | - | - | - |

**Acceptance:** Each of the 12 keys exists on the interruption point object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-016 Symbol `[core]`

**Shall:** Seized Schematic shall provide the following properties on the symbol object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `name` | Name of the symbol | text | - | - | computed |
| `net_connecting` | The symbol joins the nets at its connection points | integer | - | - | - |
| `number` | Number of the symbol in its library | integer | - | - | computed |
| `pct_type` | Kind of process control point the symbol stands for | integer | - | - | - |
| `supplementary_field` | Free fields for your own data | ml_text | - | x99 | - |
| `symbol_description` | What the symbol stands for | ml_text | - | - | - |
| `symbol_type` | What the symbol is, such as a component, a terminal or a connection symbol | integer | - | - | computed |
| `tags` | Words the symbol is found by | text | - | - | computed |
| `target_tracking` | How a target search passes through the symbol | text | - | - | - |
| `trade_function_definition` | Discipline of the symbol's function definition | ml_text | - | - | computed |
| `transformation_point` | Points the symbol is mirrored and rotated about | text | - | x16 | - |
| `use_first_variant_of_connection_definition_point_symbol` | Variant A is always used, whichever way the line runs | boolean | - | - | - |
| `connection_point_number` | Number of each connection point of the symbol | text | - | x100 | computed |
| `property_arrangements` | Names of the symbol's property arrangements | ml_text | - | x64 | - |
| `symbol_representation_type` | Diagram the symbol is made for, such as multi-line or single-line | text | - | - | computed |
| `symbol_variant_assignment_internal` | Variant used for each direction of insertion | integer | - | x4 | - |
| `creation_date` | When the symbol was created | datetime | - | - | - |
| `creator` | Who created the symbol | text | - | - | - |
| `last_editor_sign_in_name` | Sign-in name of who last changed the symbol | text | - | - | - |
| `modification_date_automatic` | When the symbol was last changed | datetime | - | - | - |
| `modification_date_manual` | Date of change entered by hand | text | - | - | - |
| `modification_note` | What the last change was about | ml_text | - | - | - |
| `version` | Version of the symbol | text | - | - | - |
| `dxf_export_name_of_block` | Name of the block the symbol becomes in a DXF or DWG file | text | - | - | - |
| `default_property_arrangement_for_variant_a` | Property arrangement variant A starts with | integer | - | - | - |
| `default_property_arrangement_for_variant_a_alternative` | Property arrangement variant A starts with when the page is set to the alternative one | integer | - | - | - |
| `default_property_arrangement_for_variant_b` | Property arrangement variant B starts with | integer | - | - | - |
| `default_property_arrangement_for_variant_b_alternative` | Property arrangement variant B starts with when the page is set to the alternative one | integer | - | - | - |
| `default_property_arrangement_for_variant_c` | Property arrangement variant C starts with | integer | - | - | - |
| `default_property_arrangement_for_variant_c_alternative` | Property arrangement variant C starts with when the page is set to the alternative one | integer | - | - | - |
| `default_property_arrangement_for_variant_d` | Property arrangement variant D starts with | integer | - | - | - |
| `default_property_arrangement_for_variant_d_alternative` | Property arrangement variant D starts with when the page is set to the alternative one | integer | - | - | - |
| `default_property_arrangement_for_variant_e` | Property arrangement variant E starts with | integer | - | - | - |
| `default_property_arrangement_for_variant_e_alternative` | Property arrangement variant E starts with when the page is set to the alternative one | integer | - | - | - |
| `default_property_arrangement_for_variant_f` | Property arrangement variant F starts with | integer | - | - | - |
| `default_property_arrangement_for_variant_f_alternative` | Property arrangement variant F starts with when the page is set to the alternative one | integer | - | - | - |
| `default_property_arrangement_for_variant_g` | Property arrangement variant G starts with | integer | - | - | - |
| `default_property_arrangement_for_variant_g_alternative` | Property arrangement variant G starts with when the page is set to the alternative one | integer | - | - | - |
| `default_property_arrangement_for_variant_h` | Property arrangement variant H starts with | integer | - | - | - |
| `default_property_arrangement_for_variant_h_alternative` | Property arrangement variant H starts with when the page is set to the alternative one | integer | - | - | - |
| `default_variant` | Variant the symbol is inserted in | integer | - | - | - |
| `intrinsically_safe` | Whether the symbol starts as intrinsically safe | integer | - | - | - |
| `main_function` | Whether the symbol starts as a main function | integer | - | - | - |
| `prevent_new_placement` | The symbol is no longer offered for insertion | boolean | - | - | - |
| `safety_function` | Whether the symbol starts as a safety function | integer | - | - | - |
| `symbol_representation_type_encoded` | Number of the diagram kind the symbol is made for | integer | - | - | - |
| `with_signal_isolation` | Whether the symbol starts with electrically isolated signals | integer | - | - | - |
| `symbol_for_contact_image_of_motor_overload_switch` | Symbol drawn in the contact image of a motor overload switch | text | - | - | - |

**Acceptance:** Each of the 48 keys exists on the symbol object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-017 Symbol variant `[core]`

**Shall:** Seized Schematic shall provide the following properties on the symbol variant object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `number_of_connecting_points` | Number of connection points of the variant | integer | - | - | computed |
| `symbol_description` | What the symbol stands for | ml_text | - | - | computed |
| `symbol_library` | Library the symbol is from | text | - | - | computed |
| `symbol_name` | Name of the symbol | text | - | - | computed |
| `symbol_number` | Number of the symbol in its library | integer | - | - | computed |
| `variant_name` | Letter of the variant, A to H | text | - | - | computed |

**Acceptance:** Each of the 6 keys exists on the symbol variant object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-018 Symbol library `[core]`

**Shall:** Seized Schematic shall provide the following properties on the symbol library object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `compressed_symbol_library` | The library holds only the symbols the project uses | boolean | - | - | - |
| `number_of_locked_symbols` | Number of symbols that are no longer offered for insertion | integer | - | - | computed |
| `number_of_symbol_variants` | Number of variants of all symbols together | integer | - | - | computed |
| `number_of_symbols` | Number of symbols in the library | integer | - | - | computed |
| `supplementary_field` | Free fields for your own data | ml_text | - | x1000 | - |
| `symbol_library` | Name of the library | text | - | - | computed |
| `symbol_library_description` | What the library is for | ml_text | - | - | - |
| `font_size` | Font size texts of new symbols start with | coordinate_1d | - | - | - |
| `error_import` | Messages about faults while the library was imported | text | - | x1024 | - |
| `error_symbol_editor` | Messages about symbols the editor could not load | text | - | x1024 | - |
| `error_connection_point` | Messages about faulty connection points | text | - | x1024 | - |
| `error_connection_point_logic` | Messages about faulty connection point logic | text | - | x1024 | - |
| `error_function_definition` | Messages about missing or unknown function definitions | text | - | x1024 | - |
| `error_property_placement` | Messages about faulty property placements | text | - | x1024 | - |
| `error_representation_type` | Messages about unknown kinds of diagram | text | - | x1024 | - |
| `error_symbol_graphic` | Messages about faulty symbol graphics | text | - | x1024 | - |
| `error_symbol_variant` | Messages about faulty or missing variants | text | - | x1024 | - |
| `number_of_messages` | Number of messages about the library | integer | - | - | - |
| `name_of_original_symbol_library` | Library this one was made from | text | - | - | - |
| `company_code` | Company the library belongs to | text | - | - | - |
| `creation_date` | When the library was created | datetime | - | - | - |
| `creator` | Who created the library | text | - | - | - |
| `last_editor_sign_in_name` | Sign-in name of who last changed the library | text | - | - | - |
| `modification_date_automatic` | When the library was last changed | datetime | - | - | - |
| `modification_date_manual` | Date of change entered by hand | text | - | - | - |
| `version` | Version of the library | text | - | - | - |
| `grid` | Grid symbols are drawn on | coordinate_1d | - | - | - |
| `plot_frame_to_edit_symbol` | Plot frame shown while a symbol is edited | text | - | - | - |

**Acceptance:** Each of the 28 keys exists on the symbol library object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-019 Function definition library `[core]`

**Shall:** Seized Schematic shall provide the following properties on the function definition library object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `creation_date` | When the function definition library was created | datetime | - | - | - |
| `creator` | Who created the function definition library | text | - | - | - |
| `last_editor_sign_in_name` | Sign-in name of who last changed the library | text | - | - | - |
| `modification_date` | When the library was last changed | datetime | - | - | - |
| `version_information_of_function_definition_library` | Version of the function definition library | text | - | - | - |

**Acceptance:** Each of the 5 keys exists on the function definition library object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-020 Macro box `[core]`

**Shall:** Seized Schematic shall provide the following properties on the macro box object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `macro_company_standard` | Company standard the macro follows | text | - | - | - |
| `macro_directory` | Folder the macro is saved to | text | - | - | - |
| `macro_name` | Name the macro is saved under | text | - | - | - |
| `macro_name_automatic` | Name the macro gets when none is entered | text | - | - | computed |
| `macro_also_insert_macro_box` | Whether the box itself is inserted with the macro | integer | - | - | - |
| `macro_associated_part_number` | Part the macro belongs to | text | - | - | - |
| `macro_associated_part_number_automatic` | Part number, taken from the device in the box when none is entered | text | - | - | computed |
| `macro_associated_part_variant` | Variant of that part | text | - | - | - |
| `macro_associated_part_variant_automatic` | Part variant, taken from the device in the box when none is entered | text | - | - | computed |
| `macro_description` | What the macro contains | ml_text | - | - | - |
| `macro_authoring_application_version` | Program version the macro was made with | text | - | - | - |
| `macro_file_name` | File the macro was inserted from | text | - | - | - |
| `macro_inserted_by` | Who inserted the macro | text | - | - | - |
| `macro_modification_date` | When the macro was last changed | datetime | - | - | - |
| `macro_protected_group` | The macro's contents are inserted as a protected group | boolean | - | - | - |
| `macro_representation_type` | Diagram the macro is made for, such as multi-line or single-line | integer | - | - | - |
| `macro_source_reference` | Drawing or document the macro was made from | text | - | - | - |
| `macro_source_project` | Project the macro was made in | text | - | - | - |
| `macro_take_connection_point_designations_into_account` | Whether macros are told apart by their connection point designations too | integer | - | - | - |
| `macro_variant` | Variant of the macro, A to P | integer | - | - | - |
| `macro_version` | Version of the macro | text | - | - | - |
| `macro_version_automatic` | Version the macro gets when none is entered | text | - | - | computed |

**Acceptance:** Each of the 22 keys exists on the macro box object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-021 Macro box (referenced) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the macro box (referenced) object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `macro_standard` | Drawing standard the macro follows, such as IEC or NFPA | integer | - | - | - |
| `macro_is_referenced_by_a_part` | A part in the parts database uses the macro | integer | - | - | computed |
| `macro_type` | Whether it is a window, symbol or page macro | integer | - | - | computed |
| `macro_type_of_usage` | What the macro is used for, such as a device or a mounting | integer | - | - | - |

**Acceptance:** Each of the 4 keys exists on the macro box (referenced) object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-022 Layout space `[core]`

**Shall:** Seized Schematic shall provide the following properties on the layout space object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `layout_space_name` | Name of the layout space | text | - | - | - |
| `layout_space_name_full` | Name with all structure identifiers | text | - | - | computed |
| `layout_space_name_identifying` | Name with the structure identifiers that make it unique | text | - | - | computed |
| `layout_space_name_in_reports` | Name as reports print it | text | - | - | computed |
| `macro_associated_part_number` | Part the 3D macro belongs to | text | - | - | - |
| `macro_associated_part_variant` | Variant of that part | text | - | - | - |
| `macro_description` | What the 3D macro contains | ml_text | - | - | - |
| `macro_name` | Name the 3D macro is saved under | text | - | - | - |
| `macro_source_reference` | Drawing or document the 3D macro was made from | text | - | - | - |
| `macro_source_project` | Project the 3D macro was made in | text | - | - | - |
| `macro_variant` | Variant of the 3D macro | integer | - | - | - |
| `macro_version` | Version of the 3D macro | text | - | - | - |
| `grid_size` | Grid items are placed on in the layout space | coordinate_1d | - | - | - |
| `creation_date` | When the layout space was created | datetime | - | - | - |
| `creator` | Who created the layout space | text | - | - | - |
| `last_editor_sign_in_name` | Sign-in name of who last changed the layout space | text | - | - | computed |
| `layout_space_in_draft_mode` | The layout space is a draft and is left out of reports | boolean | - | - | - |
| `modification_date_automatic` | When the layout space was last changed | datetime | - | - | - |
| `automatically_generated` | Whether the program created the layout space | integer | - | - | - |
| `keep_parts_at_placement` | Items keep their part when they are placed again | boolean | - | - | - |

**Acceptance:** Each of the 20 keys exists on the layout space object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-023 Placement `[core]`

**Shall:** Seized Schematic shall provide the following properties on the placement object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `creator_change_tracking` | Who made the tracked change | text | - | - | - |
| `modification_date_change_tracking` | When the tracked change was made | datetime | - | - | - |
| `modification_time_change_tracking` | Time of day the tracked change was made | text | - | - | computed |
| `revision_marker_change_tracking` | Text the revision marker shows | text | - | - | - |
| `revision_marker_format_change_tracking` | Format the revision marker is written in | text | - | - | - |

**Acceptance:** Each of the 5 keys exists on the placement object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-024 Placement on layer `[core]`

**Shall:** Seized Schematic shall provide the following properties on the placement on layer object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `color_compatibility` | Colour the object is drawn in | integer | - | - | - |
| `invisible` | Whether the object is hidden on the page | integer | - | - | - |
| `layer` | Layer the object is on | integer | - | - | - |
| `column_number` | Column of the page the object is in | text | - | - | computed |
| `page_description` | Description of the page the object is on | ml_text | - | - | computed |
| `placement` | Page, column and row of the object | text | - | - | computed |
| `row_number` | Row of the page the object is in | text | - | - | computed |
| `graphical_placement` | Position of the object on the page, as coordinates | text | - | - | computed |
| `parametric_rules` | Rules that set the object's size and position from values | text | - | - | - |

**Acceptance:** Each of the 9 keys exists on the placement on layer object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-025 Model view `[core]`

**Shall:** Seized Schematic shall provide the following properties on the model view object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `model_view_apply_viewpoint_to_mounting_surface` | The viewpoint turns with the mounting surface shown | boolean | - | - | - |
| `model_view_basic_item` | Item the view shows, such as a mounting panel or a door | text | - | - | computed |
| `model_view_description` | Description of the model view | text | - | - | - |
| `model_view_display_freely_routed_cables` | Cables that run outside ducts are shown | boolean | - | - | - |
| `model_view_display_freely_routed_hose_lines` | Hose lines that run outside ducts are shown | boolean | - | - | - |
| `model_view_display_freely_routed_hoses` | Hoses that run outside ducts are shown | boolean | - | - | - |
| `model_view_display_freely_routed_pipes` | Pipes that run outside ducts are shown | boolean | - | - | - |
| `model_view_display_freely_routed_wires` | Wires that run outside ducts are shown | boolean | - | - | - |
| `model_view_display_item_edges_in_black` | Edges are drawn in black instead of the item's colour | boolean | - | - | - |
| `model_view_display_item_silhouettes` | Outlines of round shapes are drawn | boolean | - | - | - |
| `model_view_do_not_automatically_rotate_texts_from` | Texts from the layout space keep their angle when the view is turned | boolean | - | - | - |
| `model_view_edge_width` | Thickness the edges are drawn with | coordinate_1d | - | - | - |
| `model_view_frozen` | The view keeps its picture and is not updated | boolean | - | - | - |
| `model_view_item_labeling` | What the items in the view are labelled with | text | - | - | - |
| `model_view_layout_space_description` | Description of the layout space shown | ml_text | - | - | computed |
| `model_view_layout_space_name` | Name of the layout space shown | text | - | - | computed |
| `model_view_name` | Name of the model view | text | - | - | - |
| `model_view_rotation` | Angle the view is turned by | integer | - | - | - |
| `model_view_scale` | Scale the view is drawn at | decimal | - | - | - |
| `model_view_scheme_for_automatic_dimensioning` | Scheme the automatic dimensions follow | text | - | - | - |
| `model_view_selection_scheme` | Scheme that chooses which items are shown | text | - | - | - |
| `show_bending_extents` | Bend allowances of copper busbars are shown | boolean | - | - | - |
| `show_bending_line` | Bending lines of copper busbars are shown | boolean | - | - | - |
| `show_bending_note` | Notes on the bends of copper busbars are shown | boolean | - | - | - |
| `show_drilling_pattern` | Holes and cut-outs are shown | boolean | - | - | - |
| `model_view_manual_displacement` | Point: manual displacement of model view | coordinate_xy | - | - | - |
| `model_view_name_of_the_report_template` | Report template the view was generated by | text | - | - | - |

**Acceptance:** Each of the 27 keys exists on the model view object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-026 Mechanical object `[core]`

**Shall:** Seized Schematic shall provide the following properties on the mechanical object object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `file_name` | File the 3D model was imported from | text | - | - | computed |
| `information` | Remark on the mechanical item | ml_text | - | - | - |
| `mechanical_model_is_obsolete` | The model file has changed since it was imported | boolean | - | - | computed |
| `object_name` | Name of the item in the 3D model | text | - | - | computed |
| `schematic_link` | Whether the item stands for a device of the schematic | integer | - | - | computed |
| `trade_electrical_engineering` | The item belongs to electrical engineering | boolean | - | - | computed |
| `trade_fluid_power` | The item belongs to fluid power | boolean | - | - | computed |
| `trade_process_engineering` | The item belongs to process engineering | boolean | - | - | computed |
| `airflow_specific_reserved_area_x_coordinate_end_point` | X coordinate where the area kept free for airflow ends | decimal | - | - | - |
| `airflow_specific_reserved_area_x_coordinate_starting_point` | X coordinate where the area kept free for airflow begins | decimal | - | - | - |
| `airflow_specific_reserved_area_y_coordinate_end_point` | Y coordinate where the area kept free for airflow ends | decimal | - | - | - |
| `airflow_specific_reserved_area_y_coordinate_starting_point` | Y coordinate where the area kept free for airflow begins | decimal | - | - | - |
| `airflow_specific_reserved_area_z_coordinate_end_point` | Z coordinate where the area kept free for airflow ends | decimal | - | - | - |
| `airflow_specific_reserved_area_z_coordinate_starting_point` | Z coordinate where the area kept free for airflow begins | decimal | - | - | - |

**Acceptance:** Each of the 14 keys exists on the mechanical object object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-027 3D function `[core]`

**Shall:** Seized Schematic shall provide the following properties on the 3d function object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `alternative_designation_of_the_part_placement` | Second designation shown at the item instead of the automatic one | text | - | - | - |
| `counter_in_item_id_relative_to_macro_template` | Number of the item within the macro it was made from | integer | - | - | - |
| `cut_out_depth_copper` | Depth of the cut-out in the copper | text | - | - | - |
| `cut_out_diameter_of_the_hole` | Diameter of a round hole | quantity | - | - | computed |
| `cut_out_edge_length` | Edge length of a square or hexagonal cut-out | quantity | - | - | computed |
| `cut_out_height` | Height of the cut-out | text | - | - | computed |
| `cut_out_length` | Length of a slot or rectangular cut-out | quantity | - | - | computed |
| `cut_out_nominal_diameter_of_the_threaded_hole` | Thread of the hole, such as M6 | text | - | - | computed |
| `cut_out_outline` | Name of the free outline the cut-out follows | text | - | - | computed |
| `cut_out_radius_chamfer_distance` | Corner radius or chamfer of the cut-out | quantity | - | - | computed |
| `cut_out_width` | Width of the cut-out | text | - | - | computed |
| `designation_in_mechanics_structure` | Name of the item in the tree of the layout space | text | - | - | computed |
| `designation_of_the_part_placement_automatic` | Designation the item gets when none is entered | text | - | - | computed |
| `distance_to_mounting_surface` | Gap between the item and the surface it is mounted on | decimal | - | - | - |
| `extra_length` | Length added to the item's own, for cutting | coordinate_1d | - | - | - |
| `full_item_designation` | Item designation with those of the items around it | text | - | - | computed |
| `grouping_sign_for_item_designation` | Sign between the levels of the item designation | text | - | - | - |
| `grouping_sign_for_item_designation_automatic` | Sign in effect: the one entered, else the project's | text | - | - | computed |
| `has_base_points` | The item has base points it can be placed by | boolean | - | - | computed |
| `has_mounting_grid` | The item offers a mounting grid | boolean | - | - | computed |
| `has_mounting_lines` | The item offers mounting lines, such as a mounting rail does | boolean | - | - | computed |
| `has_mounting_points` | The item offers mounting points | boolean | - | - | computed |
| `is_associated_mounting_material` | The item is mounting material of the item it belongs to | boolean | - | - | - |
| `item_id_relative_to_macro_template` | Identifier of the item within the macro it was made from | text | - | - | computed |
| `item_description` | Description of the item | ml_text | - | - | - |
| `item_designation` | Name of the item in the layout space | text | - | - | computed |
| `item_is_immovably_attached_to_the_superior_item` | The item cannot be moved apart from the item it sits on | boolean | - | - | - |
| `item_requires_holes_in_mounting_surface` | The item needs holes in the surface it is mounted on | boolean | - | - | - |
| `layout_space_description` | Description of the layout space the item is in | ml_text | - | - | computed |
| `layout_space_name_of_the_part_placement` | Name of the layout space the item is in | text | - | - | computed |
| `local_connection_point_pattern` | The item has connection points of its own instead of the part's pattern | boolean | - | - | - |
| `machining` | The item is a machining step, such as a hole, and not a part | boolean | - | - | - |
| `multiple_cut_out_possible` | The cut-out may be made more than once | boolean | - | - | - |
| `name_of_the_m_cad_file` | File of the mechanical design program the item is from | text | - | - | - |
| `object_was_transferred_during_part_migration` | The item was carried over when the parts data was converted | boolean | - | - | - |
| `prefabricated` | The item comes finished and is not manufactured | boolean | - | - | - |
| `routing_path_curve_automatically_generated` | The program created the routing path | boolean | - | - | computed |
| `routing_path_curve_cross_section` | Cross-section the routing path offers | quantity | - | - | - |
| `routing_path_curve_length` | Length of the routing path, entered by hand | coordinate_1d | - | - | - |
| `routing_path_curve_length_automatic` | Length measured along the routing path | coordinate_1d | - | - | computed |
| `variable_for_placeable_functions_configurator` | Variable the configurator places functions by | text | - | - | - |
| `product_configurator_identifier` | Identifier of the item in the product configurator | text | - | - | computed |
| `total_weight` | Weight of the item and everything mounted on it | quantity | - | - | computed |
| `clamping_space_offset` | Offset of each connection point's clamping space | decimal | - | x1000 | computed |
| `connection_point_pattern_additional_length` | Extra wire length needed at each connection point | coordinate_1d | - | x1000 | computed |
| `connection_point_pattern_bus_interface_name` | Bus interface of each connection point | text | - | x1000 | computed |
| `connection_point_pattern_connection_category` | Kind of connection each point takes | integer | - | x1000 | computed |
| `connection_point_pattern_connection_dimension` | Size of each connection point, such as a bolt diameter | quantity | - | x1000 | computed |
| `connection_point_pattern_dual_sleeve_prescribed` | Two wires at the point must share a twin ferrule, per connection point | boolean | - | x1000 | computed |
| `connection_point_pattern_internal_external_index` | Whether each connection point faces inwards or outwards | integer | - | x1000 | computed |
| `connection_point_pattern_level` | Level of each connection point on a multi-level terminal | integer | - | x1000 | computed |
| `connection_point_pattern_max_awg` | Largest AWG size each connection point takes | text | - | x1000 | computed |
| `connection_point_pattern_max_cross_section` | Largest cross-section each connection point takes | coordinate_1d | - | x1000 | computed |
| `connection_point_pattern_max_number_of_connections` | Wires each connection point takes | integer | - | x1000 | computed |
| `connection_point_pattern_min_awg` | Smallest AWG size each connection point takes | text | - | x1000 | computed |
| `connection_point_pattern_min_cross_section` | Smallest cross-section each connection point takes | coordinate_1d | - | x1000 | computed |
| `connection_point_pattern_plug_designation` | Plug designation of each connection point | text | - | x1000 | computed |
| `connection_point_pattern_routing_direction` | Direction the wire leaves each connection point in | integer | - | x1000 | computed |
| `connection_point_pattern_terminal_designation` | Terminal designation of each connection point | text | - | x1000 | computed |
| `connection_point_pattern_wire_termination_processing_3d_panel` | Treatment of the wire end at each connection point | integer | - | x1000 | computed |
| `connection_point_pattern_x_position` | X position of each connection point | coordinate_1d | - | x1000 | computed |
| `connection_point_pattern_x_vector` | X part of each connection point's wire direction | coordinate_1d | - | x1000 | computed |
| `connection_point_pattern_y_position` | Y position of each connection point | coordinate_1d | - | x1000 | computed |
| `connection_point_pattern_y_vector` | Y part of each connection point's wire direction | coordinate_1d | - | x1000 | computed |
| `connection_point_pattern_z_position` | Z position of each connection point | coordinate_1d | - | x1000 | computed |
| `connection_point_pattern_z_vector` | Z part of each connection point's wire direction | coordinate_1d | - | x1000 | computed |
| `max_tightening_torque` | Highest tightening torque of each connection point | decimal | - | x1000 | computed |
| `min_tightening_torque` | Lowest tightening torque of each connection point | decimal | - | x1000 | computed |
| `shaft_diameter` | Shaft diameter of the screwdriver for each connection point | decimal | - | x1000 | computed |
| `socket_size` | Drive or socket size each connection point needs | text | - | x1000 | computed |
| `stripping_length` | Length the insulation is removed for each connection point | decimal | - | x1000 | computed |
| `superior_device` | Device the item belongs to | text | - | - | computed |
| `superior_mounting_surface` | Mounting surface the item is on | text | - | - | computed |
| `x_end_point_clamping_space` | X coordinate where each clamping space ends | coordinate_1d | - | x1000 | computed |
| `x_position_tool` | X position of the tool at each connection point | coordinate_1d | - | x1000 | computed |
| `x_starting_point_clamping_space` | X coordinate where each clamping space begins | coordinate_1d | - | x1000 | computed |
| `x_vector_tool` | X part of the tool's direction at each connection point | coordinate_1d | - | x1000 | computed |
| `y_end_point_clamping_space` | Y coordinate where each clamping space ends | coordinate_1d | - | x1000 | computed |
| `y_position_tool` | Y position of the tool at each connection point | coordinate_1d | - | x1000 | computed |
| `y_starting_point_clamping_space` | Y coordinate where each clamping space begins | coordinate_1d | - | x1000 | computed |
| `y_vector_tool` | Y part of the tool's direction at each connection point | coordinate_1d | - | x1000 | computed |
| `z_end_point_clamping_space` | Z coordinate where each clamping space ends | coordinate_1d | - | x1000 | computed |
| `z_position_tool` | Z position of the tool at each connection point | coordinate_1d | - | x1000 | computed |
| `z_starting_point_clamping_space` | Z coordinate where each clamping space begins | coordinate_1d | - | x1000 | computed |
| `z_vector_tool` | Z part of the tool's direction at each connection point | coordinate_1d | - | x1000 | computed |
| `exclude_from_collision_check` | The collision check ignores the item | boolean | - | - | - |
| `layout_space_connection_filter` | Connections that may use this duct or routing range | text | - | - | - |
| `output_in_mounting_list` | The item is listed in the mounting list | boolean | - | - | - |
| `thermal_design_air_conditioning_field` | Climate zone of the enclosure the item is in | integer | - | - | - |
| `thermal_design_air_conditioning_field_automatic` | Climate zone, taken from the enclosure when none is entered | integer | - | - | computed |
| `thermal_design_air_conditioning_field_device` | Climate zone the climate control device serves | integer | - | - | - |
| `thermal_design_device_power_dissipation` | Heat loss of the device with its simultaneity factor | quantity | - | - | computed |
| `thermal_design_installation_situation` | How the enclosure stands, such as free or against a wall | integer | - | - | - |
| `thermal_design_max_external_temperature` | Highest temperature around the enclosure | quantity | - | - | - |
| `thermal_design_max_internal_temperature` | Highest temperature allowed in the enclosure | quantity | - | - | - |
| `thermal_design_min_external_temperature` | Lowest temperature around the enclosure | quantity | - | - | - |
| `thermal_design_min_internal_temperature` | Lowest temperature allowed in the enclosure | quantity | - | - | - |
| `thermal_design_operating_current` | Current the heat loss is calculated for | quantity | - | - | - |
| `thermal_design_simultaneity_factor_automatic` | Simultaneity factor, taken from the enclosure when none is entered | decimal | - | - | computed |
| `thermal_design_simultaneity_factor_device` | Share of time or load the device adds heat for | decimal | - | - | - |

**Acceptance:** Each of the 100 keys exists on the 3d function object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-028 Device list entry `[core]`

**Shall:** Seized Schematic shall provide the following properties on the device list entry object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `device_description` | Description of the device in the device list | text | - | - | - |
| `discontinued_part` | The manufacturer no longer makes the part | boolean | - | - | computed |
| `erp_pdm_number` | Number of the part in the ERP or PDM system | text | - | - | computed |
| `macro` | Macro the part is inserted with | text | - | - | computed |
| `manufacturer` | Manufacturer of the part | text | - | - | computed |
| `number_allowed` | Pieces of the part the project may use | integer | - | - | - |
| `order_number` | Number the part is ordered by | text | - | - | computed |
| `part_number` | Part number | text | - | - | - |
| `part_designation` | Designations of the part, from the parts data | ml_text | - | numbered x3 | computed |
| `spare_quantity` | Pieces not used yet | integer | - | - | computed |
| `system_part` | Ready-made system the part belongs to | text | - | - | - |
| `total_number_allowed` | Pieces the project may use, over all entries of the part | integer | - | - | computed |
| `type_number` | Type number of the part | text | - | - | computed |
| `used_unit_quantity` | Pieces used in the project | integer | - | - | computed |
| `variant` | Variant of the part | text | - | - | - |

**Acceptance:** Each of the 15 keys exists on the device list entry object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-029 PLC communication unit `[core]`

**Shall:** Seized Schematic shall provide the following properties on the plc communication unit object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `plc_object_id` | Identifier of the object in the PLC project | text | - | - | - |
| `address_range` | Addresses the range covers | text | - | - | - |
| `alternative_ring_bus_fieldbus` | Second path of the ring bus | text | - | - | - |
| `bus_system` | Bus system, such as PROFINET | integer | - | - | - |
| `communication_unit` | Name of the communication unit | text | - | - | - |
| `configuration_project` | PLC project the unit is configured in | text | - | - | - |
| `dns_industrial_ethernet_device_name` | Device name on the Ethernet network | text | - | - | - |
| `data_transfer_rate` | Transfer rate of the bus, such as 100 Mbit/s | text | - | - | - |
| `domain_postfix` | Domain appended to the device name | text | - | - | - |
| `end_ip_address` | Last IP address of the range | text | - | - | - |
| `mac_address` | MAC address of the unit | text | - | - | - |
| `node_group_ring_bus_fieldbus` | Group of ring nodes the unit belongs to | text | - | - | - |
| `object_id_of_communication_unit` | Identifier of the communication unit | text | - | - | - |
| `service_info_ring_bus_fieldbus` | Service data of the node on the ring bus | text | - | - | - |
| `start_ip_address` | First IP address of the range | text | - | - | - |
| `start_address_of_plc_card` | First address of the card | text | - | - | - |
| `subslot` | Subslot within the slot | text | - | - | - |
| `supplementary_field` | Free fields for your own data | text | - | numbered x10 | - |
| `use_dhcp` | The unit gets its IP address from a DHCP server | boolean | - | - | - |

**Acceptance:** Each of the 19 keys exists on the plc communication unit object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-030 Terminal strip (in reports) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the terminal strip (in reports) object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `terminal_strips_first_terminal` | Designation of the strip's first terminal | text | - | - | computed |
| `terminal_strips_last_terminal` | Designation of the strip's last terminal | text | - | - | computed |
| `terminal_strips_number_of_n_terminals` | Number of N terminals on the strip | integer | - | - | computed |
| `terminal_strips_number_of_pe_terminals` | Number of PE terminals on the strip | integer | - | - | computed |
| `terminal_strips_number_of_sh_terminals` | Number of shield terminals on the strip | integer | - | - | computed |
| `terminal_strips_number_of_general_terminals` | Number of terminals that are neither N, PE nor shield | integer | - | - | computed |
| `terminal_strips_number_of_terminals` | Number of terminals on the strip | integer | - | - | computed |
| `terminal_strips_number_of_terminals_and_accessories_for` | Number of terminals and accessories on the strip | integer | - | - | computed |
| `terminal_strips_page_name_of_terminal_diagram` | Page of the strip's terminal diagram | text | - | - | computed |
| `terminal_strips_page_name_of_terminal_line_up` | Page of the strip's terminal line-up diagram | text | - | - | computed |
| `terminal_strips_page_name_of_terminal_connection_diagram` | Page of the strip's terminal connection diagram | text | - | - | computed |
| `terminal_strips_total_number_of_objects_on_terminal` | Number of all objects on the strip, distributed terminals included | integer | - | - | computed |
| `terminal_strips_number_of_main_terminals` | Number of main terminals on the strip | integer | - | - | computed |

**Acceptance:** Each of the 13 keys exists on the terminal strip (in reports) object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-031 Plugs (in reports) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the plugs (in reports) object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `plugs_first_pin` | Designation of the plug's first pin | text | - | - | computed |
| `plugs_last_pin` | Designation of the plug's last pin | text | - | - | computed |
| `plugs_number_of_n_pins` | Number of N pins | integer | - | - | computed |
| `plugs_number_of_pe_pins` | Number of PE pins | integer | - | - | computed |
| `plugs_number_of_sh_pins` | Number of shield pins | integer | - | - | computed |
| `plugs_number_of_female_pins` | Number of female pins | integer | - | - | computed |
| `plugs_number_of_general_pins` | Number of pins that are neither N, PE nor shield | integer | - | - | computed |
| `plugs_number_of_male_pins` | Number of male pins | integer | - | - | computed |
| `plugs_number_of_pins_male_and_female_pin` | Number of pins, a mated pair counted as one | integer | - | - | computed |
| `plugs_number_of_pins_and_accessories_for_plug` | Number of pins and accessories of the plug | integer | - | - | computed |
| `plugs_page_name_of_pin_connection_diagram` | Page of the plug's pin connection diagram | text | - | - | computed |
| `plugs_page_name_of_plug_diagram` | Page of the plug's plug diagram | text | - | - | computed |
| `plugs_total_number_of_pins` | Number of all pins, male and female counted separately | integer | - | - | computed |

**Acceptance:** Each of the 13 keys exists on the plugs (in reports) object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-032 Cables (in reports) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the cables (in reports) object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `cable_conduit_number_of_connections_cross_section_diameter` | Number of conductors and cross-section of the cable | text | - | - | computed |
| `cables_connection_splicers_passed_through` | Connection splicers the cable passes through, in order | text | - | - | computed |
| `cables_number_of_n_conductors` | Number of N conductors | integer | - | - | computed |
| `cables_number_of_pe_conductors` | Number of PE conductors | integer | - | - | computed |
| `cables_number_of_all_connections` | Number of all conductors, shields included | integer | - | - | computed |
| `cables_number_of_connections_to_this_target_this` | Number of conductors that go to this target | integer | - | - | computed |
| `cables_number_of_free_connections` | Number of conductors not connected | integer | - | - | computed |
| `cables_number_of_general_connections` | Number of conductors that are neither N, PE nor shield | integer | - | - | computed |
| `cables_number_of_shields` | Number of shields | integer | - | - | computed |
| `cables_number_of_used_connections` | Number of conductors connected | integer | - | - | computed |
| `cables_page_name_of_cable_connection_diagram` | Page of the cable's connection diagram | text | - | - | computed |
| `cables_page_name_of_the_cable_diagram` | Page of the cable's cable diagram | text | - | - | computed |
| `name_automatically_assigned` | Cable numbering gave the cable its name | boolean | - | - | - |

**Acceptance:** Each of the 13 keys exists on the cables (in reports) object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-033 Routing path (topology) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the routing path (topology) object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `topology_direction_for_height_difference` | Whether the routing path runs up or down | integer | - | - | - |
| `topology_fill_capacity` | How full the routing path may be | text | - | - | - |
| `topology_height_difference` | Height the routing path climbs or falls | text | - | - | computed |
| `topology_routing_length_automatic` | Length measured on the page and converted by its scale | quantity | - | - | computed |
| `topology_routing_path_cross_section` | Cross-section the routing path offers for cables | quantity | - | - | - |
| `topology_routing_path_type_routing_path` | Kind of routing path, such as cable tray or conduit | ml_text | - | - | - |
| `topology_source_of_routing_path` | Routing point the path starts at | text | - | - | - |
| `topology_target_of_routing_path` | Routing point the path ends at | text | - | - | - |
| `topology_automatically_generated_routing_path` | The program created the routing path | boolean | - | - | - |
| `topology_connection_filter` | Connections and cables that may use the routing path | text | - | - | - |

**Acceptance:** Each of the 10 keys exists on the routing path (topology) object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-034 Routing connection (topology) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the routing connection (topology) object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `topology_generated_single_line` | The connection was created from a single-line diagram | boolean | - | - | computed |

**Acceptance:** Each of the 1 keys exists on the routing connection (topology) object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-035 Copper bundle `[core]`

**Shall:** Seized Schematic shall provide the following properties on the copper bundle object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `copper_bundle_name` | Name of the bundle of copper busbars | text | - | - | - |

**Acceptance:** Each of the 1 keys exists on the copper bundle object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-036 Reference (base object) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the reference (base object) object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `property_arrangement` | Property arrangement the placement uses | text | - | - | - |
| `x_coordinate` | X coordinate on the page | coordinate_1d | - | - | - |
| `y_coordinate` | Y coordinate on the page | coordinate_1d | - | - | - |
| `page_name` | Name of the page the object is on | text | - | - | computed |
| `page_name_full` | Name of the page with all structure identifiers | text | - | - | computed |
| `page_type` | Type of the page the object is on | text | - | - | computed |
| `representation_type_report_type` | Diagram kind, or on report pages the report type | text | - | - | computed |
| `user_defined_property_arrangement_name` | Name of the saved property arrangement in use | text | - | - | - |

**Acceptance:** Each of the 8 keys exists on the reference (base object) object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-037 Text (base object) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the text (base object) object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `language` | Language the text is shown in | integer | - | - | - |
| `rotation_angle_for_text` | Angle the text is turned by | decimal | - | - | - |
| `alignment` | Side or corner the text is aligned to | integer | - | - | - |
| `font` | Font of the text | integer | - | - | - |
| `font_bold` | The text is bold | boolean | - | - | - |
| `font_italic` | The text is italic | boolean | - | - | - |
| `font_underline` | The text is underlined | boolean | - | - | - |

**Acceptance:** Each of the 7 keys exists on the text (base object) object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-038 Text `[core]`

**Shall:** Seized Schematic shall provide the following properties on the text object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `text_contents` | The text itself, in every language it has | ml_text | - | - | - |

**Acceptance:** Each of the 1 keys exists on the text object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-039 Placeholder text `[core]`

**Shall:** Seized Schematic shall provide the following properties on the placeholder text object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `placeholder_object_description` | What the placeholder object is for | ml_text | - | - | - |
| `placeholder_object_name` | Name of the placeholder object | text | - | - | computed |
| `placeholder_object_last_value_set_selected` | Value set chosen last | text | - | - | - |
| `value_set_name` | Names of the value sets | text | - | x100 | computed |
| `remove_placeholder_object_after_generation_with_template` | The placeholder object is removed once a template has been generated from it | boolean | - | - | computed |
| `use_placeholder_object_in_template_generator` | The template generator offers the placeholder object | boolean | - | - | computed |

**Acceptance:** Each of the 6 keys exists on the placeholder text object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-040 Path function text `[core]`

**Shall:** Seized Schematic shall provide the following properties on the path function text object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `affected_functions` | Functions that take their text from this path function text | text | - | - | computed |

**Acceptance:** Each of the 1 keys exists on the path function text object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-041 Free symbolic address (in assignment list) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the free symbolic address (in assignment list) object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `direction` | Direction data runs in at the bus port | integer | - | - | - |
| `name_of_the_communication_unit` | Name of the communication unit | text | - | - | - |

**Acceptance:** Each of the 2 keys exists on the free symbolic address (in assignment list) object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

### PRPB-042 Free symbolic address (in reports) `[core]`

**Shall:** Seized Schematic shall provide the following properties on the free symbolic address (in reports) object class, each addressable by its key, readable and (unless computed) writable through dialogs, forms, scripting and import/export.

**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `pre_planning` | Planning object the free address belongs to | text | - | - | computed |

**Acceptance:** Each of the 1 keys exists on the free symbolic address (in reports) object class with the stated type; computed keys reject writes; indexed keys accept the listed slot counts.

