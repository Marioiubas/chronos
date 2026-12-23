//! What a campaign's report may say (ADR-0066 P6): used by the command that writes it and by `verify-evidence`.

pub const REPORT: &str = "chronos-campaign-report/1";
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
