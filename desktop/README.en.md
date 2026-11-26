# Relay for Mac

[中文](README.md)

A Rust macOS client for an existing Relay server. Navigation, account controls, the composer, networking, and local file access are native. System WebKit renders messages and documents; the app does not load the hosted website or run a local HTTP server.

## Install

Open `Relay-0.1.0-universal.dmg` and drag Relay to Applications. Supports Apple Silicon, Intel, and macOS 11+. This preview is ad-hoc signed, without Apple notarization. If macOS blocks the first launch, use **System Settings → Privacy & Security → Open Anyway**.

The app restores a saved Keychain credential or imports the server and SK from `~/.config/agent-manager/config.json`. Native screens also support email/password or SK login, registration, verification codes, password reset, and SK management. Credentials are saved only to Keychain when requested.

Existing Go daemons continue discovering sessions and executing work. No device registration or daemon restart is required. Open **Devices** for CLI and skill setup instructions for a new machine.

## Features

- Device switching, search, working-directory filters, favorites, native titles, and renaming.
- Live conversations, older-message and session pagination, per-session drafts, messages during execution, manual stop, permission modes and approvals for Codex and Claude Code.
- New sessions with recent folders, local and remote directory browsing.
- File selection, drag and drop, clipboard images, image compression, OSS uploads, previews and original downloads.
- Markdown, code blocks, tables, formulas, Mermaid pan/zoom/fit/fullscreen, and sandboxed HTML with inline scripts.
- File links, side previews, fullscreen, separate document windows, Finder reveal for local files.
- Conversation and file sharing with expiry (1 hour to 30 days), share lists and revocation.
- Hold-to-talk using macOS speech recognition; release to append an editable transcript to the original draft. Audio is not uploaded to Relay.
- Notification inbox, read state, history, and system notifications only when an Agent explicitly sends one.

Enable system notifications to keep Relay in the menu bar after closing its window. Quit from the menu bar to stop it completely. Notifications are polled while the app runs; delivery pauses while the app is fully quit or the Mac sleeps. Historical unread messages are not displayed as new alerts at startup. Hosted Web Push remains separately available. Task completion never triggers automatic notifications.

Uploads follow server limits: up to 8 attachments, including at most 4 images; 16 MiB per ordinary file and 32 MiB combined. Images are reduced to at most 2048 pixels and approximately 1 MiB, then uploaded directly using OSS presigned URLs.

## Direct local files

The app compares the same physical machine identity as the daemon: SHA-256 of `relay-machine-v1:<IOPlatformUUID>:<uid>:physical`. Names and working-directory paths are not used as identity evidence.

Matching local files are read and watched directly. This branch has no API client, creates no server file job, and performs no OSS upload. Errors remain local instead of silently falling back to remote transfer. Explicitly sharing a local file exports a copy to OSS.

Remote files use server caches, direct OSS downloads and daemon watch leases. Verified bytes are cached locally for up to 30 days, capped at approximately 500 MiB per credential/server scope, with private filesystem permissions. Logging out clears the current scope. Local preview content stays in memory.

Previews support files up to 16 MiB. Plain text display is limited to 256 KiB / 5,000 lines; saved files retain all bytes. HTML inline scripts are allowed inside an isolated iframe; external scripts, network access, forms and eval are restricted. Separate windows keep watching local files; remote documents are snapshots.

## Build

Requires macOS, Rust 1.87+ and Xcode Command Line Tools.

```bash
cd desktop
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run --locked
RELAY_VERIFY_READER=1 cargo run --locked -- --demo-preview
```

Optional renderer tests require Python Playwright and Chromium or installed Chrome:

```bash
python3 tests/reader_browser.py
```

Read-only production verification, using the existing CLI credential:

```bash
cargo run --locked --example verify_live
```

Create a universal app and DMG:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
python3 macos/package.py --universal
```

Artifacts and checksums are written to `dist/desktop/<version>/`. `--install` copies the app to `~/Applications`. Add `--replace-installed` to replace the same Bundle ID while retaining a backup. Packaging does not deploy a server or restart daemons. Use Developer ID signing and notarization for a notarized distribution.
