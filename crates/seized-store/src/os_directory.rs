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

pub use system::{domain, entries, groups_of, identity, members_of};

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

    /// The groups of account `user` (`DOMAIN\\name`), those within groups too; empty for one the
    /// directory does not know.
    pub fn groups_of(user: &str) -> Result<Vec<String>, String> {
        let mut c = powershell(
            "$short = $env:SEIZED_USER.Split('\\')[-1]; \
             if ((Get-CimInstance Win32_ComputerSystem).PartOfDomain) { \
             $r = ([adsisearcher]('(&(objectCategory=person)(objectClass=user)(samAccountName=' + $env:SEIZED_FIND + '))')).FindOne(); \
             if ($r) { $e = $r.GetDirectoryEntry(); $e.RefreshCache(@('tokenGroups')); \
             foreach ($s in $e.Properties['tokenGroups']) { \
             try { (New-Object Security.Principal.SecurityIdentifier([byte[]]$s, 0)).Translate([Security.Principal.NTAccount]).Value } catch { } } } }; \
             foreach ($g in Get-LocalGroup) { \
             if (Get-LocalGroupMember $g -ErrorAction SilentlyContinue | Where-Object { $_.Name -eq $env:SEIZED_USER -or $_.Name.Split('\\')[-1] -eq $short }) { \
             $g.SID.Translate([Security.Principal.NTAccount]).Value } }",
        );
        let short = user.rsplit('\\').next().unwrap_or(user);
        c.env("SEIZED_USER", user);
        c.env("SEIZED_FIND", ldap_escaped(short));
        Ok(lines(&output(&mut c)?))
    }

    /// The accounts in group `group`, those of groups within it too.
    pub fn members_of(group: &str) -> Result<Vec<String>, String> {
        let mut c = powershell(
            "$name = { param($sid) $sid.Translate([Security.Principal.NTAccount]).Value }; \
             $l = Get-LocalGroup $env:SEIZED_GROUP -ErrorAction SilentlyContinue; \
             if ($l) { Get-LocalGroupMember $l | ForEach-Object { $_.Name } } \
             elseif ((Get-CimInstance Win32_ComputerSystem).PartOfDomain) { \
             $g = ([adsisearcher]('(&(objectCategory=group)(samAccountName=' + $env:SEIZED_FIND + '))')).FindOne(); \
             if ($g) { \
             $s = [adsisearcher]''; \
             $dn = [string]$g.Properties['distinguishedname'][0]; \
             $dn = $dn.Replace('\\', '\\5c').Replace('*', '\\2a').Replace('(', '\\28').Replace(')', '\\29'); \
             $s.Filter = '(&(objectCategory=person)(objectClass=user)(memberOf:1.2.840.113556.1.4.1941:=' + $dn + '))'; \
             $s.PageSize = 500; \
             foreach ($r in $s.FindAll()) { \
             & $name (New-Object Security.Principal.SecurityIdentifier([byte[]]$r.Properties['objectsid'][0], 0)) } } }",
        );
        let short = group.rsplit('\\').next().unwrap_or(group);
        c.env("SEIZED_GROUP", short);
        c.env("SEIZED_FIND", ldap_escaped(short));
        Ok(lines(&output(&mut c)?))
    }

    /// The domain in front of the names of this computer's domain; none outside of one.
    pub fn domain() -> Option<String> {
        let mut c = powershell(
            "Get-CimInstance Win32_NTDomain | Where-Object { $_.DnsForestName } | \
             Select-Object -First 1 | ForEach-Object { $_.DomainName }",
        );
        lines(&output(&mut c).ok()?).into_iter().next()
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

/// The lines of `text` that say something.
#[cfg_attr(not(windows), allow(dead_code))]
fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

/// Whether the system's tools take `name` for a name: one that begins with a dash is an option
/// to them.
#[cfg_attr(windows, allow(dead_code))]
fn is_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && !name.contains(['\0', '\n', ':'])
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

    pub fn groups_of(user: &str) -> Result<Vec<String>, String> {
        if !is_name(user) {
            return Ok(Vec::new());
        }
        // An account the system does not know is an error of the tool and no fault.
        let known = output(Command::new("/usr/bin/id").args(["-Gn", user]));
        Ok(known
            .unwrap_or_default()
            .split_whitespace()
            .map(String::from)
            .collect())
    }

    pub fn members_of(group: &str) -> Result<Vec<String>, String> {
        if !is_name(group) {
            return Ok(Vec::new());
        }
        let path = format!("/Groups/{group}");
        let list = output(Command::new("/usr/bin/dscl").args([
            "/Search",
            "-read",
            &path,
            "GroupMembership",
        ]));
        Ok(list
            .unwrap_or_default()
            .split_whitespace()
            .skip(1)
            .map(String::from)
            .collect())
    }

    /// Names have no domain here.
    pub fn domain() -> Option<String> {
        None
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

    pub fn groups_of(user: &str) -> Result<Vec<String>, String> {
        if !is_name(user) {
            return Ok(Vec::new());
        }
        // An account the system does not know is an error of the tool and no fault.
        let known = output(Command::new("/usr/bin/id").args(["-Gnz", "--", user]));
        Ok(known
            .unwrap_or_default()
            .split('\0')
            .filter(|g| !g.trim().is_empty())
            .map(String::from)
            .collect())
    }

    pub fn members_of(group: &str) -> Result<Vec<String>, String> {
        if !is_name(group) {
            return Ok(Vec::new());
        }
        let get = |list: &str, name: &str| {
            output(Command::new("/usr/bin/getent").args([list, "--", name])).unwrap_or_default()
        };
        let entry = get("group", group);
        let f: Vec<&str> = entry.trim().split(':').collect();
        let (Some(number), Some(members)) = (f.get(2), f.get(3)) else {
            return Ok(Vec::new());
        };
        let mut all: Vec<String> = members
            .split(',')
            .filter(|m| !m.is_empty())
            .map(String::from)
            .collect();
        // Those whose own group it is are not named in it.
        let users = output(Command::new("/usr/bin/getent").arg("passwd")).unwrap_or_default();
        all.extend(users.lines().filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            (f.get(3) == Some(number)).then(|| f[0].to_string())
        }));
        all.sort();
        all.dedup();
        Ok(all)
    }

    /// Names have no domain here.
    pub fn domain() -> Option<String> {
        None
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
        // Asked by name, the system says the same.
        let groups = groups_of(&me.name).unwrap();
        assert!(!groups.is_empty());
        #[cfg(not(windows))]
        assert!(groups.iter().all(|g| me.groups.contains(g)), "{groups:?}");
        let some = groups.iter().map(|g| members_of(g).unwrap());
        assert!(some.flatten().any(|m| m.eq_ignore_ascii_case(&me.name)));
        assert_eq!(groups_of("no such account").unwrap(), Vec::<String>::new());
        assert_eq!(members_of("--help").unwrap(), Vec::<String>::new());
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
