# Property Model: Projects, Pages, Forms and Other Objects

## Overview
This section defines the property model for the container and support object classes of Seized Schematic: projects, pages, forms (report and table layouts), plot frames, pre-planning segments and their definitions and templates, change and deletion records, comments, structure identifiers, custom property definitions, project options, and several small drawing primitives (line, rectangle, circle, polyline, image, hyperlink, QR code, layer). A property is a named, typed attribute that any part of the application can read or write by its key.

The model is consumed by:
- Property dialogs and navigators, which render one editor per key according to its type and read-only flag.
- Report and form generation, which places property values into table cells, headers and plot frames.
- Scripting and automation, which reads and writes values by key.
- Import and export, which maps external fields to keys.
- Filters, sorting and search, which compare values by type.

Properties for devices, parts, connections and other schematic objects are specified in sibling property-model sections (PRPA and PRPB).

## Conventions
- **Value types.** `text` is a single-language string; `multilingual text` holds one string per project language; `integer`, `decimal` and `boolean` are plain; `coordinate` is a single X or Y length in millimetres (unit group `length`); `value+unit` stores a number with a unit from the stated unit group; `date/time` is a calendar date or timestamp. Times of day are often held as text.
- **Indexed properties.** A property marked `xN` has up to N numbered slots addressed as `key[i]`; `open-ended` means the slot count is not bounded in advance. Source rows that were numbered variants of one property are modelled as separate keys here only where the source distinguished them (for example sub-identifier levels 1 to 9).
- **Read-only/computed.** Values marked `yes` are produced by the system (counters, totals, identities, lifecycle data) and must not be written by users, scripts or import.
- **Keys.** Keys are `lower_snake_case`, derived from the display name, unique within an object class, and listed per class. The abbreviation "device tag" is written out in keys. A repeated source name within one class gets a `_v2` suffix.
- **Per slot / per level.** A meaning ending in "per slot" or "per level" describes an indexed property.
- **Out-of-scope here.** Wording of display strings is left to localisation resources.

## Requirements
### PRPC-001 Basic object `[core]`
**Shall:** Seized Schematic shall provide the following 1 properties on the basic object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `object_identification` | Unique textual identity of the object within its container | text | - | - | yes |

**Acceptance:** Each of the 1 listed keys can be read on a basic object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-002 Project: archive and backup `[core]`
**Shall:** Seized Schematic shall provide the following 10 properties on the project object class (archive and backup), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `customer` | Customer name shown in archive listings | text | - | - | yes |
| `data_backup_back_up_external_documents` | The backup includes the documents linked to the project | boolean | - | - | no |
| `data_backup_back_up_image_files` | The backup includes the image files placed in the project | boolean | - | - | no |
| `data_backup_backup_directory` | Folder the last backup was written to | text | - | - | no |
| `data_backup_backup_medium` | Where the last backup was written to, such as a drive or an e-mail | integer | - | - | no |
| `data_backup_complete_backup` | The backup contains the master data the project uses as well | boolean | - | - | no |
| `data_backup_description` | Note entered when the project was backed up | text | - | - | no |
| `data_backup_email_message_split_size_in_mb` | Size in MB above which an e-mailed backup is split | decimal | - | - | no |
| `data_backup_method` | How the project was backed up: as a copy, filed off or archived | integer | - | - | no |
| `data_backup_reorganize_project` | The project is reorganised before it is backed up | boolean | - | - | no |

**Acceptance:** Each of the 10 listed keys can be read on a project object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-003 Project: customer address `[core]`
**Shall:** Seized Schematic shall provide the following 19 properties on the project object class (customer address), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `customer_city` | City of the customer | text | - | - | no |
| `customer_country` | Country of the customer | text | - | - | no |
| `customer_customer_number` | Number the customer is kept under in your own records | text | - | - | no |
| `customer_description` | Remarks on the customer | multilingual text | - | - | no |
| `customer_email` | E-mail address of the customer | text | - | - | no |
| `customer_fax` | Fax number of the customer | text | - | - | no |
| `customer_full_name` | Complete name of the customer with title and legal form | text | - | - | no |
| `customer_name_1` | First line of the customer's name | text | - | - | no |
| `customer_name_2` | Second line of the customer's name, such as the department | text | - | - | no |
| `customer_name_3` | Third line of the customer's name | text | - | - | no |
| `customer_po_box` | P.O. box of the customer | text | - | - | no |
| `customer_phone` | Telephone number of the customer | text | - | - | no |
| `customer_short_name` | Short name the customer is chosen by | text | - | - | no |
| `customer_state_region` | State or region of the customer | text | - | - | no |
| `customer_street` | Street and house number of the customer | text | - | - | no |
| `customer_title` | Form of address of the customer's contact | text | - | - | no |
| `customer_zip_code_city` | Postcode belonging to the customer's street address | text | - | - | no |
| `customer_zip_code_po_box` | Postcode belonging to the customer's P.O. box | text | - | - | no |
| `customer_code` | Internal code identifying the customer | text | - | - | no |

**Acceptance:** Each of the 19 listed keys can be read on a project object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-004 Project: descriptive and statistical data `[core]`
**Shall:** Seized Schematic shall provide the following 37 properties on the project object class (descriptive and statistical data), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `automationml_area` | Plant-hierarchy label for exchange export: area | text | - | - | no |
| `automationml_building` | Plant-hierarchy label for exchange export: building | text | - | - | no |
| `automationml_company` | Plant-hierarchy label for exchange export: company | text | - | - | no |
| `automationml_plant` | Plant-hierarchy label for exchange export: plant | text | - | - | no |
| `automationml_works` | Plant-hierarchy label for exchange export: works | text | - | - | no |
| `commission` | Order or commission description for the project | multilingual text | - | - | no |
| `company_address_1` | First line of the issuing company address | text | - | - | no |
| `company_address_2` | Second line of the issuing company address | text | - | - | no |
| `company_name` | Name of the issuing company | text | - | - | no |
| `control_voltage` | Control circuit voltage of the installation | text | - | - | no |
| `created_pages` | Count of pages created manually | integer | - | - | yes |
| `degree_of_protection` | Ingress-protection rating of the installation | multilingual text | - | - | no |
| `enclosures` | Description of the enclosures used | multilingual text | - | - | no |
| `environmental_consideration` | Environmental conditions or requirements noted for the project | multilingual text | - | - | no |
| `feed_in` | Supply feed description of the installation | text | - | - | no |
| `generated_report_pages` | Count of pages produced by report generation | integer | - | - | yes |
| `input_lead` | Incoming supply cable or lead description | text | - | - | no |
| `job_number` | Internal job reference | text | - | - | no |
| `location` | Place where the plant is located | multilingual text | - | - | no |
| `make` | Manufacturer or builder of the plant | multilingual text | - | - | no |
| `manufacturing_date` | Date of manufacture as free text | text | - | - | no |
| `number_of_frozen_pages_per_page_type` | Count of locked report pages, per page type | integer | - | x100 | yes |
| `number_of_layout_spaces` | Count of 3D panel layout spaces in the project | integer | - | - | yes |
| `number_of_pages_per_page_type` | Count of pages, per page type | integer | - | x100 | yes |
| `part_features` | Special part characteristics noted for the project | multilingual text | - | - | no |
| `place_of_installation` | Where the equipment is finally installed | multilingual text | - | - | no |
| `project_description` | Free description of the project | multilingual text | - | - | no |
| `project_name_full` | Project name including its folder or location context | text | - | - | yes |
| `project_path` | Storage location of the project | text | - | - | yes |
| `project_path_full` | Complete absolute storage location of the project | text | - | - | yes |
| `project_template` | Template the project was created from | text | - | - | no |
| `project_type` | Kind of project in your own words, such as machine or building | multilingual text | - | - | no |
| `regulation` | Standards or regulations the project follows | multilingual text | - | - | no |
| `source_language` | Language in which the project was authored | text | - | - | yes |
| `supplementary_field` | Free-purpose extra fields | multilingual text | - | x1000 | no |
| `total_no_of_pages` | Total count of pages in the project | integer | - | - | yes |
| `trade_of_part_reference` | Trade assignment applied to part references, per slot | integer | - | x50 | no |

**Acceptance:** Each of the 37 listed keys can be read on a project object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-005 Project: end-customer address `[core]`
**Shall:** Seized Schematic shall provide the following 18 properties on the project object class (end-customer address), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `end_customer_city` | City of the end customer | text | - | - | no |
| `end_customer_country` | Country of the end customer | text | - | - | no |
| `end_customer_customer_number` | Number the end customer is kept under in your own records | text | - | - | no |
| `end_customer_description` | Remarks on the end customer | multilingual text | - | - | no |
| `end_customer_email` | E-mail address of the end customer | text | - | - | no |
| `end_customer_fax` | Fax number of the end customer | text | - | - | no |
| `end_customer_full_name` | Complete name of the end customer with title and legal form | text | - | - | no |
| `end_customer_name_1` | First line of the end customer's name | text | - | - | no |
| `end_customer_name_2` | Second line of the end customer's name, such as the department | text | - | - | no |
| `end_customer_name_3` | Third line of the end customer's name | text | - | - | no |
| `end_customer_po_box` | P.O. box of the end customer | text | - | - | no |
| `end_customer_phone` | Telephone number of the end customer | text | - | - | no |
| `end_customer_short_name` | Short name the end customer is chosen by | text | - | - | no |
| `end_customer_state_region` | State or region of the end customer | text | - | - | no |
| `end_customer_street` | Street and house number of the end customer | text | - | - | no |
| `end_customer_title` | Form of address of the end customer's contact | text | - | - | no |
| `end_customer_zip_code_city` | Postcode belonging to the end customer's street address | text | - | - | no |
| `end_customer_zip_code_po_box` | Postcode belonging to the end customer's P.O. box | text | - | - | no |

