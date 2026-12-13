#![cfg(target_os = "macos")]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use midir::{MidiInput, ext::VirtualInput as _};

// Run a fresh probe, just as the CLI and the GUI do on each refresh.
fn probe(binary: &str, arg: &str) -> String {
    let mut child = Command::new(binary)
        .arg(arg)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{arg} hung during MIDI discovery");
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{arg} failed: {}", output.status);
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn discovers_temporary_coremidi_destination() {
    let name = format!("Bridge test {}", std::process::id());
    // A virtual input on the receiver side is an output for Bridge.
    let _receiver = MidiInput::new("Bridge test receiver")
        .unwrap()
        .create_virtual(&name, |_, _, ()| {}, ())
        .unwrap();

    let listing = probe(env!("CARGO_BIN_EXE_opentheremin-bridge"), "list");
    assert!(
        listing
            .split_once("MIDI outputs:")
            .is_some_and(|(_, outputs)| outputs.contains(&name)),
        "CLI missed {name}: {listing}"
    );

    #[cfg(feature = "gui")]
    {
        let events = probe(
            env!("CARGO_BIN_EXE_opentheremin-bridge-gui"),
            "--internal-discover",
        );
        assert!(
            events.lines().any(|line| {
                let event: serde_json::Value = serde_json::from_str(line).unwrap();
                event["Ports"]["midi"].as_array().is_some_and(|names| {
                    names
                        .iter()
                        .any(|n| n.as_str().is_some_and(|s| s.contains(&name)))
                })
            }),
            "GUI worker missed {name}: {events}"
        );
    }
}
