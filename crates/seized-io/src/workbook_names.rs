//! Named ranges and calculation of XLSX workbooks (ADR-0261; spec PRJ-062…064): external
//! editing names the rows an import reads back, which the user widens over new ones in the
//! spreadsheet's name manager, and can have the spreadsheet calculate a template's formulas.

use crate::list_file::{unzip, xml_escape, xml_unescape, zip};

const WORKBOOK: &str = "xl/workbook.xml";

/// Workbook `bytes` with `edit` applied to its workbook part.
fn edited(bytes: &[u8], edit: impl FnOnce(&str) -> String) -> Result<Vec<u8>, String> {
    let mut files = unzip(bytes)?;
    let part = files
        .iter_mut()
        .find(|(n, _)| n == WORKBOOK)
        .ok_or("the file has no workbook")?;
    part.1 = edit(&String::from_utf8_lossy(&part.1)).into_bytes();
    let refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, d)| (n.as_str(), d.clone())).collect();
    Ok(zip(&refs))
}

/// `xml` with `element` before the first of `followers` it has, else at its end: the parts
/// of a workbook stand in a fixed order.
fn insert_before(xml: &str, followers: &[&str], element: &str) -> String {
    let at = followers
        .iter()
        .filter_map(|f| xml.find(&format!("<{f}")))
        .chain(xml.find("</workbook>"))
        .min()
        .unwrap_or(xml.len());
    format!("{}{element}{}", &xml[..at], &xml[at..])
}

/// What may follow the defined names and the calculation settings in a workbook.
const AFTER_CALCULATION: [&str; 6] = [
    "oleSize",
    "customWorkbookViews",
    "pivotCaches",
    "webPublishing",
    "fileRecoveryPr",
    "extLst",
];

/// `workbook` with `name` for rows `first` to `last` (from 0) of `sheet`, replacing the
/// range the name had.
pub fn name_rows(
    workbook: &[u8],
    name: &str,
    sheet: &str,
    (first, last): (usize, usize),
) -> Result<Vec<u8>, String> {
    edited(workbook, |xml| {
        let range = format!(
            "'{}'!${}:${}",
            sheet.replace('\'', "''"),
            first + 1,
            last + 1
        );
        let element = format!(
            "<definedName name=\"{}\">{}</definedName>",
            xml_escape(name),
            xml_escape(&range)
        );
        if let Some((from, to, _)) = find_name(xml, name) {
            format!("{}{element}{}", &xml[..from], &xml[to..])
        } else if let Some(at) = xml.find("</definedNames>") {
            format!("{}{element}{}", &xml[..at], &xml[at..])
        } else {
            let mut followers = vec!["calcPr"];
            followers.extend(AFTER_CALCULATION);
            let names = format!("<definedNames>{element}</definedNames>");
            insert_before(xml, &followers, &names)
        }
    })
}

/// Where the element defining `name` lies in `xml`, and what it refers to.
fn find_name(xml: &str, name: &str) -> Option<(usize, usize, String)> {
    let mut at = 0;
    while let Some(k) = xml[at..].find("<definedName ") {
        let from = at + k;
        let open = from + xml[from..].find('>')?;
        let to = from + xml[from..].find("</definedName>")? + "</definedName>".len();
        if xml[from..open].contains(&format!(" name=\"{}\"", xml_escape(name))) {
            let refers = xml_unescape(&xml[open + 1..to - "</definedName>".len()]);
            return Some((from, to, refers));
        }
        at = to;
    }
    None
}

/// The rows (from 0, both included) `name` covers in `workbook`; none when it has no such
/// name, or one that names no rows.
pub fn named_rows(workbook: &[u8], name: &str) -> Result<Option<(usize, usize)>, String> {
    let files = unzip(workbook)?;
    let Some((_, part)) = files.iter().find(|(n, _)| n == WORKBOOK) else {
        return Err("the file has no workbook".into());
    };
    let Some((_, _, refers)) = find_name(&String::from_utf8_lossy(part), name) else {
        return Ok(None);
    };
    // `'Data'!$3:$9` as written here, or `Data!$A$3:$F$9` as a spreadsheet may keep it.
    let cells = refers.rsplit('!').next().unwrap_or_default();
    let row = |t: &str| {
        t.chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
            .map(|n| n - 1)
    };
    let (a, b) = cells.split_once(':').unwrap_or((cells, cells));
    Ok(row(a).zip(row(b)).map(|(a, b)| (a.min(b), a.max(b))))
}

/// `workbook` set to calculate every formula when a spreadsheet opens it.
pub fn calculate_on_load(workbook: &[u8]) -> Result<Vec<u8>, String> {
    edited(workbook, |xml| {
        let setting = "<calcPr fullCalcOnLoad=\"1\"/>";
        match xml.find("<calcPr") {
            Some(from) => {
                let to = from + xml[from..].find('>').map_or(0, |e| e + 1);
                format!("{}{setting}{}", &xml[..from], &xml[to..])
            }
            None => insert_before(xml, &AFTER_CALCULATION, setting),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list_file::write_xlsx;

    fn workbook_xml(bytes: &[u8]) -> String {
        let files = unzip(bytes).unwrap();
        let (_, part) = files.iter().find(|(n, _)| n == WORKBOOK).unwrap();
        String::from_utf8_lossy(part).into_owned()
    }

    #[test]
    fn a_range_is_named_and_found_again() {
        let book = write_xlsx(&[("It's", vec![vec!["a".to_string()]])]);
        assert_eq!(named_rows(&book, "Import").unwrap(), None);
        let book = name_rows(&book, "Import", "It's", (2, 8)).unwrap();
        assert_eq!(named_rows(&book, "Import").unwrap(), Some((2, 8)));
        // Named again, the name moves instead of standing twice.
        let book = name_rows(&book, "Import", "It's", (0, 4)).unwrap();
        assert_eq!(named_rows(&book, "Import").unwrap(), Some((0, 4)));
        assert_eq!(workbook_xml(&book).matches("<definedName ").count(), 1);
        // As a spreadsheet writes a range of cells.
        let xml = "<workbook><definedNames><definedName name=\"X\" hidden=\"0\">Data!$A$3:$F$9</definedName></definedNames></workbook>";
        assert_eq!(find_name(xml, "X").unwrap().2, "Data!$A$3:$F$9");
    }

    #[test]
    fn calculation_follows_the_names_as_the_schema_orders_them() {
        let book = write_xlsx(&[("Data", vec![vec!["a".to_string()]])]);
        let book = calculate_on_load(&book).unwrap();
        let book = name_rows(&book, "Import", "Data", (0, 0)).unwrap();
        let xml = workbook_xml(&book);
        let (names, calc) = (xml.find("<definedNames>"), xml.find("<calcPr"));
        assert!(names.is_some() && names < calc, "{xml}");
        assert!(xml.contains("fullCalcOnLoad"));
    }
}
