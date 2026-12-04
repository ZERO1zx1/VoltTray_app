use super::{bluetooth_identity, infer_type, make_device_dto, PeripheralDeviceDto};
use serde_json::Value;

fn parse(raw: &[u8]) -> Vec<PeripheralDeviceDto> {
    let Ok(reply) = serde_json::from_slice::<Value>(raw) else {
        return Vec::new();
    };
    if reply["type"] != "a{oa{sa{sv}}}" {
        return Vec::new();
    }
    let data = &reply["data"];
    let Some(objects) = data.as_object().or_else(|| data[0].as_object()) else {
        return Vec::new();
    };

    objects
        .values()
        .filter_map(|interfaces| {
            let device = &interfaces["org.bluez.Device1"];
            if device["Connected"]["data"] != true {
                return None;
            }
            let address = device["Address"]["data"].as_str()?;
            let id = bluetooth_identity(address)?;
            let name = device["Alias"]["data"]
                .as_str()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or("Bluetooth Device");
            let percent = interfaces["org.bluez.Battery1"]["Percentage"]["data"]
                .as_u64()
                .filter(|percent| *percent <= 100);
            let (kind, label_en, label_mn) = infer_type(name, name, "Device");
            let mut reading = make_device_dto(
                0,
                kind,
                label_en,
                label_mn,
                name,
                percent.unwrap_or_default() as u8,
                "unknown",
                "bluetooth",
                "other",
            );
            reading.device_id = Some(id);
            reading.battery_available = percent.is_some();
            reading.battery_source = percent.map(|_| "BlueZ Battery1".into());
            Some(reading)
        })
        .collect()
}

pub(super) fn probe() -> Vec<PeripheralDeviceDto> {
    let output = std::process::Command::new("busctl")
        .args([
            "--system",
            "--json=short",
            "--timeout=1s",
            "--auto-start=no",
            "--allow-interactive-authorization=no",
            "call",
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
        ])
        .output();
    match output {
        Ok(output) if output.status.success() => parse(&output.stdout),
        _ => Vec::new(),
    }
}

pub(super) fn enrich(devices: &mut Vec<PeripheralDeviceDto>, readings: Vec<PeripheralDeviceDto>) {
    for mut reading in readings {
        if let Some(existing) = devices
            .iter_mut()
            .find(|device| device.device_id == reading.device_id)
        {
            if reading.battery_available && !existing.battery_available {
                existing.battery_pct = reading.battery_pct;
                existing.battery_available = true;
                existing.battery_source = reading.battery_source;
            }
        } else {
            reading.slot_id = format!("slot_{}", devices.len() + 1);
            devices.push(reading);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_connected_devices_and_distinguishes_zero_from_missing_battery() {
        let payload = json!({
            "type": "a{oa{sa{sv}}}",
            "data": [{
                "/org/bluez/hci0/dev_00": {
                    "org.bluez.Device1": {
                        "Address": {"type": "s", "data": "AA:BB:CC:DD:EE:00"},
                        "Alias": {"type": "s", "data": "Bluetooth Mouse"},
                        "Connected": {"type": "b", "data": true}
                    },
                    "org.bluez.Battery1": {"Percentage": {"type": "y", "data": 0}}
                },
                "/org/bluez/hci0/dev_01": {
                    "org.bluez.Device1": {
                        "Address": {"type": "s", "data": "AA:BB:CC:DD:EE:01"},
                        "Connected": {"type": "b", "data": true}
                    }
                },
                "/org/bluez/hci0/dev_02": {
                    "org.bluez.Device1": {
                        "Address": {"type": "s", "data": "AA:BB:CC:DD:EE:02"},
                        "Connected": {"type": "b", "data": false}
                    }
                }
            }]
        });
        let readings = parse(payload.to_string().as_bytes());
        assert_eq!(readings.len(), 2);
        assert_eq!(readings.iter().filter(|d| d.battery_available).count(), 1);
        let zero = readings.iter().find(|d| d.battery_available).unwrap();
        assert_eq!(zero.battery_pct, 0);
        assert_eq!(zero.device_id.as_deref(), Some("bluetooth:aa:bb:cc:dd:ee:00"));
    }
}
