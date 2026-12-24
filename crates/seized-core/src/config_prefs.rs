//! The configurator's preferences that are rules rather than values (T11.60; spec ECA-021,
//! ECA-032): fitting table columns to a preferred width, and the layout pattern of log lines.

pub const EXIT_CONFIRMATION_SETTING: &str = "user.configurator.exit_confirmation";
pub const MODEL_IN_TITLE_SETTING: &str = "user.configurator.model_in_title";
pub const COLUMN_SIZING_SETTING: &str = "user.configurator.column_sizing";
pub const PREFERRED_WIDTH_SETTING: &str = "user.configurator.preferred_column_width";
pub const ERROR_COLOUR_SETTING: &str = "user.configurator.error_colour";
pub const WARNING_COLOUR_SETTING: &str = "user.configurator.warning_colour";
pub const NOTES_FOLDER_SETTING: &str = "user.configurator.notes_folder";
/// The file types notes are edited in as text (ECC-028).
pub const TEXT_TYPES_SETTING: &str = "user.configurator.text_types";
/// The program that takes over a PLC discipline's generated code (ECC-015).
pub const PLC_TOOL_SETTING: &str = "user.configurator.plc_tool";
/// What edits each type of resource (ECM-010).
pub const EDITORS_SETTING: &str = "user.configurator.editors";
pub const INSPECTOR_DEPTH_SETTING: &str = "user.configurator.inspector_depth";
pub const FAVOURITE_LIBRARIES_SETTING: &str = "user.configurator.favourite_libraries";
pub const UNITS_ALPHABETICAL_SETTING: &str = "user.configurator.units_alphabetical";
pub const OBJECTS_ALPHABETICAL_SETTING: &str = "user.configurator.objects_alphabetical";
pub const DECORATORS_SETTING: &str = "user.configurator.decorators";
pub const PRESELECT_IMPORT_SETTING: &str = "user.configurator.preselect_import";
pub const INACTIVE_COLOUR_SETTING: &str = "user.configurator.inactive_colour";
pub const CODE_KEYWORD_COLOUR_SETTING: &str = "user.configurator.code_keyword_colour";
pub const CODE_STRING_COLOUR_SETTING: &str = "user.configurator.code_string_colour";
pub const CODE_NUMBER_COLOUR_SETTING: &str = "user.configurator.code_number_colour";
pub const CODE_COMMENT_COLOUR_SETTING: &str = "user.configurator.code_comment_colour";
/// The colours of the XML editor's source view (ECC-029), each with its caption.
pub const XML_COLOUR_SETTINGS: [(&str, &str); 5] = [
    ("user.configurator.xml_tag_colour", "Element names in XML"),
    (
        "user.configurator.xml_attribute_colour",
        "Attribute names in XML",
    ),
    (
        "user.configurator.xml_value_colour",
        "Attribute values in XML",
    ),
    ("user.configurator.xml_comment_colour", "Comments in XML"),
    ("user.configurator.xml_text_colour", "Content in XML"),
];
pub const TEMP_FOLDER_SETTING: &str = "user.configurator.temp_folder";
pub const MEDIA_FOLDER_SETTING: &str = "user.configurator.media_folder";
/// Where data files are looked for that do not lie beside the model (ECA-025).
pub const DATA_FOLDER_SETTING: &str = "user.configurator.data_folder";
/// Whether editing an office database document warns of the suite's quick starter (ECA-025).
pub const OFFICE_WARNING_SETTING: &str = "user.configurator.office_warning";
/// Whether the queries of data sources are written to a file for a problem report (ECA-025).
pub const LOG_QUERIES_SETTING: &str = "user.configurator.log_queries";
/// The Java program that runs the Java drivers of data sources (ADR-0183).
pub const JAVA_SETTING: &str = "user.configurator.java";
pub const PROFILING_SETTING: &str = "user.configurator.profiling";
pub const PROFILING_MS_SETTING: &str = "user.configurator.profiling_ms";
pub const INSPECT_BRANCHES_SETTING: &str = "user.configurator.inspect_branches";
pub const OBSERVE_CONDITIONS_SETTING: &str = "user.configurator.observe_conditions";
pub const FILTER_CONFLICT_SETTING: &str = "user.configurator.filter_conflict";
/// How many component editors stay open; opening another closes the oldest without changes
/// (ECA-023). 0: no limit.
pub const MAX_EDITORS_SETTING: &str = "user.configurator.max_editors";
pub const CLOSE_EDITORS_SETTING: &str = "user.configurator.close_editors";
pub const LOG_ROLLING_SETTING: &str = "user.configurator.log_rolling_file";
pub const LOG_ROLLING_LAYOUT_SETTING: &str = "user.configurator.log_rolling_layout";
pub const LOG_CONSOLE_SETTING: &str = "user.configurator.log_console";
pub const LOG_CONSOLE_LAYOUT_SETTING: &str = "user.configurator.log_console_layout";
pub const LOG_STRUCTURE_SETTING: &str = "user.configurator.log_structure";
pub const LOG_FILE_SETTING: &str = "user.configurator.log_file";
pub const LOG_LAYOUT_SETTING: &str = "user.configurator.log_layout";
pub const LOG_MAX_KB_SETTING: &str = "user.configurator.log_max_kb";

