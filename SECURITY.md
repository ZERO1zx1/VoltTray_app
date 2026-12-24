# Security Policy

## Scope and threat model

VoltTray is a local-first desktop battery monitor. The desktop runtime probes supported local OS interfaces and has no telemetry or outbound analytics. Its Tauri Content Security Policy is offline-only (<code>default-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'</code>). Local state is stored in the per-user application configuration directory as <code>volttray-state.json</code> and contains only four preferences: <code>locale</code>, <code>notificationsEnabled</code>, <code>lowBatteryThresholdPct</code>, and <code>launchAtLogin</code>.

VoltTray ships no custom udev rules. Every Linux battery reading comes from interfaces the kernel already exposes to any user: <code>/sys/class/power_supply</code>, UPower, BlueZ's <code>org.bluez.Battery1</code>, OpenRazer, or HeadsetControl.

Install scripts and release downloads contact GitHub when the user explicitly runs them. That download behavior is separate from the desktop runtime.

## Reporting a vulnerability

Please do not publish exploitable details in a public issue. [Report a vulnerability privately through GitHub](https://github.com/ZERO1zx1/VoltTray_app/security/advisories/new) and include:

- affected version or commit;
- operating system and relevant configuration;
- a concise reproduction and impact description;
- any suggested mitigation.

Maintainers should acknowledge the report, coordinate a fix and release with the reporter, and publish an advisory after users have a reasonable update path. Do not include device serials, Bluetooth addresses, or unrelated personal data in a report.

## Supported versions

Security fixes are prepared for the current <code>main</code> branch. Older releases may not receive backports.
