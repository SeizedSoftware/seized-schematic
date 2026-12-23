//! CSV as the exchanges read and write it (SYS-008: no office suite needed): RFC 4180
//! fields, `;` or `,` separated.

/// A CSV text's rows (RFC 4180): fields separated by `;` or `,` (whichever the first line
/// has more of), quoted fields with doubled quotes, line breaks inside quotes kept.
pub fn parse(text: &str) -> Vec<Vec<String>> {
    let first = text.lines().next().unwrap_or("");
    let sep = if first.matches(';').count() >= first.matches(',').count() {
        ';'
    } else {
        ','
    };
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            quoted = true;
        } else if c == sep {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// `rows` as CSV text separated by `sep`: a field holding the separator, a quote or a line
/// break is quoted, its quotes doubled; every row ends with a line break.
pub fn write(rows: &[Vec<String>], sep: char) -> String {
    let mut out = String::new();
    for r in rows {
        let line: Vec<String> = r
            .iter()
            .map(|t| {
                if t.contains(sep) || t.contains('"') || t.contains('\n') || t.contains('\r') {
                    format!("\"{}\"", t.replace('"', "\"\""))
                } else {
                    t.clone()
                }
            })
            .collect();
        out.push_str(&line.join(&sep.to_string()));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_round_trips_quotes_separators_and_line_breaks() {
        assert_eq!(
            parse("a,\"b,\"\"c\"\"\"\n1,2\n"),
            [vec!["a", "b,\"c\""], vec!["1", "2"]]
        );
        let rows = vec![
            vec!["Part".to_string(), "Text".to_string()],
            vec!["A;1".to_string(), "two\nlines \"q\"".to_string()],
        ];
        assert_eq!(parse(&write(&rows, ';')), rows);
    }
}
