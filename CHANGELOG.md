# Changelog

## [1.1.0] - 2026-12-24

### Changed
- Removed the kAirPods D-Bus and M220-specific adapters in favor of fully generic detection: BlueZ `org.bluez.Battery1` now covers split left/right/case Bluetooth headset readings without any external service.
- Upgraded to `windows-rs` 0.101 and refreshed other dependencies (Tauri, serde, Vite, Express 5, GitHub Actions).

### Fixed
- Fixed the CLI `uninstall` command leaving a dangling launcher symlink behind on a second uninstall.
- Fixed the local dev/fallback server's catch-all route after the Express 5 upgrade.

### Security
- Removed the only custom udev rule VoltTray shipped (`70-volttray-m220.rules`). Every Linux battery reading now comes from interfaces the kernel already exposes to any user: `power_supply`, UPower, BlueZ `Battery1`, OpenRazer, or HeadsetControl.

## [1.0.1] - 2026-12-04

### Improved
- Detect more connected peripherals and read standard Bluetooth LE battery levels on Windows and Linux where available.
- Keep connected Windows BLE devices visible when they do not report battery levels.
- Refresh the bilingual landing page with a clearer download link and accurate install-command copy feedback.

### Fixed
- Make Linux local-server autostart invoke the installed Node runtime and preserve the configured port.
- Share hardware scans across local API clients and return current settings after a scan finishes.
- Report settings write failures and retain the previous saved state when a write fails.

## [1.0.0] - 2026-11-22

### Added
- Native `400 × 480` Tauri v2 desktop tray popup with dedicated Preferences panel (`EN` / `MN`, low-battery alerts, `10% / 15% / 20%` threshold, launch at login, keep on top).
- Rust background low-battery daemon with `+5%` recharge hysteresis so native desktop notifications fire even when the tray popup is hidden.
- Real battery design health (`%`) detection via Linux `sysfs` (`energy_full / energy_full_design`) and Windows WMI (`BatteryFullChargedCapacity / BatteryStaticData`).
- Cross-platform CLI installer (`scripts/cli.mjs` — `doctor`, `install`, `uninstall`, `--dry-run`, `--lang en|mn`) plus one-line `scripts/install.sh` (Linux) and `scripts/install.ps1` (Windows).
- Lightweight, 100% original `landing/` site (32 KB) aligned with the desktop app's visual system.
- Multi-resolution VoltTray application icons (`32x32`, `128x128`, `256x256`, `512x512`, and multi-size `.ico`).
- MIT `LICENSE`, GitHub Actions `ci.yml`, and tag-triggered `release.yml`.
- Native headless CLI commands for battery status (table, JSON, and low-battery filtering), autostart, test notifications, and environment diagnostics.
- Single-instance protection that opens the existing popup when VoltTray is launched again.
- CLI and supported-device guides, contribution and security policies, code of conduct, and issue/PR templates.
- Weekly Dependabot updates and automatic deployment of the static landing site to GitHub Pages.

### Changed
- Reorganized repository into a clean Tauri + React structure (`src/components/`, `src/lib/`, `src/server/`, `src-tauri/src/`).
- Merged Windows PowerShell probing into a single hidden (`CREATE_NO_WINDOW`) invocation.
- Guarded `state.json` persistence with `settingsEqual` to stop periodic disk writes on hardware poll ticks.
- Added Windows and Linux Rust CI checks, formatting and Clippy gates, and deterministic npm installs.
- Release builds remain drafts for review and include a SHA-256 manifest for downloaded installers.
- Bundled fonts locally and improved disabled controls, secondary text contrast, and device component layouts.

### Security
- Removed broad `99-volttray-peripherals.rules` udev rule; retained strictly scoped `70-volttray-m220.rules` (`bInterfaceNumber=02` only).
- Enforced strict read-only operation (removed legacy RGB/DPI/audio write paths and telemetry code).
- Removed outbound font requests from desktop `index.html` to honor offline Tauri CSP (`font-src 'self'`).
- Propagated desktop IPC failures to the UI with rollback and a localized error banner.
- Reaped notification child processes, prevented Linux notification argument injection, and removed the Windows temporary tray-icon notification fallback.
- Removed unused AI template metadata and public assets.