/// Colour text `#rrggbb` as its three channels; none when it is not one.
pub fn parse_colour(text: &str) -> Option<[u8; 3]> {
    let h = text.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let c = |k: usize| u8::from_str_radix(&h[k..k + 2], 16).ok();
    Some([c(0)?, c(2)?, c(4)?])
}

/// When table columns are fitted to their content (ECA-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnSizing {
    /// Never: the widths stay as the user left them.
    Off,
    /// Once, from the content present when the table opens.
    OnOpen,
    /// At every refresh.
    OnRefresh,
}

impl ColumnSizing {
    /// The keys of the setting's choice, in order.
    pub const KEYS: &'static [&'static str] = &["off", "on_open", "on_refresh"];

    /// The mode of setting key `key`; unknown keys are Off.
    pub fn of(key: &str) -> Self {
        match key {
            "on_open" => ColumnSizing::OnOpen,
            "on_refresh" => ColumnSizing::OnRefresh,
            _ => ColumnSizing::Off,
        }
    }
}

/// Column widths fitted into `available` (ECA-021): every column wider than `preferred` is
/// first shrunk to it, then the space left over goes back to the shrunk columns in proportion
/// to how much each lost, never beyond its content width. A `preferred` of 0 or less leaves
/// the widths as they are.
pub fn fit_columns(content: &[f32], preferred: f32, available: f32) -> Vec<f32> {
    if preferred <= 0.0 {
        return content.to_vec();
    }
    let mut out: Vec<f32> = content.iter().map(|w| w.min(preferred)).collect();
    let lost: Vec<f32> = content
        .iter()
        .zip(&out)
        .map(|(c, o)| (c - o).max(0.0))
        .collect();
    let total_lost: f32 = lost.iter().sum();
    let free = available - out.iter().sum::<f32>();
    if total_lost > 0.0 && free > 0.0 {
        let give = free.min(total_lost);
        for (o, l) in out.iter_mut().zip(&lost) {
            *o += give * l / total_lost;
        }
    }
    out
}

/// Date-time pattern `java` (the reference's `yyyy-MM-dd HH:mm:ss` style) as a chrono format.
fn chrono_format(java: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = java.chars().collect();
    let mut k = 0;
    while k < chars.len() {
        let c = chars[k];
        let run = chars[k..].iter().take_while(|x| **x == c).count();
        let token = match (c, run) {
            ('y' | 'Y', 4) => Some("%Y"),
            ('y', 2) => Some("%y"),
            ('M', 2) => Some("%m"),
            ('d', 2) => Some("%d"),
            ('H' | 'h', 2) => Some("%H"),
            ('m', 2) => Some("%M"),
            ('s', 2) => Some("%S"),
            ('S', 3) => Some("%3f"),
            _ => None,
        };
        match token {
            Some(t) => {
                out.push_str(t);
                k += run;
            }
            None => {
                if c == '%' {
                    out.push('%');
                }
                out.push(c);
                k += 1;
            }
        }
    }
    out
}

/// The default log line layout (ECA-032).
pub const DEFAULT_LAYOUT: &str = "%d{yyyy-MM-dd HH:mm:ss} <%c> %m";