**Acceptance:** Each of the 18 listed keys can be read on a project object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-006 Project: display and format templates `[core]`
**Shall:** Seized Schematic shall provide the following 55 properties on the project object class (display and format templates), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `block_property_format_pct_loop_function` | Block-property display template for PCT loop function, per slot | text | - | x100 | no |
| `block_property_format_pct_loop` | Block-property display template for PCT loop, per slot | text | - | x100 | no |
| `block_property_format_plc_box` | Block-property display template for PLC box, per slot | text | - | x100 | no |
| `block_property_format_plc_connection_point` | Block-property display template for PLC connection point, per slot | text | - | x100 | no |
| `block_property_format_busbar` | Block-property display template for busbar, per slot | text | - | x100 | no |
| `block_property_format_cable_shield` | Block-property display template for cable / shield, per slot | text | - | x100 | no |
| `block_property_format_connection` | Block-property display template for connection, per slot | text | - | x100 | no |
| `block_property_format_device_box` | Block-property display template for device box, per slot | text | - | x100 | no |
| `block_property_format_device_connection_point` | Block-property display template for device connection point, per slot | text | - | x100 | no |
| `block_property_format_fluid_connection_splicer_line_connector` | Block-property display template for fluid connection splicer / line connector, per slot | text | - | x100 | no |
| `block_property_format_fluid_device` | Block-property display template for fluid device, per slot | text | - | x100 | no |
| `block_property_format_general_devices` | Block-property display template for general devices, per slot | text | - | x100 | no |
| `block_property_format_interruption_point` | Block-property display template for interruption point, per slot | text | - | x100 | no |
| `block_property_format_mechanical` | Block-property display template for mechanical, per slot | text | - | x100 | no |
| `block_property_format_page` | Block-property display template for page, per slot | text | - | x100 | no |
| `block_property_format_pin` | Block-property display template for pin, per slot | text | - | x100 | no |
| `block_property_format_piping_definition` | Block-property display template for piping definition, per slot | text | - | x100 | no |
| `block_property_format_plug_definition` | Block-property display template for plug definition, per slot | text | - | x100 | no |
| `block_property_format_potential_definition` | Block-property display template for potential definition, per slot | text | - | x100 | no |
| `block_property_format_pre_planning` | Block-property display template for pre-planning, per slot | text | - | x100 | no |
| `block_property_format_process_engineering` | Block-property display template for process engineering, per slot | text | - | x100 | no |
| `block_property_format_structure_box` | Block-property display template for structure box, per slot | text | - | x100 | no |
| `block_property_format_terminal_strip_definition` | Block-property display template for terminal strip definition, per slot | text | - | x100 | no |
| `block_property_format_terminal` | Block-property display template for terminal, per slot | text | - | x100 | no |
| `block_property_replacement_text` | Substitute text for block properties, per slot | text | - | x100 | no |
| `format_of_displayed_device_tag_busbar` | Template for the shown device tag of busbar | text | - | - | no |
| `format_of_displayed_device_tag_cable_shield` | Template for the shown device tag of cable / shield | text | - | - | no |
| `format_of_displayed_device_tag_cable_connection` | Template for the shown device tag of cable connection | text | - | - | no |
| `format_of_displayed_device_tag_device_box` | Template for the shown device tag of device box | text | - | - | no |
| `format_of_displayed_device_tag_device_connection_point` | Template for the shown device tag of device connection point | text | - | - | no |
| `format_of_displayed_device_tag_fluid_connection_splicer_line_connector` | Template for the shown device tag of fluid connection splicer / line connector | text | - | - | no |
| `format_of_displayed_device_tag_fluid_device` | Template for the shown device tag of fluid device | text | - | - | no |
| `format_of_displayed_device_tag_general_devices` | Template for the shown device tag of general devices | text | - | - | no |
| `format_of_displayed_device_tag_interruption_point` | Template for the shown device tag of interruption point | text | - | - | no |
| `format_of_displayed_device_tag_plc_box` | Template for the shown device tag of PLC box | text | - | - | no |
| `format_of_displayed_device_tag_plc_connection_point` | Template for the shown device tag of PLC connection point | text | - | - | no |
| `format_of_displayed_device_tag_pin` | Template for the shown device tag of pin | text | - | - | no |
| `format_of_displayed_device_tag_plug_definition` | Template for the shown device tag of plug definition | text | - | - | no |
| `format_of_displayed_device_tag_terminal` | Template for the shown device tag of terminal | text | - | - | no |
| `format_of_displayed_device_tag_terminal_strip_definition` | Template for the shown device tag of terminal strip definition | text | - | - | no |
| `format_of_full_device_tag_busbar` | Template for the complete device tag of busbar | text | - | - | no |
| `format_of_full_device_tag_cable_shield` | Template for the complete device tag of cable / shield | text | - | - | no |
| `format_of_full_device_tag_cable_connection` | Template for the complete device tag of cable connection | text | - | - | no |
| `format_of_full_device_tag_device_box` | Template for the complete device tag of device box | text | - | - | no |
| `format_of_full_device_tag_device_connection_point` | Template for the complete device tag of device connection point | text | - | - | no |
| `format_of_full_device_tag_fluid_connection_splicer_line_connector` | Template for the complete device tag of fluid connection splicer / line connector | text | - | - | no |
| `format_of_full_device_tag_fluid_device` | Template for the complete device tag of fluid device | text | - | - | no |
| `format_of_full_device_tag_general_devices` | Template for the complete device tag of general devices | text | - | - | no |
| `format_of_full_device_tag_interruption_point` | Template for the complete device tag of interruption point | text | - | - | no |
| `format_of_full_device_tag_plc_box` | Template for the complete device tag of PLC box | text | - | - | no |
| `format_of_full_device_tag_plc_connection_point` | Template for the complete device tag of PLC connection point | text | - | - | no |
| `format_of_full_device_tag_pin` | Template for the complete device tag of pin | text | - | - | no |
| `format_of_full_device_tag_plug_definition` | Template for the complete device tag of plug definition | text | - | - | no |
| `format_of_full_device_tag_terminal` | Template for the complete device tag of terminal | text | - | - | no |
| `format_of_full_device_tag_terminal_strip_definition` | Template for the complete device tag of terminal strip definition | text | - | - | no |

**Acceptance:** Each of the 55 listed keys can be read on a project object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-007 Project: naming, structure and device-tag rules `[core]`
**Shall:** Seized Schematic shall provide the following 55 properties on the project object class (naming, structure and device-tag rules), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `edit_device_tag_in_individual_fields` | Edit device tags as separate fields instead of one string | boolean | - | - | no |
| `naming_format_for_plc_bus_technology` | Template for names of PLC / bus technology | text | - | - | no |
| `naming_format_for_busbars` | Template for names of busbars | text | - | - | no |
| `naming_format_for_cables` | Template for names of cables | text | - | - | no |
| `naming_format_for_device_boxes` | Template for names of device boxes | text | - | - | no |
| `naming_format_for_devices` | Template for names of devices | text | - | - | no |
| `naming_format_for_fluid_connection_splicer_line_connector` | Template for names of fluid connection splicer / line connector | text | - | - | no |
| `naming_format_for_fluid_devices` | Template for names of fluid devices | text | - | - | no |
| `naming_format_for_interruption_points` | Template for names of interruption points | text | - | - | no |
| `naming_format_for_mechanical_devices` | Template for names of mechanical devices | text | - | - | no |
| `naming_format_for_pages` | Template for names of pages | text | - | - | no |
| `naming_format_for_plugs` | Template for names of plugs | text | - | - | no |
| `naming_format_for_structure_boxes` | Template for names of structure boxes | text | - | - | no |
| `naming_format_for_terminal_strips` | Template for names of terminal strips | text | - | - | no |
| `nested_device_tags` | Rule for building device tags nested inside others | text | - | - | no |
| `processing_mode_for_the_cloud` | How the project is handled by the cloud service | text | - | - | no |
| `project_status` | Lifecycle state of the project | text | - | - | yes |
| `project_structure_document_type` | Whether document type is used as a structure level | text | - | - | no |
| `project_structure_function_designation` | Whether function designation is used as a structure level | text | - | - | no |
| `project_structure_functional_assignment` | Whether functional assignment is used as a structure level | text | - | - | no |
| `project_structure_higher_level_function_number` | Whether higher-level function number is used as a structure level | text | - | - | no |
| `project_structure_installation_site` | Whether installation site is used as a structure level | text | - | - | no |
| `project_structure_location_designation` | Whether location designation is used as a structure level | text | - | - | no |
| `project_structure_product` | Whether product is used as a structure level | text | - | - | no |
| `project_structure_user_defined_structure` | Whether user-defined structure is used as a structure level | text | - | - | no |
| `revision_change_tracking_started` | Whether change tracking has been switched on | boolean | - | - | no |
| `revision_temporary_reference_project` | Marks the project as a short-lived comparison baseline | boolean | - | - | no |
| `separator_for_structures` | Character placed between structure levels | text | - | - | no |
| `sequence_of_individual_device_tag_properties` | Order in which device-tag parts are assembled | text | - | - | no |
| `sequence_of_the_project_structures_in_the_page_name` | Order of structure levels inside page names | text | - | - | no |
| `show_descriptive_identifiers_in_device_navigators` | Show readable descriptions instead of raw identifiers in device trees | boolean | - | - | no |
| `show_descriptive_identifiers_in_page_tree` | Show readable descriptions instead of raw identifiers in the page tree | boolean | - | - | no |
| `show_tab_for_device_tag_structures` | Show the device-tag structure tab in editors | boolean | - | - | no |
| `start_page_name_with_document_type` | Prefix page names with the document type | boolean | - | - | no |
| `structure_format_for_plc_bus_technology` | Template for structure levels of PLC / bus technology | text | - | - | no |
| `structure_format_for_busbars` | Template for structure levels of busbars | text | - | - | no |
| `structure_format_for_cables` | Template for structure levels of cables | text | - | - | no |
| `structure_format_for_device_boxes` | Template for structure levels of device boxes | text | - | - | no |
| `structure_format_for_fluid_connection_splicer_line_connector` | Template for structure levels of fluid connection splicer / line connector | text | - | - | no |
| `structure_format_for_fluid_devices` | Template for structure levels of fluid devices | text | - | - | no |
| `structure_format_for_general_devices` | Template for structure levels of general devices | text | - | - | no |
| `structure_format_for_interruption_points` | Template for structure levels of interruption points | text | - | - | no |
| `structure_format_for_mechanical_devices` | Template for structure levels of mechanical devices | text | - | - | no |
| `structure_format_for_pages` | Template for structure levels of pages | text | - | - | no |
| `structure_format_for_plugs` | Template for structure levels of plugs | text | - | - | no |
| `structure_format_for_structure_boxes` | Template for structure levels of structure boxes | text | - | - | no |
| `structure_format_for_terminal_strips` | Template for structure levels of terminal strips | text | - | - | no |
| `structure_of_the_tree_structure_in_the_device_navigators` | Level layout of the device navigator tree | text | - | - | no |
| `structure_of_tree_structure_in_page_tree` | Level layout of the page tree | text | - | - | no |
| `superior_naming_format_for_all_devices` | Common naming template applied above every device class | text | - | - | no |
| `superior_structure_format_for_all_devices` | Common structure template applied above every device class | text | - | - | no |
| `superior_structure_formats` | Templates for the shared upper structure levels | text | - | - | no |
| `unique_project_id` | Globally unique identifier of the project | text | - | - | yes |
| `unique_project_id_for_the_cloud` | Identifier used when the project is synchronised to the cloud | text | - | - | no |
| `use_page_name_in_device_tag` | Include the page name when composing device tags | boolean | - | - | no |

