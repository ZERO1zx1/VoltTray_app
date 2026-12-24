# Device battery SDK research and implementation plan

Checked 2026-11-29. This document separates an operating-system battery API from a model-specific driver. No single SDK exposes reliable battery data for every mouse, keyboard, headset, controller, or receiver.

## Recommended provider order

| Priority | Platform | Provider/API | Devices | Integration decision |
| --- | --- | --- | --- | --- |
| 1 | Linux | UPower and `/sys/class/power_supply` | Laptop, UPS, Bluetooth and HID devices when the kernel exposes them | Keep as the generic read-only baseline. UPower exposes `Percentage`, `State`, `IsPresent`, `EnergyFull`, and `EnergyFullDesign`; sysfs is the fallback. |
| 2 | Linux | BlueZ `org.bluez.Battery1` D-Bus | BLE mice, keyboards, headsets, gamepads and split-device components | Add a direct D-Bus provider. Read optional `Percentage`, `Charging`, `Device`, and `Identifier`; never treat an absent property as 0%. |
| 3 | Linux | OpenRazer sysfs | Razer mice, keyboards, headsets and accessories | Keep the existing adapter. It is a vendor provider, not a universal mouse API. |
| 4 | Linux | HeadsetControl JSON or library | Supported USB/wireless headsets | Keep subprocess JSON for portability; consider the C++ library only if process startup becomes a measured problem. |
| 5 | Windows | Windows battery class / `Win32_Battery` / `Windows.Devices.Power` | System batteries and devices that publish a Windows battery object | Keep the current WMI/PnP path and add a native BatteryReport path only when Windows CI has fixtures for it. Null report values must remain unavailable. |
| 6 | Windows/Linux | HID battery usage and model adapters | Receivers and proprietary gaming devices | Add only with a documented report layout, stable identity, permission scope, parser fixtures, and a read-only review. |

## What the official APIs actually guarantee

Linux power-supply sysfs defines common attributes such as `CAPACITY` (0–100), `STATUS`, and health/capacity fields, but individual hardware may omit any attribute. See the [Linux power-supply class](https://www.kernel.org/doc/html/latest/power/power_supply_class.html).

UPower exposes a D-Bus device interface with read-only `Percentage`, `State`, `IsPresent`, `EnergyFull`, and `EnergyFullDesign` properties. See the [UPower device reference](https://upower.freedesktop.org/docs/Device.html).

BlueZ's `org.bluez.Battery1` interface makes `Percentage` optional and explicitly says the property is absent when the level is unknown. Component batteries can expose stable `Device` and `Identifier` values such as left, right, or case. See the [BlueZ Battery1 reference](https://github.com/bluez/bluez/blob/master/doc/org.bluez.Battery.rst).

OpenRazer is a community driver stack for Razer peripherals, so its sysfs values are useful only when OpenRazer is installed and the device is supported. See [OpenRazer](https://openrazer.github.io/) and its [developer documentation](https://github.com/openrazer/openrazer/wiki/Developer-Documentation).

HeadsetControl documents two integration levels: parse `headsetcontrol -o json`, or link its C/C++ library. Its JSON contract distinguishes `BATTERY_AVAILABLE`, `BATTERY_CHARGING`, and `BATTERY_UNAVAILABLE`; that distinction must be preserved in VoltTray. See [HeadsetControl library usage](https://github.com/Sapd/HeadsetControl/blob/master/docs/LIBRARY_USAGE.md).

On Windows, `Win32_Battery` represents batteries exposed to the WMI provider, while the native `BatteryReport` API returns charge/capacity/status values that may be null when the controller does not report them. See [Win32_Battery](https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-battery), [BatteryReport](https://learn.microsoft.com/en-us/uwp/api/windows.devices.power.batteryreport), and [Microsoft battery information](https://learn.microsoft.com/en-us/windows/win32/power/battery-information).

## VoltTray mapping

The current code already has these provider boundaries:

- Linux: `probe_sysfs`, `probe_upower`, BlueZ `Battery1`, `probe_openrazer_sysfs`, `probe_headsetcontrol`, and generic HID discovery.
- Windows: one PowerShell collection for `Win32_Battery` health and PnP battery properties, plus a BLE GATT Battery Service provider for connected Bluetooth LE devices.
- Shared output: `battery_available`, `battery_pct`, `charging_state`, `battery_source`, `protocol_driver`, and a stable `device_id` where the OS provides one.

The generic mouse change uses kernel input capabilities on Linux and the Windows Mouse device class. That improves device discovery, but it cannot create battery telemetry when a wired mouse, receiver, or proprietary firmware does not publish one. The UI must show “battery unavailable” in that case, never a fabricated 0%.

## Implementation order

1. Add a BlueZ `Battery1` provider that consumes `busctl --json=short` or a small D-Bus client, keyed by `Device` + `Identifier`, and merge it with UPower by the Bluetooth identity.
2. Add parser fixtures for mouse, keyboard, headset, controller, left/right/case, absent percentage, charging, disconnected, malformed, and out-of-range payloads.
3. Add Windows fixtures for Mouse-class devices with and without a PnP battery property. Keep WMI/PnP as the compatibility path until native BatteryReport is covered by a Windows test fixture.
4. Add vendor adapters only after a public protocol or driver contract is documented. A device being visible through HID does not prove its battery report layout.
5. Maintain a compatibility table based on tested hardware. “Generic detection” means the OS can identify the device; it does not mean every model's proprietary battery protocol is supported.

## Safety and licensing boundary

All providers must be read-only. They may enumerate devices and read battery/status reports, but must not pair Bluetooth devices, change DPI/RGB/audio, write firmware, set charge limits, or send vendor configuration reports. External provider code and protocols remain attributed to their upstream projects; VoltTray's adapter code must preserve their licenses and notices.

The current repository has no new native SDK dependency. This keeps the Windows/Linux release small and avoids shipping an unverified proprietary protocol implementation.

## Device coverage follow-up

The native probes no longer stop at eight devices. Windows lists present Mouse
and Keyboard class nodes when PnP has no battery reading and leaves the
transport unknown when it cannot establish Bluetooth. Linux uses BlueZ
Device1 for connected Bluetooth devices and same-object Battery1 for optional
battery readings. The BlueZ provider requires system bus access and
`busctl` with JSON support. A missing provider leaves existing sensors usable.

Validate inventory and telemetry separately on real Windows and Linux
hardware. Cover BLE mouse/keyboard/headset/controller, a wired peripheral,
two identical peripherals, and a proprietary receiver. Check disconnect and
reconnect, unknown charge, and a valid zero reading. Windows GATT, composite
device grouping, Bluetooth component batteries on separate objects, and
proprietary receiver adapters require further implementation and fixtures.

## Windows BLE provider

Windows now queries the standard GATT Battery Service and Battery Level
characteristic on connected BLE endpoints. It shares exact Bluetooth-address
matching and battery fallback precedence with the Linux BlueZ provider.
Existing OS readings take precedence when present. A response must contain
one byte in the range 0–100; multiple battery service instances are left to a
component-aware adapter. Windows GATT access and receiver coverage need
physical-device validation.

For the Windows BLE check, use a connected device with a standard Battery
Level characteristic and compare the app reading with the OS or vendor tool.
Repeat after disconnecting and reconnecting. Check that an inaccessible or
unsupported GATT service leaves existing PnP results available and that a
valid zero remains a measured reading.
