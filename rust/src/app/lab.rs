//! The laboratory's command-line side (ADR-0010), the port of Java's `LabCommands` for `script FILE`: replay a lab
//! script headlessly and print its run as a trace, and for `render FILE PNG`: draw it (ADR-0044).

use super::raft;
use crate::error::{Error, Result};
use crate::lab::{LabController, LabScript, LabSession};
use crate::network::Mesh;
use crate::picture;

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

/// `render FILE PNG` (ADR-0044): replays the script, selects the leader so the picture shows a log (Java's
/// `LabCommands.controllerFor`), draws the laboratory at [`picture::WIDTH`] by [`picture::HEIGHT`], and writes it as a
/// PNG. The line it returns is Java's; the pixels are the Rust port's own.
pub fn render_png(script: &LabScript, png: &str) -> Result<String> {
    let session = LabSession::replay(script)?;
    let controller = controller_for(&session)?;
    let picture = picture::snapshot(&controller, picture::WIDTH, picture::HEIGHT)?;
    let bytes = crate::chart::png::encode(&picture)?;
    std::fs::write(png, bytes)
        .map_err(|error| Error::Failed(format!("Cannot write {png}: {error}")))?;
    Ok(format!(
        "# wrote {} ({}x{}) at t={} after {} actions",
        super::files::normalize(png),
        picture::WIDTH,
        picture::HEIGHT,
        session.now().ticks(),
        script.actions.len()
    ))
}

/// A controller over the session with the current leader selected, so pictures show a log.
pub fn controller_for(session: &LabSession) -> Result<LabController<'_>> {
    let mut controller = LabController::over(session)?;
    if let Some(leader) = session.view()?.leader {
        controller.select(leader, false)?;
    }
    Ok(controller)
}
