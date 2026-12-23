//! The operating system's users and groups (ADR-0272; spec PART-042): who is signed in, the
//! groups they belong to, and the accounts rights management imports from.
//!
//! The system's own tools are asked, by their full path: a program of the same name on the
//! user's search path would otherwise decide which rights they get.

use std::process::Command;

/// The signed-in account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Identity {
    /// The account's name, on Windows with its domain or computer (`DOMAIN\name`).
    pub name: String,
    pub groups: Vec<String>,
}

/// A user or group the system knows.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    /// Users before groups.
    pub group: bool,
    pub name: String,
    pub description: String,
}

/// What a system tool prints, without a console window flashing up.
fn output(c: &mut Command) -> Result<String, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    let tool = c.get_program().to_string_lossy().into_owned();
    let out = c.output().map_err(|e| format!("{tool}: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{tool}: {}", why.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The entries whose name or description contains `find`, case aside, users first.
fn matching(mut all: Vec<Entry>, find: &str) -> Vec<Entry> {
    let find = find.trim().to_lowercase();
    all.retain(|e| {
        e.name.to_lowercase().contains(&find) || e.description.to_lowercase().contains(&find)
    });
    all.sort();
    all.dedup();
    all
}

pub use system::{entries, identity};

#[cfg(windows)]
mod system {
    use super::*;

    /// Windows PowerShell where Windows installs it; the environment names another place only
    /// where there is none.
    fn powershell(script: &str) -> Command {
        const TOOL: &str = r"System32\WindowsPowerShell\v1.0\powershell.exe";
        let usual = std::path::Path::new(r"C:\Windows").join(TOOL);
        let tool = if usual.is_file() {
            usual
        } else {
            std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(TOOL)
        };
        let mut c = Command::new(tool);
        c.args(["-NoProfile", "-NonInteractive", "-Command"]);
        c.arg(format!(
            "[Console]::OutputEncoding = [Text.Encoding]::UTF8; {script}"
        ));
        c
    }

    /// The signed-in account: its name, then its groups, from the sign-in token, which holds
    /// the directory's groups also without the directory in reach.
    pub fn identity() -> Result<Identity, String> {
        let text = output(&mut powershell(
            "$me = [Security.Principal.WindowsIdentity]::GetCurrent(); $me.Name; \
             foreach ($g in $me.Groups) { \
             try { $g.Translate([Security.Principal.NTAccount]).Value } catch { } }",
        ))?;
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
        Ok(Identity {
            name: lines.next().ok_or("Windows names no user")?.to_string(),
            groups: lines.map(String::from).collect(),
        })
    }

    /// The computer's users and groups and, on a computer of a domain, up to 200 of each of
    /// the domain's whose account name contains `find`.
    pub fn entries(find: &str) -> Result<Vec<Entry>, String> {
        // `find` goes in as a variable, never as part of the script.
        let mut c = powershell(
            "$name = { param($sid) $sid.Translate([Security.Principal.NTAccount]).Value }; \
             foreach ($u in Get-LocalUser) { \"u`t$(& $name $u.SID)`t$($u.FullName)\" }; \
             foreach ($g in Get-LocalGroup) { \"g`t$(& $name $g.SID)`t$($g.Description)\" }; \
             if ((Get-CimInstance Win32_ComputerSystem).PartOfDomain) { \
             foreach ($k in @(@('u', '(&(objectCategory=person)(objectClass=user)'), \
             @('g', '(&(objectCategory=group)'))) { \
             $s = [adsisearcher]($k[1] + '(samAccountName=*' + $env:SEIZED_FIND + '*))'); \
             $s.SizeLimit = 200; \
             foreach ($r in $s.FindAll()) { \
             $sid = New-Object Security.Principal.SecurityIdentifier([byte[]]$r.Properties['objectsid'][0], 0); \
             \"$($k[0])`t$(& $name $sid)`t$($r.Properties['displayname'])\" } } }",
        );
        c.env("SEIZED_FIND", ldap_escaped(find.trim()));
        Ok(matching(tabbed(&output(&mut c)?), find))
    }
}

/// `text` inside an LDAP filter (RFC 4515): what the filter's own syntax uses, escaped.
#[cfg_attr(not(windows), allow(dead_code))]
fn ldap_escaped(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '*' | '(' | ')' | '\\' | '\0' => format!("\\{:02x}", c as u32),
            c => c.to_string(),
        })
        .collect()
}

