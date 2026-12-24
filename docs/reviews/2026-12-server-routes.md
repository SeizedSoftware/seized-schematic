# Security review: every route of the server and the other listeners (T14.33)

2026-12-24, by a reader who wrote none of it. Scope: all 236 routes of `seized-server`, and what else listens: the web
configurator, the job workers, the remote control and its HTTP actions, and the MCP server. For each route: whether it asks
for a sign-in and a role, whether it looks at the organization, what files it names, which tokens and links open it, whom
it calls, and what a guest reaches.

`crates/seized-server/tests/routes.rs` now holds a list of whom each route answers. It asks every registered route as nine
kinds of caller, from nobody to the main administrator, and fails when one answers somebody else or is in no list. **A new
route goes into the list of those who may ask it.** What a caller may do with one project or file is the storage's and
viewer's own question, in their tests.

| | Finding | Answer | Test |
|---|---|---|---|
| High | Whoever may start jobs named any file of the worker's computer as what started one; the job then filed or deleted it | only a file the definition's trigger waits for | `a_job_takes_no_file_its_trigger_does_not_wait_for` |
| Medium | A role taken away while a file was being sent still counted when it was stored: schemes, library documents, parts databases, configurator models, orders | asked again when it is stored | `a_right_lost_during_an_upload_is_lost_for_it`; orders and new databases: read |
| Medium | A copy for an older version replaced whatever project had its name, somebody else's too | needs the right to delete it | `a_copy_for_an_older_version_replaces_no_project_of_somebody_else` |
| Medium | The viewer's files of a deleted project stayed for ever and counted for nobody | removed with it | `what_the_viewer_showed_goes_with_the_project` |
| Medium | Orders did not count as storage of a free organization | they do | `orders_count_as_storage_too` |
| Medium | A form for the viewer, read whole into memory, could be as large as any upload | 256 MB | `a_viewer_form_has_its_own_limit` |
| Medium | The production access code and the PINs of workplaces have four digits and could be tried without end | five tries, then longer and longer waits | `the_access_code_and_the_pins_are_not_found_by_trying` |
| Low | Guests signed in at workplaces and read the settings of production | for users of production | `every_route_answers_only_whom_it_is_for` |
| Low | Jobs with a web trigger could be queued without end, without a sign-in | 300 an hour per client | `one_client_does_not_fill_the_queue_without_a_sign_in` |
| Low | Guests saw the address a job's result goes to, which can hold a key | users only | `a_guest_does_not_see_where_a_result_goes` |
| Low | Members a project is no longer shared with went on getting its mails | they get none | `a_member_the_project_is_no_longer_shared_with_gets_no_mail` |
| Low | A client of the MCP server that knew the session of another could use or end it | a session is its client's own | `a_client_uses_no_session_of_another` |
| Low | A project restored from a backup could take the place of one outside its folder, by its name | the name is checked first | `a_restored_project_takes_the_place_of_none_outside_its_folder` |
| Low | A line break in an attachment's name wrote headers into a mail | replaced | `mails_are_checked_and_written_as_mime` |
| Low | New folders took names that renaming refuses | the same rule | `members_teams_tokens_and_folders` |

Left as it is:

* Guests of data management see the jobs, and download parts databases, configurator models and schemes of their own
  organization.
* A token for one product also reads the names of the members and teams.
* Two companies on one server whose jobs have the same name and a web trigger share that address.
* The MCP server takes short tokens that somebody types; those the program makes are long.

Files the viewer left behind before this stay until somebody removes them.

Not covered: the scripts of the browser pages for accounts, assistant, jobs and downloads were searched for inserted HTML
but not read; the client side in `seized-cloud`, the server's command line and part of the MCP tools were not read.
