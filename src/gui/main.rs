#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

#[cfg(windows)]
mod window;
#[cfg(windows)]
mod worker;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use std::ffi::OsStr;
    use std::process::ExitCode;

    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let result = match args.first().map(std::ffi::OsString::as_os_str) {
        None => {
            if let Err(error) = window::run(false) {
                native_windows_gui::error_message("OpenTheremin Bridge", &format!("{error:#}"));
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
        Some(flag) if flag == OsStr::new(worker::RUN_COMMAND) && args.len() == 3 => {
            match (args[1].to_str(), args[2].to_str()) {
                (Some(serial), Some(midi)) => worker::run_forwarding(serial, midi),
                _ => Err(anyhow::anyhow!("port names must be valid Unicode")),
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

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("OpenTheremin Bridge GUI is available on Windows.");
    std::process::ExitCode::FAILURE
}
