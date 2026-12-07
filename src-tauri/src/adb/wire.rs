//! Trames du protocole serveur adb : longueur en 4 chiffres hexadécimaux + charge utile.

use std::io::{self, Read};

use super::types::{DeviceEntry, DeviceState};
use super::AdbError;

/// Requête au serveur : longueur en hexadécimal minuscule sur 4 caractères, puis le service.
pub fn encode_request(service: &str) -> Vec<u8> {
    let mut out = format!("{:04x}", service.len()).into_bytes();
    out.extend_from_slice(service.as_bytes());
    out
}

/// Lit `OKAY`, ou `FAIL` suivi d'un message.
pub fn read_status<R: Read>(r: &mut R) -> Result<(), AdbError> {
    let mut status = [0u8; 4];
    r.read_exact(&mut status)?;
    match &status {
        b"OKAY" => Ok(()),
        b"FAIL" => Err(AdbError::Fail(read_hex_string(r)?)),
        other => Err(AdbError::Protocol(format!(
            "statut inattendu {:?}",
            String::from_utf8_lossy(other)
        ))),
    }
}

/// Lit une chaîne préfixée par sa longueur en 4 chiffres hexadécimaux.
pub fn read_hex_string<R: Read>(r: &mut R) -> io::Result<String> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let len = std::str::from_utf8(&len)
        .ok()
        .and_then(|s| usize::from_str_radix(s, 16).ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "longueur hexadécimale invalide"))?;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Une ligne `serial\tétat` par appareil.
pub fn parse_device_list(s: &str) -> Vec<DeviceEntry> {
    s.lines()
        .filter_map(|line| {
            let (serial, state) = line.split_once('\t')?;
            let serial = serial.trim();
            if serial.is_empty() {
                return None;
            }
            Some(DeviceEntry { serial: serial.to_string(), state: parse_state(state.trim()) })
        })
        .collect()
}

fn parse_state(s: &str) -> DeviceState {
    match s {
        "device" => DeviceState::Device,
        "unauthorized" => DeviceState::Unauthorized,
        "offline" => DeviceState::Offline,
        "authorizing" | "connecting" => DeviceState::Connecting,
        s if s.starts_with("no permissions") => DeviceState::NoPermissions,
        other => DeviceState::Other(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adb::types::DeviceState;
    use crate::adb::AdbError;

    #[test]
    fn encode_request_prefixes_hex_length() {
        assert_eq!(encode_request("host:version"), b"000chost:version");
    }

    #[test]
    fn read_status_okay() {
        assert!(read_status(&mut &b"OKAY"[..]).is_ok());
    }

    #[test]
    fn read_status_fail_carries_message() {
        assert!(matches!(
            read_status(&mut &b"FAIL0010device not found"[..]),
            Err(AdbError::Fail(m)) if m == "device not found"
        ));
    }

    #[test]
    fn parse_device_list_maps_states() {
        let l = parse_device_list(
            "emulator-5554\tdevice\nABC\tunauthorized\nXYZ\tno permissions (udev); see [x]\nQQ\toffline\n",
        );
        assert_eq!(
            l.iter().map(|d| &d.state).collect::<Vec<_>>(),
            [
                &DeviceState::Device,
                &DeviceState::Unauthorized,
                &DeviceState::NoPermissions,
                &DeviceState::Offline
            ]
        );
        assert_eq!(l[0].serial, "emulator-5554");
        assert!(parse_device_list("").is_empty());
    }
}
