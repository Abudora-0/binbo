//! Folder pairs: keeping a local folder and a Drive folder synced with rclone.
//!
//! Every run starts from an rclone dry run, and what actually runs is checked
//! against the plan the user saw.

pub mod plan;
pub mod rules;
pub mod run;
mod service;
mod store;
mod twoway;

use serde::{Deserialize, Serialize};

pub use service::{Event, PairView, PlanView, Service};

/// Folders that can be rebuilt, and the file Backblaze uses to hold an empty folder
/// open. No mode transfers them. rclone also leaves what
/// is excluded where it is, so copies already on either side are never removed.
/// Changing this list means renaming the two-way history, see `twoway::history`.
const EXCLUDED: &[&str] = &[
    "node_modules/**",
    ".venv/**",
    "venv/**",
    "__pycache__/**",
    ".bzEmpty",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// The Drive folder follows the local one.
    OneWayUp,
    /// The local folder follows the Drive one.
    OneWayDown,
    /// Each folder follows changes made in the other.
    TwoWay,
}

impl Mode {
    fn writes_local(self) -> bool {
        matches!(self, Self::OneWayDown | Self::TwoWay)
    }

    fn writes_drive(self) -> bool {
        matches!(self, Self::OneWayUp | Self::TwoWay)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Schedule {
    Manual,
    Hourly,
    Daily,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    #[default]
    Running,
    Ok,
    Failed,
    Cancelled,
    /// Binbo closed while the run was going.
    Interrupted,
    /// Stopped before changing anything, because the plan no longer matched.
    Review,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub account_id: i64,
    pub local_path: String,
    /// Folder inside the drive, without slashes at either end. Empty for the whole drive.
    pub remote_path: String,
    pub mode: Mode,
    pub skip_gdocs: bool,
    pub schedule: Schedule,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pair {
    pub id: i64,
    #[serde(flatten)]
    pub settings: Settings,
    pub enabled: bool,
    /// Set once the user has reviewed a dry run of these settings.
    pub reviewed_at: Option<String>,
    pub last_run_at: Option<String>,
    pub last_status: Option<Outcome>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: i64,
    pub started_at: String,
    pub finished_at: Option<String>,
    #[serde(flatten)]
    pub report: run::Report,
}
