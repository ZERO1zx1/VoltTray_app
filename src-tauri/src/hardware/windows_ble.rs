use super::{bluetooth_identity, infer_type, make_device_dto, PeripheralDeviceDto};
use std::time::{Duration, Instant};
use windows::core::{RuntimeType, GUID, HSTRING};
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
    if Instant::now() >= deadline {
        return None;
    }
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

struct WinRtApartment;

impl WinRtApartment {
    fn initialize() -> Option<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.ok()?;
        Some(Self)
    }
}

impl Drop for WinRtApartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn read_endpoint(endpoint_id: &str, name: &str, deadline: Instant) -> Option<PeripheralDeviceDto> {
    let _apartment = WinRtApartment::initialize()?;
    let device = wait(
        BluetoothLEDevice::FromIdAsync(&HSTRING::from(endpoint_id)),
        deadline,
    )?;
    let address = device.BluetoothAddress().ok()?;
    let id = address_identity(&format!("{address:012x}"))?;
    let percent = battery_level(&device, deadline);
    let (kind, label_en, label_mn) = infer_type(name, name, "Device");
    let mut reading = make_device_dto(
        0,
        kind,
        label_en,
        label_mn,
        name,
        percent.unwrap_or_default(),
        "unknown",
        "bluetooth",
        if percent.is_some() {
            "standard_ble_bas"
        } else {
            "other"
        },
    );
    reading.device_id = Some(id);
    reading.battery_available = percent.is_some();
    reading.battery_source = percent.map(|_| "Windows BLE GATT".into());
    Some(reading)
}

fn read_connected_devices() -> Option<Vec<PeripheralDeviceDto>> {
    let _apartment = WinRtApartment::initialize()?;
    let selector = BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
        BluetoothConnectionStatus::Connected,
    )
    .ok()?;
    let endpoints = wait(
        DeviceInformation::FindAllAsyncAqsFilter(&selector),
        Instant::now() + Duration::from_secs(3),
    )?;

    // Start every endpoint read before waiting so a slow GATT device cannot delay the others.
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut workers = Vec::new();
    for endpoint in endpoints {
        let Ok(endpoint_id) = endpoint.Id() else {
            continue;
        };
        let endpoint_id = endpoint_id.to_string_lossy();
        let name = endpoint
            .Name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_default();
        if let Ok(worker) =
            std::thread::Builder::new().spawn(move || read_endpoint(&endpoint_id, &name, deadline))
        {
            workers.push(worker);
        }
    }
    Some(
        workers
            .into_iter()
            .filter_map(|worker| worker.join().ok().flatten())
            .collect(),
    )
}

pub(super) fn probe() -> Vec<PeripheralDeviceDto> {
    // Enumerate from an MTA thread regardless of the caller's COM apartment.
    std::thread::spawn(|| read_connected_devices().unwrap_or_default())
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
