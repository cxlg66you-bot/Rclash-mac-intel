<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/rclash-app-icon-dark-1024.png">
  <img src="assets/brand/rclash-app-icon-light-1024.png" alt="Rclash Logo" width="112" height="112">
</picture>

# Rclash

**A lightweight desktop proxy client built with Rust and GPUI.**

[![Release](https://img.shields.io/github/v/release/2716190547/Rclash?label=Release&color=3D6599&style=flat-square)](https://github.com/2716190547/Rclash/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-1.100.0-AD583B?logo=rust&logoColor=white&style=flat-square)](rust-toolchain.toml)
[![GPUI](https://img.shields.io/badge/UI-GPUI-3D6599?style=flat-square)](https://www.gpui.rs/)
[![Platforms](https://img.shields.io/badge/macOS%20%7C%20Windows%20%7C%20Linux-485260?style=flat-square)](https://github.com/2716190547/Rclash/releases/latest)
[![License](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-537566?style=flat-square)](LICENSE-MIT)

[简体中文](README.md) · **English** · [Website](https://2716190547.github.io/Rclash/) · [Download](https://github.com/2716190547/Rclash/releases/latest) · [Quick start](#quick-start) · [Changelog](CHANGELOG.md)

</div>

Check your outbound IP, measure latency, and switch nodes from Home. To see why a request took a particular route, look up its domain in Connections and inspect the matched rule and proxy chain. Close the main window and Rclash keeps running in the system tray.

| Light · Expanded sidebar | Dark · Collapsed sidebar |
| :---: | :---: |
| [![Light · Expanded sidebar](docs/screenshots/v0.2.0/home-en-light.png)](docs/screenshots/v0.2.0/home-en-light.png) | [![Dark · Collapsed sidebar](docs/screenshots/v0.2.0/home-en-dark.png)](docs/screenshots/v0.2.0/home-en-dark.png) |

<p align="center"><sub>Rclash v0.2.0 · Home on macOS. Nodes, traffic, and memory readings are sample data. Click either image to enlarge.</sub></p>

## Download and install

Get the package for your platform from [GitHub Releases](https://github.com/2716190547/Rclash/releases/latest) or the [Gitee mirror](https://gitee.com/zeng_sc/rclash-releases/releases). Verify the download against `SHA256SUMS` on the same page.

| Platform | File ending | Installation |
| --- | --- | --- |
| macOS · Apple Silicon | `macos-arm64.dmg`, `macos-arm64.zip` | Open the DMG or extract the ZIP and drag `Rclash.app` into Applications. The app has an ad-hoc signature and has not been notarized. |
| macOS · Intel (x86_64) | `macos-x86_64.dmg`, `macos-x86_64.zip` | Open the DMG or extract the ZIP and drag `Rclash.app` into Applications. The app has an ad-hoc signature and has not been notarized. |
| Windows · x86_64 | `windows-x86_64-setup.exe`, `windows-x86_64.zip` | Run the installer and launch Rclash from Start, or extract the entire ZIP and run `rclash_app.exe`. The app is unsigned. Enabling TUN installs the bundled Windows service via UAC. |
| Linux · x86_64 | `linux-x86_64.deb`, `linux-x86_64.tar.gz` | On Debian or Ubuntu, run `sudo apt install ./Rclash-*.deb`. Alternatively, extract the tar.gz and run `Rclash.AppDir/usr/bin/rclash_app`. |

Available formats vary by release. On Windows and Linux, use v0.2.2 or later to avoid the startup crash in v0.2.0.

Rclash follows your system language by default. Choose any of the 12 languages under **Settings → Language**. Appearance can follow the system or stay in light or dark mode.

### App updates

If you use an older version, upgrade manually first. Starting with v0.2.2, official builds check for updates 30 seconds after launch and every six hours thereafter. Use **Settings → About & Diagnostics** to turn off automatic updates or check manually.

On macOS (Apple Silicon and Intel) and default Windows installations, Rclash downloads and verifies updates in the background. Once ready, **Install update** appears at the top right of Home and next to the app version in Settings. In narrow windows, Home shows only the download icon. Select it to install and restart Rclash. The managed proxy restarts briefly. If recovery fails, Rclash attempts to restore the previous version. You can wait to install. Rclash rechecks the saved package on the next launch.

Portable Windows and Linux builds show a download link under **About & Diagnostics**.

## Quick start

Bring a subscription URL or Clash YAML configuration. Rclash does not supply proxy nodes.

1. On first use, click **Import from Clash Verge** or **Import from FlClash** on Home if detected. You can also add a subscription or create a local profile under **Profiles → Profiles & Overrides**.
2. Click **Start Managed Core**. Once Home shows **Connected**, open **Proxies**, test latency, and select a node.
3. On Home, select **Rule** mode and enable **System Proxy**. Visit a page in a browser that uses the system proxy. Search for its domain in **Connections** to verify the route.

**Portable installation or missing import button?** Under **Profiles → Profiles & Overrides**, click **Choose folder…** and select the Clash Verge folder containing `profiles.yaml` or the FlClash folder containing `database.sqlite` and `profiles/`. Import starts when you select the folder.

Rclash copies subscriptions and local YAML files while the other client keeps running. On first import, Rclash selects the source’s active profile when available. Later imports preserve the current selection. The import report lists skipped items. Importing leaves the running core, system proxy and TUN untouched.

- **Clash Verge / Rev** also imports Merge, JavaScript and rule overrides. If both versions are installed, automatic discovery prefers Rev. Choose the older folder manually to import from it.
- **FlClash** imports standard subscription URLs and local profiles. Custom profiles, encrypted subscriptions, extra scripts and app-specific rules are skipped.

**Already running a core?** Add its HTTP or HTTPS controller under **Profiles → Core Endpoints**. Releases ship with [Concord 0b9ec3d](https://github.com/concord-net/concord/tree/0b9ec3d6200428f03647bda4de7a534878021aa7). Use Settings to download Mihomo, meow-rs, or clash-rs, or select a local executable. Supply any GeoDB files required by your routing rules separately.

## Everyday use

- **Manage profiles** — Import from Clash Verge, Clash Verge Rev or FlClash. Apply YAML merges and JavaScript overrides globally or per profile, and preview the diff before applying changes.
- **Switch routes** — Pin groups, test one node or a whole group, then check the outbound IP and service availability on Home.
- **Inspect connections** — Search by domain and compare matched rules, proxy chains, and live transfer rates. Pause and filter logs for more detail.

## How Rclash reduces background work

Rust and GPUI draw a GPU-accelerated desktop interface without bundling Chromium. Tokio handles core communication and subscription updates in the background. The active page determines which data the app requests.

| View | Resource use |
| --- | --- |
| Home | Fetches a connection snapshot about every three seconds. Only the Connections page subscribes to the live connection stream. |
| Logs | Subscribes to core logs only while the page is open and processes entries in batches. The default buffers hold 5,000 log entries and 60 traffic samples. |
| Main window closed | Stops collecting connections, logs, and memory readings. Releases cached connection rows, rules, and diff previews. If the macOS menu bar shows network speeds, only the traffic stream stays active. |

Home shows app and core memory separately. Actual usage depends on the rule set, connection count, and core. See the [stream plan](crates/rclash_backend/src/external_backend.rs), [bounded buffers](crates/rclash_core/src/buffers.rs), and [window cache management](crates/rclash_app/src/state.rs).

## Development and releases

The [toolchain](rust-toolchain.toml) pins Rust 1.100.0. The UI uses [Mark UI](vendor/mark-ui) components and follows the [design system](docs/design/design-system.md). The first build uses [release-core.py](scripts/release-core.py) to download and verify the pinned Concord source archive. The [release workflow](.github/workflows/release.yml) lists platform dependencies.

| macOS | Windows (PowerShell) | Linux |
| --- | --- | --- |
| `./packaging/build-macos.sh` | `./packaging/build-windows.ps1` | `./packaging/build-linux.sh` |

The Windows installer requires NSIS 3. The Linux DEB requires `dpkg-dev`. For archive-only builds, use `--no-dmg` on macOS, `-ZipOnly` on Windows, or `--tar-only` on Linux.

For local macOS updates, run `./packaging/build-macos.sh --install --no-dmg`. [Configure the update signing keys](docs/release-updates.md) before the first release. Before publishing, sync the workspace version in `Cargo.toml`, `Cargo.lock`, and [CHANGELOG.md](CHANGELOG.md). After pushing the release commit to `main`, run `./scripts/release-macos.sh` from a clean checkout on an Apple Silicon Mac. It builds the DMG and ZIP locally, uploads them to a draft, and starts Desktop release to build Windows and Linux packages, sign the update manifest and publish. Stable releases sync to Gitee automatically. Never reuse a published tag.

## License and community

Rclash source is available under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). The bundled Concord core has a separate [GPL-3.0 license](https://github.com/concord-net/concord/blob/0b9ec3d6200428f03647bda4de7a534878021aa7/LICENSE).

[LINUX DO](https://linux.do/) · Chinese-language technology community
