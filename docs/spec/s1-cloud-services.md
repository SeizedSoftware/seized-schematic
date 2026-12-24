# Cloud Services: Cloud Platform, Data Management, Parts Catalog Portal, Cloud Storage, Mobile and Web Viewer

## Overview
This area describes the optional online companion services of Seized Schematic: a cloud workspace (identity, organizations, users, roles, licenses, downloads), a project and engineering-data management service (project archives, files, parts databases, master data), a manufacturer parts catalog portal, a cloud parts library with draft/release workflow, a mobile-friendly documentation viewer built around QR codes, and a browser-based project viewer with red-lining and green-lining (review markup). They let teams share project archives, keep parts and master data consistent between the desktop CAD application and a central store, and let non-CAD users (service staff, reviewers, customers) inspect and annotate documentation without installing the CAD application. The desktop application remains fully usable offline; every service in this area is an integration that the desktop client reaches through documented HTTP APIs, and the server components are intended to be self-hostable.

## Concepts and data model

### Identity and tenancy
| Entity | Key attributes | Rules |
|---|---|---|
| Identity | display name, company, address, profile picture, privacy flags, UI language/appearance/regional settings | One identity per person. Created at first sign-up. Linked to one or more sign-in accounts, to organization memberships and (for company organizations) to a license serial number and customer number. |
| Sign-in account | kind (native e-mail+password, Microsoft work/school, Google), e-mail, optional second factor | An identity may have a native account plus linked external accounts. An external account may only be unlinked while a native account exists; a native account may only be deleted while the user is signed in through another account. |
| Organization | name, type (free/self-service or company), storage quota, main administrator | A separate protected workspace. Any identity may create any number. Type "company" is bound to a customer number, created by the operator (not by users), cannot be renamed or deleted by users and unlocks teams, role templates, downloads, AI assistant and use of the desktop client. |
| Membership | identity, organization, role per product, optional team memberships, invitation state | A user holds at most one role per product per organization. Invitation states: not sent, open, expired, joined. |
| Product role | product id, role name | Product ids: user management, downloads, project data management, parts catalog portal, part-request process, cloud parts library, mobile documentation viewer, web project viewer, signing service. "Unassigned" hides the product from dashboard and menu and withholds the license. |
| Team | name, short name (auto-generated, editable), description, role template, members | Members may come from an external directory (then read-only locally). Deleting a team revokes everything it granted. |
| Role template | name, per-product role map, default flag | Only products with license type Free or Concurrent can be mapped. At most one template is the default. |
| License | type: single, concurrent, free | Single = one seat per user, bounded by purchased count. Concurrent = more users may hold the role than seats exist; simultaneous use is bounded by seats; may be pinned permanently to a user (that seat leaves the pool). Free = unlimited. Granting a role grants the license; revoking the role revokes it. |
| Personal access token | unique name, organization, product, expiry, secret | Secret shown only once at creation. Reminder mail before expiry. |

Rules shared by several requirements:
- Role resolution with teams: a user's effective role for a product is the highest-privilege role among direct assignment and all team-template assignments. A change to a template or a team replaces earlier manual changes for members of that team.
- Removing a user from a team removes the roles that came via that team and applies the default template's roles.
- Every destructive or account-critical action (e-mail change, password change, account removal, identity deletion, token creation) re-authenticates the user (password or linked account) and, when two-factor is on, requires a one-time code or a recovery code.
- The main administrator of an organization is distinct from the per-product "Admin" role.

### Project data management model
| Entity | Attributes | Rules |
|---|---|---|
| Folder | name, parent, owner | Visible to every member. Names should be unique; same-named folders cannot be moved into a common folder. |
| Project | archive file (project backup), name, size <= 2 GB, owner, modification date, publish state, optional auto-created "Documents" and "Images" sub-folders | Visible only to creator, users it is shared with, and organization administrators. |
| File | name, format, folder | Any format. |
| Share grant | subject (internal user / team / external e-mail), permission (Edit, Limited, View for internal and team; Download, View for external), optional expiry date | Highest permission wins when several grants hit one user. A grantee may re-share only within own permission and own expiry. |
| Parts database | name, description, parts, local replicas | Created online or uploaded from a local parts database file; synchronized from the desktop client. |
| Master data scheme | folder/file path map for symbols, images, macros, documents | Chosen per user; uploaded from the desktop client; cloud copy is marked as cloud scheme. |

Permission model (internal users and teams): Edit requires role Designer or higher; Limited requires User or higher; View is available to every role including Guest. If the chosen permission exceeds the role's rights the next lower permission that fits is applied. External users can only receive Download or View.

### Parts catalog and cloud parts library model
- Catalog part: manufacturer, part number, type number, order number, product group, classification (standard classification and manufacturer catalog), descriptive texts in several languages, preview image, documents, data types available (commercial data, function template, logic macro, 2D graphics, connection point pattern, drilling pattern, 3D graphics, DXF drawing), conformance flag with the open data standard, accessories, sub-parts.
- Cloud library element status: Draft (visible only to Designers), Released (visible to all), Invalid (failed validation: missing mandatory fields, unknown units, name conflicts). Editing a released element makes it Draft again; discarding the draft restores the last released state.
- Element kinds: part (with variants named by up to 3 characters; first variant is named "1"), document, accessory list, accessory placement, collection (named subset of parts, optionally shared with all members).

### Documentation viewer model
Hierarchy: Location (optional, nestable) > Documentation (mandatory) > Folder (optional, nestable) > File. A documentation carries general machine information (free-form typed fields plus contacts and dates), linked enclosures (registered by type-plate data), recent-activity log and a unique documentation QR code.

### Review markup model
- Red-lining: one or more elements (sketch, line, rectangle, polygon, text, attachment) with description, status (Draft, Review, Approved, Done, Rejected), history, optional notification recipients, read/unread flag per viewer.
- Green-lining: personal progress mark (sketch, check mark), visibility Public or Private, no status or comments.
- Markup belongs to a project version of the viewer's published project view, never to the editable project archive.

## Requirements

### CLD-001 Organizations, identities and company organizations `[later]`
**Shall:** Seized Schematic shall model cloud workspaces as organizations owned by identities, distinguishing self-service organizations from operator-provisioned company organizations.
**Details:**
- An identity stores personal data, company, address and picture and is the anchor for sign-in accounts, memberships, serial/customer number links.
- Self-service organization: any user may create it at any time; active immediately; independent of customer number; membership by invitation to any valid e-mail address; no teams; the installed desktop client cannot be used if the user is only a member of such organizations.
- Company organization: created by the operator for a customer number and activated by the first user who registers with serial and customer number (recommended: the license administrator); members are invited by the main administrator, or auto-invited when they register with the customer number; teams are available only with subscription licensing; the desktop client stays signed in to the company organization while the browser can still switch to others.
- A user can see an organization's type under the organization list in their settings.
- Role/function matrix for organization operations (x = allowed, (x) = conditional or operator-only): switch organization and create organization are open to everyone (main administrator, "Manage" role, plain users); delete and rename are main-administrator only for both kinds, and for company organizations only the operator performs them; leave is allowed to everyone except the main administrator; create company organization is operator-only.
**Acceptance:** A user creates two free organizations and one invitation to a company organization; the list shows the type of each, and only the free ones offer rename/delete to the owner.

