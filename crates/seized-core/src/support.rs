//! Support reports (T11.57; spec ECC-036, ECU-070, ECA-050): their priority, archive name and
//! details text, and where a support request goes.

/// A support report's priority (ECC-036): low unless said otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReportPriority {
    #[default]
    Low,
    Medium,
    High,
}

impl ReportPriority {
    pub fn key(self) -> &'static str {
        match self {
            ReportPriority::Low => "low",
            ReportPriority::Medium => "medium",
            ReportPriority::High => "high",
        }
    }

    /// The priority named `text` (any case); empty is low, anything else an error.
    pub fn of(text: &str) -> Result<ReportPriority, String> {
        match text.trim().to_lowercase().as_str() {
            "" | "low" => Ok(ReportPriority::Low),
            "medium" => Ok(ReportPriority::Medium),
            "high" => Ok(ReportPriority::High),
            other => Err(format!("{other} is no priority (low, medium, high)")),
        }
    }
}

/// Now, in local time: when a report is made.
pub fn now() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

/// The archive's name (ECU-070): `Report_<priority>_<YYYY-MM-DD_HH-MM>.zip`.
pub fn report_name(priority: ReportPriority, at: chrono::NaiveDateTime) -> String {
    format!(
        "Report_{}_{}.zip",
        priority.key(),
        at.format("%Y-%m-%d_%H-%M")
    )
}

/// The details file of a report (ECC-036): its priority, the description and what it holds.
pub fn report_details(
    priority: ReportPriority,
    description: &str,
    version: &str,
    at: chrono::NaiveDateTime,
    contents: &[String],
) -> String {
    let mut s = format!(
        "Priority: {}\nCreated: {}\nVersion: {version}\n\nDescription:\n{}\n\nContents:\n",
        priority.key(),
        at.format("%Y-%m-%d %H:%M"),
        description.trim()
    );
    for c in contents {
        s.push_str(&format!("- {c}\n"));
    }
    s
}

/// The model variable naming where the model's support requests go (ECA-050).
pub const SUPPORT_ADDRESS_KEY: &str = "config_model.support_address";

/// Where a support request goes (ECA-050): the address the model sets, else the vendor's.
pub fn support_address(model: &str, vendor: &str) -> Option<String> {
    [model, vendor]
        .into_iter()
        .map(str::trim)
        .find(|a| !a.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_details_and_addresses() {
        // ECC-036 AC: priority High names the archive and is stated in the details.
        let at = chrono::NaiveDate::from_ymd_opt(2008, 8, 14)
            .unwrap()
            .and_hms_opt(18, 23, 5)
            .unwrap();
        let high = ReportPriority::of("High").unwrap();
        assert_eq!(report_name(high, at), "Report_high_2008-08-14_18-23.zip");
        assert!(
            report_details(high, "Crash", "1.0", at, &["model".into()])
                .starts_with("Priority: high\n")
        );
        assert_eq!(ReportPriority::of(""), Ok(ReportPriority::Low));
        assert!(ReportPriority::of("urgent").is_err());
        // ECA-050 AC: a set address redirects the request.
        assert_eq!(
            support_address(" help@acme.example ", "vendor@example.com").as_deref(),
            Some("help@acme.example")
        );
        assert_eq!(
            support_address("", "vendor@example.com").as_deref(),
            Some("vendor@example.com")
        );
        assert_eq!(support_address("", ""), None);
    }
}
