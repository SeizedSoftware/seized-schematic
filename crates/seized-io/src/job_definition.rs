//! Reading job definitions (`.jmx`, T11.8, ADR-0178; spec ECS-033, ECS-035, ECS-040, ECS-048,
//! ECC-039) into `seized_core::config_job::Job`: the XML declaration required, a byte-order
//! mark refused, commented-out actions gone with their comments, nested action blocks
//! flattened in document order, fragments included with `xi:include` (ECS-034, ADR-0199)
//! and the mutexes of the job server read (ECS-037); the job server's triggers are refused by
//! name until T11.55.

use std::path::{Path, PathBuf};

use roxmltree::{Document, Node};
use seized_core::config_job::{Action, DEFAULT_JSON_KEY, FileTrigger, Job, WebTrigger};

fn at(doc: &Document, n: &Node, message: impl std::fmt::Display) -> String {
    format!("line {}: {message}", doc.text_pos_at(n.range().start).row)
}

fn elements<'a, 'i>(n: &Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(Node::is_element)
}

/// The `value` of the single child `name` of `n`, if there is one.
fn value(doc: &Document, n: &Node, name: &str) -> Result<Option<String>, String> {
    let mut found = elements(n).filter(|c| c.tag_name().name() == name);
    let Some(c) = found.next() else {
        return Ok(None);
    };
    if found.next().is_some() {
        return Err(at(doc, &c, format!("a second {name}")));
    }
    c.attribute("value")
        .map(|v| Some(v.to_string()))
        .ok_or_else(|| at(doc, &c, format!("{name} needs a value")))
}

/// The XInclude namespace (ECS-034).
const XINCLUDE: &str = "http://www.w3.org/2001/XInclude";

/// Where includes are resolved: the including file's folder and the files on the way there.
struct Includes {
    base: Option<PathBuf>,
    chain: Vec<PathBuf>,
}

/// Reads job definition `text` (ECS-033); it cannot include fragments, having no folder to
/// resolve them in.
pub fn parse(text: &str) -> Result<Job, String> {
    read(
        text,
        &mut Includes {
            base: None,
            chain: Vec::new(),
        },
    )
}