/// The lines `u|g`, name and description, tab-separated.
#[cfg_attr(not(windows), allow(dead_code))]
fn tabbed(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.trim_end().splitn(3, '\t');
            let group = f.next()? == "g";
            let name = f.next().filter(|n| !n.is_empty())?.to_string();
            let description = f.next().unwrap_or_default().to_string();
            Some(Entry {
                group,
                name,
                description,
            })
        })
        .collect()
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;

    pub fn identity() -> Result<Identity, String> {
        let id = |what: &str| output(Command::new("/usr/bin/id").arg(what));
        Ok(Identity {
            name: id("-un")?.trim().to_string(),
            groups: id("-Gn")?.split_whitespace().map(String::from).collect(),
        })
    }

    pub fn entries(find: &str) -> Result<Vec<Entry>, String> {
        let list = |what: &str, key: &str| {
            output(Command::new("/usr/bin/dscl").args([".", "-list", what, key]))
        };
        let mut all = unix_names(&list("/Users", "RealName")?, false);
        all.extend(unix_names(&list("/Groups", "RealName")?, true));
        Ok(matching(all, find))
    }

    /// `dscl`'s two columns; names with a leading underscore are the system's own.
    fn unix_names(text: &str, group: bool) -> Vec<Entry> {
        text.lines()
            .filter(|l| !l.starts_with(['_', ' ']))
            .filter_map(|l| {
                let (name, description) = l.split_once(' ').unwrap_or((l, ""));
                (!name.is_empty()).then(|| Entry {
                    group,
                    name: name.to_string(),
                    description: description.trim().to_string(),
                })
            })
            .collect()
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use super::*;

    pub fn identity() -> Result<Identity, String> {
        // Zero-terminated: a directory's group names may hold spaces.
        let id = |what: &str| output(Command::new("/usr/bin/id").arg(what));
        Ok(Identity {
            name: id("-un")?.trim().to_string(),
            groups: id("-Gnz")?
                .split('\0')
                .filter(|g| !g.is_empty())
                .map(String::from)
                .collect(),
        })
    }

    pub fn entries(find: &str) -> Result<Vec<Entry>, String> {
        let get = |what: &str| output(Command::new("/usr/bin/getent").arg(what));
        let mut all = accounts(&get("passwd")?, false);
        all.extend(accounts(&get("group")?, true));
        // A directory service rarely lists its accounts, but knows the one asked for.
        if !find.trim().is_empty() {
            for (list, group) in [("passwd", false), ("group", true)] {
                let mut c = Command::new("/usr/bin/getent");
                if let Ok(text) = output(c.args([list, "--", find.trim()])) {
                    all.extend(accounts(&text, group));
                }
            }
        }
        Ok(matching(all, find))
    }
}

/// The accounts of a `passwd` or `group` list. Users below number 1000 and `nobody` belong to
/// the system; groups are all listed, since an administrator may use any.
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
fn accounts(text: &str, group: bool) -> Vec<Entry> {
    const FIRST_USER: u32 = 1000;
    const NOBODY: u32 = 65534;
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            let number: u32 = f.get(2)?.parse().ok()?;
            if !group && (number < FIRST_USER || number == NOBODY) {
                return None;
            }
            let full_name = f.get(4).filter(|_| !group).unwrap_or(&"");
            Some(Entry {
                group,
                name: f[0].to_string(),
                description: full_name.split(',').next().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_names_who_is_signed_in_and_its_accounts() {
        // Runs on every system of the test matrix.
        let me = identity().unwrap();
        assert!(!me.name.is_empty());
        assert!(!me.groups.is_empty(), "{me:?}");
        assert!(entries("").unwrap().iter().any(|e| e.group));
        assert_eq!(entries("no such account *)(").unwrap(), []);
    }

    #[test]
    fn unix_lists_leave_out_the_systems_own_users() {
        let users = accounts(
            "root:x:0:0:root:/root:/bin/sh\nanna:x:1000:1000:Anna Berg,,,:/home/anna:/bin/sh\n\
             nobody:x:65534:65534::/:/bin/false\nbroken",
            false,
        );
        let anna = Entry {
            group: false,
            name: "anna".into(),
            description: "Anna Berg".into(),
        };
        assert_eq!(users, std::slice::from_ref(&anna));
        let groups = accounts("wheel:x:10:anna\n", true);
        assert_eq!(groups[0].name, "wheel");
        assert_eq!(groups[0].description, "");
        let all = [groups, users].concat();
        assert_eq!(matching(all.clone(), "BERG"), [anna]);
        assert!(!matching(all, "")[0].group, "users first");
    }

    #[test]
    fn windows_lists_are_tabbed_and_the_find_text_cannot_change_the_filter() {
        let l = tabbed("u\tDOM\\anna\tAnna Berg\r\ng\tDOM\\Engineers\t\r\n\r\nu\t\t\r\n");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].name, "DOM\\anna");
        assert!(l[1].group);
        assert_eq!(ldap_escaped("a*)(b\\"), "a\\2a\\29\\28b\\5c");
    }
}
