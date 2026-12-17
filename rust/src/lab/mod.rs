//! The laboratory's headless side (ADR-0010), the port of Java's `chronos.visualization`: the setup a lab run starts
//! from, its replayable script, the session that applies the script's controls, the read model the window draws, the
//! time axis (ADR-0037), and the window's controller without its Swing. The Swing window stays Java's.

pub mod axis;
pub mod controller;
pub mod script;
pub mod session;
pub mod setup;
pub mod text;
pub mod view;

pub use axis::TimeAxis;
pub use controller::LabController;
pub use script::{LabAction, LabScript};
pub use session::LabSession;
pub use setup::LabSetup;
pub use view::ClusterView;
