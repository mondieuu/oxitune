<div align="center">

<img src="assets/logo-512.png" width="128" alt="Oxitune logo">

# Oxitune

**A fast, easy-to-use music player written in Rust.**

Instant response, a clean modern interface, synced lyrics, album art and a one-click installer.

[![CI](https://github.com/mondieuu/oxitune/actions/workflows/ci.yml/badge.svg)](https://github.com/mondieuu/oxitune/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/mondieuu/oxitune?color=1d9bf0)](https://github.com/mondieuu/oxitune/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platform: Windows](https://img.shields.io/badge/platform-Windows-0078d4)
![Rust](https://img.shields.io/badge/made%20with-Rust-b7410e)

[**Download**](https://github.com/mondieuu/oxitune/releases/latest) · [Features](#features) · [Build from source](#build-from-source) · [Türkçe](docs/README.tr.md)

<img src="docs/images/library.png" alt="Oxitune library view" width="860">

</div>

## Install

1. Download **`Oxitune-Setup-x.y.z.exe`** from the [latest release](https://github.com/mondieuu/oxitune/releases/latest).
2. Run it, pick a folder (or keep the default) and press **Install**.

No administrator rights needed. The installer adds Start menu / desktop shortcuts and an
entry in *Settings → Apps*, so you can uninstall it like any other program.

> The installer is not code-signed yet, so Windows SmartScreen may show a warning the
> first time. Choose **More info → Run anyway**. You can verify the download against
> `SHA256SUMS.txt` on the release page.

<div align="center">
<img src="docs/images/installer.png" alt="Oxitune installer" width="520">
</div>

## Features

- **Fast.** A native Rust app (egui) that starts instantly and stays responsive with large libraries; album art is decoded on a background thread.
- **Library and playlists.** Add folders, browse by artist and album, open an album to see its tracks, or use the *All songs* tab. Multiple playlists, drag and drop, search that ignores case and diacritics.
- **Lots of formats.** MP3, FLAC, OGG/Vorbis, WAV, AAC/M4A and more (via Symphonia).
- **Synced lyrics.** Reads `.lrc` files and embedded lyrics, and can fetch missing ones from [lrclib.net](https://lrclib.net).
- **Online metadata.** Finds missing titles, artists, albums and cover art, shows an artist biography, and can write the corrected tags back to your files (both optional).
- **10-band equalizer** and a **spectrum / waveform visualizer**.
- **Windows integration.** Media keys, the Windows media card (volume flyout / lock screen), and Previous / Play / Next buttons on the taskbar thumbnail.
- **Themes.** *Modern* (dark and light, with colors taken from the album art) and *Classic*.
- **English and Türkçe.**
- **Updates from GitHub.** *File → Settings → Check for updates* downloads the new installer, verifies its SHA-256 checksum and installs it.
- **Portable data.** Settings, playlists and the library are stored in `oxitune-data` next to the program.

<table>
  <tr>
    <td><img src="docs/images/now-playing.png" alt="Now playing with lyrics"></td>
    <td><img src="docs/images/playlist.png" alt="Playlist view"></td>
  </tr>
  <tr>
    <td><img src="docs/images/light-theme.png" alt="Light theme"></td>
    <td><img src="docs/images/visualizer.png" alt="Visualizer"></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img src="docs/images/settings.png" alt="Settings with update check" width="60%"></td>
  </tr>
</table>

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| `Space` | Play / pause |
| `Ctrl` + `→` / `←` | Next / previous track |
| `Ctrl` + `↑` / `↓` | Volume up / down |
| `Enter` | Play the selected track |
| `Delete` | Remove the selected track from the playlist |
| Media keys | Play / pause, next, previous (also work while the window is in the background) |

## Privacy

Oxitune only talks to the internet when you let it: lyrics ([lrclib.net](https://lrclib.net)), track
metadata and cover art (iTunes Search API), artist biographies (Wikipedia) and update checks
(GitHub). Online lookups can be turned off in *Settings*, and your music files never leave your PC.

## Build from source

You need [Rust](https://rustup.rs) (stable) on Windows.

```powershell
git clone https://github.com/mondieuu/oxitune.git
cd oxitune
cargo run --release -p oxitune      # run the player
cargo test --workspace              # run the tests
./scripts/build-installer.ps1       # build dist/Oxitune-Setup-<version>.exe
```

Project layout:

| Path | Contents |
| --- | --- |
| `crates/core` | Track model, library scanning, playlists, audio engine, plugin interface |
| `crates/plugins` | Equalizer, spectrum, lyrics, online metadata, biography, update checker |
| `crates/app` | The egui user interface and Windows integration |
| `crates/installer` | The self-extracting installer / uninstaller |
| `scripts/` | Build and packaging scripts |
| `docs/` | Screenshots and translated documentation |

Releases are automated: pushing a tag such as `v0.2.0` makes GitHub Actions build the installer and
publish it together with `SHA256SUMS.txt`, which is what the in-app updater downloads.

## Contributing

Bug reports, ideas and pull requests are welcome. Please open an
[issue](https://github.com/mondieuu/oxitune/issues) first for larger changes.

## Credits

The Modern theme is inspired by [Eole](https://github.com/Ottodix/Eole-foobar-theme) for foobar2000.
Oxitune is an independent project and contains no code from foobar2000 or Eole.

## License

[MIT](LICENSE)
