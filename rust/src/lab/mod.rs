//! The laboratory's headless side (ADR-0010), the port of Java's `chronos.visualization` without its views yet: the
//! setup a lab run starts from, its replayable script, and the session that applies the script's controls. The Swing
//! window stays Java's; the port replays scripts as traces.

pub mod script;
pub mod session;
pub mod setup;
pub mod text;

pub use script::{LabAction, LabScript};
pub use session::LabSession;
pub use setup::LabSetup;
