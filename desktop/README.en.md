# Relay for Mac

[简体中文](README.md)

Loads the existing Relay web interface in macOS WebKit. A private Rust process adds local file access and automatic LAN transfers; conversations, approvals, attachments, sharing and accounts keep using the web application.

![Existing web interface and local preview with fixture data](screenshots/web-preview.png)

## Install and sign in

[Download Relay for Mac](https://relay.chaojibot.com/downloads/mac). The login screen, sidebar and [installation guide](https://relay.chaojibot.com/docs/) also include this public download link.

Open `Relay-0.3.2-universal.dmg` and drag Relay into Applications. Requires macOS 13+; supports Apple Silicon and Intel. Preview builds use an ad-hoc signature and are not notarized. If macOS blocks the first launch, choose **Open Anyway** in System Settings → Privacy & Security.

Sign in using your existing Relay email and password. WebKit stores the browser session. Valid browser sessions saved by the previous client are migrated when available; an SK-only installation requires a normal web login. SKs are never exchanged for browser credentials. Set a self-hosted server directly on the login page with **服务地址 → 连接**, or use **Relay → 服务地址…** (⌘,) or the menu bar icon. Saving switches immediately and persists across restarts. First launch uses existing desktop settings, then CLI configuration, then `https://relay.chaojibot.com`. `open -a Relay --args --server https://relay.example.com` remains a temporary override. Switching closes old file windows and releases local previews; accounts and credentials are not transferred. Sign in separately to each server. Device daemon settings are unaffected.

## Automatic file routing

Click a file link in a conversation. Relay selects the route automatically:

| Source | Transfer | Change detection |
| --- | --- | --- |
| This Mac | Rust reads the file directly; no server or OSS upload | Filesystem events with metadata checks |
| Device on the same IPv4 subnet | HTTPS directly to the device with a pinned certificate | Metadata every 2 seconds; content only when changed |
| Other device, or unavailable direct connection | Existing cloud jobs, OSS cache and presigned downloads | Existing device watches and polling fallback |

The preview identifies local or LAN reads. If a LAN connection fails, the current content remains visible while Relay falls back to the cloud. The existing 16 MiB limit applies; downloads preserve all bytes while text previews retain the web application's display limits. Missing or unreadable local files show an error directly.

Local identity compares the authenticated device record against the current Mac's `IOPlatformUUID + uid` digest, never its name or directory. Local reads work with existing daemons. LAN transfers require an updated server and **Relay CLI 0.7.3+** on the source device. After updating, run `relayctl daemon restart` when its tasks have finished; no registration changes are needed. Allow macOS local network access and incoming Relay connections in the source device's firewall. IPv6-only and cross-subnet networks use cloud fallback.

The daemon chooses an available TLS port. Addresses and certificates arrive through authenticated device metadata; the client probes only advertised private addresses on its own subnet. Five-minute grants bind access to an owned device and a specific path. File contents bypass the server. The endpoint rejects browser-origin requests and follows the source OS user's file permissions.

Local and LAN files stay in memory, outside the web application's persistent cache. Closing the last preview window releases its handle. Fullscreen, independent windows, original downloads and change updates remain available. Explicit sharing exports a copy through the existing cloud flow; uploaded attachments retain their original OSS behavior.

HTML previews retain the existing sandbox: inline scripts allowed, external scripts, network access and `eval` blocked. Sandboxed documents cannot access the native bridge. Voice and notification availability depends on WebKit and browser permissions; this wrapper does not implement separate native speech or push services.

## Build and verify

Requires macOS 13+, Rust 1.87+, Xcode Command Line Tools, Go and Python:

```bash
cd desktop
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --bin relay-core
python3 tests/bridge.py
python3 tests/lan.py
python3 macos/package.py --debug --no-dmg
python3 tests/native.py ../dist/desktop/0.3.2/Relay.app
```

Native tests serve the repository's existing web UI locally and verify actual app previews without cloud file jobs. LAN tests exercise the Go TLS service and Rust client, including certificate pinning, grants and updates; a private IPv4 interface is required.

```bash
python3 -m pip install playwright
python3 -m playwright install chromium
python3 tests/accelerator_browser.py
rustup target add aarch64-apple-darwin x86_64-apple-darwin
python3 macos/package.py --universal
```

Artifacts are written to `dist/desktop/<version>/`: app, DMG and SHA-256 checksum. `--install --replace-installed` upgrades `~/Applications/Relay.app`, keeping `Relay.previous.app`. Packaging does not deploy the server or restart device daemons.

Universal release builds also stage the DMG, checksums and release manifest in `dist/downloads/desktop/`. Copy that directory into `desktop/` under the server's `relay.downloads` directory. `/downloads/mac` redirects to the current release. Version directories are immutable; update `current.json` for subsequent releases. To stage an existing bundle, run `python3 macos/stage_downloads.py ../dist/desktop/0.3.2`.

## Structure

- `native/Sources/`: AppKit windows, WebKit, file dialogs and browser-cookie synchronization.
- `web/accelerator.js`: file acceleration for the configured origin's top-level conversation and file pages.
- `src/core.rs`: private Rust subprocess handling identity, file access and watches.
- `src/direct.rs`: subnet detection, certificate pinning, grants and direct transfers.
- `internal/relay/direct_files.go`: daemon TLS file endpoint.
- `server/.../DirectFiles.java`: owner checks and path-bound grants; no schema migration.

The native bridge accepts only file operations, verifies origin, page path and main frame. Quitting the app stops only its own Rust process, leaving the existing Relay daemon running.
