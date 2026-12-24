<p align="center">
  <img src="assets/logo.png" width="128" alt="Melodify logo">
</p>

<h1 align="center">Melodify</h1>

<p align="center">A fast, polished desktop music player and downloader for Windows, written in Rust.</p>

Search YouTube or paste a link, download the audio, and play your library offline with gapless crossfade, an equalizer, synced lyrics, a live visualizer and Discord status. Version 6 is a complete rewrite in Rust (egui, Symphonia and rodio). The old Python version is kept in `legacy/` for reference.

## Download

Grab `Melodify.exe` from the [latest release](https://github.com/JustMrKoala/Melodify/releases/latest). It is a single portable file.

For Android, download `Melodify-android.apk` from the same page, open it on your phone and allow installing from that source. Phones from before about 2017 may need `Melodify-android-32bit.apk`.

For search and downloads Melodify needs `yt-dlp` (in your PATH, next to the exe, or set in Settings). `ffmpeg` is optional and lets downloads be converted to M4A or MP3. Both can be installed with `winget install yt-dlp` and `winget install ffmpeg`.

## Features

**Playback**
* Gapless crossfade (0 to 12 s) and a soft fade on pause and resume
* 5 band equalizer with presets (Bass boost, Vocal, Lo-fi, ...)
* Playback speed, shuffle, repeat (all or one) and a sleep timer (minutes or end of song)
* Queue with "Play next" and "Add to queue", plus autoplay of similar songs
* Picks up where you left off after a restart
* Windows media overlay and media keys
* Lives in the notification area: closing the window keeps the music playing, and Melodify can start with Windows
* Dark glass (acrylic) title bar on Windows 11
* Discord "Listening to" status with cover art, progress and a YouTube button

**Library**
* Home page with shortcuts, "Jump back in", top songs, your artists and discovery
* Library with filter, sorting and smart filters (most played, never played, local, ...)
* Playlists with mosaic covers, drag to reorder, drag songs onto the sidebar, M3U export and suggestions
* Artist pages, history per day, and stats with charts and fun facts
* Import local files by dragging them in or from the menu (MP3, M4A, FLAC, WAV, OGG)
* Titles are cleaned up ("Official Video" removed, artist and title split) and can be edited

**Search and downloads**
* Search shows official songs (from YouTube Music, with the real artist and album) apart from videos uploaded by anyone, so covers and slowed versions no longer win
* Search for artists and bands: their page shows their popular songs, ready to download, even if you have none yet
* Paste a link to a video or a whole playlist
* Download queue with parallel downloads, progress, speed, cancel and retry
* Update yt-dlp from inside the app

**Lyrics and visuals**
* Synced lyrics (lrclib.net) that scroll along; click a line to jump there
* Lyrics are saved with every download, so they also work offline
* Per song offset, and paste your own lyrics (LRC works too)
* Now Playing screen tinted by the cover, with a live spectrum visualizer
* Mini player that stays on top
* Command palette (Ctrl + K), accent colours, interface scale and compact rows

## Android

`android/` holds a native Android version (Android 8 and up, Kotlin with Compose and Media3) with the same look and the same YouTube Music search:

* Search songs, videos and artists, or share a link from the YouTube app to Melodify
* Songs are downloaded to the phone by a built in yt-dlp and play offline, with their covers and synced lyrics
* Plays in the background with controls in the notification and on the lock screen
* Queue, shuffle, repeat, playlists, likes, equalizer presets, playback speed and a sleep timer
* Takes over likes, playlists and songs from the PC: copy `library.json` to the phone and pick it in Settings

Not in the Android version: crossfade, the visualizer, stats and Discord status.

Build it with a JDK 17 or 21 and the Android SDK (platform 35):

```powershell
cd android; .\gradlew assembleRelease
```

The APKs land in `android/app/build/outputs/apk/release`; nearly every phone needs `arm64-v8a`. The APK contains [youtubedl-android](https://github.com/JunkFood02/youtubedl-android), which is GPL 3.0.

## Keyboard shortcuts

| Key | Action |
|---|---|
| Space | Play / pause |
| Ctrl + Left / Right | Previous / next |
| Left / Right | Seek 5 s (Shift: 30 s) |
| Up / Down | Volume |
| M, S, R, L, Q, N | Mute, shuffle, repeat, like, queue, Now Playing |
| Ctrl + K / Ctrl + F / Ctrl + M | Palette, search, mini player |
| ? | All shortcuts |

## Data

Everything lives in `%USERPROFILE%\.melodify`:

* `library.json`: library, playlists, history, settings and session
* `music\`, `artwork\` (square covers), `lyrics\` (cache)

On first start the `data.json` of the Python version is imported automatically. That file itself is never changed.

## Building

```powershell
cargo run --release
```

Or build a standalone exe with an icon into `dist\Melodify.exe`:

```powershell
.\build.ps1
```

The logo and icon are generated by `python tools/brand.py` (needs Pillow and NumPy).

## Tests

```powershell
cargo test
```

Extra tests that use your real library, sound card, Discord or the internet: `cargo test -- --ignored --nocapture`. Among them, `decodes_library` decodes and seeks every file in your music folder, and `discord_probe` shows a test status on Discord for 10 seconds.

Performance helpers (environment variables):

* `MELODIFY_BENCH=1`: plays muted on start, handy for measuring CPU while playing
* `MELODIFY_REPAINT_LOG=path\to\file.log`: logs why egui redrew each frame

## License

See [LICENSE](LICENSE).
