#![forbid(unsafe_code)]

pub mod parser;
pub mod ports;
pub mod runtime;

pub const BUILD_VERSION: &str = env!("CARGO_PKG_VERSION");
