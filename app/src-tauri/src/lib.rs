//! Perecix Scripts: scripts that do routine tasks on the computer, together with the user and with their AI.

mod admin;
mod ais;
mod commands;
mod desktop;
#[cfg(feature = "drive")]
mod drive;
mod google;
mod host;
mod hotkeys;
mod i18n;
mod menus;
mod page;
mod settings;
mod state;
mod tab;
mod windows;

pub use desktop::run;