**Acceptance:** Each of the 55 listed keys can be read on a project object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-008 Project: settings, thermal design and links `[core]`
**Shall:** Seized Schematic shall provide the following 7 properties on the project object class (settings, thermal design and links), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `number_of_units_quantity` | Quantity of parts, per slot | integer | - | x50 | no |
| `type_of_project` | Numeric project kind (for example schematic versus pre-planning) | integer | - | - | yes |
| `subproject_of` | Parent project this one belongs to | text | - | - | no |
| `thermal_design_frequency` | Supply frequency used for the thermal calculation | integer | - | - | no |
| `thermal_design_simultaneity_factor` | Share of load assumed to run at once | decimal | - | - | no |
| `thermal_design_total_power_dissipation_for_air_conditioning_field` | Total heat loss of each cooled enclosure section | text | - | x100 | no |
| `thermal_design_voltage` | Supply voltage used for the thermal calculation | integer | - | - | no |

**Acceptance:** Each of the 7 listed keys can be read on a project object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-009 Project: authorship, dates and revision tracking `[core]`
**Shall:** Seized Schematic shall provide the following 63 properties on the project object class (authorship, dates and revision tracking), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `approved_by` | Person who approved | text | - | - | no |
| `approved_date` | Date of approval | date/time | - | - | no |
| `checked_by` | Person who checked | text | - | - | no |
| `checked_date` | Date of the check | date/time | - | - | no |
| `creation_date` | Date of first creation | date/time | - | - | yes |
| `creation_time` | Time of day of first creation | text | - | - | yes |
| `creator` | Author who created the object | text | - | - | no |
| `creator_city` | City of the company that creates the project | text | - | - | no |
| `creator_country` | Country of the company that creates the project | text | - | - | no |
| `creator_customer_number` | Number the creating company is kept under at the customer | text | - | - | no |
| `creator_description` | Remarks on the company that creates the project | multilingual text | - | - | no |
| `creator_email` | E-mail address of the project's creator | text | - | - | no |
| `creator_fax` | Fax number of the project's creator | text | - | - | no |
| `creator_full_name` | Complete name of the creating company or person | text | - | - | no |
| `creator_name_1` | First line of the creator's name | text | - | - | no |
| `creator_name_2` | Second line of the creator's name, such as the department | text | - | - | no |
| `creator_name_3` | Third line of the creator's name | text | - | - | no |
| `creator_po_box` | P.O. box of the creating company | text | - | - | no |
| `creator_phone` | Telephone number of the project's creator | text | - | - | no |
| `creator_short_name` | Short name the creator is chosen by | text | - | - | no |
| `creator_state_region` | State or region of the creating company | text | - | - | no |
| `creator_street` | Street and house number of the creating company | text | - | - | no |
| `creator_title` | Form of address of the project's creator | text | - | - | no |
| `creator_zip_code_city` | Postcode belonging to the creator's street address | text | - | - | no |
| `creator_zip_code_po_box` | Postcode belonging to the creator's P.O. box | text | - | - | no |
| `date` | Date of the current save or output | date/time | - | - | yes |
| `defined_working_section_from_change_tracking` | Scope bounds of the change-tracking work, per revision | multilingual text | - | x1000 | no |
| `application_build_number_of_the_last_modification_or_update` | Build number of the application that last changed it | text | - | - | yes |
| `application_version_of_the_last_modification_or_update` | Version of the application that last changed it | text | - | - | yes |
| `highest_revision_index_change_tracking` | Largest revision index issued so far | text | - | - | yes |
| `last_editor_email` | E-mail of the most recent editor | text | - | - | yes |
| `last_editor_id` | Account identifier of the most recent editor | text | - | - | yes |
| `last_editor_name` | Display name of the most recent editor | text | - | - | yes |
| `last_editor_phone` | Telephone number of the most recent editor | text | - | - | yes |
| `last_editor_sign_in_name` | Login name of the most recent editor | text | - | - | no |
| `last_modification_date_per_page_type` | Latest edit date, per page type | date/time | - | x100 | yes |
| `last_modification_time_per_page_type` | Latest edit time, per page type | text | - | x50 | yes |
| `last_translation_date` | Date of the latest translation run | date/time | - | - | no |
| `last_translation_time` | Time of the latest translation run | text | - | - | yes |
| `license_number_of_dongle` | Licence number of the hardware key in use | text | - | - | yes |
| `modification_date` | When the change was recorded | date/time | - | - | yes |
| `modification_time` | Time of day of the last edit | text | - | - | yes |
| `project_end` | Planned or actual end date of the project | date/time | - | - | no |
| `project_name` | Short project name | text | - | - | yes |
| `project_start` | Start date of the project | date/time | - | - | no |
| `responsible_for_project` | Person in charge of the project | text | - | - | no |
| `revision_change_marker_from_property_comparison` | Marker text set when a property comparison finds a change | text | - | - | no |
| `revision_comment_change_tracking` | Comment attached to each revision | multilingual text | - | x1000 | no |
| `revision_created_by_change_tracking` | Author of each revision | text | - | x1000 | no |
| `revision_date_change_tracking` | Date of each revision | date/time | - | x1000 | no |
| `revision_marker_from_property_comparison` | Marker text set by a property comparison | text | - | - | no |
| `revision_name_change_tracking` | Name of each revision | text | - | x1000 | no |
| `revision_time_change_tracking` | Time of day of each revision | text | - | x1000 | yes |
| `revision_original_project_name` | Name of the project this revision was copied from | text | - | - | yes |
| `revision_original_project_name_complete` | Full name of the originating project including location | text | - | - | no |
| `revisions` | Revision identifiers recorded, per slot | text | - | x1000 | no |
| `time_of_the_day` | Current time of day at output | text | - | - | yes |
| `user` | User responsible for the entry | text | - | - | no |
| `user_code_change_tracking` | Short code of each revising user | text | - | x1000 | no |
| `user_name_change_tracking` | Name of each revising user | text | - | x1000 | no |
| `user_email_address_change_tracking` | E-mail of each revising user | text | - | x1000 | no |
| `user_phone_number_change_tracking` | Telephone of each revising user | text | - | x1000 | no |
| `workstation` | Computer name where the work was done | text | - | - | no |

**Acceptance:** Each of the 63 listed keys can be read on a project object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-010 Page: descriptive data `[core]`
**Shall:** Seized Schematic shall provide the following 17 properties on the page object class (descriptive data), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `block_property` | Value of a block property on the page, per slot | text | - | x100 | yes |
| `counter_page_number` | Page number derived from the counter | text | - | - | yes |
| `drawing_number` | Document number of the drawing | multilingual text | - | - | no |
| `object_identifier` | Internal identifier of the page object | text | - | - | yes |
| `page_description` | Free description of the page | multilingual text | - | - | no |
| `page_name` | Name of the page within its structure | text | - | - | no |
| `page_name_full` | Page name including all structure parts | text | - | - | yes |
| `page_name_identifying` | Page name unique enough to identify it | text | - | - | yes |
| `page_number` | Number of the page | text | - | - | yes |
| `report_source_project` | Project from which report data was drawn | text | - | - | no |
| `source` | Origin of the page content | text | - | - | no |
| `special_remarks_of_creator` | Notes from the page author | multilingual text | - | - | no |
| `suppl_field_group` | Extra field for grouping | multilingual text | - | - | no |
| `suppl_field_page` | Extra field for page-level notes | multilingual text | - | - | no |
| `suppl_field_sheet_no` | Extra field for the sheet number | text | - | - | no |
| `supplementary_field` | Free-purpose extra fields | multilingual text | - | x1000 | no |
| `trade` | Trade or discipline assigned to the page | integer | - | - | no |

