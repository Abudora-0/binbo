// The phone app grows into the shared code one step at a time.
#![cfg_attr(mobile, allow(dead_code))]

mod accounts;
pub mod combined;
#[cfg(desktop)]
mod commands;
pub mod db;
#[cfg(desktop)]
mod desktop;
#[cfg(desktop)]
mod diagnostics;
pub mod drive;
#[cfg(desktop)]
pub mod engine_update;
pub mod error;
mod files;
pub mod google;
mod identity;
mod koofr;
#[cfg(mobile)]
mod mobile;
#[cfg(desktop)]
mod mounts;
mod platform;
#[cfg(desktop)]
mod preferences;
mod preview;
mod problem;
pub mod provider;
mod random;
pub mod rclone;
pub mod sign_in;
// Only the phone moves files through it, but its test runs on the PC.
#[cfg(any(mobile, test))]
mod staging;
#[cfg(desktop)]
mod startup;
#[cfg(desktop)]
pub mod sync;
pub mod transfer;
mod trash;
#[cfg(desktop)]
mod tray;
#[cfg(desktop)]
mod updates;
mod web;

#[cfg(mobile)]
pub use mobile::run;
#[cfg(desktop)]
pub use startup::run;
