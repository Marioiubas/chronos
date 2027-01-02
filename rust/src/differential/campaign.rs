//! What a campaign's report may say (ADR-0066 P6): used by the command that writes it and by `verify-evidence`.

pub const REPORT: &str = "chronos-campaign-report/1";
/// The report of a campaign file of version 3: the same and `not_seen`, what the file says that nobody can see (ADR-0074).
pub const REPORT_2: &str = "chronos-campaign-report/2";
/// The only value of `accepts`.
pub const NOTHING: &str = "nothing";

/// A gap outweighs everything: what was not compared may differ too.
pub fn status(gaps: usize, discrepancies: usize) -> &'static str {
    match (gaps, discrepancies) {
        (0, 0) => "agrees",
        (0, _) => "differs",
        _ => "incomplete",
    }
}
