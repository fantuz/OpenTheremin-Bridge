#![forbid(unsafe_code)]

pub mod parser;
pub mod ports;
pub mod runtime;

/// The Windows MIDI preview is packaged independently of stable `WinMM` builds.
#[cfg(all(windows, feature = "windows-midi-services"))]
pub const BUILD_VERSION: &str = "0.4.0-rc.3";
#[cfg(not(all(windows, feature = "windows-midi-services")))]
pub const BUILD_VERSION: &str = env!("CARGO_PKG_VERSION");