/// Reads the job definition file `path`, fragments it includes resolved relative to it
/// (ECS-034).
pub fn parse_file(path: &Path) -> Result<Job, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    read(
        &text,
        &mut Includes {
            base: path.parent().map(Path::to_path_buf),
            chain: vec![canonical(path)],
        },
    )
    .map_err(|e| format!("{}: {e}", path.display()))
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn read(text: &str, inc: &mut Includes) -> Result<Job, String> {
    if text.starts_with('\u{feff}') {
        return Err("a job definition is UTF-8 without a byte-order mark".into());
    }
    if !text.trim_start().starts_with("<?xml") {
        return Err("a job definition begins with an XML declaration".into());
    }
    let doc = Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if root.tag_name().name() != "jobdefinition" {
        return Err(at(&doc, &root, "the root element is jobdefinition"));
    }
    let attr = |name: &str| root.attribute(name).map(str::to_string);
    let mut job = Job {
        name: attr("name").ok_or_else(|| at(&doc, &root, "a job needs a name"))?,
        model: attr("model").ok_or_else(|| at(&doc, &root, "a job needs a model"))?,
        priority: attr("priority"),
        worker_mutex: attr("workerMutex").filter(|m| !m.trim().is_empty()),
        global_mutex: attr("globalMutex").filter(|m| !m.trim().is_empty()),
        success_mail: seized_core::mail::recipients(
            &attr("successMailRecipients").unwrap_or_default(),
        ),
        failed_mail: seized_core::mail::recipients(
            &attr("failedMailRecipients").unwrap_or_default(),
        ),
        continue_on_error: root.attribute("continueOnError") == Some("true"),
        ..Job::default()
    };
    let mut actions_seen = false;
    for c in elements(&root) {
        match c.tag_name().name() {
            "fileTrigger" | "filetrigger" => {
                if job.file_trigger.is_some() {
                    return Err(at(&doc, &c, "a second file trigger"));
                }
                job.file_trigger = Some(FileTrigger {
                    incoming: value(&doc, &c, "incomingFolder")?
                        .ok_or_else(|| at(&doc, &c, "a file trigger needs an incomingFolder"))?,
                    output: value(&doc, &c, "outputFolder")?,
                    failed: value(&doc, &c, "failedFolder")?,
                    filter: value(&doc, &c, "filter")?
                        .ok_or_else(|| at(&doc, &c, "a file trigger needs a filter"))?,
                });
            }
            "actions" => {
                if actions_seen {
                    return Err(at(&doc, &c, "a second actions block"));
                }
                actions_seen = true;
                actions(&doc, &c, &mut job.actions, inc)?;
            }
            "webServiceTrigger" | "webservicetrigger" => {
                if job.web_trigger.is_some() {
                    return Err(at(&doc, &c, "a second web service trigger"));
                }
                let port = value(&doc, &c, "port")?
                    .ok_or_else(|| at(&doc, &c, "a web service trigger needs a port"))?;
                let port = port
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|p| *p > 0)
                    .ok_or_else(|| at(&doc, &c, format!("{port} is no port (1 to 65535)")))?;
                job.web_trigger = Some(WebTrigger {
                    json_alias: value(&doc, &c, "jsonAlias")?
                        .filter(|a| !a.trim().is_empty())
                        .unwrap_or_else(|| DEFAULT_JSON_KEY.to_string()),
                    output: value(&doc, &c, "outputFolder")?,
                    failed: value(&doc, &c, "failedFolder")?,
                    port,
                });
            }
            // ECS-049: before the actions, one status page, relative.
            "custom" => {
                if actions_seen {
                    return Err(at(&doc, &c, "custom comes before the actions"));
                }
                if job.status_page.is_some() {
                    return Err(at(&doc, &c, "a second custom block"));
                }
                let page = value(&doc, &c, "statusPage")?
                    .ok_or_else(|| at(&doc, &c, "custom needs a statusPage"))?;
                let p = page.trim();
                if Path::new(p).is_absolute() || p.starts_with('/') || p.starts_with('\\') {
                    return Err(at(
                        &doc,
                        &c,
                        format!("{p}: the status page is relative to the repository folder"),
                    ));
                }
                job.status_page = Some(p.to_string());
            }
            t => return Err(at(&doc, &c, format!("{t} cannot be in jobdefinition"))),
        }
    }
    if job.file_trigger.is_some() && job.web_trigger.is_some() {
        return Err(at(
            &doc,
            &root,
            "a job has a file trigger or a web service trigger, not both",
        ));
    }
    if !actions_seen {
        return Err(at(&doc, &root, "a job needs an actions block"));
    }
    Ok(job)
}

fn actions(
    doc: &Document,
    n: &Node,
    out: &mut Vec<Action>,
    inc: &mut Includes,
) -> Result<(), String> {
    for c in elements(n) {
        match c.tag_name().name() {
            "action" => out.push(Action {
                name: c
                    .attribute("name")
                    .ok_or_else(|| at(doc, &c, "an action needs a name"))?
                    .to_string(),
                arguments: c
                    .attribute("arguments")
                    .ok_or_else(|| at(doc, &c, "an action needs arguments"))?
                    .to_string(),
            }),
            "actions" => actions(doc, &c, out, inc)?,
            "include" => include(doc, &c, out, inc)?,
            t => return Err(at(doc, &c, format!("{t} cannot be in actions"))),
        }
    }
    Ok(())
}

