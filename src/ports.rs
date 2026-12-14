use std::error::Error;
use std::fmt::{self, Write as _};

use anyhow::{Context, Result};
use midir::MidiOutput;
use serialport::SerialPortType;

const DISCOVERY_CLIENT_NAME: &str = "OpenTheremin Bridge port discovery";
const CH340_VENDOR_ID: u16 = 0x1a86;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SerialKind {
    Usb,
    Pci,
    Bluetooth,
    Unknown,
}

impl fmt::Display for SerialKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Usb => "USB",
            Self::Pci => "PCI",
            Self::Bluetooth => "Bluetooth",
            Self::Unknown => "unknown",
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SerialDescriptor {
    pub name: String,
    pub kind: SerialKind,
    pub usb_vid: Option<u16>,
    pub usb_pid: Option<u16>,
    pub serial_number: Option<String>,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
}

impl SerialDescriptor {
    #[must_use]
    pub fn is_open_theremin_candidate(&self) -> bool {
        self.usb_vid == Some(CH340_VENDOR_ID)
            || [
                &self.name,
                text_or_empty(self.manufacturer.as_deref()),
                text_or_empty(self.product.as_deref()),
            ]
            .into_iter()
            .any(|value| {
                let value = value.to_ascii_lowercase();
                value.contains("ch340")
                    || value.contains("ch341")
                    || value.contains("usb-serial")
                    || value.contains("usb serial")
            })
    }
}

impl fmt::Display for SerialDescriptor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} [{}",
            sanitize_display_text(&self.name),
            self.kind
        )?;
        if let (Some(vid), Some(pid)) = (self.usb_vid, self.usb_pid) {
            write!(formatter, " {vid:04X}:{pid:04X}")?;
        }
        if let Some(product) = &self.product {
            write!(formatter, ", {}", sanitize_display_text(product))?;
        }
        if let Some(manufacturer) = &self.manufacturer {
            write!(formatter, ", {}", sanitize_display_text(manufacturer))?;
        }
        if let Some(serial_number) = &self.serial_number {
            write!(
                formatter,
                ", serial {}",
                sanitize_display_text(serial_number)
            )?;
        }
        formatter.write_str("]")?;
        if self.is_open_theremin_candidate() {
            formatter.write_str(" (OpenTheremin/CH340 candidate)")?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PortSelectionError {
    NotFound {
        kind: &'static str,
        query: String,
        available: Vec<String>,
    },
    Ambiguous {
        kind: &'static str,
        query: String,
        matches: Vec<String>,
    },
}

impl fmt::Display for PortSelectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound {
                kind,
                query,
                available,
            } => {
                write!(formatter, "no {kind} matches {query:?}")?;
                write_names(formatter, "available", available)
            }
            Self::Ambiguous {
                kind,
                query,
                matches,
            } => {
                write!(formatter, "{kind} selection {query:?} is ambiguous")?;
                write_names(formatter, "matches", matches)
            }
        }
    }
}

impl Error for PortSelectionError {}

/// Enumerates the serial ports currently visible to the operating system.
///
/// # Errors
///
/// Returns an error when the platform serial-port API cannot be queried.
pub fn serial_ports() -> Result<Vec<SerialDescriptor>> {
    serial_ports_for(None)
}

