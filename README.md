# OpenWrt RouterView

Native Android/Linux router dashboard written in **Rust + egui**. The UI is not a WebView and does not require a Java/Kotlin application layer.

## Features

- OpenWrt-branded dashboard with live WAN traffic graph.
- Internet reachability, uptime, CPU load, memory, temperature and interface details.
- Connected clients from the router neighbour table, with DHCP names and Wi-Fi association hints.
- Read-only Wi-Fi radio overview (SSID, channel and encryption).
- Android ARM64 APK workflow; tag a version as `v0.2.0` to publish a GitHub Release.

## Install the router agent

Copy `router/install.sh` to your OpenWrt router and run:

```sh
scp router/install.sh root@192.168.1.1:/tmp/routerview-install.sh
ssh root@192.168.1.1 'sh /tmp/routerview-install.sh'
```

Save the API token printed by the installer. In RouterView enter the router LAN IP and token.

The agent is a small read-only CGI endpoint. It reads standard OpenWrt procfs/sysfs/UCI data; it does not change Wi-Fi, firewall, DHCP, WAN or system configuration. The token is stored in `/etc/routerview.token` with mode 0600.

**Security:** use this only on a trusted LAN. The current endpoint uses HTTP and a query-string token, so do not expose it to the public internet or forward its port. Use a VPN or a TLS reverse proxy if remote access is required.

## Build

Linux desktop:

```sh
cargo check
cargo run
```

Android ARM64:

```sh
rustup target add aarch64-linux-android
cargo install cargo-apk --version 0.10.0 --locked
cargo apk build --release --lib
```

GitHub Actions builds an APK on pushes and pull requests. Push a version tag (`git tag v0.2.0 && git push origin v0.2.0`) to attach the APK to a GitHub Release.

## Current limitations

This version is a monitoring dashboard, not a full router configuration panel. Wi-Fi settings, firewall edits, reboot and firmware upgrades are intentionally not exposed until they can be implemented with explicit confirmation, CSRF-safe authenticated operations and rollback.