/// The actions of the fragment `n` includes, in its place (ECS-034).
fn include(
    doc: &Document,
    n: &Node,
    out: &mut Vec<Action>,
    inc: &mut Includes,
) -> Result<(), String> {
    if n.tag_name().namespace() != Some(XINCLUDE) {
        return Err(at(
            doc,
            n,
            format!("include belongs to the XInclude namespace ({XINCLUDE})"),
        ));
    }
    if elements(n).next().is_some() {
        return Err(at(doc, n, "an include has no children"));
    }
    let href = n
        .attribute("href")
        .ok_or_else(|| at(doc, n, "an include needs an href"))?;
    let path = match href.strip_prefix("file:///") {
        // `file:///C:/x` on Windows, `file:///srv/x` elsewhere.
        Some(rest) if rest.contains(':') => PathBuf::from(rest),
        Some(rest) => PathBuf::from(format!("/{rest}")),
        None => {
            let base = inc.base.as_ref().ok_or_else(|| {
                at(
                    doc,
                    n,
                    "a definition read without its file includes nothing",
                )
            })?;
            base.join(href)
        }
    };
    let key = canonical(&path);
    if inc.chain.contains(&key) {
        return Err(at(doc, n, format!("{href} includes itself")));
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| at(doc, n, format!("{}: {e}", path.display())))?;
    let fragment = Document::parse(&text).map_err(|e| at(doc, n, format!("{href}: {e}")))?;
    let mut inner = Includes {
        base: path.parent().map(Path::to_path_buf),
        chain: inc.chain.iter().cloned().chain([key]).collect(),
    };
    actions(&fragment, &fragment.root_element(), out, &mut inner)
        .map_err(|e| at(doc, n, format!("{href}: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOB: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<jobdefinition name="='Order ' + trigger.fileName" model="=trigger.filePath" continueOnError="true">
  <fileTrigger>
    <incomingFolder value="in"/>
    <outputFolder value="out"/>
    <filter value="*.sscm"/>
  </fileTrigger>
  <actions>
    <action name="config.set_value" arguments="List{'P.M1', 'A', '1'}"/>
    <!-- <action name="config.set_value" arguments="List{'P.M1', 'A', '9'}"/> -->
    <actions>
      <action name="config.set_value" arguments="'P.M1', 'B', '2'"/>
    </actions>
    <action name="config.save" arguments=""/>
  </actions>
</jobdefinition>"#;

    #[test]
    fn a_definition_reads_with_its_active_actions_in_order() {
        // ECS-033 AC: the commented-out action is gone; three run, in document order.
        let j = parse(JOB).unwrap();
        assert_eq!(j.name, "='Order ' + trigger.fileName");
        assert_eq!(j.model, "=trigger.filePath");
        assert!(j.continue_on_error);
        let t = j.file_trigger.unwrap();
        assert_eq!(
            (
                t.incoming.as_str(),
                t.output.as_deref(),
                t.failed,
                t.filter.as_str()
            ),
            ("in", Some("out"), None, "*.sscm")
        );
        let names: Vec<(&str, &str)> = j
            .actions
            .iter()
            .map(|a| (a.name.as_str(), a.arguments.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("config.set_value", "List{'P.M1', 'A', '1'}"),
                ("config.set_value", "'P.M1', 'B', '2'"),
                ("config.save", "")
            ]
        );
    }

    #[test]
    fn fragments_are_included_in_place() {
        // ECS-034 AC: a fragment of three update-extension actions runs in place, in order;
        // relative (sub-folder, parent) and absolute hrefs; nested fragments; cycles refused.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("jobs");
        std::fs::create_dir_all(dir.join("parts")).unwrap();
        std::fs::write(
            dir.join("parts/update.xml"),
            "<actions>\n  <action name=\"config.update_extensions\" arguments=\"'P.A'\"/>\n  <action name=\"config.update_extensions\" arguments=\"'P.B'\"/>\n  <actions><action name=\"config.update_extensions\" arguments=\"'P.C'\"/></actions>\n</actions>",
        )
        .unwrap();
        std::fs::write(
            tmp.path().join("save.xml"),
            "<fragment><actions><action name=\"config.save\" arguments=\"\"/></actions></fragment>",
        )
        .unwrap();
        let absolute = format!(
            "file:///{}",
            tmp.path()
                .join("save.xml")
                .display()
                .to_string()
                .trim_start_matches('/')
        );
        let main = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<jobdefinition name="n" model="m" workerMutex="ecad" failedMailRecipients="a@x.org, b@x.org" xmlns:xi="http://www.w3.org/2001/XInclude">
  <actions>
    <action name="first" arguments=""/>
    <xi:include href="parts/update.xml"/>
    <action name="last" arguments=""/>
    <xi:include href="{absolute}"/>
  </actions>
</jobdefinition>"#
        );
        let file = dir.join("main.jmx");
        std::fs::write(&file, main).unwrap();
        let j = parse_file(&file).unwrap();
        let order: Vec<String> = j
            .actions
            .iter()
            .map(|a| format!("{} {}", a.name, a.arguments))
            .collect();
        assert_eq!(
            order,
            [
                "first ",
                "config.update_extensions 'P.A'",
                "config.update_extensions 'P.B'",
                "config.update_extensions 'P.C'",
                "last ",
                "config.save "
            ]
        );
        assert_eq!(j.worker_mutex.as_deref(), Some("ecad"));
        assert!(j.success_mail.is_empty());
        // ECS-038: the comma-separated recipients.
        assert_eq!(j.failed_mail, ["a@x.org", "b@x.org"]);
        assert_eq!(j.global_mutex, None);
        // The text alone has no folder to resolve the include in.
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(parse(&text).unwrap_err().contains("includes nothing"));
        // A fragment including its includer is refused.
        std::fs::write(
            dir.join("loop.xml"),
            "<actions xmlns:xi=\"http://www.w3.org/2001/XInclude\"><xi:include href=\"loop.xml\"/></actions>",
        )
        .unwrap();
        let looping = r#"<?xml version="1.0"?><jobdefinition name="n" model="m"><actions><xi:include xmlns:xi="http://www.w3.org/2001/XInclude" href="loop.xml"/></actions></jobdefinition>"#;
        std::fs::write(dir.join("loop.jmx"), looping).unwrap();
        assert!(
            parse_file(&dir.join("loop.jmx"))
                .unwrap_err()
                .contains("includes itself")
        );
        // An include outside the XInclude namespace, or with children, is refused.
        let plain = r#"<?xml version="1.0"?><jobdefinition name="n" model="m"><actions><include href="x"/></actions></jobdefinition>"#;
        assert!(parse(plain).unwrap_err().contains("XInclude namespace"));
    }

    #[test]
    fn a_web_service_trigger_reads_its_alias_folders_and_port() {
        // ECS-042: the JSON alias (default json), the folders and the port.
        let j = parse(r#"<?xml version="1.0"?><jobdefinition name="n" model="m"><webServiceTrigger><jsonAlias value="order"/><outputFolder value="out"/><failedFolder value="bad"/><port value="8686"/></webServiceTrigger><actions/></jobdefinition>"#).unwrap();
        let w = j.web_trigger.unwrap();
        assert_eq!(
            (
                w.json_alias.as_str(),
                w.output.as_deref(),
                w.failed.as_deref(),
                w.port
            ),
            ("order", Some("out"), Some("bad"), 8686)
        );
        let j = parse(r#"<?xml version="1.0"?><jobdefinition name="n" model="m"><webServiceTrigger><port value="1"/></webServiceTrigger><actions/></jobdefinition>"#).unwrap();
        assert_eq!(j.web_trigger.unwrap().json_alias, "json");
    }

    #[test]
    fn a_custom_status_page_is_relative() {
        // ECS-049 AC: a relative page is read; an absolute path is refused.
        let def = |page: &str| {
            format!(
                r#"<?xml version="1.0"?><jobdefinition name="n" model="m"><custom><statusPage value="{page}"/></custom><actions/></jobdefinition>"#
            )
        };
        assert_eq!(
            parse(&def("pages/status.html"))
                .unwrap()
                .status_page
                .as_deref(),
            Some("pages/status.html")
        );
        assert!(
            parse(&def("/srv/status.html"))
                .unwrap_err()
                .contains("relative")
        );
        let late = r#"<?xml version="1.0"?><jobdefinition name="n" model="m"><actions/><custom><statusPage value="s.html"/></custom></jobdefinition>"#;
        assert!(parse(late).unwrap_err().contains("before the actions"));
    }

    #[test]
    fn malformed_definitions_are_refused() {
        // ECS-033 AC: without the header the file is invalid.
        let body = JOB.split_once("?>").unwrap().1;
        assert!(parse(body).unwrap_err().contains("XML declaration"));
        assert!(
            parse(&format!("\u{feff}{JOB}"))
                .unwrap_err()
                .contains("byte-order")
        );
        for (xml, what) in [
            (
                "<jobdefinition model='m'><actions/></jobdefinition>",
                "needs a name",
            ),
            (
                "<jobdefinition name='n' model='m'/>",
                "needs an actions block",
            ),
            (
                "<jobdefinition name='n' model='m'><actions/><webServiceTrigger/></jobdefinition>",
                "needs a port",
            ),
            (
                "<jobdefinition name='n' model='m'><actions/><webServiceTrigger><port value='0'/></webServiceTrigger></jobdefinition>",
                "no port",
            ),
            (
                "<jobdefinition name='n' model='m'><fileTrigger><incomingFolder value='i'/></fileTrigger><actions/></jobdefinition>",
                "needs a filter",
            ),
            (
                "<jobdefinition name='n' model='m'><actions><action name='x'/></actions></jobdefinition>",
                "needs arguments",
            ),
        ] {
            let e = parse(&format!("<?xml version=\"1.0\"?>\n{xml}")).unwrap_err();
            assert!(e.contains(what), "{xml}: {e}");
        }
    }
}
