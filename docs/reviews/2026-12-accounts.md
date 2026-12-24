# Security review: accounts and sign-in (T14.30, pull request 49)

2026-12-24, before the merge. The reviewer had the change and the specification, not the author's reasoning, and read the
code without running it. Scope: registration, sign-in, OpenID Connect, organizations, roles, invitations, directory,
tokens, and what of the older server they open to new people. No route without a check of the organization was found.
Decisions that follow from it are in [ADR-0301](../adr/0301-accounts-and-organizations.md),
[ADR-0302](../adr/0302-openid-connect.md) and [ADR-0311](../adr/0311-job-results-and-workers.md).

| | Finding | Answer | Test |
|---|---|---|---|
| High | A stolen sign-in made an endless token that no list showed | needs a proof; every token is listed and can be deleted | `a_sign_in_makes_no_token_without_a_proof_and_a_name` |
| High | Tokens made for an address went on working after its owner registered | they end | `tokens_made_for_a_member_end_when_the_person_comes` |
| High | On an open server a stranger could run a worker: read result folders, set mail senders, supply pages | company organizations only; result folders per organization; sender is the operator's | `a_free_organization_runs_no_workers_and_mails_no_strangers`, `several_organizations_name_their_own_result_folders`, `mails_come_from_the_operator_and_a_refused_one_waits` |
| Medium | An address a foreign directory claims was enough to join a company | needs a confirmed address | `a_directorys_word_makes_nobody_a_colleague` |
| Medium | A manager could lock out the main administrator with the directory policy | main administrator only; the operator can undo it | `only_the_main_administrator_decides_whose_directory_counts` |
| Medium | Codes of six digits, shared by all requests for an address, could be guessed | twelve letters where an account opens; counted per request | `a_code_for_somebodys_account_is_not_guessed` |
| Medium | Wrong passwords locked anybody out | counted per address and client | `somebody_elses_wrong_passwords_lock_nobody_out` |
| Medium | Invitations without limit | limits per address and organization | `an_invitation_is_not_repeated_without_end` |
| Medium | Strangers could fill disk and memory | limits per client, on bodies, mails and free storage | `nobody_fills_the_disk_without_a_sign_in`, `one_client_tries_few_addresses`, `a_free_organization_has_so_much_storage` |
| Medium | Password hashes, providers and directories shared a few places, so one slow provider stopped all sign-ins | places of their own, with a time limit | none: read |
| Medium | A mail the relay refuses was tried for ever, before all others | later and later, then given up | `mails_come_from_the_operator_and_a_refused_one_waits` |
| Medium | A link could talk somebody into approving a stranger's program | the person types the code and proves themselves; a program approves none | `a_program_lets_in_no_other_and_a_person_proves_themselves_first` |
| Medium | A provider's old sign-in counted as a proof | `auth_time` is required | `a_proof_needs_a_fresh_sign_in_at_the_provider` |
| Medium | Removed members went on getting mails | joined members only | `mails_go_to_members_who_are_still_there` |
| Low | Sign-in during a change of password; refresh of a directory during a change of organization | checked again when written | none: read |
| Low | All members saw the list of members and teams | needs a role that works with it | `the_members_are_for_those_who_work_with_them` |
| Low | Another site could sign somebody out | needs the page's header | `another_site_signs_nobody_out` |
| Low | A neighbouring subdomain could plant a cookie | `__Host-` cookies | `over_https_no_neighbour_plants_a_cookie` |
| Low | Removing the password removed two factors | two factors go first, with a code | `two_factors_go_only_with_a_code` |
| Low | Managers of members read the mails of orders | needs the administrator of the data too | `the_members_are_for_those_who_work_with_them` |
| Low | A removed member came back with the organization's numbers | by invitation only | `who_left_gets_no_mail_and_does_not_come_back_alone` |
| Low | An older `server.db` stayed readable for others | closed at every start | `an_older_database_is_closed_to_others` |
| Low | After the conversion nobody could change a wrong main administrator | `company --main-administrator` | `only_the_main_administrator_decides_whose_directory_counts` |
| Low | A reassigned mail address revives the old membership; secrets in clear text in `server.db` | accepted, ADR-0301 | |
| Suspected | Keys that Entra ID publishes for one tenant only were taken for any | the key's own issuer is checked | `a_key_counts_for_its_own_issuer` |

The named tests fail on the reviewed version and pass on the corrected one, two excepted that need its new options
(`a_free_organization_has_so_much_storage`, `several_organizations_name_their_own_result_folders`).

Not covered: Entra ID and Google were never tried for real.

## The rest of the server

2026-12-24, with the browser pages, the program's side and the assistant. Read by their author, who knows them: this is
no second pair of eyes, unlike the review above. Scope: library, catalog, viewer, markups, orders, production, storage,
jobs, downloads, mails, pages, assistant, and how uploaded projects and databases are opened. The tests are in
`crates/seized-server/tests/file_security.rs`; each failed before its fix.

| | Finding | Answer | Test |
|---|---|---|---|
| Critical | An element of the library could name its own document: a Designer read, and removed, any file the server can reach, `server.db` included. Older than the accounts | a document comes from an upload only; what is no hash names no file | `a_library_element_names_no_file_of_its_own_choice` |
| Medium | Files of replaced releases and discarded drafts stayed for ever and counted for nobody | removed with their last use | `documents_released_or_discarded_leave_no_file_behind` |
| Medium | An uploaded project, parts database or model could hold a view that never ends in the place of a table | databases with views, triggers or virtual tables are refused | `a_database_that_brings_queries_is_refused` |
| Medium | Uploads at the same time passed the storage of a free organization | what is left is checked again after the upload | none: read |
| Medium | The viewer's search held the database, and with it everybody, while it read a project | reads beside it | none: read |
| Low | Guests started, stopped and removed jobs | needs the role User | `a_guest_starts_no_jobs` |
| Low | Users saw what is wrong with a draft they do not see | told with the draft only | none: read |

Accepted:
* A Designer who knows the production administration's code chooses its mail server, which may be any address the server
  reaches. Companies only.
* The code of the production administration and the PINs of workplaces can be tried without limit by members. They keep
  colleagues apart; they are no protection from an attacker, who needs to be a member first. Since the
  [review of the routes](2026-12-server-routes.md) tries are counted.
* Rows in the database (chats, orders, markups) do not count against a free organization's storage; bodies are limited.
  Orders do since the review of the routes.
* What a file or a comment says can mislead the assistant (ADR-0323). It reads what the member may read, and changes only
  the open project, in steps to undo.