**Acceptance:** Each of the 17 listed keys can be read on a page object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-011 Page: structure identifiers of the page `[core]`
**Shall:** Seized Schematic shall provide the following 74 properties on the page object class (structure identifiers of the page), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `document_type` | Complete document type part of the page identity | text | - | - | no |
| `document_type_main_identifier` | Top level of the document type part | text | - | - | yes |
| `document_type_main_identifier_description` | Top level of the document type part, described in words | multilingual text | - | - | yes |
| `document_type_sub_identifier_complete` | All sub-levels of document type joined together | text | - | - | yes |
| `document_type_with_preceding_sign` | Document type including its leading sign | text | - | - | yes |
| `document_type_description` | Wording describing the document type | multilingual text | - | - | yes |
| `function_designation` | Complete function designation part of the page identity | text | - | - | no |
| `function_designation_main_identifier` | Top level of the function designation part | text | - | - | yes |
| `function_designation_sub_identifier_1` | Level 1 of the function designation part of the page identity | text | - | - | yes |
| `function_designation_sub_identifier_2` | Level 2 of the function designation part of the page identity | text | - | - | yes |
| `function_designation_sub_identifier_3` | Level 3 of the function designation part of the page identity | text | - | - | yes |
| `function_designation_sub_identifier_4` | Level 4 of the function designation part of the page identity | text | - | - | yes |
| `function_designation_sub_identifier_5` | Level 5 of the function designation part of the page identity | text | - | - | yes |
| `function_designation_sub_identifier_6` | Level 6 of the function designation part of the page identity | text | - | - | yes |
| `function_designation_sub_identifier_7` | Level 7 of the function designation part of the page identity | text | - | - | yes |
| `function_designation_sub_identifier_8` | Level 8 of the function designation part of the page identity | text | - | - | yes |
| `function_designation_sub_identifier_9` | Level 9 of the function designation part of the page identity | text | - | - | yes |
| `function_designation_sub_identifier_complete` | All sub-levels of function designation joined together | text | - | - | yes |
| `functional_assignment` | Complete functional assignment part of the page identity | text | - | - | no |
| `functional_assignment_main_identifier` | Top level of the functional assignment part | text | - | - | yes |
| `functional_assignment_sub_identifier_1` | Level 1 of the functional assignment part of the page identity | text | - | - | yes |
| `functional_assignment_sub_identifier_2` | Level 2 of the functional assignment part of the page identity | text | - | - | yes |
| `functional_assignment_sub_identifier_3` | Level 3 of the functional assignment part of the page identity | text | - | - | yes |
| `functional_assignment_sub_identifier_4` | Level 4 of the functional assignment part of the page identity | text | - | - | yes |
| `functional_assignment_sub_identifier_5` | Level 5 of the functional assignment part of the page identity | text | - | - | yes |
| `functional_assignment_sub_identifier_6` | Level 6 of the functional assignment part of the page identity | text | - | - | yes |
| `functional_assignment_sub_identifier_7` | Level 7 of the functional assignment part of the page identity | text | - | - | yes |
| `functional_assignment_sub_identifier_8` | Level 8 of the functional assignment part of the page identity | text | - | - | yes |
| `functional_assignment_sub_identifier_9` | Level 9 of the functional assignment part of the page identity | text | - | - | yes |
| `functional_assignment_sub_identifier_complete` | All sub-levels of functional assignment joined together | text | - | - | yes |
| `installation_site` | Complete installation site part of the page identity | text | - | - | no |
| `installation_site_main_identifier` | Top level of the installation site part | text | - | - | yes |
| `installation_site_sub_identifier_1` | Level 1 of the installation site part of the page identity | text | - | - | yes |
| `installation_site_sub_identifier_2` | Level 2 of the installation site part of the page identity | text | - | - | yes |
| `installation_site_sub_identifier_3` | Level 3 of the installation site part of the page identity | text | - | - | yes |
| `installation_site_sub_identifier_4` | Level 4 of the installation site part of the page identity | text | - | - | yes |
| `installation_site_sub_identifier_5` | Level 5 of the installation site part of the page identity | text | - | - | yes |
| `installation_site_sub_identifier_6` | Level 6 of the installation site part of the page identity | text | - | - | yes |
| `installation_site_sub_identifier_7` | Level 7 of the installation site part of the page identity | text | - | - | yes |
| `installation_site_sub_identifier_8` | Level 8 of the installation site part of the page identity | text | - | - | yes |
| `installation_site_sub_identifier_9` | Level 9 of the installation site part of the page identity | text | - | - | yes |
| `location_designation` | Complete location designation part of the page identity | text | - | - | no |
| `location_designation_main_identifier` | Top level of the location designation part | text | - | - | yes |
| `location_designation_sub_identifier_1` | Level 1 of the location designation part of the page identity | text | - | - | yes |
| `location_designation_sub_identifier_2` | Level 2 of the location designation part of the page identity | text | - | - | yes |
| `location_designation_sub_identifier_3` | Level 3 of the location designation part of the page identity | text | - | - | yes |
| `location_designation_sub_identifier_4` | Level 4 of the location designation part of the page identity | text | - | - | yes |
| `location_designation_sub_identifier_5` | Level 5 of the location designation part of the page identity | text | - | - | yes |
| `location_designation_sub_identifier_6` | Level 6 of the location designation part of the page identity | text | - | - | yes |
| `location_designation_sub_identifier_7` | Level 7 of the location designation part of the page identity | text | - | - | yes |
| `location_designation_sub_identifier_8` | Level 8 of the location designation part of the page identity | text | - | - | yes |
| `location_designation_sub_identifier_9` | Level 9 of the location designation part of the page identity | text | - | - | yes |
| `location_designation_sub_identifier_complete` | All sub-levels of location designation joined together | text | - | - | yes |
| `product` | Complete product part of the page identity | text | - | - | yes |
| `product_main_identifier` | Top level of the product part | text | - | - | yes |
| `product_sub_identifier_1` | Level 1 of the product part of the page identity | text | - | - | yes |
| `product_sub_identifier_2` | Level 2 of the product part of the page identity | text | - | - | yes |
| `product_sub_identifier_3` | Level 3 of the product part of the page identity | text | - | - | yes |
| `product_sub_identifier_4` | Level 4 of the product part of the page identity | text | - | - | yes |
| `product_sub_identifier_5` | Level 5 of the product part of the page identity | text | - | - | yes |
| `product_sub_identifier_6` | Level 6 of the product part of the page identity | text | - | - | yes |
| `product_sub_identifier_7` | Level 7 of the product part of the page identity | text | - | - | yes |
| `product_sub_identifier_8` | Level 8 of the product part of the page identity | text | - | - | yes |
| `product_sub_identifier_9` | Level 9 of the product part of the page identity | text | - | - | yes |
| `product_sub_identifier_complete` | All sub-levels of product joined together | text | - | - | yes |
| `user_defined_structure_sub_identifier_1` | Level 1 of the user-defined structure part of the page identity | text | - | - | yes |
| `user_defined_structure_sub_identifier_2` | Level 2 of the user-defined structure part of the page identity | text | - | - | yes |
| `user_defined_structure_sub_identifier_3` | Level 3 of the user-defined structure part of the page identity | text | - | - | yes |
| `user_defined_structure_sub_identifier_4` | Level 4 of the user-defined structure part of the page identity | text | - | - | yes |
| `user_defined_structure_sub_identifier_5` | Level 5 of the user-defined structure part of the page identity | text | - | - | yes |
| `user_defined_structure_sub_identifier_6` | Level 6 of the user-defined structure part of the page identity | text | - | - | yes |
| `user_defined_structure_sub_identifier_7` | Level 7 of the user-defined structure part of the page identity | text | - | - | yes |
| `user_defined_structure_sub_identifier_8` | Level 8 of the user-defined structure part of the page identity | text | - | - | yes |
| `user_defined_structure_sub_identifier_9` | Level 9 of the user-defined structure part of the page identity | text | - | - | yes |

**Acceptance:** Each of the 74 listed keys can be read on a page object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-012 Page: formats and macro origin `[core]`
**Shall:** Seized Schematic shall provide the following 8 properties on the page object class (formats and macro origin), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `block_property_format` | Display template for block property, per slot | text | - | x100 | no |
| `macro_description` | Description of the macro the page came from | multilingual text | - | x100 | no |
| `macro_description_v2` | Description of the macro the page came from | multilingual text | - | - | no |
| `macro_name` | Name of the macro the page came from | text | - | - | yes |
| `macro_name_v2` | Name of the macro the page came from | text | - | - | no |
| `macro_source_reference` | Where the macro was loaded from | text | - | - | no |
| `macro_source_project` | Project that supplied the macro | text | - | - | no |
| `macro_version` | Version of the macro | text | - | - | no |

**Acceptance:** Each of the 8 listed keys can be read on a page object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-013 Page: leading identifiers and counters `[core]`
**Shall:** Seized Schematic shall provide the following 15 properties on the page object class (leading identifiers and counters), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `associated_project_revision_change_tracking` | Project revision this page version belongs to, per slot | text | - | x1000 | no |
| `contains_results_in_the_search_results_list` | Page has hits in the current search list | boolean | - | - | yes |
| `document_type_leading_identifiers` | Inherited document type identifiers from parent levels, per level | text | - | x10 | yes |
| `function_designation_leading_identifiers` | Inherited function designation identifiers from parent levels, per level | text | - | x10 | yes |
| `functional_assignment_leading_identifiers` | Inherited functional assignment identifiers from parent levels, per level | text | - | x10 | yes |
| `higher_level_function_number_leading_identifiers` | Inherited higher-level function number identifiers from parent levels, per level | text | - | x10 | yes |
| `installation_site_leading_identifiers` | Inherited installation site identifiers from parent levels, per level | text | - | x10 | yes |
| `location_designation_leading_identifiers` | Inherited location designation identifiers from parent levels, per level | text | - | x10 | yes |
| `page_counter` | Running page counter value | text | - | - | yes |
| `page_subcounter` | Secondary running counter below the page counter | text | - | - | yes |
| `page_type_id` | Numeric code of the page type | integer | - | - | yes |
| `raw_structure_parts_in_identity` | Raw structure parts embedded in the object identity, per level | text | - | x10 | yes |
| `product_leading_identifiers` | Inherited product identifiers from parent levels, per level | text | - | x10 | yes |
| `structure_path_in_identity` | Structure path embedded in the object identity, with separators | text | - | - | yes |
| `user_defined_structure_leading_identifiers` | Inherited user-defined structure identifiers from parent levels, per level | text | - | x10 | yes |

**Acceptance:** Each of the 15 listed keys can be read on a page object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-014 Page: revision and approval `[core]`
**Shall:** Seized Schematic shall provide the following 28 properties on the page object class (revision and approval), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `approved_by` | Person who approved | text | - | - | no |
| `approved_date` | Date of approval | date/time | - | - | no |
| `associated_revision_name_change_tracking` | Name of the revision linked to each version | text | - | x1000 | yes |
| `any_page_or_object_marked_by_comparison` | Page or any contained object carries a comparison marker | boolean | - | - | no |
| `any_object_marked_by_comparison` | Some contained object carries a comparison marker | boolean | - | - | no |
| `checked_by` | Person who checked | text | - | - | no |
| `checked_date` | Date of the check | date/time | - | - | no |
| `creation_date` | Date of first creation | date/time | - | - | yes |
| `creation_time` | Time of day of first creation | text | - | - | yes |
| `creator` | Author who created the object | text | - | - | no |
| `defined_working_section_from_change_tracking` | Scope bounds of the change-tracking work, per revision | multilingual text | - | x1000 | no |
| `last_editor_sign_in_name` | Login name of the most recent editor | text | - | - | yes |
| `modification_date_automatic` | Last edit date set by the system | date/time | - | - | yes |
| `modification_date_manual` | Last edit date as entered by the user | date/time | - | - | no |
| `modification_time_automatic` | Last edit time set by the system | text | - | - | yes |
| `origin` | Where the page originates | text | - | - | no |
| `page_in_draft_mode` | Page is marked as a work in progress | boolean | - | - | no |
| `reason_for_revision_change_change_tracking` | Why each revision was made | multilingual text | - | x1000 | no |
| `replaced_by` | Page that supersedes this one | text | - | - | no |
| `replacement_of` | Page that this one supersedes | text | - | - | no |
| `revision_created_by_change_tracking` | Author of each revision | text | - | x1000 | no |
| `revision_date_change_tracking` | Date of each revision | date/time | - | x1000 | no |
| `revision_description_change_tracking` | Description of each revision | multilingual text | - | x1000 | no |
| `revision_index_change_tracking` | Index label of each revision | text | - | x1000 | no |
| `revision_time_change_tracking` | Time of day of each revision | text | - | x1000 | yes |
| `revision_approved_by_change_tracking` | Approver of each revision | text | - | x1000 | no |
| `revision_approved_date_change_tracking` | Approval date of each revision | date/time | - | x1000 | no |
| `watermark_revision` | Watermark text shown for the page revision state | text | - | - | yes |

**Acceptance:** Each of the 28 listed keys can be read on a page object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-015 Page: layout settings `[core]`
**Shall:** Seized Schematic shall provide the following 12 properties on the page object class (layout settings), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `automatically_generated` | How the page or segment was auto-created (numeric code) | integer | - | - | no |
| `change_of_standard_do_not_rotate_and_flip` | Keep orientation fixed when changing the standard | boolean | - | - | no |
| `external_document` | Path of an attached outside document | text | - | - | no |
| `form_name` | Form used by the page | text | - | - | no |
| `grid` | Drawing grid spacing | quantity | length | - | no |
| `keep_parts_at_placement` | Retain part data when placing devices | boolean | - | - | no |
| `page_type` | What the page holds, such as a multi-line schematic, a panel layout or a report | text | - | - | no |
| `plot_frame_name` | Plot frame used by the page | text | - | - | no |
| `scale` | Numeric drawing scale | decimal | - | - | no |
| `scale_ratio` | Drawing scale written as a ratio | text | - | - | yes |
| `string_for_column_designation` | Custom text for column labels, per column | text | - | x1000 | no |
| `structure_segment_for_the_pandi_diagram` | Pre-planning segment shown on this fluid diagram | text | - | - | no |