fn serial_ports_for(selector: Option<&str>) -> Result<Vec<SerialDescriptor>> {
    let mut descriptors = serialport::available_ports()
        .context("could not enumerate serial ports")?
        .into_iter()
        .map(|port| {
            let mut descriptor = SerialDescriptor {
                name: port.port_name,
                kind: SerialKind::Unknown,
                usb_vid: None,
                usb_pid: None,
                serial_number: None,
                manufacturer: None,
                product: None,
            };

            match port.port_type {
                SerialPortType::UsbPort(info) => {
                    descriptor.kind = SerialKind::Usb;
                    descriptor.usb_vid = Some(info.vid);
                    descriptor.usb_pid = Some(info.pid);
                    descriptor.serial_number = info.serial_number;
                    descriptor.manufacturer = info.manufacturer;
                    descriptor.product = info.product;
                }
                SerialPortType::PciPort => descriptor.kind = SerialKind::Pci,
                SerialPortType::BluetoothPort => descriptor.kind = SerialKind::Bluetooth,
                SerialPortType::Unknown => {}
            }
            descriptor
        })
        .collect::<Vec<_>>();

    if cfg!(target_os = "macos") {
        prefer_callout_ports(&mut descriptors, selector);
    }
    descriptors.sort_by_key(|descriptor| natural_port_name(&descriptor.name));
    Ok(descriptors)
}

// IOKit exposes callout and dial-in paths for the same serial interface.
// Keep an explicitly requested dial-in path working for existing CLI users.
fn prefer_callout_ports(ports: &mut Vec<SerialDescriptor>, selector: Option<&str>) {
    let callouts = ports
        .iter()
        .filter_map(|port| port.name.strip_prefix("/dev/cu.").map(str::to_owned))
        .collect::<std::collections::HashSet<_>>();
    ports.retain(|port| {
        let Some(suffix) = port.name.strip_prefix("/dev/tty.") else {
            return true;
        };
        !callouts.contains(suffix) || selector.is_some_and(|s| port.name.eq_ignore_ascii_case(s))
    });
}

/// Enumerates the MIDI output ports currently visible to the operating system.
///
/// # Errors
///
/// Returns an error when the native MIDI API cannot be initialized or a port
/// name cannot be read.
pub fn midi_output_names() -> Result<Vec<String>> {
    let output = MidiOutput::new(DISCOVERY_CLIENT_NAME)
        .context("could not initialize the operating system MIDI output API")?;
    output
        .ports()
        .iter()
        .enumerate()
        .map(|(index, port)| {
            output
                .port_name(port)
                .with_context(|| format!("could not read the name of MIDI output {index}"))
        })
        .collect()
}

/// Resolves an explicit serial-port selector or the special `auto` selector.
///
/// # Errors
///
/// Returns an error when enumeration fails, no port matches, or the selector is
/// ambiguous.
pub fn resolve_serial(selector: &str) -> Result<String> {
    let descriptors = serial_ports_for(Some(selector))?;
    Ok(select_serial_descriptor(&descriptors, selector)?.name)
}

/// Resolves a MIDI output name using exact matching before unique substrings.
///
/// # Errors
///
/// Returns an error when enumeration fails, no output matches, or the selector
/// is ambiguous.
pub fn resolve_midi_output(selector: &str) -> Result<String> {
    let names = midi_output_names()?;
    let index = select_name(&names, selector, "MIDI output")?;
    Ok(names[index].clone())
}

// COM11 is a device address, even while only COM110 is plugged in.
pub(crate) fn numbered_com_port(name: &str) -> bool {
    cfg!(windows)
        && name.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("COM"))
        && name.len() > 3
        && name[3..].bytes().all(|b| b.is_ascii_digit())
}

/// Selects a serial descriptor without opening the port.
/// Numbered Windows COM addresses require an exact, case-insensitive match.
///
/// # Errors
///
/// Returns [`PortSelectionError`] when no descriptor matches or the selection
/// is ambiguous.
pub fn select_serial_descriptor(
    descriptors: &[SerialDescriptor],
    selector: &str,
) -> std::result::Result<SerialDescriptor, PortSelectionError> {
    if selector.eq_ignore_ascii_case("auto") {
        return select_serial_automatically(descriptors);
    }
    let names = descriptors
        .iter()
        .map(|descriptor| descriptor.name.clone())
        .collect::<Vec<_>>();
    let index = match_name(
        &names,
        selector,
        "serial port",
        !numbered_com_port(selector),
    )?;
    Ok(descriptors[index].clone())
}

