//! The laboratory's command-line side (ADR-0010), the port of Java's `LabCommands` for `script FILE`: replay a lab
//! script headlessly and print its run as a trace. The window and `render` stay Java's.

use super::raft;
use crate::error::Result;
use crate::lab::{LabScript, LabSession};
use crate::network::Mesh;

/// The scenario name a replayed script's trace header shows, with the script's options.
pub const SCENARIO: &str = "lab-script";

/// The replayed run: header, trace, footer, per-node lines, and a summary with the monitor's result.
pub fn render(script: &LabScript) -> Result<Vec<String>> {
    let session = LabSession::replay(script)?;
    // Java names the run by its configuration alone: regions do not appear in the name (ADR-0035 left it so).
    let name = raft::name(SCENARIO, &script.setup.config, &Mesh::uniform(1)?);
    let cluster = session.cluster();
    let mut lines = raft::body(&name, cluster, session.events())?;
    lines.push(format!(
        "# lab actions={} leaders={} converged={} {}",
        script.actions.len(),
        raft::leaders(cluster),
        if cluster.converged()? { "yes" } else { "no" },
        raft::invariants_text(cluster)?
    ));
    Ok(lines)
}

/// The `axis` command's output: the script's run on its time axis (ADR-0037).
pub fn axis(script: &LabScript) -> Result<String> {
    Ok(crate::lab::TimeAxis::of_session(&LabSession::replay(script)?)?.format())
}