**Acceptance:** Each of the 12 listed keys can be read on a page object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-016 Page: special: ordering and counting `[core]`
**Shall:** Seized Schematic shall provide the following 10 properties on the page object class (special: ordering and counting), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `automatic_page_modified` | Auto-generated page was hand-edited | boolean | - | - | no |
| `frozen_report_page` | Report page is locked against regeneration | boolean | - | - | yes |
| `highest_page_number_per_structure` | Largest page number used within each structure | text | - | - | yes |
| `next_page` | Page that follows this one | text | - | - | yes |
| `number_of_pages_per_property` | Count of pages per property value | integer | - | - | no |
| `number_of_pages_per_structure` | Count of pages within the structure | integer | - | - | yes |
| `page_counter_per_property` | Running page counter per property value | integer | - | - | no |
| `page_names_per_property` | Page-name template used per property value | text | - | - | no |
| `previous_page` | Page that precedes this one | text | - | - | yes |
| `subproject_number` | Number of the subproject the page belongs to | text | - | - | no |

**Acceptance:** Each of the 10 listed keys can be read on a page object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-017 Form (base object) `[core]`
**Shall:** Seized Schematic shall provide the following 11 properties on the form (base object) object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `company_code` | Code of the company owning the form | text | - | - | no |
| `description_form_plot_frame_outline_form_copper` | Description of the form-like object | multilingual text | - | - | no |
| `name_form_plot_frame_outline_form_copper` | Name of the form-like object | text | - | - | no |
| `supplementary_field` | Free-purpose extra fields | multilingual text | - | x99 | no |
| `creation_date` | Date of first creation | date/time | - | - | no |
| `creator` | Author who created the object | text | - | - | no |
| `last_editor_sign_in_name` | Login name of the most recent editor | text | - | - | no |
| `modification_date_automatic` | Last edit date set by the system | date/time | - | - | no |
| `modification_date_manual` | Last edit date as entered by the user | text | - | - | no |
| `version` | Version label of the object | text | - | - | no |
| `grid` | Drawing grid spacing | coordinate | length | - | no |

**Acceptance:** Each of the 11 listed keys can be read on a form (base object) object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-018 Form: general table and output settings `[core]`
**Shall:** Seized Schematic shall provide the following 46 properties on the form object class (general table and output settings), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `form_type` | Report the form is made for, such as terminal diagram or parts list | text | - | - | yes |
| `properties_formatted_replacement_text` | Substitute text for formatted properties, per slot | text | - | x10 | no |
| `adapt_row_height_dynamically` | Rows grow to fit their content | boolean | - | - | no |
| `align_graphics_to_insertion_point_without_alignment_box` | Anchor graphics at the insertion point when no alignment box exists | boolean | - | - | no |
| `alphanumeric_sorting_for_internal_connection_points` | Sort inner connection points as letters and numbers | boolean | - | - | no |
| `apply_abbreviation_rules_to_all_structure_properties` | Shorten every structure property using the abbreviation rules | boolean | - | - | no |
| `assignment_function_definition_to_graphic` | Maps a function definition to its graphic | text | - | - | no |
| `assignment_index_to_graphic` | Maps an index entry to its graphic | text | - | - | no |
| `assignment_property_value_to_graphic` | Maps property values to graphics, per slot | text | - | x10 | no |
| `column_width` | Width of a table column | coordinate | length | - | no |
| `combine_in_a_line_by` | Property used to merge records into one line | text | - | - | no |
| `combine_multi_level_terminals` | Merge stacked terminal levels into a single entry | boolean | - | - | no |
| `connection_point_specific_output` | Output one record per connection point | boolean | - | - | no |
| `connections` | Which connections are listed | text | - | - | no |
| `display_alignable_accessories` | Show accessories that can be aligned | boolean | - | - | no |
| `dynamic_line_adjustment` | Lines resize automatically to data | boolean | - | - | no |
| `form_for_subsequent_pages` | Form used for overflow pages | text | - | - | no |
| `form_handling` | Toggles special form processing mode | boolean | - | - | no |
| `form_orientation` | Portrait or landscape selection | integer | - | - | no |
| `format_for_automatic_page_description` | Template for auto-created page descriptions | text | - | - | no |
| `generate_data_headers_for_the_first_x_sorting_properties` | How many leading sort keys receive group headers | integer | - | - | no |
| `horizontal_symbol_distance` | Spacing between neighbouring symbols | coordinate | length | - | no |
| `manufacturer_supplier_list` | Which manufacturer or supplier listing is applied | integer | - | - | no |
| `no_line_feed_in_data_header_area` | Disable line wrapping in data headers | boolean | - | - | no |
| `no_of_columns` | Number of columns in the form | integer | - | - | no |
| `no_of_rows` | Number of rows in the form | integer | - | - | no |
| `number_of_adjacent_symbols` | How many symbols sit side by side | integer | - | - | no |
| `output_all_subordinate_segments` | Include every child segment in the output | boolean | - | - | no |
| `output_only_used_symbols` | List only symbols that are actually in use | boolean | - | - | no |
| `plot_frame_to_edit_form` | Plot frame used when editing the form | text | - | - | no |
| `regenerate_header_after_change` | Condition for rebuilding the header | text | - | - | no |
| `replace_variable_values_with_text` | Show text instead of variable values | boolean | - | - | no |
| `reuse_data_header_area_for_new_column` | New columns share the existing data header | boolean | - | - | no |
| `reuse_header_for_new_column` | New columns share the existing header | boolean | - | - | no |
| `revision_output_type` | Revision output variant | boolean | - | - | no |
| `revision_output_with_deleted_pages` | Include removed pages in revision output | boolean | - | - | no |
| `row_height` | Height of a table row | coordinate | length | - | no |
| `separator_for_combined_values` | Text between merged values | text | - | - | no |
| `separator_for_multiple_values` | Text between repeated values | text | - | - | no |
| `structure_identifier_overview` | Mode for the structure-identifier summary | integer | - | - | no |
| `summarize_external_and_internal_targets_in_internal_targets` | Fold outer targets into the inner target list | boolean | - | - | no |
| `suppress_data_lines` | Hide data lines | boolean | - | - | no |
| `suppress_property_placements` | Hide placed properties | boolean | - | - | no |
| `symbol_variant` | Symbol variant number to use | integer | - | - | no |
| `use_plot_frame_to_edit_form_property_for_reports` | Reports also use the plot-frame-for-editing choice | boolean | - | - | no |
| `use_new_column_for_each_device` | Start a fresh column per device | boolean | - | - | no |

**Acceptance:** Each of the 46 listed keys can be read on a form object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-019 Form: graphics, counters and messages (mostly computed) `[core]`
**Shall:** Seized Schematic shall provide the following 15 properties on the form object class (graphics, counters and messages (mostly computed)), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `error_import` | Import error messages, per slot | text | - | x1024 | no |
| `error_graphic` | Graphic-related error messages, per slot | text | - | x1024 | no |
| `error_property_placement` | Property-placement error messages, per slot | text | - | x1024 | no |
| `number_of_messages` | Count of stored message entries | integer | - | - | no |
| `cable_graphic` | Graphic used to draw a cable | text | - | - | yes |
| `component_graphic` | Graphic used to draw a component | text | - | - | yes |
| `connection_graphic` | Graphic used to draw a connection | text | - | - | yes |
| `consecutive_number` | Running number of the record | text | - | - | yes |
| `consecutive_number_header` | Running number of the header block | text | - | - | yes |
| `consecutive_number_page` | Running number of the output page | text | - | - | yes |
| `number_of_combined_records` | Count of records merged in the current line | integer | - | - | yes |
| `number_of_targets_at_target_connection_point` | Count of targets at the destination connection point | integer | - | - | yes |
| `placeholder_format` | Template for placeholder text | text | - | - | yes |
| `result_from_value_set` | Computed outcome of the value set, per slot | text | - | x100 | yes |
| `symbol_graphic` | Graphic used to draw a symbol | text | - | - | yes |

**Acceptance:** Each of the 15 listed keys can be read on a form object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-020 Form: jumper drawing `[core]`
**Shall:** Seized Schematic shall provide the following 29 properties on the form object class (jumper drawing), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `graphic_for_external_insertable_jumpers` | Graphic drawn for external insertable jumpers | text | - | - | yes |
| `graphic_for_external_saddle_jumpers` | Graphic drawn for external saddle jumpers | text | - | - | yes |
| `graphic_for_external_switching_jumpers` | Graphic drawn for external switching jumpers | text | - | - | yes |
| `graphic_for_external_wire_jumpers` | Graphic drawn for external wire jumpers | text | - | - | yes |
| `graphic_for_insertable_jumpers` | Graphic drawn for insertable jumpers | text | - | - | yes |
| `graphic_for_internal_insertable_jumpers` | Graphic drawn for internal insertable jumpers | text | - | - | yes |
| `graphic_for_internal_saddle_jumpers` | Graphic drawn for internal saddle jumpers | text | - | - | yes |
| `graphic_for_internal_switching_jumpers` | Graphic drawn for internal switching jumpers | text | - | - | yes |
| `graphic_for_internal_wire_jumpers` | Graphic drawn for internal wire jumpers | text | - | - | yes |
| `graphic_for_jumpers_female_pin_end` | Graphic drawn for jumpers: Female pin end | text | - | - | yes |
| `graphic_for_jumpers_male_pin_end` | Graphic drawn for jumpers: Male pin end | text | - | - | yes |
| `graphic_for_saddle_jumper_slot_3` | Graphic drawn for saddle jumper slot 3 | text | - | - | yes |
| `graphic_for_saddle_jumper_slot_4` | Graphic drawn for saddle jumper slot 4 | text | - | - | yes |
| `graphic_for_saddle_jumper_slot_5` | Graphic drawn for saddle jumper slot 5 | text | - | - | yes |
| `graphic_for_saddle_jumpers` | Graphic drawn for saddle jumpers | text | - | - | yes |
| `graphic_for_saddle_insertable_and_wire_jumpers` | Graphic drawn for saddle, insertable and wire jumpers | text | - | - | yes |
| `graphic_for_wire_jumpers` | Graphic drawn for wire jumpers | text | - | - | yes |
| `jumper_display` | Selects how jumpers are drawn | integer | - | - | no |
| `jumpers_height_of_external_wire_jumper_insertable_jumper` | Height at which external wire and insertable jumpers are drawn over the terminal | coordinate | length | - | no |
| `jumpers_height_of_first_level` | Height of the lowest jumper level over the terminal | coordinate | length | - | no |
| `jumpers_height_of_internal_wire_jumper_insertable_jumper` | Height at which internal wire and insertable jumpers are drawn over the terminal | coordinate | length | - | no |
| `jumpers_line_thickness` | Line thickness jumpers are drawn with | coordinate | length | - | no |
| `jumpers_number_of_levels` | Number of levels jumpers are spread over before they overlap | integer | - | - | no |
| `jumpers_radius_for_nodes` | Radius of the dot where jumpers join | coordinate | length | - | no |
| `jumpers_radius_of_connecting_points` | Radius of the dot where a jumper meets its terminal | coordinate | length | - | no |
| `jumpers_spacing` | Distance between two jumper levels | coordinate | length | - | no |
| `jumpers_spacing_of_external_wire_jumper_insertable_jumper` | Distance between external wire and insertable jumpers | coordinate | length | - | no |
| `jumpers_spacing_of_internal_wire_jumper_insertable_jumper` | Distance between internal wire and insertable jumpers | coordinate | length | - | no |
| `jumpers_suppress_graphic_for_saddle_jumper_option` | Terminals that could take a saddle jumper but have none show no graphic | boolean | - | - | no |

