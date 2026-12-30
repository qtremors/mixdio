# Mixdio - Releases

> **Project:** Mixdio
> **Version:** 0.3.1
> **Last Updated:** 2026-12-30

| Version | Key Focus |
| --- | --- |
| [v0.3.1](#v031) | More formats, a real shuffle, whole albums, and pages that use the whole window |
| [v0.3.0](#v030) | New name and interface, word by word lyrics, smart mixes, batch editing, and an equalizer |
| [v0.1.0](#v010) | First release, as Tremors Music: native desktop playback, local library, playlists, and lyrics |

---

# v0.3.1

Fixes for what got in the way in v0.3.0, and more of your files that play.

- **Shuffle** starts with a different track each time, and makes a new order after every round.
- **More files play:** HE-AAC and surround AAC, True Audio, AU, Wave64, and WAV files beyond 4 GB. **Settings → Library** lists every format.
- **Albums** open on every click, and stay whole when a track has a guest or its files do not name an album artist.
- **Choose folders** with the dialog of your system. Nothing asks for a typed path any more.
- **Lyrics and Up next** can be shown or hidden in fullscreen, with buttons or Ctrl + L and Ctrl + Q.
- **The notification area** turns the mini player off as well as on, and holds shuffle and favorite.
- **Settings, About, and other pages** use wide windows, and adapt to narrow ones.
- **Start radio** from an album, artist, genre, or playlist, filter any page with rules such as `genre:jazz`, and press F2 to edit tags.

The files to download are the same as for v0.3.0 below. The [changelog](CHANGELOG.md) has every change.

---

# v0.3.0

Tremors Music is now **Mixdio**. It is still free and still makes no network requests. Nearly everything else has been rebuilt since v0.1.0.

## Coming from Tremors Music

Your library comes along. Install Mixdio and open it once: folders, playlists, favorites, play counts, settings, and the queue are there. The Windows installer finds the earlier app and offers to replace it. The old library is copied rather than moved, so nothing is lost if you go back.

## Highlights

- **Views for every page.** Covers in three sizes, a list, or a compact list, sorted by up to 17 properties, with the columns you choose. Each page remembers its view.
- **Word by word lyrics**, also in fullscreen beside the artwork. Click a line to jump to it, or time your own in the editor.
- **Playlist covers** built from one to nine of the albums inside, generated in one of twelve styles, or your own picture. Albums without artwork get a generated one too.
- **Search with rules**, such as `genre:soul year>=2020`. Save them as a smart mix that keeps updating.
- **Listening history** with top tracks, artists, and albums for a week, a month, a year, or all time.
- **Batch editing** of tags, covers, and loudness, while the music goes on.

## Sound

- Plays FLAC, ALAC, WAV, AIFF, CAF, DSD, WavPack, Monkey’s Audio, Opus, Ogg Vorbis, MP3, AAC, MKA, WebM, and CUE sheets.
- Gapless albums, and crossfade between other tracks.
- An equalizer with ten bands or parametric filters, with import of AutoEq presets, and crossfeed for headphones.
- Exclusive output on Windows, at the sample rate of each file. The signal path shows what happens to the sound.
- Even loudness with ReplayGain, read from your tags or measured by Mixdio.

## On your desktop

- A mini player, media keys, a sleep timer, and playback that goes on after the window closes, if you like.
- Open files, folders, and playlists from your file manager, or drop them on the window.
- Everything works by keyboard. Press **F1** for the list.
- Quick with large collections. In our tests, a search through 10,000 tracks took 14 ms at most.

## Downloads

| File | For |
| --- | --- |
| `windows-x64-setup.exe` | Windows 10 version 1903 or newer, and Windows 11. Installs for your account, without an administrator |
| `windows-x64-portable.zip` | The same without installing. Extract it and run `mixdio.exe` |
| `linux-x64.deb` | Ubuntu 24.04, Debian 13, and newer |
| `linux-x64.tar.gz` | Other systems with glibc 2.39 or newer. Run `./install.sh`, or `./mixdio` to try it |
| Source code | [On GitHub](https://github.com/qtremors/mixdio/tree/v0.3.0), under the tag of the version |

Each file has a `.sha256` checksum. The Windows files are not signed, so Windows may say that it does not know this app: choose **More info**, then **Run anyway**.

## Good to know

- This release was tested on Linux and, for Windows, in a compatibility layer. If something is wrong on your computer, [tell us](https://github.com/qtremors/mixdio/issues); **Settings → About** copies the details that help.
- WMA files and protected music from stores cannot be played.
- Everything that changed, version by version, is in the [changelog](CHANGELOG.md). How your data is kept is in the [privacy policy](PRIVACY.md).

---

# v0.1.0

Tremors Music v0.1.0 is the first release of the native Rust and GPUI application for Windows and Linux. It gives your local music collection a home without accounts, ads, telemetry, or cloud services.

## Highlights

- Browse songs, albums, artists, genres, favorites, recently added, and most played.
- Build playlists and reorder your playback queue, including duplicate tracks.
- Follow local timed lyrics and select a line to seek.
- Restore your queue and position after reopening, with playback paused.
- Choose light or dark themes, seven accents, and fullscreen playback.
- Keep music, lyrics, preferences, and library data on your device.

## Music Library and Folders

- **Search and sorting:** Find tracks across your library and browse album and artist collections.
- **Folder management:** Add folders through a native picker or typed path, rescan, cancel scans, and relocate a folder while retaining matching library records.
- **Incremental updates:** Skip unchanged files and optionally watch registered folders for changes.
- **Local maintenance:** Remove folders, reset library records, and clean unused cached artwork without editing or deleting music and lyric files.

## Playback, Queues, and Playlists

- **Transport controls:** Play, pause, seek, change volume, shuffle, and repeat, with keyboard shortcuts and desktop media controls through Windows SMTC or Linux MPRIS.
- **Queue editing:** Play next, append songs, and reorder entries with buttons or drag-and-drop while preserving duplicate entries.
- **Saved listening:** Create, rename, and delete playlists. Save the queue and playback position for a paused return on the next launch.
- **ReplayGain:** Enable optional track normalization with peak limiting.
- **Audio formats:** Play MP3, FLAC, PCM WAV, Ogg Vorbis, AAC/ADTS, and AAC or ALAC in M4A. WMA and Opus are unsupported.

## Lyrics and Appearance

- **Local lyrics:** Read embedded plain lyrics, LRC, and millisecond ID3 SYLT. A matching UTF-8 `.lrc` sidecar takes precedence.
- **Timed playback:** Follow highlighted lines, scroll with playback, and seek by selecting a lyric line.
- **Your listening space:** Switch themes and accents, control song-list artwork visibility, and open an immersive fullscreen player.

## Privacy and Desktop Setup

- **Offline use:** No sign-in, uploads, cloud sync, online metadata lookups, or automatic update checks. Startup diagnostics remain local.
- **Windows:** Requires Windows 10 version 1903 or newer, or Windows 11, on x64. Packaging supports a per-user installer and a portable ZIP.
- **Linux:** Native builds use the host's graphics, audio, and font libraries. Build and installation guidance covers Debian/Ubuntu, Arch, and Fedora.
- **Source and integrity:** Packaging includes separate matching source archives, dependency notices, and SHA-256 checksums. The application is licensed under GNU GPL v3 only.

## Getting Started and Support

See the [README](README.md#getting-started) to add your music and learn the controls. Download available packages from [GitHub Releases](https://github.com/qtremors/mixdio/releases), and report problems through [GitHub Issues](https://github.com/qtremors/mixdio/issues).

Read the [privacy policy](PRIVACY.md) for local storage and reset behavior, the [developer guide](DEVELOPMENT.md) for builds and verification, and [TASKS.md](TASKS.md) for open findings and remaining platform checks. Version-specific development history is recorded in [CHANGELOG.md](CHANGELOG.md).
