<div align="center">

<img src="assets/logo-512.png" width="128" alt="Oxitune logo">

# Oxitune

**A fast, easy-to-use music player written in Rust.**

Your own files or your own [Jellyfin](https://jellyfin.org) server, a calm black interface, synced lyrics, album art and a one-click installer.

[![Release](https://img.shields.io/github/v/release/mondieuu/oxitune?color=1d9bf0)](https://github.com/mondieuu/oxitune/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platform: Windows](https://img.shields.io/badge/platform-Windows-0078d4)
![Platform: iOS](https://img.shields.io/badge/platform-iOS-lightgrey)
![Rust](https://img.shields.io/badge/made%20with-Rust-b7410e)

[**Download**](https://github.com/mondieuu/oxitune/releases/latest) · [Features](#features) · [Build from source](#build-from-source) · [Türkçe](docs/README.tr.md)

<img src="docs/images/library.png" alt="Oxitune library view" width="860">

</div>

## Install

1. Download **`Oxitune-Setup-x.y.z.exe`** from the [latest release](https://github.com/mondieuu/oxitune/releases/latest).
2. Run it, pick a folder (or keep the default) and press **Install**.

No administrator rights needed. The installer adds Start menu / desktop shortcuts and an
entry in *Settings → Apps*, so you can uninstall it like any other program.

Oxitune starts in Turkish. To switch to English, click the gear and pick **English** under *Dil* (Language).

> The installer is not code-signed yet, so Windows SmartScreen may show a warning the
> first time. Choose **More info → Run anyway**. You can verify the download against
> `SHA256SUMS.txt` on the release page.

<div align="center">
<img src="docs/images/installer.png" alt="Oxitune installer" width="520">
</div>

## Features

- **Fast.** A native Rust app (egui) that starts instantly and stays responsive with large libraries; album art is decoded on a background thread.
- **Library and playlists.** A home page with what you played and added last. Browse by playlist, album, artist, song or genre, and search in a way that ignores case and diacritics. Create, rename, sort and fill playlists in a few clicks.
- **Fits any window.** Wide on a big screen, and as compact as a phone app when you make the window narrow.
- **Your own Jellyfin server.** Sign in and the server's library and playlists appear, next to any folders you add from this PC. Changes to playlists are saved on the server, so they show up on your other devices. Songs are downloaded before they play and the next one is fetched ahead.
- **Downloads.** Keep a playlist, album or genre on your PC, as the original files or as smaller 96, 128 or 192 kbps copies.
- **Gapless playback.** Songs follow each other without a gap, with an optional crossfade, and the volume is evened out for files that carry a ReplayGain tag. Pick the output device in *Settings*.
- **Picks up where you left off.** The last song and its position come back when you start Oxitune again.
- **Favorites and smart lists.** Mark songs as favorites; *Most played*, *Recently played* and *Recently added* fill themselves. With Jellyfin, favorites and listens are kept in sync with the server, and listens can also be sent to [ListenBrainz](https://listenbrainz.org).
- **Your own smart lists and folders.** Set rules by artist, album, title, genre, year, favorites or plays and the list fills itself; group playlists in folders and give them your own cover. Rules and folders stay on this PC.
- **Works offline.** Favorites and plays made while the server is unreachable are sent when it comes back.
- **Share cards.** Copy or save a picture of the song, or of up to six lines of its lyrics.
- **Queue.** *Play next*, *Add to queue*, and an *Up next* list you can reorder.
- **Artists, albums, discs.** Browse by artist; multi-disc albums and compilations stay together.
- **Your library stays current.** Folders are checked every two minutes for new and deleted files. Edit the tags of your own files, and import or export M3U playlists.
- **Download songs (Vinyra).** Type a list of songs, open a TXT file or paste a YouTube or Spotify playlist link; [Vinyra](https://github.com/mondieuu/vinyra)'s engine finds each song on YouTube and saves it as MP3, M4A, FLAC or WAV, with tags and cover art, straight into your library. It needs `yt-dlp` and FFmpeg, which are not part of Oxitune: they are found if installed, or installed with winget when you ask. Oxitune keeps its own copy of `yt-dlp` up to date (checked at most once a day, when you open the download screen). Only download what you have the right to.
- **Sleep timer, tray and mini player.** Stop the music after a while or at the end of the song, keep playing from the notification area, or shrink Oxitune to a small always-on-top window.
- **Lots of formats.** MP3, FLAC, OGG/Vorbis, WAV, AAC/M4A and more (via Symphonia).
- **Synced lyrics.** Reads `.lrc` files and embedded lyrics, and can fetch missing ones from [lrclib.net](https://lrclib.net).
- **Online metadata.** Finds missing titles, artists, albums and cover art, shows an artist biography, and can write the corrected tags back to your files (both optional; files that belong to a server are never changed).
- **10-band equalizer** and a **spectrum / waveform visualizer**.
- **Windows integration.** Media keys, the Windows media card (volume flyout / lock screen), and Previous / Play / Next buttons on the taskbar thumbnail.
- **Other looks.** The default *Glass* look (a floating sidebar and player bar made of blurred glass, a colour background taken from the cover, and a full-screen player), plus *Oxitune*, *Modern* (dark and light) and *Classic* with a menu bar and panels, under *Settings → Appearance*.
- **English and Türkçe.**
- **Updates from GitHub.** *Settings → Check for updates* downloads the new installer, verifies its SHA-256 checksum and installs it.
- **Portable data.** Settings, playlists and the library are stored in `oxitune-data` next to the program.

<table>
  <tr>
    <td><img src="docs/images/now-playing.png" alt="Now playing"></td>
    <td><img src="docs/images/lyrics.png" alt="Synced lyrics"></td>
  </tr>
  <tr>
    <td><img src="docs/images/playlist.png" alt="Playlist view"></td>
    <td><img src="docs/images/settings.png" alt="Settings"></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img src="docs/images/compact.png" alt="Oxitune in a narrow window" width="80%"></td>
  </tr>
</table>

The optional *Modern* look:

<table>
  <tr>
    <td><img src="docs/images/light-theme.png" alt="Modern look, light"></td>
    <td><img src="docs/images/visualizer.png" alt="Modern look, dark, with the visualizer"></td>
  </tr>
</table>

## iPhone and iPad

The [`ios/`](ios) folder holds Oxitune for iPhone and iPad: a SwiftUI app for your own Jellyfin server, with playlists, search, background playback and downloads for offline listening. It is not on the App Store; you build it with Xcode and install it on your own device. See [ios/README.md](ios/README.md) (in Turkish) for the steps.

## Connecting to Jellyfin

1. Start Oxitune and enter your user name and password.
2. If the server is not on this PC, click **Server address** and enter it (for example `https://music.example.com`).
3. Press **Sign In**.

No server? Click **Use without a server** and add a music folder from *Settings*.

The password is used once and never stored. The access token Jellyfin returns is encrypted with your
Windows account. The library is synced when Oxitune starts and every two minutes. If the server runs on the same
PC, songs are played straight from their folder and nothing is copied.

*Upload a song* in the settings needs a small companion service running next to the Jellyfin server.
That service is not part of this repository yet; everything else works with a standard Jellyfin server.

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| `Space` | Play / pause |
| `Ctrl` + `→` / `←` | Next / previous track |
| `Ctrl` + `↑` / `↓` | Volume up / down |
| `→` / `←` | Skip 5 seconds forward / back |
| `Ctrl` + `F` | Search |
| `Ctrl` + `M` | Mini player |
| `Esc` | Go back |
| `Enter` / `Delete` | Play / remove the selected track (*Modern* and *Classic* looks) |
| Media keys | Play / pause, next, previous (also work while the window is in the background) |

## Privacy

Oxitune talks to the internet for these things, each of which can be turned off in *Settings*: lyrics
([lrclib.net](https://lrclib.net)), track metadata and cover art (iTunes Search API), artist biographies
(Wikipedia) and update checks (GitHub). Lookups and the update check are on by default; writing found tags
into your files and sending listens to ListenBrainz are off until you turn them on. If you sign in to a Jellyfin server, Oxitune also talks to that server. If you use *Download songs*, the song names and links you enter are sent to YouTube, and Spotify links to Spotify; `yt-dlp` updates come from its GitHub page. Your music files never leave your PC.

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
| `crates/plugins` | Equalizer, spectrum, Jellyfin client, lyrics, online metadata, biography, update checker |
| `crates/app` | The egui user interface and Windows integration |
| `crates/installer` | The self-extracting installer / uninstaller |
| `scripts/` | Build and packaging scripts |
| `docs/` | Screenshots and translated documentation |

Each release contains the installer and `SHA256SUMS.txt`, which is what the in-app updater downloads.

The artists, songs and covers in the screenshots are made up.

## Contributing

Bug reports, ideas and pull requests are welcome. Please open an
[issue](https://github.com/mondieuu/oxitune/issues) first for larger changes.

## Credits

The Modern theme is inspired by [Eole](https://github.com/Ottodix/Eole-foobar-theme) for foobar2000.
Oxitune is an independent project and contains no code from foobar2000 or Eole.

The Glass look uses the [Inter](https://github.com/rsms/inter) typeface, under the
[SIL Open Font License 1.1](assets/fonts/Inter-LICENSE.txt).

## License

[MIT](LICENSE)