**Acceptance:** Each of the 29 listed keys can be read on a form object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-021 Form: cable chart layout `[core]`
**Shall:** Seized Schematic shall provide the following 19 properties on the form object class (cable chart layout), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `cable_chart_header_perpendicular_to_data_area` | The cable headers stand at right angles to the conductor columns | boolean | - | - | no |
| `cable_chart_no_of_cables_external` | Number of cable columns for external targets | integer | - | - | no |
| `cable_chart_no_of_cables_internal` | Number of cable columns for internal targets | integer | - | - | no |
| `cable_chart_no_of_cables_a` | Number of cable columns in cable area A | integer | - | - | no |
| `cable_chart_no_of_cables_b` | Number of cable columns in cable area B | integer | - | - | no |
| `cable_chart_no_of_cables_c` | Number of cable columns in cable area C | integer | - | - | no |
| `cable_chart_no_of_cables_d` | Number of cable columns in cable area D | integer | - | - | no |
| `cable_chart_spacing_for_data_area_a` | Distance between two conductor columns in cable area A | coordinate | length | - | no |
| `cable_chart_spacing_for_data_area_b` | Distance between two conductor columns in cable area B | coordinate | length | - | no |
| `cable_chart_spacing_for_data_area_c` | Distance between two conductor columns in cable area C | coordinate | length | - | no |
| `cable_chart_spacing_for_data_area_d` | Distance between two conductor columns in cable area D | coordinate | length | - | no |
| `cable_chart_spacing_for_data_area_external` | Distance between two conductor columns for external targets | coordinate | length | - | no |
| `cable_chart_spacing_for_data_area_internal` | Distance between two conductor columns for internal targets | coordinate | length | - | no |
| `cable_chart_spacing_for_header_a` | Distance between two cable headers in cable area A | coordinate | length | - | no |
| `cable_chart_spacing_for_header_b` | Distance between two cable headers in cable area B | coordinate | length | - | no |
| `cable_chart_spacing_for_header_c` | Distance between two cable headers in cable area C | coordinate | length | - | no |
| `cable_chart_spacing_for_header_d` | Distance between two cable headers in cable area D | coordinate | length | - | no |
| `cable_chart_spacing_for_header_external` | Distance between two cable headers for external targets | coordinate | length | - | no |
| `cable_chart_spacing_for_header_internal` | Distance between two cable headers for internal targets | coordinate | length | - | no |

**Acceptance:** Each of the 19 listed keys can be read on a form object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-022 Form: connection diagram layout `[core]`
**Shall:** Seized Schematic shall provide the following 11 properties on the form object class (connection diagram layout), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `connection_diagram_display_all_targets` | Every target of a connection point is shown, not the first alone | boolean | - | - | no |
| `connection_diagram_do_not_divide_targets` | Internal and external targets are shown on the same side | boolean | - | - | no |
| `connection_diagram_external_targets_in_table_form` | External targets are listed in a table instead of being drawn | boolean | - | - | no |
| `connection_diagram_internal_targets_in_table_form` | Internal targets are listed in a table instead of being drawn | boolean | - | - | no |
| `connection_diagram_interval_between_steps_external` | Distance between two target steps on the external side | coordinate | length | - | no |
| `connection_diagram_interval_between_steps_internal` | Distance between two target steps on the internal side | coordinate | length | - | no |
| `connection_diagram_number_of_steps_external` | Number of steps external targets are staggered over | integer | - | - | no |
| `connection_diagram_number_of_steps_internal` | Number of steps internal targets are staggered over | integer | - | - | no |
| `connection_diagram_output_only_connected_connection_points` | Connection points without a connection are left out | boolean | - | - | no |
| `connection_diagram_output_only_connected_connection_points_at_targets` | At the targets, connection points without a connection are left out | boolean | - | - | no |
| `connection_diagram_target_tracking_across_all_devices` | Targets are followed through terminals and plugs to the next real device | boolean | - | - | no |

**Acceptance:** Each of the 11 listed keys can be read on a form object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-023 Plot frame `[core]`
**Shall:** Seized Schematic shall provide the following 40 properties on the plot frame object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `plot_frame_dimensions_x_axis` | Frame width | coordinate | length | - | no |
| `plot_frame_dimensions_y_axis` | Frame height | coordinate | length | - | no |
| `error_import` | Import error messages, per slot | text | - | x1024 | no |
| `error_graphic` | Graphic-related error messages, per slot | text | - | x1024 | no |
| `error_property_placement` | Property-placement error messages, per slot | text | - | x1024 | no |
| `number_of_messages` | Count of stored message entries | integer | - | - | no |
| `add_page_names` | Include page names in the frame | boolean | - | - | no |
| `alphabetical_column_row_distribution` | Use letters for column or row labels | text | - | - | no |
| `asynchronous_columns` | Columns follow independent widths | text | - | - | no |
| `asynchronous_rows` | Rows follow independent heights | text | - | - | no |
| `column_numbering_format` | Style of column labels | integer | - | - | no |
| `column_width` | Width of a table column | coordinate | length | x1000 | no |
| `contact_image_margin_in_path` | Contact-image margin along the current path | coordinate | length | - | no |
| `contact_image_margin_on_component` | Contact-image margin at the component | coordinate | length | - | no |
| `contact_image_offset` | Contact-image shift | coordinate | length | - | no |
| `continuous_row_column_designation` | Labels continue across pages | boolean | - | - | no |
| `device_tag_adoption_only_from_boxes` | Take device tags from boxes only | boolean | - | - | no |
| `device_tag_adoption_search_direction_conforming_to_gost_standard` | Search for device tags in the GOST-style direction | boolean | - | - | no |
| `dxf_export_insertion_point_x` | Export insertion X | coordinate | length | - | no |
| `dxf_export_insertion_point_y` | Export insertion Y | coordinate | length | - | no |
| `dxf_export_name_of_block` | Block name in DXF export | text | - | - | no |
| `grid_offset_x` | Horizontal grid shift | coordinate | length | - | no |
| `grid_offset_y` | Vertical grid shift | coordinate | length | - | no |
| `inverse_column_numbering` | Number columns right to left | boolean | - | - | no |
| `inverse_row_numbering` | Number rows bottom to top | boolean | - | - | no |
| `number_of_characters_for_column_row` | Label length for columns or rows | integer | - | - | no |
| `number_of_columns` | Column count | integer | - | - | no |
| `number_of_ladders` | Count of ladder strips | integer | - | - | no |
| `number_of_rows` | Row count | integer | - | - | no |
| `page_orientation_paper_format` | Paper size and orientation code | integer | - | - | no |
| `property_arrangement_automatic_x_coordinate_path` | Auto placement X along a path | coordinate | length | - | no |
| `property_arrangement_automatic_y_coordinate_path` | Auto placement Y along a path | coordinate | length | - | no |
| `reporting_direction` | Direction in which report data flows | integer | - | - | no |
| `row_height` | Height of a table row | coordinate | length | x1000 | no |
| `row_numbering_format` | Style of row labels | integer | - | - | no |
| `show_column_designation_on_non_logical_pages` | Display column labels on non-logic pages | boolean | - | - | no |
| `start_value_column` | First column number | integer | - | - | no |
| `start_value_row` | First row number | integer | - | - | no |
| `string_for_alphanumeric` | Alphabet used for letter labels | text | - | - | no |
| `string_for_row_designation` | Custom text for row labels, per row | text | - | x1000 | no |

**Acceptance:** Each of the 40 listed keys can be read on a plot frame object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-024 Property arrangement `[ext]`
**Shall:** Seized Schematic shall provide the following 6 properties on the property arrangement object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `assignment` | What the arrangement is assigned to | text | - | - | yes |
| `displayed_name` | Name shown to users | multilingual text | - | - | no |
| `identifying_name` | Unique technical name | text | - | - | yes |
| `standard_arrangement` | Is the default arrangement | boolean | - | - | yes |
| `type` | Whether the arrangement was made in the project or came with the symbol | integer | - | - | yes |
| `usage_count` | Number of places using it | integer | - | - | yes |

**Acceptance:** Each of the 6 listed keys can be read on a property arrangement object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-025 Project option `[ext]`
**Shall:** Seized Schematic shall provide the following 4 properties on the project option object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `project_option_active` | Option is currently enabled | boolean | - | - | yes |
| `project_option_group_name` | Group the option belongs to | text | - | - | yes |
| `project_option_description` | Description of the option | multilingual text | - | - | no |
| `project_option_name` | Name of the option | text | - | - | yes |

**Acceptance:** Each of the 4 listed keys can be read on a project option object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-026 Project option section `[ext]`
**Shall:** Seized Schematic shall provide the following 2 properties on the project option section object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `project_option_section_description` | Description of the section | multilingual text | - | - | no |
| `project_option_section_name` | Name of the option section | text | - | - | yes |

**Acceptance:** Each of the 2 listed keys can be read on a project option section object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-027 Project options group `[ext]`
**Shall:** Seized Schematic shall provide the following 1 properties on the project options group object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `project_option_group_description` | Description of the option group | multilingual text | - | - | no |

**Acceptance:** Each of the 1 listed keys can be read on a project options group object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-028 User-defined property `[ext]`
**Shall:** Seized Schematic shall provide the following 16 properties on the user-defined property object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `assignments` | Objects that use the property | text | - | - | yes |
| `category` | Property category code | integer | - | - | yes |
| `data_type` | Value type code | integer | - | - | yes |
| `default_value_for_selection_list` | Default entries of the choice list, per slot | multilingual text | - | x100 | yes |
| `description` | Description of the property | multilingual text | - | - | no |
| `display_type` | How the value is shown | integer | - | - | yes |
| `displayed_name` | Name shown to users | multilingual text | - | - | yes |
| `do_not_use_anymore` | Flagged as deprecated | boolean | - | - | yes |
| `identifying_name` | Unique technical name | text | - | - | yes |
| `part_reference_assigned` | Property is linked to a part reference | boolean | - | - | yes |
| `translate_property_value` | Value is subject to translation | boolean | - | - | yes |
| `usage_count` | Number of places using it | integer | - | - | yes |
| `block_property_format` | Display template for block property, per slot | text | - | - | no |
| `modification_date` | When the change was recorded | date/time | - | - | no |
| `subcategory` | Subcategory code | integer | - | - | yes |
| `subcategory_1` | First subcategory code | integer | - | - | yes |

