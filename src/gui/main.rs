#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[path = "desktop.rs"]
mod window;
#[cfg(windows)]
mod window;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod worker;

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn main() -> std::process::ExitCode {
    use std::ffi::OsStr;
    use std::process::ExitCode;

    use opentheremin_bridge::runtime::MonitorMode;

    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let result = match args.first().map(std::ffi::OsString::as_os_str) {
        None => {
            if let Err(error) = window::run(false) {
                #[cfg(windows)]
                native_windows_gui::error_message("OpenTheremin Bridge", &format!("{error:#}"));
                #[cfg(not(windows))]
                eprintln!("OpenTheremin Bridge could not open: {error:#}");
                return ExitCode::FAILURE;
            }
            return ExitCode::SUCCESS;
        }
        Some(flag) if flag == OsStr::new("--version") && args.len() == 1 => {
            println!("opentheremin-bridge-gui {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some(flag) if flag == OsStr::new("--smoke-window") && args.len() == 1 => {
            window::run(true).map(|()| println!("OpenTheremin Bridge GUI ready"))
        }
        Some(flag) if flag == OsStr::new(worker::DISCOVER_COMMAND) && args.len() == 1 => {
            worker::discover_ports()
        }
        Some(flag) if flag == OsStr::new(worker::RUN_COMMAND) && args.len() == 4 => {
            let mode = match args[3].to_str() {
                Some("off") => Some(MonitorMode::Off),
                Some("decoded") => Some(MonitorMode::Decoded),
                Some("hex") => Some(MonitorMode::Hex),
                _ => None,
            };
            match (args[1].to_str(), args[2].to_str(), mode) {
                (Some(serial), Some(midi), Some(mode)) => {
                    worker::run_forwarding(serial, midi, mode)
                }
                _ => Err(anyhow::anyhow!("invalid port name or monitor mode")),
            }
        }
        _ => Err(anyhow::anyhow!("invalid arguments")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = worker::emit(&worker::Event::Status(format!("{error:#}")));
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn main() -> std::process::ExitCode {
    eprintln!("OpenTheremin Bridge GUI is available on Windows, macOS, and Linux.");
    std::process::ExitCode::FAILURE
}
