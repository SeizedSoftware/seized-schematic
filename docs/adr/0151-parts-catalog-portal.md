# ADR-0151: The parts catalog portal

* Status: accepted
* Date: 2026-11-23
* Task: T9.13 (spec CLD-041 … CLD-050, DEV-012, PART-007 and PART-034 for the portal search and icon)
* Builds on: ADR-0146 (online services), ADR-0148 (blobs), PART-036 (parts packages and import behaviours)

## Context

The portal is where manufacturers' parts reach designers. The spec asks for:

* a search with operators and filters;
* a part detail view;
* a download list;
* import into the local parts database with the four import types;
* macros placed directly;
* commercial data as CSV, DXF and data sheets;
* feedback to manufacturers;
* part requests seen across the organization;
* the portal's place in the insert center, part selection and the parts editor search.

The catalog is not organization data: every organization on a server sees the same catalog. Manufacturers are not
accounts here.

Two things already exist and should be reused:

* the parts exchange package with its import behaviours: Add new only, Update existing only, Update existing and add
  new, Replace existing and add new (`parts_exchange`, PART-036);
* the blob store with streamed transfers (ADR-0148).

## Decision

### The catalog on the server

* **Storage:**
  * The catalog is server-wide: one table of catalog parts, outside every organization.
  * Each catalog part keeps its searchable fields: manufacturer, number, variant, type number, product group and
    designation.
  * It keeps its **data types**: commercial data always; logic macro, 2D graphics, 3D graphics and DXF when present.
  * It keeps whether it conforms to the open data standard, and its data-sheet link.
  * It keeps its **single-part parts package** (the part and the accessory parts it names) as XML.
  * Its macro and DXF files are blobs.
* **Who fills it:**
  * The server's operator fills the catalog with `seized-server catalog <data dir> <package.xml> [<extras.toml>]`, or
    `seized_server::load_catalog` in tests.
  * The package is split into one entry per part. The extras name the macro and DXF files, graphics flags, data-sheet
    links and conformance per part.
  * Loading the same part again replaces it.
  * Manufacturer self-service is not part of this server.
* **Access:**
  * Every account has portal access and part-request access, both on by default.
  * An organization's administrator can turn either off per member (CLD-041: "none" removes the portal).
  * The client asks `GET /catalog/access` and shows no portal tile without access.

### Searching

* `seized_core::catalog` parses the portal query (CLD-042):
  * `+word` must occur;
  * `-word` must not occur;
  * a quoted phrase must occur and counts double;
  * plain words are optional;
  * a query with no `+` term needs at least one of its other terms;
  * hits are ordered by score, then number.
* This is deliberately not the insert center's syntax (DEV-010). The spec says the portal ignores operators,
  wildcards and configured properties: searches from the insert center and parts editor send the raw text.
* Filters: manufacturer, product group, data types (all those asked), and conformance.
* Results come in pages. "Select all" selects the rows of the shown page (CLD-045).

### The member's side

* **Download list:** per account, on the server.
* **Feedback** (CLD-049) and **part requests** (CLD-050) are stored on the server:
  * both are refused without consent;
  * requests are listed organization-wide with their status;
  * forwarding to manufacturers is the operator's business, outside the server;
  * a failed search offers a request with the typed text as part number (CLD-050).
* **Import (CLD-046)** downloads the parts' packages and runs `parts_exchange::import` on the local parts database
  with the chosen behaviour and the optional protected-fields scheme. "Add new only" leaves existing parts untouched
  because that is what the behaviour does.
* **Insert macro (CLD-047)** downloads the macro file and places it as macro files are placed. It is offered only for
  parts with a logic macro.
* **Viewer (CLD-044):** the macro viewer is offered only for parts with 2D or 3D graphics.
* **Commercial data** goes out as CSV, one row per part (CLD-048).
* **DXF** downloads are for the browser in the spec; here they are files of the parts that have them.

### In the desktop

* **Portal window:**
  * search, filters, pages;
  * the detail view with properties and accessories;
  * the download list;
  * every row action as the scope matrix gives it for the client.
* **Insert center (DEV-012):**
  * the home view shows the portal icon only when signed in, the scheme shows it, and no parts pre-filtering is
    active;
  * searches with the portal in scope report the portal's hit count.
* **Part selection (PART-034):** shows the portal icon under the same conditions, also needing "modification allowed
  during selection".
* **Parts editor (PART-007):** a Find that finds nothing locally searches the portal with the raw text.

## Consequences

* Catalog parts arrive in the local database by the same import as any parts package, so protection schemes,
  behaviours and validation are shared.
* The catalog's contents are the operator's: the server ships none. Selectors and configurators that run at the
  manufacturer (CLD-043) are external pages and remain a gap. Our selection aids are the filters.

## Amendment (2026-12-24, T14.30)

The portal is offered by the roles of the signed-in member, asked once for all services in the background
([ADR-0322](0322-the-program-and-the-online-services.md)), not by a request of its own.

## Amendment (2026-12-24, T14.31)

The portal has a page in the browser, `/catalog/`, and what was left as a gap is there:

* **More filters:** the manufacturer's catalog and the classes of standard classifications. The extras name them,
  because the parts package has no place for them. `GET /catalog/filters` lists what the catalog has.
* **Pictures (CLD-044):** the extras name macros as `graphics`. When a part is loaded, the command line program draws
  them (`macro-form`) into the same form the web viewer shows (ADR-0147): each variant of a window or symbol macro is a
  page, each variant of a 3D macro a glTF model. The browser shows them with the viewer's own 3D code. The desktop opens
  this page rather than having a second viewer. The flags `graphics_2d` and `graphics_3d` stay for catalogs whose
  pictures are elsewhere.
* **Selectors (CLD-043)** are data of the operator, in two kinds:
  * A *guide* narrows the manufacturer's parts by the values of some of their properties. Each question offers the
    values that fit the other answers. No program of the manufacturer's runs on the server.
  * A *configurator* is an https address with places for the part's number and the way back. It opens in the browser,
    and returns to `/catalog/#configured=NUMBERS`. The page names the parts and adds them to the download list only when
    the user confirms, so that a link from anywhere cannot fill the list. The list belongs to the account, so the
    desktop's window has them too.
* **Feedback and requests** go by mail to the contact the operator set for the manufacturer, at most 30 a day from one
  account. Without a contact they stay with the operator, who reads them and sets the status of a request on the
  command line.
* **Files (CLD-048):** commercial data as CSV, and the DXF drawings of up to 200 parts as a ZIP with a readme.
* **Insert part (CLD-046)** imports the part and puts it on the cursor: as the catalog's macro when there is one, else as
  the parts database inserts it.
* **The insert center (DEV-012)** has a portal window of its own, beside the one of the ribbon.