### CLD-002 Identity registration `[later]`
**Shall:** Seized Schematic shall let a new user register an identity by e-mail verification and choose between a free organization and a company organization.
**Details:**
- Flow: enter e-mail, receive a 6-digit confirmation code, enter it, then pick the organization type.
- Free organization path: name the organization, give e-mail and password (typed twice), complete profile, then see organization summary.
- Company organization path: enter license serial number and customer number (serial number is shown in the license-selection dialog of the desktop client, the customer number comes from the company's license administrator), then e-mail, password twice, profile.
- A registered identity is required before any product can be downloaded and the user must belong to a company organization to download.
**Acceptance:** Registering with a wrong confirmation code is rejected; with the correct code and a valid serial/customer pair the user lands on the dashboard of the company organization.

### CLD-003 Sign-in `[later]`
**Shall:** Seized Schematic shall support sign-in in the browser and in the desktop client with a native account or a linked external account and then select an organization.
**Details:**
- Prerequisites: identity exists; Microsoft accounts must be part of the tenant directory service (see federation requirements); Google accounts must belong to the Google Workspace domain.
- Desktop client: at start the license-selection dialog appears; after choosing a license package a sign-in dialog appears offering credentials entry or choice of a linked account. Cloud products can also be reached via a menu entry of the utilities menu, which requires desktop version 2.9 equivalent or newer (i.e. the client must be new enough for the cloud protocol).
- Browser: entry from the vendor home page profile icon; same options.
- If the user belongs to several organizations a "Select organization" dialog appears; afterwards the dashboard shows the products allowed by the user's roles.
- Company-organization switch in the desktop client requires sign-out, restart of the client, sign-in, and then the select dialog (only offered if member of several company organizations).
**Acceptance:** A user with two organizations signs in and is prompted to choose; a user with one is taken directly to the dashboard.

### CLD-004 Federation with Microsoft Entra ID `[later]`
**Shall:** Seized Schematic shall allow organizations to connect their Microsoft Entra ID tenant for sign-in and for inviting users and groups.
**Details:**
- Three set-up routes: (a) recommended: the tenant administrator opens a tenant-specific admin-consent URL (tenant id inserted), signs in, approves the requested permissions, ignores the redirect error; the enterprise application then exists and its permissions must be confirmed in the tenant's security settings; (b) a normal user starts the connection from the account section of their settings, the tenant may show a consent-request flow and the administrator approves the request; (c) the tenant administrator is the first to sign in with the directory account and ticks the organization-wide consent, thereby becoming main administrator (can hand the role over later without losing the connection, and can remove the directory account again).
- After connection, the tenant administrator may toggle whether sign-in is generally allowed and whether user assignment is required (if required, only explicitly assigned users can sign in).
- Permissions requested: read all users (for inviting) and read group memberships (for inviting groups).
- Users or teams that originate from the directory carry a marker and can only be edited or deleted in the directory.
**Acceptance:** With user assignment enabled, a directory user who is not assigned cannot sign in; after assignment sign-in succeeds.

### CLD-005 Federation with Google Workspace `[later]`
**Shall:** Seized Schematic shall support Google Workspace accounts as external sign-in accounts.
**Details:**
- If the Workspace permits all apps by default, the first user (or the workspace administrator) simply signs in with the Workspace account; it does not matter whether a native account existed first.
- If only allow-listed apps are allowed, the administrator adds the service manually by name or client id.
- After the first sign-in the service appears in the Workspace security settings; limited access to Google identity services is required.
- Blocking the service in the Workspace makes sign-in with those accounts fail with an error; users with an additional native account can still sign in with it.
**Acceptance:** Blocking the app in the workspace makes a Workspace-only user fail sign-in while a user having a native account succeeds.

### CLD-006 Usage-improvement program consent `[later]`
**Shall:** Seized Schematic shall offer an anonymous, opt-in/opt-out usage-statistics program with a one-time prompt and a privacy setting.
**Details:**
- First start shows a yes/no choice; the dialog never reappears; the choice can be changed any time under the privacy section of the cloud settings.
- Collected (anonymized): hardware summary, operating-system summary, product edition/version, licensed modules, UI/help language, UI layout configuration, settings in use, interaction style (commands, context menus, drag and drop), functions used, coarse project characteristics (page count, number of users, anonymized project id), performance timings, an anonymous machine GUID.
- Never collected: company/user/computer names, IP addresses, contact data, project/page/file/path names, customer/part/macro data, typed text.
- Transmission: once, after the session ends, over HTTPS; discarded if offline; no interruption or measurable slowdown; no access path to recorded data from outside; participation voluntary and unpaid.
- Default state of the program is enabled until the user decides.
**Acceptance:** With the program off, no telemetry request is issued at exit; offline exit discards the buffer.

### CLD-007 Dashboard, cloud menu and notifications `[later]`
**Shall:** Seized Schematic shall provide a per-user dashboard of permitted products and a cloud menu opened from the profile icon in the header.
**Details:**
- Dashboard content depends on the user's roles; products with "Unassigned" are hidden.
- Cloud menu entries: My settings, Organization (shows current organization and switches rapidly), Downloads, User management, plus a contact function used to reach the operator for company-organization rename/delete/restore.
- Action feedback: messages show in-progress, success, failure; a notification list in the header tracks long-running actions (publishing, offline preparation).
**Acceptance:** A user with only the viewer role sees only that tile and no User management entry.

### CLD-008 AI assistant (chat and prompt library) `[later]`
**Shall:** Seized Schematic shall provide an optional AI assistant with chat, chat history management and a library of ready-made prompts.
**Details:**
- Available only in company organizations; opened from the dashboard or from a project header icon inside other cloud products.
- Interface: chat field, prompt library, "all chats" list; send with Enter or the send icon.
- Chat history actions: list all chats, rename (dialog with new name), delete (confirmation).
- Prompt library: grouped by area; choosing a preview inserts it in the chat; sending as for normal messages.
- A visible disclaimer states that generated answers may be wrong and need checking.
- The same assistant is reachable from the data management, parts portal, cloud library and web viewer.
**Acceptance:** Renamed chat shows the new title in the list; deleting removes it.

### CLD-009 Settings pages and profile `[later]`
**Shall:** Seized Schematic shall provide a "My settings" area with overview, profile, sign-in, privacy, user-interface and organization sections.
**Details:**
- Sections: Overview (profile picture with crop-and-apply, quick access); Profile (personal data, company, address, edited via an edit icon and Save); Sign-in (native account, single sign-on accounts, tokens, delete identity); Privacy (marketing/notification consent, improvement program); User interface (language, appearance, regional settings; affects only the web UI); Organization (my organizations with properties and storage use, invitations to accept, create organization, deleted organizations restorable within 30 days); app-specific settings per product, per user only.
- Profile picture: browse a file, choose crop section, apply.
- Complete contact data in the profile is recommended because it is forwarded with part requests and feedback.
**Acceptance:** Changing the language changes the web UI only, not the desktop client.

### CLD-010 Credential and account management `[later]`
**Shall:** Seized Schematic shall let users change e-mail and password, create, link, unlink and delete accounts, and delete their identity.
**Details:**
- Change e-mail: re-authenticate (password or linked account; if 2FA then code or recovery code), enter the new address twice, confirm.
- Change password: same re-authentication, new password twice.
- Create native account (after having signed in only externally): enter e-mail, confirm, password, create. Link external account: re-enter password, authenticate with the provider. Unlink external account: only if a native account exists; password check (and 2FA).
- Delete native account: only while signed in with another account; dialog, password prompt, permanent deletion.
- Delete identity: first hand over the main administrator role in every organization; re-authenticate (and 2FA); user is signed out immediately and the identity is permanently deleted; afterwards neither the cloud nor the desktop client (current versions) can be used.
**Acceptance:** Deleting identity is blocked while the user is main administrator of any organization.

### CLD-011 Two-factor authentication `[later]`
**Shall:** Seized Schematic shall support TOTP-based two-factor authentication for native accounts with recovery codes.
**Details:**
- Requires a native account and an authenticator app on a mobile device.
- Enable: re-authenticate, scan the QR code, enter the displayed code, confirm; a confirmation mail is sent; recovery codes are shown once and must be stored separately.
- Afterwards sign-in requires password then code.
- Recovery codes: up to 5 may be used between enabling and disabling; each works once; using one lets the user sign in and disable 2FA when the device is lost.
- Disable: re-authenticate, enter code, confirm; confirmation mail sent.
- Organizations may enforce 2FA for native-account sign-in (see sign-in policy).
**Acceptance:** A recovery code works exactly once; the sixth use is refused.

### CLD-012 Personal access tokens `[later]`
**Shall:** Seized Schematic shall issue personal access tokens as non-interactive credentials for cloud APIs, scripts and third-party tools.
**Details:**
- Create: re-authenticate (and 2FA if on), give a unique name, choose organization, product and validity duration; the secret is displayed once and cannot be retrieved again; a reminder e-mail precedes expiry.
- Delete: removes the token and invalidates it immediately.
- A signing service role exists that only permits creating such tokens for that service.
**Acceptance:** A token scoped to one organization and product is rejected for another product.

### CLD-013 Privacy, appearance and app-specific settings `[later]`
**Shall:** Seized Schematic shall store per-user notification, improvement-program, appearance and per-product settings.
**Details:**
- Privacy: notification (marketing) preferences and improvement-program participation, each with Save.
- Appearance/language/regional settings change on an icon next to each item, then Save.
- App-specific settings: choose product icon, edit, Save; user-private.
**Acceptance:** Saved settings persist across sessions and do not affect other users.

### CLD-014 Software downloads `[later]`
**Shall:** Seized Schematic shall provide a browser-only downloads area (company organizations) for product releases, updates, tools and older releases.
**Details:**
- Tabs: Latest release (installable major versions plus updates), Tools (helper utilities for integrating the product in workflows), Archive (last three versions, updates and service packs), Activation keys.
- Download a product: select, press Download (installs a major version). Download an update: select product, open its update list, choose update; an installed major version is required; a download-manager inside the installer package is an alternative.
- Archive works the same for old releases and their updates.
- Roles: Admin and User may open downloads, fetch products/updates/archive/tools; only Admin sees license activation keys, copies serial numbers/keys and updates licenses; only User may request a key.
**Acceptance:** A User-role member cannot see the activation-key list but can issue a request.

### CLD-015 Module quantities and requests `[later]`
**Shall:** Seized Schematic shall let administrators of the optional seat server (SYS-018) manage how many of each module there are, and let users request modules. There are no activation keys or serial numbers (SYS-017).
**Details:**
- The administration lists the modules with their quantity, or unlimited, and the last day on which they are given out.
- User request: select a module (add more modules with an add button), press Request; the administrator of the seat server sees who asked for what, and removes the request when it is settled.
- Changed quantities hold as soon as the service is updated; nothing has to be entered at the workstations.
**Acceptance:** A user requests two modules; the administrator sees the request, raises the quantities and updates the service, and the user can start with the modules.

### CLD-016 Organization lifecycle `[later]`
**Shall:** Seized Schematic shall support creating, switching, renaming, leaving, deleting and restoring organizations.
**Details:**
- Create: type a name and press Create; creator becomes main administrator and gets an invitation e-mail to user management; the name appears in the organization list.
- Switch: pick from the list; header shows the current organization under the user name.
- Rename: main administrator only; dialog with new name.
- Leave: any non-main-administrator; confirmation dialog names the organization; user is signed out and the organization disappears from the choice list.
- Delete: main administrator only and only if no paid product was bought for it; dialog states a 30-day restore period; all members signed out.
- Restore: within 30 days via Restore next to a deleted organization.
- Company organizations: renaming, deletion and restoration can only be done by the operator through the contact function; deleting detaches the customer number and turns it into a plain organization (which may then be deleted or restored, but not as company organization).
- A member can e-mail the main administrator via a "contact main administrator" action that opens the mail client.
**Acceptance:** A deleted organization can be restored on day 29 but not on day 31.

### CLD-017 User management interface `[later]`
**Shall:** Seized Schematic shall provide a user-management console for main administrators and users holding the "Manage" role.
**Details:**
- Open from the cloud menu.
- Users view: navigation bar, selection list with invitation state, tabs General (status, account), Licenses & roles, Teams.
- Teams view: team list with member counts; panes Team and Members.
- Role templates view and organization settings are reached from the navigation bar.
- Role-based function matrix for user management (both roles allowed unless noted): open console, invite, delete, assign and revoke roles/licenses, change sign-in policy, filter/sort users, add/remove users to/from teams, create/delete/edit/sort teams, create/edit/delete role templates, set or change default template. Only the main administrator can hand over the main-administrator role.
- The "Manage" role may be removed from an organization whereas the main administrator cannot (must hand over first). Only the main administrator or a Manage-role user can grant the Manage role.
**Acceptance:** A Manage-role user does not see the hand-over action.

### CLD-018 Product role catalogs `[later]`
**Shall:** Seized Schematic shall define per-product role sets with the rights listed in the data-management, portal, library, mobile viewer, web viewer and downloads requirements.
**Details:**
- Role sets: user management {Main administrator, Manage}; downloads {Admin, User}; data management, mobile documentation viewer, web project viewer {Admin, Designer, User, Guest}; cloud parts library {Designer, User}; parts portal and part request {User}; signing service {User}; the configuration/typical-builder product {Designer, User} (see CLD-026).
- A role may be absent ("Unassigned") in all products.
**Acceptance:** Trying to assign "Guest" for the cloud parts library is refused.

### CLD-019 Assigning and revoking roles and licenses `[later]`
**Shall:** Seized Schematic shall let authorized users assign or revoke a product role (and thereby license) for one user, many users, or a role template.
**Details:**
- Single user: select the user, open role editor, pick a role per product from a dropdown, Save.
- Many users: switch the list to multi-select, select all or several, open the editor, choose role, Save; the same role is applied to all.
- Revoke: choose Unassigned and Save; the product disappears from that user's dashboard and menu.
- Concurrent licenses can be pinned permanently to a user, shrinking the free pool.
- Template roles are limited to Free and Concurrent products.
- A manual change on a member of a team with a template is overwritten when that template changes or is replaced.
**Acceptance:** Assigning a role to ten users in one operation creates ten identical role records.

### CLD-020 Inviting, filtering and removing users `[later]`
**Shall:** Seized Schematic shall support inviting users by e-mail (singly or in bulk), filtering and sorting the user list, and deleting users.
**Details:**
- Invite via e-mail: dialog accepting one or many addresses separated by semicolon, comma, tab or newline (so a pasted recipient list works; distribution groups must be expanded first); invalid addresses are highlighted in red; a pending-invitation icon shows beside names until accepted.
- Invite via directory: see federation requirement.
- Filter by invitation state: expired, not sent, open, joined; choose criteria with check marks and Apply.
- Sort by chosen criteria and Apply.
- Delete user: select, delete icon, confirm. Directory-sourced users can only be deleted in the directory.
- Organization policy "Organization" auto-invites users who sign in using customer and serial number and notifies the main administrator by e-mail, whose address is visible to them.
- Re-invite of expired invitations is supported.
**Acceptance:** Pasting "a@x.com; b@x.com,c" flags the third entry as invalid.

### CLD-021 Directory permission grants and group invitation `[later]`
**Shall:** Seized Schematic shall guide an administrator through granting directory read permissions and then invite users or whole groups from the directory.
**Details:**
- Group-read permission flow (tenant admin signed in with the directory account): open "add from directory", see the message that group reading is not permitted, follow the grant link, sign in as tenant administrator, confirm, optionally grant to all organization members who have user-management access.
- First-time user-read permission flow: when adding a user for the first time the dialog offers to grant it (and, for tenant administrators, the group permission at the same time via a checkbox).
- After permission: type a name, choose the user, Add; the user becomes a member immediately.
- Group invite: search by (partial) group name; multiple groups allowed; groups are expanded into their users which are listed as recipients; Invite.
**Acceptance:** Without group-read permission the group search shows the grant prompt.

### CLD-022 Organization sign-in and join policy `[later]`
**Shall:** Seized Schematic shall let administrators restrict how members sign in and join.
**Details:**
- Dialog "Organization settings" with three independent choices: (a) directory (Microsoft work/school) accounts only — selectable only by an administrator who is signed in with such an account; members not yet signed in that way can do so; (b) native account with mandatory two-factor; (c) auto-invite members who register with customer and serial number.
- Confirm with Apply.
**Acceptance:** With policy (b), a native-account user without 2FA is forced to enroll before entering.

### CLD-023 Teams `[later]`
**Shall:** Seized Schematic shall provide teams for grouping users, assigning roles through templates and sharing data.
**Details:**
- Create: name; short name auto-generated but editable; optional description; optional role template (roles apply immediately to members added).
- Edit: name, short name, description, template; changing the template reapplies roles to all members at once.
- Sort the team list by chosen criteria.
- Delete: confirmation dialog; members lose the roles that came through the team.
- Membership: from the team side (member picker with search by name or e-mail, check/uncheck, Save) or from the user side (team picker, Save). Adding gives the template roles; removing removes team-derived roles and applies the default template.
- Teams usable as share targets in data management and web viewer; notification features are disabled for teams larger than 100 members.
- Directory-sourced teams are read-only locally.
**Acceptance:** Removing a user from the only team that granted a role makes the role fall back to the default template.

### CLD-024 Role templates `[later]`
**Shall:** Seized Schematic shall provide named role templates, a default template and assignment to teams.
**Details:**
- Create with name; optional flag "default for new users".
- Edit name/flag; edit role per product through dropdowns and Save.
- Assign to a team via the team editor dropdown.
- Delete: all roles that came via the template are reset.
- Default template: applies only to future new members, not to existing ones; can be moved to another template or switched off.
- Conflict rule: highest functional scope among multiple teams wins.
**Acceptance:** Changing the default template does not alter existing users' roles.

### CLD-025 Hand over main administrator `[later]`
**Shall:** Seized Schematic shall allow the main administrator to transfer the role to another member.
**Details:**
- Select the user, press "Hand over role", confirm in dialog; the recipient gets an e-mail; Manage-role users cannot do this.
- Required before the previous holder can leave or delete their identity.
**Acceptance:** After hand-over, the previous holder is no longer main administrator and may leave the organization.

### CLD-026 Template-builder product roles `[later]`
**Shall:** Seized Schematic shall define two roles for the cloud configuration/typical-builder product: Designer and User.
**Details:**
- Designer works in both the authoring area and the project-builder area; User works only in the project-builder area.
- Authoring area (Designer only): create, edit, delete, publish, upload, export and import libraries and library versions; library settings; create/edit/delete macro typicals, adding macros to a macro typical; script typicals; typical groups; configurators; configuration variables (including move and reference); manual translation of names and display names of typicals, groups and configurators, and ordering machine translation of them.
- Project-builder area: select a published library (both roles); select an unpublished library or an editing version of a library (Designer only); select/create local projects (both roles, only inside the installed desktop client); select/create cloud projects (both roles); run a configuration, generate project documentation, import and export XML/spreadsheet files (both roles).
**Acceptance:** A User-role member can run a configuration on a published library but cannot see unpublished libraries.

### CLD-027 Project data management: scope, interface and access `[ext]`
**Shall:** Seized Schematic shall provide a central cloud service for project archives, parts data and master data that exchanges data bidirectionally with the desktop application.
**Details:**
- Purpose: one location for engineering data to promote reuse, quality and consistency; data can be downloaded into the desktop client, modified locally and uploaded back; local sources can be compared with cloud copies to find differences.
- Three areas — Projects, Parts data, Master data — with the same layout: header (with path navigation), navigation bar, selection area, workspace.
- Open from the dashboard in the browser, or from the cloud tab of the desktop client.
- Desktop client capability for two-way parts/master-data exchange requires a client version that supports it (the current generation); a migration route exists from the cloud parts library (see migration requirement), and is mandatory for that client generation.
- Minimum software requirements of cloud products are published separately (not functional).
**Acceptance:** From the desktop client the data-management view opens inside the application.

### CLD-028 Data management role and permission matrix `[ext]`
**Shall:** Seized Schematic shall enforce a four-role matrix (Admin, Designer, User, Guest) for projects, folders and files.
**Details:**
- Projects: Admin and Designer may download/save/open locally, upload, delete, move, publish to the web viewer, generate a project for an older version, share with internal user/external user/team and set sharing period, download project documents and images. Only Admin may view all projects of the organization. Admin, Designer and User may view the "shared with" detail and view (not download) project documents and images. All four roles may open a published project in the web viewer and view project details.
- Folders: Admin and Designer create, rename, delete, move, update; Admin, Designer, User may see the name of the folder holding a project; all four roles see folder details.
- Files: Admin and Designer upload, download, share (internal/external/team/period) and delete; Admin, Designer and User view a file and its "shared with" detail; all four roles view file details.
- The effective access of a user to a particular object is the intersection of the role matrix and the share grant (see sharing model).
**Acceptance:** A Guest cannot see the "Shared with" panel of a project; a User can but cannot change it.

### CLD-029 Sharing permission model `[ext]`
**Shall:** Seized Schematic shall provide Edit, Limited and View permissions for internal users and teams, and Download and View for external recipients.
**Details:**
- Edit permission grants every Admin/Designer operation on that object except "view all projects" (download/open, upload, delete, move, publish, version generation, re-sharing to internal/external/team/with period, document/image download, folder and file management).
- Limited permission: view project details, view who it is shared with, view project documents and images, view folder details and folder name, view files, file details and their sharing.
- View permission: view project details, folder details and file details only.
- Role compatibility: Edit needs Designer; Limited needs User or Designer; View is allowed to everyone. When the requested permission exceeds the role the next lower permission that the role supports is used; the UI still offers all three.
- External recipients: Download = download/open project, view details, download and view documents/images, download and view files; View = project details, file view and file details only. External users do not become organization members.
- Several grants: the highest wins (e.g. Edit directly, View via team => Edit).
- Chain sharing: a grantee with Edit may re-share; the re-share period must lie inside the grantee's own period.
- Teams: inherited from team members. An administrator can invite a new person into the organization while sharing; the invitee gets both an organization invitation and a data-management invitation. Non-administrators may only share with existing members.
**Acceptance:** Granting View to a team does not reduce an existing Edit grant of one of its members.

### CLD-030 Project storage rules and upload `[ext]`
**Shall:** Seized Schematic shall store project backup archives, accept uploads up to 2 GB and optionally unpack documents and images into sub-folders.
**Details:**
- Only the project backup archive format is accepted (Seized Schematic's own archive; import of the commercial suite's project backup archive may be provided as interoperability).
- Project visibility: creator, grantees and organization admins. Folders are visible to everyone.
- Upload into a chosen target folder either from the desktop client (current selection in a project navigator, then Upload in the data-management view) or in the browser (file picker); upload may auto-create "Documents" and "Images" folders under the project containing the project's embedded documents/images.
- Uploading to the same folder overwrites the stored file entirely; no merge. Concurrency advice: check modification date and author in project details and coordinate; the later upload wins.
- If the project was published to the web viewer it must be published again after upload.
**Acceptance:** Two sequential uploads of the same project leave only the second content in storage; a >2 GB archive is rejected.

### CLD-031 Downloading and opening projects `[ext]`
**Shall:** Seized Schematic shall download a stored project to the local machine, open it locally, and let the user continue offline.
**Details:**
- "Open project" in the desktop client downloads and restores it; if it already exists locally a restore prompt appears twice (confirm to overwrite).
- In the browser a download action stores the archive; it can be opened later in the desktop client with or without connectivity.
- Edits are local; upload again to publish changes to grantees.
**Acceptance:** Opening a stored project while offline after a download works with no network calls.

### CLD-032 Generate project for an older version `[ext]`
**Shall:** Seized Schematic shall generate a downgraded copy of a stored project for a chosen older application version, available only from the desktop client.
**Details:**
- Procedure: row action menu, choose target version; once generated, the menu offers "Open project" for that version, confirm.
- Warnings that must be shown: downgraded format may lose or corrupt objects or display them differently; lost data is not recovered when the project is later reopened in a newer version; no guarantee of identical content; recommend working in the current version.
**Acceptance:** Downgrade produces a separate archive entry marked with its target version.

### CLD-033 Publish to the web viewer and open from data management `[ext]`
**Shall:** Seized Schematic shall allow publishing a stored project to the web viewer and opening it there.
**Details:**
- Row action Publish; publication status viewable via a status icon; Open in viewer is a separate action.
- Roles: Admin/Designer publish; all roles open.
- All project languages are loaded one after another beginning with the project's display language, so many languages lengthen publishing.
**Acceptance:** A Guest sees "open" but not "publish".

### CLD-034 Delete project `[ext]`
**Shall:** Seized Schematic shall delete a project for everyone it was shared with.
**Details:** Row action Delete, confirmation dialog "Yes"; the project disappears for all grantees.
**Acceptance:** After deletion, a grantee's list no longer shows the project.

### CLD-035 Folders in project storage `[ext]`
**Shall:** Seized Schematic shall support hierarchical folders for projects.
**Details:**
- Top level reached via the "Internal" breadcrumb element; Create folder dialog with name; names should be unique (duplicates cannot be moved into a shared folder).
- Rename via row action; the new name propagates to the web viewer if the folder contains a published project.
- Delete: only if the user owns the contained projects or they were shared with him; confirmation shows project count; folders and projects deleted this way also vanish for grantees.
- Move by drag and drop: the target must not contain a same-named folder; only owner/grantee of the contained projects may move.
**Acceptance:** Moving a folder into a target with the same child name is refused.

### CLD-036 Files in project storage `[ext]`
**Shall:** Seized Schematic shall store and share arbitrary files beside projects.
**Details:**
- Upload (browser only): choose target folder, Upload, file picker.
- View: row action View or double-click the name.
- Download: row action; handled by the browser.
- Delete: confirm dialog.
- Share like projects.
**Acceptance:** Double-clicking a PDF opens its viewer.

### CLD-037 Sharing dialogs and time-limited access `[ext]`
**Shall:** Seized Schematic shall provide a share dialog (projects and files) with Internal users, Teams and External users areas and optional end dates.
**Details:**
- Open from row action; per-subject permission dropdown; search by user/team name or e-mail; an unfound user is not a member — administrator invites or use external sharing.
- External: enter an e-mail and add, choose permission (Download/View).
- Expiry: tick "Share until", pick a date; works per subject for internal users, teams and external users; the date must fit inside the sharer's own period.
- Apply commits all changes.
- Sharing a project in the web viewer also shares it in data management, and the reverse.
**Acceptance:** After the end date passes, an external recipient's link stops working.

### CLD-038 Cloud parts databases and synchronization `[ext]`
**Shall:** Seized Schematic shall store parts databases in the cloud and synchronize them with local databases from the desktop client.
**Details:**
- Databases are created online (name, description) or uploaded from a local parts database file (choose a file, then target: new cloud database with a name or existing database selected from list).
- The desktop client needs the cloud database set as database source in its parts settings; first selection downloads and builds a local copy; the cloud-database picker also offers creating a new one.
- Part-specific files (macros, images, documents) are not fetched with the database; they come via master data and the client needs a matching cloud master-data scheme configured.
- Sync checks occur at client start, when opening and when closing parts management; prompts appear if newer cloud data exist or local changes exist; sync is always performed from the client and can overwrite.
- A newly created online database is not automatically selected locally.
**Acceptance:** Editing a part in the cloud and starting the client prompts to synchronize.

### CLD-039 Cloud parts editing `[ext]`
**Shall:** Seized Schematic shall create, delete and edit parts inside a cloud database.
**Details:**
- Create: in an open database use create-part, give a part number (required), fill other properties, Create.
- Delete: select, delete icon, confirm.
- Edit tabs: Properties (fixed predefined order; property values under a property are sortable but main properties are not), Function templates (assign a function definition and edit a template), Accessories (main parts vs accessory parts; accessory placements describe positions relative to a reference point to assist 3D panel layout; a part marked as accessory cannot itself own accessories), Manufacturing (one or more drilling patterns).
- Each tab edits via an edit icon and Save.
**Acceptance:** A part flagged as accessory refuses to accept child accessories.

### CLD-040 Master data in the cloud `[ext]`
**Shall:** Seized Schematic shall manage master data (symbols, images, macros, documents) as directory trees in the cloud and synchronize them with local directories.
**Details:**
- Master data scheme: path map for folders and files; the active scheme (set per user in settings) controls what parts databases resolve; users must use the right scheme per database; if none, upload one from the desktop client (visible to all org members).
- Upload scheme from client: settings > directories > select local scheme > upload; first upload auto-creates matching directories and tags the cloud scheme as cloud-based.
- Upload in the cloud UI: choose folder, upload file(s) or folder; "upload from directory settings" is only in the desktop client and always stores at top level.
- Sync: client checks for newer cloud data at start, offers download or opening the sync dialog; dialog also opened manually via a master-data cloud button.
**Acceptance:** Uploading via directory settings places files at the root even when a subfolder is selected.

### CLD-041 Parts catalog portal: scope and access `[ext]`
**Shall:** Seized Schematic shall provide a manufacturer parts catalog portal reachable in the browser and in the desktop client.
**Details:**
- Role: exchange point between component manufacturers and designers delivering commercial data, schematic macros, multi-language text, previews and documents; data is integrated into the client during download.
- Function availability (client / browser): insert part yes/no; import part yes/no; add to download list yes/yes; request part yes/yes; insert macro yes/no; download commercial data yes/yes; DXF download of several parts no/yes; feedback yes/yes; product configurators yes/no; selection aids yes/yes.
- Access: every registered user, role "User" or none (none removes access to portal and part request); part request has its own separate "User" role.
- Needs internet; firewall/proxy/antivirus are first suspects for failures.
- Areas: Parts list, Selectors, Download list, Part request.
**Acceptance:** A user with no portal role sees no portal tile.

### CLD-042 Parts search and filtering `[ext]`
**Shall:** Seized Schematic shall search catalog parts with free text, structured filters and search operators.
**Details:**
- Filters: free text (part number, type number, text...), manufacturer, catalogs, product groups, standard classification, manufacturer catalog, data types (commercial data, function template, logic macro, 2D graphics, connection point pattern, drilling pattern, 3D graphics, DXF), open-data-standard conformance.
- Filter panel may be collapsed at small window size and reopened.
- Operators: "+word" must appear; "-word" must not appear; quoted phrase gets higher weight; plain words optional. Example "Valve +Fuse "control" -blue".
- A conformance badge marks full data sets that follow the standard; it is not a certification of content accuracy.
- Row action menu per part: depends on platform (see scope matrix).
**Acceptance:** Query `valve +fuse -blue` excludes any part containing blue and requires fuse.

### CLD-043 Manufacturer selectors `[ext]`
**Shall:** Seized Schematic shall provide guided selectors for manufacturer products.
**Details:**
- Product selection aids (browser and client): narrow by manufacturer-specified criteria to a suitable part and download its data.
- Product configurators (client only): open an external configurator (some need login at the manufacturer), either configure the previously chosen part or enter key figures to get matching parts, confirm to import the result into the cart/download list; afterwards the part behaves normally.
**Acceptance:** Confirming in the configurator adds the part to the download list.

### CLD-044 Part detail view and macro viewer `[ext]`
**Shall:** Seized Schematic shall show a part detail view and an interactive 2D/3D viewer for its graphics.
**Details:**
- Detail view (from list or download list by clicking preview or part number): preview, properties, matching accessories list.
- Macro viewer opens from the preview for parts having 2D or 3D graphics; switch 2D/3D; 3D gestures: free rotation (drag), zoom (Shift + wheel), predefined viewpoints, isometric perspectives, full-screen and back.
**Acceptance:** The viewer is not offered for parts lacking graphics data.

### CLD-045 Download list `[ext]`
**Shall:** Seized Schematic shall provide a persistent download list gathering parts for bulk actions.
**Details:**
- Add from list or detail (single or multiple selection mode); browser uses an icon, client a menu entry.
- Bulk actions: import (client only), commercial-data export (both), DXF export (browser only).
- "Select all" selects only the currently displayed rows when the page size limit is smaller than the list.
**Acceptance:** With 50 items and a 20-row page, select-all yields 20.

### CLD-046 Insert and import parts (client) `[ext]`
**Shall:** Seized Schematic shall import catalog parts into the local parts database, optionally placing the part right away.
**Details:**
- Entry: list, detail view, download list; single or multiple.
- Import dialog options: import type — add new data only; update existing data only; update existing and add new; replace existing and add new; scope of import; optional protected-fields scheme.
- Insert part: after download the part hangs on the cursor for placement.
- Import: download with a progress bar, then confirm Import to start.
**Acceptance:** "Add new only" leaves existing part data untouched.

### CLD-047 Insert macro `[ext]`
**Shall:** Seized Schematic shall let the user place a catalog logic macro directly from the portal.
**Details:** Client-only; available only for parts having a macro; from list or detail row action; macro downloads and attaches to the cursor.
**Acceptance:** Parts without macro data lack the action.

### CLD-048 Commercial, DXF and data-sheet downloads `[ext]`
**Shall:** Seized Schematic shall export commercial data to CSV, DXF geometry to ZIP, and open the manufacturer's data sheet.
**Details:**
- Commercial data CSV: columns for manufacturer name, part, type and order numbers, product group, descriptive texts, plus links to outside documents; single or multi; list, detail or download list.
- DXF data (browser only): for parts with DXF data type; a drawing of the part structure only (no logic); delivered as ZIP including a readme describing layout; multi-part download supported.
- Data sheet: for standard-conformant parts, opens the manufacturer's website.
**Acceptance:** Exported CSV for three parts has three data rows.

### CLD-049 Part feedback `[ext]`
**Shall:** Seized Schematic shall let users send feedback about a part to its manufacturer.
**Details:** Dialog opened from list or detail; part data prefilled; choose feedback kind, specifics; consent to data protection; contact details taken from the profile; optional extra info; Submit forwards to manufacturer.
**Acceptance:** Submit is disabled until consent is ticked.

### CLD-050 Part request `[ext]`
**Shall:** Seized Schematic shall let users request missing parts from manufacturers and track organization-wide requests.
**Details:**
- Requires "User" role for the request process.
- Start page: request from manufacturer, view all requests.
- Request form: mandatory fields marked with asterisk (set varies with choices), consent to forward contact data, optional extras, Submit.
- If a catalog search finds nothing, a request can be started with the search criteria prefilled.
- Overview with filter, shows requests and status of all organization members; open details by part/type or order number.
- No delivery guarantee or date.
**Acceptance:** A failed search offers "request" with the typed term prefilled.

### CLD-051 Machine documentation viewer: roles and visibility `[later]`
**Shall:** Seized Schematic shall provide a browser/mobile documentation store for machines and plants with four roles.
**Details:**
- Purpose: keep schematics, manuals, maintenance tables etc. available to service staff anywhere; reviewers can report errors through the web viewer integration and engineers publish a new version.
- Layout: navigation bar, workspace, header, documentation details panel.
- Role matrix: scanning a QR code — all four roles. Admin and Designer — add/delete/rename locations; add/delete/rename/move/share/send documentations; edit machine information; link further enclosures; import from inbox; add/delete/rename/move folders; add/delete/move files; add new versions; delete versions; publish a project file to the web viewer. Admin, Designer, User — list older versions, download files. All four — receive documentation in the inbox. Guest — only scan, inbox, nothing else.
- Visibility: Admin sees all documentations in the organization; Designer sees own plus shared; User and Guest see only shared ones.
**Acceptance:** A User cannot see a documentation that was not shared with him.

### CLD-052 QR codes `[later]`
**Shall:** Seized Schematic shall support three QR code kinds: enclosure type-plate, component and documentation.
**Details:**
- Type-plate code: needed to register an enclosure for a first documentation and to link additional enclosures; if the plate was already registered, scanning inside the app opens its documentation; scanning with a phone camera while not signed in goes to the manufacturer's product page.
- Component code: scanned from the enclosure detail (Show all components > Scan component code); components are listed under the enclosure.
- Documentation code: generated automatically per documentation; shown and downloadable in the details; scanning opens the documentation in its organization.
- Sticker: PDF download (PNG by dragging the preview out); optional up to two machine-information items chosen from general machine information; live preview; print and attach. A copy-link action provides the same target as a URL.
**Acceptance:** Sticker with two optional items shows both in preview and in the downloaded PDF.

### CLD-053 Locations, documentations, folders and machine information `[later]`
**Shall:** Seized Schematic shall structure content as Location > Documentation > Folder > File with documentation details.
**Details:**
- Location optional, nestable; selected location highlighted (click again to deselect); deleting a location deletes its content; use unique names for sites.
- Documentation mandatory, may be top-level or below a location.
- Folder optional below documentation/folder; deleting deletes content; the Folder entry is disabled until a documentation exists; likewise File.
- Add entries from the "+" menu offering Location/Documentation/Folder/File; save with a name.
- Details panel: general machine information (editable; contacts, delivery date, installation date, operation date; users can add custom typed fields), recent activities, enclosures (link more via scanning plate or manual data), documentation QR code.
**Acceptance:** Deleting a folder deletes nested files.

### CLD-054 Add documentation wizard `[later]`
**Shall:** Seized Schematic shall create a documentation through a three-step wizard.
**Details:**
- Step 1 Register enclosure: either type-plate data (series, part number, serial number — typed manually or taken from a QR scan by camera or by uploading an image up to 5 MB in jpg/jpeg/png/svg/gif/bmp) or import of a previously exported documentation ZIP (registers the enclosure and adds all contained files). The two modes exclude each other.
- Step 2 Content: documentation name (type-plate mode only), location (change location: pick existing or add new), and one of import folder (browser support varies; name taken from the folder and overrides any typed name) or use template (dropdown of templates); the two are mutually exclusive; ZIP mode skips these.
- Step 3 Summary with sticker preview; "Add documentation"; the dialog stays open and offers next steps; sticker can only be edited later from details.
**Acceptance:** Choosing import folder disables template selection.

### CLD-055 Documentation management and templates `[later]`
**Shall:** Seized Schematic shall list documentations in a management table with actions and provide reusable structure templates.
**Details:**
- Management table: all documentations with extra columns; Location column shows the parent chain, or the documentation name if unlocated; Inbox tab for received documentation.
- Actions (by role): show details, rename, share (within the organization), copy link, send (outside the organization), download (ZIP, re-importable), delete (irreversible).
- Templates (Admin, Designer): name, optional description, structure of folders and subfolders; stored and offered in wizard; deleting a template leaves documentations built from it untouched.
**Acceptance:** Downloaded ZIP can be imported through the wizard to recreate the documentation.

### CLD-056 Sending, receiving, recalling documentation `[later]`
**Shall:** Seized Schematic shall exchange documentation copies with people outside the organization via an inbox.
**Details:**
- Send: only to non-members; one e-mail at a time; optional message; optional attach sticker; the recipient gets a copy that stays in the inbox 30 days.
- Sticker send: only one recipient at a time; digital sticker lets recipient print; a printed sticker passed on becomes active for the recipient; after the recipient imports, the sender's old code becomes invalid and the sender gets a fresh code; a printed sticker is invalid for the recipient unless he generates his own.
- Recall: allowed before import; remove recipient in dialog with confirmation; item vanishes from inbox.
- Receive: import within 30 days; needs Admin or Designer in target organization (prompt to switch organization otherwise); choose organization and location; each documentation can be imported once; recipient is dropped from sender's list after import.
- Reject: only for non-imported ones; irrevocable.
**Acceptance:** After import, the recall control disappears for the sender.

### CLD-057 Sharing documentation `[later]`
**Shall:** Seized Schematic shall share documentations with organization members.
**Details:** Admin/Designer; per-user dropdown "Share"; search by name/e-mail; select-all checkbox; bulk dropdown to apply to selected; multi-documentation share from management table via multi-select mode; Apply.
**Acceptance:** Sharing three documentations with two users in one action creates six grants.

### CLD-058 Files, formats and versions in the documentation viewer `[later]`
**Shall:** Seized Schematic shall store files of many formats with version history.
**Details:**
- Formats: documents (xls, xlsx, doc, docx, txt), images (jpg, jpeg, png, gif, bmp, svg), presentations (ppt, pptx), pdf, zip, project backup archive, automation exchange (aml, aasx), xml, dwg, dsf, dxf, msg, sql.
- Not previewable: xls/xlsx/doc/docx, pptx, zip, sql, msg, aml, aasx, dwg, dxf, dsf; project archives are displayed via the web viewer after publishing.
- Actions: delete, download, move (only inside the same documentation), add comment, add/delete versions; edit and share are not file-level (sharing is documentation-level).
- Add: Admin/Designer; multiple files at once; File entry disabled without documentation.
- Version history list per file.
**Acceptance:** Moving a file to a different documentation is refused.

### CLD-059 Project archives in the documentation viewer `[later]`
**Shall:** Seized Schematic shall upload, open and delete project archives within a documentation, integrated with the web viewer and project storage.
**Details:**
- Upload from desktop client (select one project, a documentation must be selected, upload entry active; client older than the supported generation needs an add-on) or browser (choose File, pick archive, Upload); the archive also goes to data management in the background; duration depends on size.
- Name adopted from the name in the archive when it differs from the file name.
- Same-named projects share one underlying project: changes (e.g. red-lining) show in all copies; UI notes duplicates.
- Open: browser only, via embedded web viewer; first open auto-publishes. In the desktop client use the viewer directly or download and open locally.
- Delete: removes from viewer store, data management and web viewer; irreversible; data-management deletion only removes data-management and web-viewer copies and keeps a backup here, which re-uploads when reopened.
**Acceptance:** Deleting in the documentation viewer removes the project from all three stores.

### CLD-060 Cloud parts library: scope, roles and settings `[ext]`
**Shall:** Seized Schematic shall provide a cloud parts library with Designer and User roles, usable in the browser and the desktop client.
**Details:**
- Central library of parts, edited in browser or client, grouped into collections and shared with colleagues; the client can use a collection as database source.
- Roles — Designer: view (including Drafts), create, duplicate, edit, create variants, import, add to collection, release, delete parts; create/share/edit/delete collections; add/view/release/edit/delete documents; add/release/edit/delete accessory lists and placements; both roles: view released parts, view documents, view accessories, update local data from library*, check for changes*, add a collection as database source*; Designer only: upload from other database*, import from catalog portal. (*client only)
- Quota: organization settings show total storage and use per product; counts Draft and Released; Users cannot see Draft so figures may exceed what they see.
- Interface: header, navigation bar, selection area, working section, settings/debug/help panel.
- Settings: decimal separator (period/comma), decimal places, reset of all user-defined property configurations.
**Acceptance:** Setting comma separator displays 1,5 instead of 1.5.

### CLD-061 Library search and saved filters `[ext]`
**Shall:** Seized Schematic shall search parts, variants, collections, documents and accessories with saved filters.
**Details:**
- Sort by creation date, modification date or alphabet, ascending/descending.
- Search field (part number, type number...).
- Filter: manufacturer, product group, data type, record type, status (Valid/Invalid). Invalid items show a marker.
- Saved filters: apply, Save filter, name, Save; reselect later.
- Parts search also shows catalog-portal results (min five characters; filter settings don't apply to those); from there open in portal or import; a "submit part request" button when nothing found.
**Acceptance:** Typing four characters shows no portal results.

### CLD-062 Library part lifecycle `[ext]`
**Shall:** Seized Schematic shall create, duplicate, release and discard parts with draft/released states and variants.
**Details:**
- Create: part number (mandatory; hint to import from catalog if the number exists there), optional product group, record type, manufacturer, designation, description (translatable); result is Draft.
- Duplicate: new part number; optional "keep collection assignment"; result Draft.
- Release: single part; or all parts of a collection; if references are unreleased an error with link appears and "Release all" releases referenced items too.
- Editing a released part makes it Draft; Discard draft restores last release; history shows last release date, editor and drafts.
- Variants: the first is "1"; additional named with max three characters; list sorted alphanumerically; selecting a part shows merged data of all variants; creating a variant puts the part in Draft; delete variants via icon.
- Delete part: only if not in any collection; referenced elements survive; select-all covers loaded rows only.
**Acceptance:** Deleting a collection member is refused until it is removed from the collection.

### CLD-063 Library part data editing `[ext]`
**Shall:** Seized Schematic shall add, edit and remove properties on parts, organized by data category.
**Details:**
- Add property: pick property, set value; it lands in its category.
- Edit: select category, edit icon, Save. Remove: select category, remove property, Save; part becomes Draft.
- Accessories: a part flagged "is accessory" cannot own accessories; variants may be assigned as accessories of parts/lists by flagging the variant.
- After editing a part already used by a client, client must update from library.
**Acceptance:** Removing a property turns the part to Draft.

### CLD-064 Library import (package and catalog) `[ext]`
**Shall:** Seized Schematic shall import parts from exchange packages and from the catalog portal.
**Details:**
- Package import (parts archive): Browse for the file, optional "release all uploaded", Import; results go into a new collection; from within a collection, import adds to it.
- Catalog quick import: part with all accessories, sub-parts, macros, manufacturer data; confirmation dialog lists data that could be overwritten.
- Custom import: choose accessories, sub-parts, macros (required items marked and always imported), manufacturer data checkbox, summary, Import.
- Same part number: library part is overwritten by catalog data, library-only data is kept.
- Validation: unfilled mandatory fields, unknown units, duplicate names give status Invalid.
**Acceptance:** Importing a package with an unknown unit yields an Invalid element.

### CLD-065 Library integration with the desktop client `[ext]`
**Shall:** Seized Schematic shall let the desktop client consume library collections and upload local parts.
**Details:**
- Use collection: tick library collection in parts settings, choose collection, pick a scheme (create a user-defined one to avoid overwriting existing directories); elements are downloaded, summary shown, imported; the collection becomes database source and is write-protected locally.
- Requires organization login, Designer or User role, subscription license.
- Downloaded data does not auto-update: use update-from-library; delete local library data via menu.
- Upload from other database: popup on part > Upload; options release after upload, upload as part / into new collection / into existing collection; or upload all parts via menu; Designer only; referenced items (documents, accessories) go along; result Draft; same number creates a new version of the existing part marked edited.
**Acceptance:** Editing a library-sourced part locally is blocked.

### CLD-066 Collections `[ext]`
**Shall:** Seized Schematic shall group parts into shareable collections.
**Details:** Create (name, description, optional "shared with all users"); share later via option; users with User role see released parts only; edit name/description; add parts (multi-select with search); remove parts (part stays in library); delete collection; import package into collection.
**Acceptance:** A shared collection hides Draft parts from User role.

### CLD-067 Migration to project data management `[ext]`
**Shall:** Seized Schematic shall migrate a library collection into data-management parts databases and master data via a four-step dialog.
**Details:**
- Step 1: collection (fixed). Step 2: target database (existing or new); only the highest-numbered version per part migrates irrespective of release state (Draft 1.1 beats Released 1.0); existing parts may be overwritten; user-defined properties with an existing identifying name are not re-created and may be misinterpreted if configuration differs. Step 3: choose master-data scheme for macros/images/documents (upload from client if none). Step 4: overview and Migrate.
**Acceptance:** Migrating a part with Released 1.0 and Draft 1.1 yields 1.1.

### CLD-068 Library documents `[ext]`
**Shall:** Seized Schematic shall store documents (data sheets, graphics, macros) attached to parts, with draft/release.
**Details:** Add via Browse; Draft until released; icon for catalog-imported ones; name forbids / : * ? " < > |; runs of slashes collapse; edit, release, discard, delete (references broken); transferred automatically on part upload.
**Acceptance:** A name containing `?` is rejected.

### CLD-069 Library accessory lists and placements `[ext]`
**Shall:** Seized Schematic shall manage accessory lists and accessory placements as library elements.
**Details:**
- List: set of alternative accessory parts linked to parts; placement: positioning of accessories relative to a reference point to help 3D panel layout.
- Create (starts as Draft, then rename and describe), duplicate (name), edit (inline or add property), release, discard draft, delete (references broken); only parts flagged accessory may be added to a list; Draft invisible to User role.
**Acceptance:** Adding a non-accessory part to a list is refused.

### CLD-070 Web project viewer: scope, licensing and access `[ext]`
**Shall:** Seized Schematic shall provide a browser-based project viewer for schematics (2D) and enclosures (3D).
**Details:**
- Features: 2D pages; 3D with hide/show sections, highlights, free rotate; sharing with users and teams; red-lining and green-lining; browser use needs no installation; installable as web app.
- Availability matrix (desktop client / browser): add project yes/yes; create, edit red-lining no/yes; change red-lining status yes/yes; create, edit green-lining no/yes; show/hide red-lining yes/yes; offline view no/yes. Desktop client is for authoring/publishing; browser for reviewers.
- License tiers: demo (sample project only) and free (own projects).
- UI: browser — navigation bar, selection area, header, toolbar; client — embedded.
- Rendering differences between browser and client (fonts, line widths) are acceptable.
**Acceptance:** In the demo tier uploading is disabled.

### CLD-071 Web viewer roles and permissions `[ext]`
**Shall:** Seized Schematic shall apply four roles and project permissions in the web viewer.
**Details:**
- Admin: all projects of the organization. Admin/Designer: add and delete project, share with members/teams, see member list and share list. Admin/Designer/User: version list, older versions, red-lining notification settings. All roles: shared projects (extent limited by permission), offline view, red/green-line overview (Guest sees only own), add/edit/delete own markup. Folder name visible to Admin, Designer, User.
- Permissions: Edit — delete project, versions, offline, folder name, member list/share list, share, markup overview and edit; Limited — same except delete and share; View — offline view and markup creation, markup overview limited to own.
- Role/permission mapping and highest-wins as in sharing model.
**Acceptance:** Guest with View permission sees only own markups.

### CLD-072 Viewer display options, search and settings `[ext]`
**Shall:** Seized Schematic shall provide display controls, full-text search and settings in the web viewer.
**Details:**
- Line width: "real width" vs "uniform width" toggle to make thin lines visible; uniform mode also affects markups.
- Color mode: color, black and white, grayscale.
- Full-text search: pages only (not 3D, not markups; markups have their own search), substring, case-insensitive, no wildcards; can continue after first pass.
- Settings: markup defaults and templates, personal.
**Acceptance:** Searching "x1" finds "X1.2".

### CLD-073 Viewer keyboard shortcuts `[ext]`
**Shall:** Seized Schematic shall provide keyboard navigation in the web viewer.
**Details:**
- Red-lining tools after opening the red area (Alt+R): S sketch, L line, R rectangle, P polygon, T text, A attachment. Green-lining area (Alt+G): S sketch, C check mark.
- Navigation: 1 projects, 2 pages, 3 3D, 4 devices, 5 red-linings, 6 green-linings; Escape closes and Enter opens selection area.
- Workspace: Page Up/Down next/previous page; Alt+S search; U show/hide markups; W uniform/real line width; + - zoom; * 100 percent; F full screen; Ctrl+Z/Y undo/redo; Ctrl+X/C/V cut/copy/paste; Shift+R show representations of selected device.
- Project list: Up/Down to select, Enter to open or mark.
**Acceptance:** Pressing 3 opens the 3D area.

### CLD-074 Adding projects and versions in the viewer `[ext]`
**Shall:** Seized Schematic shall add projects and project versions to the viewer.
**Details:**
- Only a project view is stored; the full archive resides in data management and markup does not affect the archive; adding to the viewer also uploads to data management and vice versa (publish).
- Client: mark the project and add. Browser: pick an archive file and add it; archives written by clients back to a given earliest version are accepted.
- New version: older versions appear in a dropdown; adding a version notifies all grantees by e-mail.
- Elements flagged invisible in the CAD are not shown.
- Publishing from data management loads languages one by one.
**Acceptance:** Adding a second version keeps the first accessible in the older-versions list.

### CLD-075 Sharing projects in the viewer `[ext]`
**Shall:** Seized Schematic shall share viewer projects with internal users or teams and optionally limit the period.
**Details:** Share dialog with Internal users / Teams areas; permission dropdown; search by name/e-mail; period option; Apply; revocation notifies nobody; teams require subscription licensing; also shared in data management; same permission rules as sharing model.
**Acceptance:** Revoking removes access with no mail sent.

### CLD-076 Deleting projects and versions in the viewer `[ext]`
**Shall:** Seized Schematic shall delete only the viewer's project view, whole project or individual versions.
**Details:** Delete project: removes all versions and their markups, archive stays in data management (without markup). Delete latest version: older versions and their markups stay. Delete older version: via icon in Older versions list. Re-adding a deleted project creates version one and overwrites the same-named project in data management.
**Acceptance:** After deleting the latest version, version N-1 becomes current with markups intact.

### CLD-077 Offline view `[ext]`
**Shall:** Seized Schematic shall let browser users cache projects for offline viewing.
**Details:** Browser only; per project switch to offline (confirm); preparation progress in notifications; marked with an icon; offline means no co-editing, no new changes and no editing; bookmarking the app address beforehand allows access without connection; Online view reverses it after confirmation.
**Acceptance:** Going offline disables markup tools.

### CLD-078 Red-lining basics and drawing `[ext]`
**Shall:** Seized Schematic shall provide red-lining comments consisting of multiple elements on schematic pages.
**Details:**
- Comments are visible to other project users, except that Guest-role or View-permission users do not see those of others.
- Created only in the browser. Red pen then a tool; as many elements as desired; tools: sketch, line, rectangle, polygon, text, attachment; tools can switch mid-markup.
- Active red-lining shown in top bar; completing it (complete icon, setting status Review, selecting another, or starting a new one) closes it without deleting; one red-lining per independent comment.
- Properties panel: description (typed or template), status, element list, history (a departed member's name is dropped), delete.
- Read/unread: unread have a gray dot; click makes read, click dot makes unread again; "mark all read".
- Show/hide toggle on pages; markups reappear automatically on new markup, navigating between markups or project update (client) / new markup or element (browser).
- Delete: individual — only creator and only in Draft; all — Admin only, dialog with checkbox choosing red-linings and/or green-linings for the current version.
**Acceptance:** A non-creator cannot delete a Draft red-lining.

### CLD-079 Red-lining status workflow `[ext]`
**Shall:** Seized Schematic shall give each red-lining a status: Draft, Review, Approved, Done, Rejected.
**Details:**
- Initial Draft: editable, deletable by creator, visible to anyone with role and permission.
- Change in property panel, optionally with a comment (typed or template), saved; or drag between status columns in the overview.
- Setting Review mails the project owner/uploader (and configured notifiers); setting Rejected mails the creator.
**Acceptance:** Rejecting sends one mail to the creator.

### CLD-080 Red-lining settings and notifications `[ext]`
**Shall:** Seized Schematic shall provide personal markup defaults, shared text templates and e-mail notification routing.
**Details:**
- Default pen selection (personal): red pen auto-selected when a tool is clicked without pen; green-lining still possible.
- Description templates and status-comment templates: enable per user; create/edit templates (organization-wide library); selecting one as default is personal; templates editable after insertion; long templates scroll on touch devices.
- Notifications at project level: users/teams chosen with Notify; apply whenever any red-lining enters Review; teams with over 100 members are excluded; Admin/Designer/User may block themselves, others cannot remove a blocked user; only project owner or Admin can unblock Designer/User.
- At red-lining level: extra recipients; project-level recipients cannot be removed here.
- Recipients must already have the project shared.
- Per-red-lining assignee receives mail upon Review.
**Acceptance:** A team of 101 members cannot be added as notification target.

### CLD-081 Green-lining `[ext]`
**Shall:** Seized Schematic shall provide green-lining personal progress marks.
**Details:**
- Browser only; invisible in the desktop client. Green pen then sketch or check mark (size set by click-drag).
- No status, no comments. Properties: creator, creation date, last editor, modification date, delete.
- Visibility Public (anyone with project access) or Private (creator and Admin); marked by an icon; disabling Private makes Public; default visibility and default-pen preference are personal settings and can be overridden per item.
- Delete one via property panel; delete all (Admin only) via dialog with greenlining checkbox for current version.
**Acceptance:** A private green-lining is invisible to another Designer.

### CLD-082 3D area `[ext]`
**Shall:** Seized Schematic shall present an interactive 3D view of enclosures.
**Details:** Mouse: wheel zoom, left-drag rotate, right-drag pan. Touch: two-finger pinch zoom, one-finger rotate, two-finger drag pan. Controls: reset to initial view, hide object on click, show all again. Navigation cube: click faces, edges, corners for orthogonal and isometric views; the view animates in sync.
**Acceptance:** Clicking a cube corner gives an isometric view.