/// The rolling log file of `pattern` for time `at` (ECA-032): every `%d{format}` in the path
/// replaced by the time, so a new file begins whenever that text changes, and `\` or `/` in
/// the format makes folders. A `%d` without a format is the day.
pub fn rolling_file(pattern: &str, at: chrono::NaiveDateTime) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(p) = rest.find("%d") {
        out.push_str(&rest[..p]);
        rest = &rest[p + 2..];
        let format = match rest.strip_prefix('{').and_then(|r| r.split_once('}')) {
            Some((f, after)) => {
                rest = after;
                chrono_format(&f.replace('\\', "/"))
            }
            None => "%Y-%m-%d".to_string(),
        };
        out.push_str(&at.format(&format).to_string());
    }
    out.push_str(rest);
    out
}

/// One log line laid out by `pattern` (ECA-032): `%d` the time (ISO 8601) or `%d{format}`
/// in the given format, `%c` the last segment of the component's name, `%m` the message,
/// `%n` a line break, `%%` a percent sign; any other text as it is.
pub fn log_line(
    pattern: &str,
    at: chrono::NaiveDateTime,
    component: &str,
    message: &str,
) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(p) = rest.find('%') {
        out.push_str(&rest[..p]);
        rest = &rest[p + 1..];
        let Some(c) = rest.chars().next() else {
            out.push('%');
            break;
        };
        rest = &rest[c.len_utf8()..];
        match c {
            'd' => {
                let format = match rest.strip_prefix('{').and_then(|r| r.split_once('}')) {
                    Some((f, after)) => {
                        rest = after;
                        chrono_format(f)
                    }
                    None => "%Y-%m-%dT%H:%M:%S".to_string(),
                };
                out.push_str(&at.format(&format).to_string());
            }
            'c' => out.push_str(
                component
                    .rsplit(['.', ':', '/'])
                    .find(|s| !s.is_empty())
                    .unwrap_or(component),
            ),
            'm' => out.push_str(message),
            'n' => out.push('\n'),
            '%' => out.push('%'),
            other => {
                out.push('%');
                out.push(other);
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_shrink_to_the_preferred_width_and_regain_free_space() {
        // ECA-021 AC: preferred 100 px, one 400 px column ends between 100 and 400.
        let w = fit_columns(&[400.0, 60.0], 100.0, 300.0);
        assert!(w[0] > 100.0 && w[0] < 400.0, "{w:?}");
        assert_eq!(w[1], 60.0);
        assert!((w.iter().sum::<f32>() - 300.0).abs() < 0.01);
        // The more a column lost, the more it regains.
        let w = fit_columns(&[400.0, 200.0, 50.0], 100.0, 450.0);
        assert!(w[0] - 100.0 > w[1] - 100.0, "{w:?}");
        // Enough room: back to the content widths, never beyond.
        assert_eq!(fit_columns(&[400.0, 50.0], 100.0, 2000.0), [400.0, 50.0]);
        // No preferred width: unchanged.
        assert_eq!(fit_columns(&[400.0], 0.0, 100.0), [400.0]);
        assert_eq!(ColumnSizing::of("on_refresh"), ColumnSizing::OnRefresh);
        assert_eq!(parse_colour("#FF9600"), Some([255, 150, 0]));
        assert_eq!(parse_colour("red"), None);
    }

    #[test]
    fn the_layout_pattern_gives_the_log_line() {
        // ECA-032 AC.
        let at = chrono::NaiveDate::from_ymd_opt(2022, 11, 24)
            .unwrap()
            .and_hms_opt(14, 45, 9)
            .unwrap();
        let line = log_line(
            DEFAULT_LAYOUT,
            at,
            "seized.configurator.SchematicGenerator",
            "Cannot find parameter Location",
        );
        assert_eq!(
            line,
            "2022-11-24 14:45:09 <SchematicGenerator> Cannot find parameter Location"
        );
        assert_eq!(log_line("%d|%m%%", at, "X", "y"), "2022-11-24T14:45:09|y%");
        assert_eq!(log_line("%d{dd.MM.yy}", at, "X", ""), "24.11.22");
        // ECA-032: a file per period, and folders derived from the pattern.
        assert_eq!(
            rolling_file("logs/%d{yyyy-MM-dd_HH-mm}.log", at),
            "logs/2022-11-24_14-45.log"
        );
        assert_eq!(
            rolling_file("logs/%d{YYYY\\MM\\dd\\hh-mm}.log", at),
            "logs/2022/11/24/14-45.log"
        );
        assert_eq!(rolling_file("a%d.log", at), "a2022-11-24.log");
    }
}