/// Selects one name using a case-insensitive exact match, then a unique
/// case-insensitive substring match.
///
/// # Errors
///
/// Returns [`PortSelectionError`] when no name matches or multiple names match.
pub fn select_name(
    names: &[String],
    selector: &str,
    kind: &'static str,
) -> std::result::Result<usize, PortSelectionError> {
    match_name(names, selector, kind, true)
}

fn match_name(
    names: &[String],
    selector: &str,
    kind: &'static str,
    allow_partial: bool,
) -> std::result::Result<usize, PortSelectionError> {
    let exact = names
        .iter()
        .enumerate()
        .filter(|(_, name)| name.eq_ignore_ascii_case(selector))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();

    match exact.as_slice() {
        [index] => return Ok(*index),
        [] => {}
        _ => {
            return Err(PortSelectionError::Ambiguous {
                kind,
                query: selector.to_owned(),
                matches: exact
                    .into_iter()
                    .map(|index| names[index].clone())
                    .collect(),
            });
        }
    }

    let selector_lower = selector.to_lowercase();
    let partial = names
        .iter()
        .enumerate()
        .filter(|(_, name)| allow_partial && name.to_lowercase().contains(&selector_lower))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();

    match partial.as_slice() {
        [index] => Ok(*index),
        [] => Err(PortSelectionError::NotFound {
            kind,
            query: selector.to_owned(),
            available: names.to_vec(),
        }),
        _ => Err(PortSelectionError::Ambiguous {
            kind,
            query: selector.to_owned(),
            matches: partial
                .into_iter()
                .map(|index| names[index].clone())
                .collect(),
        }),
    }
}

#[must_use]
pub fn format_serial_ports(descriptors: &[SerialDescriptor]) -> String {
    format_list("Serial ports", descriptors)
}

#[must_use]
pub fn format_midi_outputs(names: &[String]) -> String {
    let indexed = names
        .iter()
        .enumerate()
        .map(|(index, name)| format!("{index}: {name}"))
        .collect::<Vec<_>>();
    let mut listing = format_list("MIDI outputs", &indexed);
    if cfg!(any(target_os = "macos", target_os = "linux")) && names.is_empty() {
        listing.push_str("  Use run --virtual-midi to create OpenTheremin MIDI, then select it in your receiving app.\n");
    }
    if cfg!(target_os = "macos") && names.is_empty() {
        listing.push_str(
            "  Optional IAC Driver setup in Audio MIDI Setup > Window > Show MIDI Studio.\n",
        );
        listing.push_str(
            "  Check “Device is online”, add a bus if needed, click Apply and run list again.\n",
        );
    }
    listing
}

fn select_serial_automatically(
    descriptors: &[SerialDescriptor],
) -> std::result::Result<SerialDescriptor, PortSelectionError> {
    let candidates = descriptors
        .iter()
        .filter(|descriptor| descriptor.is_open_theremin_candidate())
        .collect::<Vec<_>>();

    match candidates.as_slice() {
        [only] => Ok((*only).clone()),
        [] => Err(PortSelectionError::NotFound {
            kind: "OpenTheremin serial port",
            query: "auto".to_owned(),
            available: descriptors.iter().map(ToString::to_string).collect(),
        }),
        _ => Err(PortSelectionError::Ambiguous {
            kind: "OpenTheremin serial port",
            query: "auto".to_owned(),
            matches: candidates.into_iter().map(ToString::to_string).collect(),
        }),
    }
}

fn text_or_empty(value: Option<&str>) -> &str {
    value.unwrap_or_default()
}