**Acceptance:** Each of the 16 listed keys can be read on a user-defined property object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-029 Segment (pre-planning): segment data and flags `[ext]`
**Shall:** Seized Schematic shall provide the following 51 properties on the segment (pre-planning) object class (segment data and flags), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `activation_site` | Where the segment is activated | integer | - | - | no |
| `basic_segment_definition_displayed_name` | Name shown for the basic definition | multilingual text | - | - | yes |
| `cable_length` | Length of the cable | value+unit | length | - | no |
| `cable_type` | Type designation planned for the cable, such as NYM-J | text | - | - | no |
| `calculation_value` | Numeric value used in calculations | decimal | - | - | no |
| `connection_cross_section_diameter` | Conductor or pipe size | value+unit | length | - | no |
| `description_segment` | Description of the segment | multilingual text | - | - | no |
| `designation` | Entered designation | text | - | - | no |
| `designation_visible` | Designation as displayed | text | - | - | yes |
| `documents` | Attached document references, per slot | text | - | x20 | no |
| `documents_designation` | Title of each attached document | multilingual text | - | x20 | no |
| `documents_file_hyperlink` | Path or link of each document | text | - | x20 | no |
| `gmp_relevant` | Flagged as relevant to good manufacturing practice | boolean | - | - | no |
| `has_linked_segments` | Segment links to others | boolean | - | - | yes |
| `implementation` | Implementation status code | integer | - | - | no |
| `is_linked_to_superior_segments` | Segment links upward | boolean | - | - | yes |
| `level_in_tree` | Depth in the segment tree | integer | - | - | yes |
| `linked_segments_name` | Names of linked segments, per slot | text | - | x100 | yes |
| `macro` | Macro attached | text | - | - | no |
| `macro_id` | Identifier of the macro | text | - | - | no |
| `macro_for_pre_planning_and_pandi_diagram` | Macro for both pre-planning and fluid diagram | text | - | - | no |
| `macro_variant` | Macro variant | text | - | - | no |
| `measurand` | Quantity being measured | text | - | - | no |
| `no_of_conductors` | Conductor count | text | - | - | no |
| `number` | Number of the segment | text | - | - | no |
| `pipe_class` | Pipe class assigned | text | - | - | no |
| `power_consumption` | Power drawn by the segment | value+unit | power | - | no |
| `pre_planning_item_number` | Item number in pre-planning | text | - | - | no |
| `processing_function` | Function carried out | text | - | - | no |
| `quality_relevant` | Flagged as quality-relevant | boolean | - | - | no |
| `relevant_to_safety` | Flagged as safety-relevant | boolean | - | - | no |
| `segment_definition_displayed_name` | Name of the definition shown | multilingual text | - | - | yes |
| `sort_code_segments` | Sort position | integer | - | - | yes |
| `source_segment` | Origin segment of a link | text | - | - | no |
| `structure_identifier_segment` | Structure identifier of the segment | text | - | - | yes |
| `substance` | Medium carried | text | - | - | no |
| `target_segment` | Destination segment of a link | text | - | - | no |
| `technical_description` | Technical description text | multilingual text | - | - | no |
| `technical_facility` | Facility the segment belongs to | text | - | - | no |
| `user_defined_property_name` | Names of custom properties, per slot | multilingual text | - | x100 | yes |
| `user_defined_property_value` | Values of custom properties, per slot | multilingual text | - | x100 | yes |
| `basic_segment_definition_name_identifying` | Technical name of the basic definition | text | - | - | yes |
| `segment_definition_name_identifying` | Technical name of the definition | text | - | - | yes |
| `segment_template` | Template applied | text | - | - | yes |
| `symbolic_address_single_component` | Symbolic address for single-component output | text | - | - | no |
| `hook_up` | Hook-up assignment | text | - | - | yes |
| `automatically_generated` | How the page or segment was auto-created (numeric code) | integer | - | - | no |
| `color_for_pandi_diagram_compatibility` | Legacy colour on the fluid diagram | integer | - | - | no |
| `do_not_check_for_pre_planning_depth` | Skip depth validation | boolean | - | - | no |
| `layer_for_color_and_visibility` | Layer controlling colour and visibility | integer | - | - | no |
| `pre_planning_finished` | Pre-planning complete | boolean | - | - | no |

**Acceptance:** Each of the 51 listed keys can be read on a segment (pre-planning) object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-030 Segment (pre-planning): effort, totals and PLC counts `[ext]`
**Shall:** Seized Schematic shall provide the following 18 properties on the segment (pre-planning) object class (effort, totals and PLC counts), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `expenditure_construction` | Estimated build effort | text | - | - | no |
| `expenditure_planning` | Estimated planning effort | text | - | - | no |
| `expenditure_software` | Estimated software effort | text | - | - | no |
| `number_of_plc_counter_inputs` | Own counter inputs | integer | - | - | yes |
| `number_of_analog_plc_inputs` | Own analog inputs | integer | - | - | yes |
| `number_of_analog_plc_outputs` | Own analog outputs | integer | - | - | yes |
| `number_of_digital_plc_inputs` | Own digital inputs | integer | - | - | yes |
| `number_of_digital_plc_outputs` | Own digital outputs | integer | - | - | yes |
| `total_number_of_plc_counter_inputs` | Counter inputs incl. children | integer | - | - | yes |
| `total_number_of_analog_plc_inputs` | Analog inputs incl. children | integer | - | - | yes |
| `total_number_of_analog_plc_outputs` | Analog outputs incl. children | integer | - | - | yes |
| `total_number_of_digital_plc_inputs` | Digital inputs incl. children | integer | - | - | yes |
| `total_number_of_digital_plc_outputs` | Digital outputs incl. children | integer | - | - | yes |
| `total_calculation_value` | Sum of calculation values | decimal | - | - | yes |
| `total_expenditure_construction` | Sum of build effort | text | - | - | yes |
| `total_expenditure_planning` | Sum of planning effort | text | - | - | yes |
| `total_expenditure_software` | Sum of software effort | text | - | - | yes |
| `total_power_consumption` | Power incl. children | value+unit | power | - | yes |

**Acceptance:** Each of the 18 listed keys can be read on a segment (pre-planning) object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-031 Segment (pre-planning): single-component structure identifiers `[ext]`
**Shall:** Seized Schematic shall provide the following 8 properties on the segment (pre-planning) object class (single-component structure identifiers), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `document_type_single_component` | Document type for single-component output | text | - | - | no |
| `function_designation_single_component` | Function designation for single-component output | text | - | - | no |
| `functional_assignment_single_component` | Functional assignment for single-component output | text | - | - | no |
| `higher_level_function_number_single_component` | Higher-level function number for single-component output | text | - | - | no |
| `installation_site_single_component` | Installation site for single-component output | text | - | - | no |
| `location_designation_single_component` | Location designation for single-component output | text | - | - | no |
| `product_aspect_single_component` | Product aspect for single-component output | text | - | - | no |
| `user_defined_structure_single_component` | User structure for single-component output | text | - | - | no |

**Acceptance:** Each of the 8 listed keys can be read on a segment (pre-planning) object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-032 Segment (pre-planning): PLC address slots `[ext]`
**Shall:** Seized Schematic shall provide the following 14 properties on the segment (pre-planning) object class (PLC address slots), each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `plc_address_macro_id` | Macro for each point | text | - | x50 | no |
| `plc_address_symbolic_address_udevice_tag_data_type` | UDT data type of the name | text | - | x50 | no |
| `plc_address_symbolic_address_udevice_tag_name` | Name of the user-defined data type each symbolic address belongs to | text | - | x50 | no |
| `plc_address_address` | Address of each PLC point | text | - | x50 | no |
| `plc_address_cpu` | CPU of each point | text | - | x50 | no |
| `plc_address_configuration_project` | Configuration project of each point | text | - | x50 | no |
| `plc_address_counter` | Point is a counter | boolean | - | x50 | no |
| `plc_address_data_type` | Data type of each point | text | - | x50 | no |
| `plc_address_direction` | Input or output direction | integer | - | x50 | no |
| `plc_address_function_text` | Function text of each point | multilingual text | - | x50 | no |
| `plc_address_symbolic_address` | Symbolic name of each point | text | - | x50 | no |
| `plc_address_symbolic_address_single_component` | Single-component symbolic name | text | - | x50 | no |
| `plc_address_symbolic_address_group` | Group of symbolic name | text | - | x50 | no |
| `plc_address_workstation` | Workstation of each point | text | - | x50 | no |

**Acceptance:** Each of the 14 listed keys can be read on a segment (pre-planning) object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-033 Segment definition (pre-planning) `[ext]`
**Shall:** Seized Schematic shall provide the following 7 properties on the segment definition (pre-planning) object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `display_format_segment_name` | Format of displayed segment name | text | - | - | no |
| `segment_definition_displayed_name` | Name of the definition shown | multilingual text | - | - | no |
| `segment_definition_no_blank_space_before_the_number` | The number follows the name without a blank | boolean | - | - | no |
| `segment_definition_preceding_sign` | Leading sign | text | - | - | no |
| `segment_definition_preceding_sign_also_at_the_beginning` | Leading sign also at start | boolean | - | - | no |
| `segment_definition_separator_symbolic_address` | Separator in symbolic address | text | - | - | no |
| `structure_identifiers_without_separators` | Identifiers written without separators | boolean | - | - | no |

**Acceptance:** Each of the 7 listed keys can be read on a segment definition (pre-planning) object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-034 Segment template (pre-planning) `[ext]`
**Shall:** Seized Schematic shall provide the following 4 properties on the segment template (pre-planning) object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `designation_full` | Full designation | text | - | - | yes |
| `usage_count` | Number of places using it | integer | - | - | yes |
| `segment_template_description` | Template description | multilingual text | - | - | no |
| `segment_template_name_identifying` | Technical template name | text | - | - | yes |

**Acceptance:** Each of the 4 listed keys can be read on a segment template (pre-planning) object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-035 Change entry `[ext]`
**Shall:** Seized Schematic shall provide the following 5 properties on the change entry object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `modification_date` | When the change was recorded | date/time | - | - | yes |
| `modification_new_value` | Value after the change, one entry per changed property | text | - | open-ended | yes |
| `modification_previous_value` | Value before the change, one entry per changed property | text | - | open-ended | yes |
| `modification_property` | Which property was changed, one entry per change | text | - | open-ended | yes |
| `user_name` | Who made the change | text | - | - | yes |

