use super::{bluetooth_identity, infer_type, make_device_dto, PeripheralDeviceDto};
use std::time::{Duration, Instant};
use windows::core::{RuntimeType, GUID};
use windows::Devices::Bluetooth::GenericAttributeProfile::GattCommunicationStatus;
use windows::Devices::Bluetooth::{
    BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Storage::Streams::DataReader;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows_future::{AsyncStatus, IAsyncOperation};

const BATTERY_SERVICE: GUID = GUID::from_u128(0x0000180f_0000_1000_8000_00805f9b34fb);
const BATTERY_LEVEL: GUID = GUID::from_u128(0x00002a19_0000_1000_8000_00805f9b34fb);

pub(super) fn address_identity(value: &str) -> Option<String> {
    if value.len() != 12 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let address = (0..12)
        .step_by(2)
        .map(|offset| &value[offset..offset + 2])
        .collect::<Vec<_>>()
        .join(":");
    bluetooth_identity(&address)
}

fn wait<T: RuntimeType + 'static>(
    operation: windows::core::Result<IAsyncOperation<T>>,
    deadline: Instant,
) -> Option<T> {
    let operation = operation.ok()?;
    while operation.Status().ok()? == AsyncStatus::Started {
        if Instant::now() >= deadline {
            let _ = operation.Cancel();
            return None;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    operation.GetResults().ok()
}

fn battery_level(device: &BluetoothLEDevice, deadline: Instant) -> Option<u8> {
    let services = wait(
        device.GetGattServicesForUuidAsync(BATTERY_SERVICE),
        deadline,
    )?;
    if services.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let services = services.Services().ok()?;
    // A single percentage cannot represent multiple independent component batteries.
    if services.Size().ok()? != 1 {
        return None;
    }
    let service = services.GetAt(0).ok()?;
    let result = wait(
        service.GetCharacteristicsForUuidAsync(BATTERY_LEVEL),
        deadline,
    )?;
    if result.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let characteristics = result.Characteristics().ok()?;
    if characteristics.Size().ok()? != 1 {
        return None;
    }
    let characteristic = characteristics.GetAt(0).ok()?;
    let result = wait(
        characteristic.ReadValueWithCacheModeAsync(BluetoothCacheMode::Cached),
        deadline,
    )?;
    if result.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let buffer = result.Value().ok()?;
    if buffer.Length().ok()? != 1 {
        return None;
    }
    let percent = DataReader::FromBuffer(&buffer).ok()?.ReadByte().ok()?;
    (percent <= 100).then_some(percent)
}

fn read_connected_devices() -> Option<Vec<PeripheralDeviceDto>> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let selector = BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
        BluetoothConnectionStatus::Connected,
    )
    .ok()?;
    let endpoints = wait(
        DeviceInformation::FindAllAsyncAqsFilter(&selector),
        deadline,
    )?;
    let mut readings = Vec::new();
    for endpoint in endpoints {
        if Instant::now() >= deadline {
            break;
        }
        let Ok(endpoint_id) = endpoint.Id() else {
            continue;
        };
        let Some(device) = wait(BluetoothLEDevice::FromIdAsync(&endpoint_id), deadline) else {
            continue;
        };
        let Ok(address) = device.BluetoothAddress() else {
            continue;
        };
        let Some(id) = address_identity(&format!("{address:012x}")) else {
            continue;
        };
        let Some(percent) = battery_level(&device, deadline) else {
            continue;
        };
        let name = endpoint
            .Name()
            .map(|name| name.to_string())
            .unwrap_or_default();
        let (kind, label_en, label_mn) = infer_type(&name, &name, "Device");
        let mut reading = make_device_dto(
            0,
            kind,
            label_en,
            label_mn,
            &name,
            percent,
            "unknown",
            "bluetooth",
            "standard_ble_bas",
        );
        reading.device_id = Some(id);
        reading.battery_source = Some("Windows BLE GATT".into());
        readings.push(reading);
    }
    Some(readings)
}

pub(super) fn probe() -> Vec<PeripheralDeviceDto> {
    // Use a separate MTA thread regardless of the caller's COM apartment.
    std::thread::spawn(|| {
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            return Vec::new();
        }
        let readings = read_connected_devices().unwrap_or_default();
        unsafe { RoUninitialize() };
        readings
    })
    .join()
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::address_identity;

    #[test]
    fn normalizes_only_valid_bluetooth_addresses() {
        assert_eq!(
            address_identity("AABBCCDDEEFF").as_deref(),
            Some("bluetooth:aa:bb:cc:dd:ee:ff")
        );
        assert_eq!(address_identity("aabb"), None);
        assert_eq!(address_identity("aabbccddeefg"), None);
    }
}