fn sanitize_display_text(value: &str) -> String {
    value
        .split('\0')
        .next()
        .unwrap_or_default()
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

fn natural_port_name(name: &str) -> (String, u32) {
    let digit_start = name
        .char_indices()
        .rev()
        .take_while(|(_, character)| character.is_ascii_digit())
        .map(|(index, _)| index)
        .last()
        .unwrap_or(name.len());
    let (prefix, suffix) = name.split_at(digit_start);
    (prefix.to_lowercase(), suffix.parse().unwrap_or_default())
}

fn format_list<T: fmt::Display>(heading: &str, values: &[T]) -> String {
    let mut rendered = String::new();
    let _ = writeln!(rendered, "{heading}:");
    if values.is_empty() {
        rendered.push_str("  (none)\n");
    } else {
        for value in values {
            let _ = writeln!(rendered, "  {value}");
        }
    }
    rendered
}

fn write_names(formatter: &mut fmt::Formatter<'_>, label: &str, names: &[String]) -> fmt::Result {
    if names.is_empty() {
        return formatter.write_str("; no ports are available");
    }
    write!(formatter, "; {label}: {}", names.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn serial(name: &str) -> SerialDescriptor {
        SerialDescriptor {
            name: name.to_owned(),
            kind: SerialKind::Unknown,
            usb_vid: None,
            usb_pid: None,
            serial_number: None,
            manufacturer: None,
            product: None,
        }
    }

    #[cfg(windows)]
    #[test]
    fn numbered_com_address_never_falls_back_to_a_similar_device() {
        let mut ports = vec![serial("COM110")];
        for name in ["COM11", "com11", "COM1"] {
            assert!(matches!(
                select_serial_descriptor(&ports, name),
                Err(PortSelectionError::NotFound { .. })
            ));
        }
        assert_eq!(select_serial_descriptor(&ports, "m11").unwrap(), ports[0]);
        ports.push(serial("COM11"));
        assert_eq!(select_serial_descriptor(&ports, "com11").unwrap(), ports[1]);
        ports.push(serial("com11"));
        assert!(matches!(
            select_serial_descriptor(&ports, "COM11"),
            Err(PortSelectionError::Ambiguous { .. })
        ));
        // MIDI output names with a similar prefix keep their usual matching rules.
        assert_eq!(
            select_name(&["COM110".into()], "COM11", "MIDI output"),
            Ok(0)
        );
        for query in ["COM", "auto", "COMA", "COM11 monitor", "🪄"] {
            assert!(!numbered_com_port(query));
        }
    }

    #[test]
    fn exact_name_wins_over_partial_matches() {
        let names = vec!["Theremin OUT monitor".to_owned(), "Theremin OUT".to_owned()];
        assert_eq!(
            select_name(&names, "theremin out", "MIDI output").unwrap(),
            1
        );
    }

    #[test]
    fn unique_partial_match_is_case_insensitive() {
        let names = vec!["COM3".to_owned(), "COM11".to_owned()];
        assert_eq!(select_name(&names, "m11", "serial port").unwrap(), 1);
    }

    #[test]
    fn ambiguous_partial_match_is_rejected() {
        let names = vec!["COM3".to_owned(), "COM11".to_owned()];
        assert!(matches!(
            select_name(&names, "com", "serial port").unwrap_err(),
            PortSelectionError::Ambiguous { .. }
        ));
    }

    #[test]
    fn iac_hint_is_only_for_empty_mac_midi_lists() {
        let empty = format_midi_outputs(&[]);
        assert!(empty.starts_with("MIDI outputs:\n  (none)\n"));
        assert_eq!(
            empty.contains("--virtual-midi"),
            cfg!(any(target_os = "macos", target_os = "linux"))
        );
        assert_eq!(empty.contains("IAC Driver"), cfg!(target_os = "macos"));
        assert_eq!(
            format_midi_outputs(&["Theremin".to_owned()]),
            "MIDI outputs:\n  0: Theremin\n"
        );
    }

    #[test]
    fn macos_pair_is_one_candidate_for_discovery_auto_and_partial_selection() {
        let mut cu = serial("/dev/cu.usbserial-1420");
        cu.usb_vid = Some(CH340_VENDOR_ID);
        let mut tty = cu.clone();
        tty.name = "/dev/tty.usbserial-1420".to_owned();
        for selector in [None, Some("auto"), Some("usbserial-1420")] {
            for mut ports in [vec![tty.clone(), cu.clone()], vec![cu.clone(), tty.clone()]] {
                prefer_callout_ports(&mut ports, selector);
                assert_eq!(ports, [cu.clone()]);
                if let Some(query) = selector {
                    assert_eq!(select_serial_descriptor(&ports, query).unwrap(), cu);
                }
            }
        }
    }

    #[test]
    fn macos_explicit_dial_in_path_still_works() {
        let path = "/dev/tty.usbserial-1420";
        let mut ports = vec![serial("/dev/cu.usbserial-1420"), serial(path)];
        prefer_callout_ports(&mut ports, Some(path));
        assert_eq!(select_serial_descriptor(&ports, path).unwrap().name, path);
    }

    #[test]
    fn macos_keeps_unpaired_ports_and_distinct_devices() {
        let mut ports = [
            "/dev/tty.usbserial-1420",
            "/dev/cu.usbserial-1420",
            "/dev/tty.usbserial-142",
            "/dev/cu.usbserial-1430",
            "/dev/ttyUSB0",
        ]
        .map(serial)
        .to_vec();
        ports[1].usb_vid = Some(CH340_VENDOR_ID);
        ports[3].usb_vid = Some(CH340_VENDOR_ID);
        prefer_callout_ports(&mut ports, None);
        assert_eq!(
            ports.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            [
                "/dev/cu.usbserial-1420",
                "/dev/tty.usbserial-142",
                "/dev/cu.usbserial-1430",
                "/dev/ttyUSB0"
            ]
        );
        assert!(matches!(
            select_serial_descriptor(&ports, "auto"),
            Err(PortSelectionError::Ambiguous { .. })
        ));
    }

    #[test]
    fn auto_selects_the_only_ch340() {
        let ordinary = serial("COM3");
        let mut theremin = serial("COM11");
        theremin.kind = SerialKind::Usb;
        theremin.usb_vid = Some(CH340_VENDOR_ID);
        theremin.usb_pid = Some(0x7523);
        assert_eq!(
            select_serial_descriptor(&[ordinary, theremin], "auto")
                .unwrap()
                .name,
            "COM11"
        );
    }

    #[test]
    fn auto_refuses_multiple_ch340_ports() {
        let mut first = serial("COM10");
        first.usb_vid = Some(CH340_VENDOR_ID);
        let mut second = serial("COM11");
        second.product = Some("USB-SERIAL CH340".to_owned());
        assert!(matches!(
            select_serial_descriptor(&[first, second], "auto").unwrap_err(),
            PortSelectionError::Ambiguous { .. }
        ));
    }

    #[test]
    fn auto_refuses_a_single_non_ch340_port() {
        assert!(matches!(
            select_serial_descriptor(&[serial("ttyUSB0")], "auto").unwrap_err(),
            PortSelectionError::NotFound { .. }
        ));
    }

    #[test]
    fn auto_refuses_to_guess_among_unrecognized_ports() {
        assert!(matches!(
            select_serial_descriptor(&[serial("COM3"), serial("COM4")], "auto").unwrap_err(),
            PortSelectionError::NotFound { .. }
        ));
    }

    #[test]
    fn names_sort_naturally() {
        let mut names = ["COM11", "COM2", "COM1"];
        names.sort_by_key(|name| natural_port_name(name));
        assert_eq!(names, ["COM1", "COM2", "COM11"]);
    }

    #[test]
    fn display_sanitizes_nul_terminated_windows_metadata() {
        let mut descriptor = serial("COM3");
        descriptor.kind = SerialKind::Usb;
        descriptor.product = Some("CH340\0duplicated tail".to_owned());
        descriptor.manufacturer = Some("Maker\r\nName".to_owned());

        let rendered = descriptor.to_string();
        assert!(rendered.contains("CH340, Maker  Name"));
        assert!(!rendered.contains("duplicated tail"));
        assert!(!rendered.chars().any(char::is_control));
    }
}