**Acceptance:** Each of the 5 listed keys can be read on a change entry object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-036 Circle, arc, sector and ellipse `[ext]`
**Shall:** Seized Schematic shall provide the following 6 properties on the circle, arc, sector and ellipse object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `circle_radius` | Radius of the circle or arc | coordinate | length | - | no |
| `end_angle` | Angle where the arc or sector stops | decimal | - | - | no |
| `starting_angle` | Angle where the arc or sector begins | decimal | - | - | no |
| `x_coordinate_of_the_center` | Horizontal position of the centre | coordinate | length | - | no |
| `y_coordinate_of_the_center` | Vertical position of the centre | coordinate | length | - | no |
| `sector` | Draw as a filled pie wedge instead of a plain arc | boolean | - | - | no |

**Acceptance:** Each of the 6 listed keys can be read on a circle, arc, sector and ellipse object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-037 Comment `[ext]`
**Shall:** Seized Schematic shall provide the following 3 properties on the comment object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `author_reply` | Author of each reply in the thread | text | - | x100 | no |
| `date_and_time` | Timestamp of each reply | date/time | - | x100 | no |
| `reply_text` | Body of each reply in the comment thread | multilingual text | - | x100 | no |

**Acceptance:** Each of the 3 listed keys can be read on a comment object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-038 Component `[ext]`
**Shall:** Seized Schematic shall provide the following 6 properties on the component object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `symbol_number` | Running number of the symbol within its library | text | - | - | yes |
| `symbol` | Reference to the symbol used to draw the component | text | - | - | no |
| `symbol_description_function` | Function wording attached to the symbol | multilingual text | - | - | yes |
| `symbol_library` | Library containing the symbol | text | - | - | yes |
| `symbol_name` | Name of the symbol in its library | text | - | - | yes |
| `symbol_variant` | Symbol variant number to use | text | - | - | yes |

**Acceptance:** Each of the 6 listed keys can be read on a component object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-039 Deletion markers `[ext]`
**Shall:** Seized Schematic shall provide the following 16 properties on the deletion markers object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `associated_project_revision` | Project revision linked | text | - | - | no |
| `associated_project_revision_further` | Further linked revisions, per slot | text | - | x50 | no |
| `associated_revision_name` | Linked revision name | text | - | - | no |
| `associated_revision_name_further` | Further linked revision names, per slot | text | - | x50 | no |
| `defined_working_section` | Working scope | multilingual text | - | - | no |
| `delete_date` | Deletion date | date/time | - | - | no |
| `delete_date_further` | Further deletion dates, per slot | date/time | - | x50 | no |
| `deleted_object_further_name` | Further deleted object names, per slot | text | - | x50 | no |
| `deleted_object_further_type` | Further deleted object types, per slot | text | - | x50 | no |
| `deleted_object_name` | Deleted object name | text | - | - | no |
| `deleted_object_reason_for_revision_change_change_tracking` | Reason for deletion revision | multilingual text | - | - | no |
| `deleted_object_revision_description_change_tracking` | Deletion revision description | multilingual text | - | - | no |
| `deleted_object_revision_index` | Deletion revision index | text | - | - | no |
| `deleted_object_type` | Deleted object type | text | - | - | no |
| `user_name` | Who made the change | text | - | - | no |
| `user_name_further` | Further users, per slot | text | - | x50 | no |

**Acceptance:** Each of the 16 listed keys can be read on a deletion markers object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-040 Door position `[ext]`
**Shall:** Seized Schematic shall provide the following 5 properties on the door position object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `door_part_number` | Part number of the door | text | - | - | no |
| `door_variant` | Door variant | text | - | - | no |
| `x_position` | Horizontal placement | decimal | - | - | no |
| `y_position` | Vertical placement | decimal | - | - | no |
| `z_position` | Depth placement | decimal | - | - | no |

**Acceptance:** Each of the 5 listed keys can be read on a door position object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-041 Graphical element `[ext]`
**Shall:** Seized Schematic shall provide the following 4 properties on the graphical element object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `line_end_style` | Shape at the ends of the line | integer | - | - | no |
| `line_thickness` | Stroke width | coordinate | length | - | no |
| `line_type` | Dash style of the stroke | integer | - | - | no |
| `pattern_length` | Length of one dash pattern repeat | coordinate | length | - | no |

**Acceptance:** Each of the 4 listed keys can be read on a graphical element object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-042 Hyperlink `[ext]`
**Shall:** Seized Schematic shall provide the following 2 properties on the hyperlink object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `description_hyperlink` | Label shown for the link | text | - | - | no |
| `file_document` | Target file or document | text | - | - | no |

**Acceptance:** Each of the 2 listed keys can be read on a hyperlink object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-043 Image `[ext]`
**Shall:** Seized Schematic shall provide the following 1 properties on the image object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `image_file_description` | Description of the image file | multilingual text | - | - | no |

**Acceptance:** Each of the 1 listed keys can be read on a image object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-044 Junction (for pipings) `[ext]`
**Shall:** Seized Schematic shall provide the following 1 properties on the junction (for pipings) object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `separate_substance_at_junction` | Keep media separate where pipes meet | boolean | - | - | no |

**Acceptance:** Each of the 1 listed keys can be read on a junction (for pipings) object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-045 Layer `[ext]`
**Shall:** Seized Schematic shall provide the following 1 properties on the layer object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `layer_description` | Description of the drawing layer | multilingual text | - | - | no |

**Acceptance:** Each of the 1 listed keys can be read on a layer object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-046 Line `[ext]`
**Shall:** Seized Schematic shall provide the following 4 properties on the line object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `x_coordinate_end_point` | Horizontal position of the end | coordinate | length | - | no |
| `x_coordinate_starting_point` | Horizontal position of the start | coordinate | length | - | no |
| `y_coordinate_end_point` | Vertical position of the end | coordinate | length | - | no |
| `y_coordinate_starting_point` | Vertical position of the start | coordinate | length | - | no |

**Acceptance:** Each of the 4 listed keys can be read on a line object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-047 Locked area position `[ext]`
**Shall:** Seized Schematic shall provide the following 6 properties on the locked area position object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `front` | Placed on the front side | boolean | - | - | no |
| `height` | Vertical extent | decimal | - | - | no |
| `type` | What the area is locked for, such as mounting or drilling | integer | - | - | no |
| `width` | Horizontal extent | decimal | - | - | no |
| `x_position` | Horizontal placement | decimal | - | - | no |
| `y_position` | Vertical placement | decimal | - | - | no |

**Acceptance:** Each of the 6 listed keys can be read on a locked area position object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-048 Pipe class `[ext]`
**Shall:** Seized Schematic shall provide the following 4 properties on the pipe class object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `material` | Pipe material | multilingual text | - | - | no |
| `nominal_pressure_level` | Rated pressure class | text | - | - | no |
| `part_number` | Part numbers in the class, per slot | text | - | x1000 | yes |
| `standard` | Governing standard | text | - | - | no |

**Acceptance:** Each of the 4 listed keys can be read on a pipe class object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-049 Piping definition point `[ext]`
**Shall:** Seized Schematic shall provide the following 1 properties on the piping definition point object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `piping_exchange_source_and_target` | Swap start and end of the pipe | boolean | - | - | no |

**Acceptance:** Each of the 1 listed keys can be read on a piping definition point object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-050 Polyline `[ext]`
**Shall:** Seized Schematic shall provide the following 1 properties on the polyline object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `closed` | Last point joins the first | boolean | - | - | no |

**Acceptance:** Each of the 1 listed keys can be read on a polyline object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-051 Protected group `[ext]`
**Shall:** Seized Schematic shall provide the following 1 properties on the protected group object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `protected_group_part_number` | Part number protecting the group | text | - | - | yes |

**Acceptance:** Each of the 1 listed keys can be read on a protected group object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-052 QR code `[ext]`
**Shall:** Seized Schematic shall provide the following 2 properties on the qr code object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `block_property_value` | Encoded value of the code | text | - | - | yes |
| `block_property_format` | Display template for block property, per slot | text | - | - | no |

**Acceptance:** Each of the 2 listed keys can be read on a qr code object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-053 Rectangle `[ext]`
**Shall:** Seized Schematic shall provide the following 3 properties on the rectangle object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `rotation_angle_for_rectangle` | Rotation of the rectangle | decimal | - | - | no |
| `x_coordinate_starting_point` | Horizontal position of the start | coordinate | length | - | no |
| `y_coordinate_starting_point` | Vertical position of the start | coordinate | length | - | no |

**Acceptance:** Each of the 3 listed keys can be read on a rectangle object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-054 Structure box `[ext]`
**Shall:** Seized Schematic shall provide the following 4 properties on the structure box object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `cross_reference_main_aux_function` | Cross-reference text for main and auxiliary functions | text | - | - | yes |
| `height` | Vertical extent | coordinate | length | - | no |
| `main_placement` | Flags the main placement | boolean | - | - | no |
| `mounting_site_describing` | Description of where it mounts | multilingual text | - | - | no |

**Acceptance:** Each of the 4 listed keys can be read on a structure box object, accepts values of the stated type, and rejects writes where marked read-only.

### PRPC-055 Structure identifiers `[ext]`
**Shall:** Seized Schematic shall provide the following 13 properties on the structure identifiers object class, each addressable by its key, readable and writable through dialogs, forms, scripting and import/export except where marked read-only.
**Details:**

| key | meaning | type | unit group | indexed (N) | read-only/computed |
|---|---|---|---|---|---|
| `complete_structure_identifier` | Full structure identifier | text | - | - | no |
| `complete_structure_identifier_with_preceding_sign` | Full identifier including its leading sign | text | - | - | yes |
| `identifier_block` | Block part of the identifier | text | - | - | yes |
| `structure_description` | Description of the structure level | multilingual text | - | - | no |
| `structure_description_2` | Second description line | multilingual text | - | - | no |
| `structure_description_3` | Third description line | multilingual text | - | - | no |
| `structure_description_supplementary_field` | Extra description fields, per slot | multilingual text | - | x10 | no |
| `structure_identifier` | Identifier of the structure level | text | - | - | yes |
| `structure_identifier_superior` | Identifiers of parent levels, per level | text | - | x10 | yes |
| `structure_identifier_superior_description` | Descriptions of parent levels, per level | multilingual text | - | x10 | yes |
| `structure_identifier_superior_name_component` | Name part of each parent level | text | - | x10 | yes |
| `identifier_block_id` | Numeric ID of the identifier block | integer | - | - | yes |
| `usage_count` | Number of places using it | text | - | - | yes |

**Acceptance:** Each of the 13 listed keys can be read on a structure identifiers object, accepts values of the stated type, and rejects writes where marked read-only.
