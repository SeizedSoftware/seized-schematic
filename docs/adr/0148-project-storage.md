# ADR-0148: Project storage on the server

* Status: accepted
* Date: 2026-11-21
* Task: T9.9 (spec CLD-030 … CLD-037)
* Builds on: ADR-0146 (online services), ADR-0147 (web viewer, reserved)

## Context

T9.9 stores projects and files on the self-hostable server (ADR-0146) and shares them. The spec asks for:

* project backup archives up to 2 GB, uploaded into a folder, the later upload of the same project overwriting the
  earlier one entirely (CLD-030);
* downloading and opening a project locally, offline afterwards (CLD-031);
* a copy for an older version, as a separate entry (CLD-032);
* publishing to the web viewer, gated by role (CLD-033);
* deleting for every grantee (CLD-034);
* folder rename, move and delete with the uniqueness and ownership rules of CLD-035;
* arbitrary files beside projects (CLD-036);
* a share dialog for users, teams and external recipients with optional end dates (CLD-037).

Constraints:

* A 2 GB body cannot be held in memory, on the server or in the desktop client.
* The CI runner drops loopback TCP (ADR-0146): every test goes through the in-process transport.
* The access rules are `seized_core::cloud_access` (CLD-028, CLD-029) and must not be restated.

## Decision

### Items

* Projects and files are **items** in one table: folder, name, kind (project or file), size, SHA-256, author, owner,
  modification time, and for projects the published flag and the older format they were generated for, if any.
* An item's content is a blob below `blobs/` named by its SHA-256 (ADR-0146). A blob no item references any more is
  removed when its last item is overwritten or deleted.
* **Upload** is `PUT /folders/{folder}/projects/{name}` or `…/files/{name}` with the raw content as body:
  * it is streamed to a temporary file below `blobs/` while it is hashed, and refused with 413 once it passes the
    limit (2 GiB by default; the router takes a smaller limit for tests);
  * a project must be a project backup (`seized_store::backup::read_info` reads it); anything else is refused with
    415, so only the program's own archive format is stored (CLD-030);
  * an existing item of the same name and kind in the same folder is replaced whole (CLD-030), and needs the Upload
    operation on it; the replaced project loses its published state, because the published form is of the old
    content;
  * an upload never changes the item's grants.
* **Download** is `GET /items/{id}/content`, streamed from the blob, and needs Download on the item.
* **Generate for an older version** is `POST /items/{id}/older` with the target format (CLD-032). The server copies the
  archive and lowers its project database with `seized_store::downgrade`, which reverses the migrations above the
  target. The copy is a separate project item, named after the original with the format marked, with the same owner and
  the format recorded. The only older format today is project schema 1; going down to it drops the multi-user tables of
  ADR-0095, which hold no project content.
* **Publish** is `POST /items/{id}/publish` and needs Publish. Here it records the published state; ADR-0147 writes the
  viewer form.
* **Delete** is `DELETE /items/{id}` and needs Delete. The item, its grants and its external links go; every grantee
  stops seeing it (CLD-034).

### Visibility and permissions

* A member sees an item when `cloud_access::allowed(role, reach, ViewDetails, now)` holds. The reach is built from the
  item's owner and the grants to the member and to their teams. Administrators see every project's details (CLD-030).
* Every operation calls `allowed` with its `Op`. Nothing on the server restates the matrix.
* Folders stay visible to everyone (CLD-035):
  * rename needs ManageFolders;
  * move needs ManageFolders and Move on every item below the folder, and is refused when the target already holds a
    folder of that name, or when the target lies below the folder itself;
  * delete needs Delete on every item below and reports how many projects went.

### Sharing

* `GET /items/{id}/shares` returns the grants; it needs ViewSharedWith.
* `PUT /items/{id}/shares` replaces them all, as the dialog's Apply does (CLD-037), and needs Share.
* Grants to members and teams carry an Edit, Limited or View permission and an optional end. Grants to external
  recipients carry an e-mail, Download or View, and an optional end.
* A sharer who is not the owner may only grant within their own permission and period (`may_reshare`).
* An external grant gets a **link**:
  * the link's secret (256 bits, as for tokens) is returned once, to the sharer, when the grant is created, and is
    stored as its SHA-256;
  * `GET /links/{secret}` needs no token and serves the item's content while the grant runs;
  * after its end it answers 410 Gone (CLD-037);
  * a View grant on a file serves it inline; a View grant on a project serves nothing until the web viewer
    (ADR-0147) exists;
  * grants kept unchanged by a replace keep their link.

### The client

* `seized_core::cloud::Transport` gains `upload` (a file as body) and `download` (the body into a file). Neither
  `Http` nor `InProcess` holds a whole archive in memory.
* The desktop client uploads the open project as a backup made into a temporary file. It opens a stored project by
  downloading the archive and restoring it with the existing restore. A project that already exists locally is asked
  about twice (CLD-031). After that nothing about the project goes over the network.

## Consequences

* The server depends on `seized-store` for reading backups and for the downgrade, so the server and the desktop client
  agree on the archive format.
* Content is deduplicated by hash for free. Two items with the same content share a blob.
* Rename propagation to the viewer (CLD-035) and opening in the viewer (CLD-033) wait for ADR-0147.
* Unpacking documents and images into sub-folders on upload (CLD-030, optional) is done by the desktop client. It
  uploads them as files into `Documents` and `Images` folders below a folder named after the project.
