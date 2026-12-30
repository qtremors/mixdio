# Mixdio - Privacy Policy

## Local Processing

Mixdio processes music locally. It has no accounts, telemetry, uploads, cloud sync, online metadata lookup or automatic update checks. Icons are bundled; no backend server is needed.

The app reads selected music folders, metadata, embedded artwork and matching `.lrc`, `.ttml`, and `.txt` lyric files. Browsing and scanning never modify music. The metadata editor writes tags, embedded lyrics, and images only when you choose **Save to file**. It checks for outside file changes and validates a temporary copy before replacing the original. The local lyric editor writes a matching sidecar only when you choose **Save lyrics**, with an outside-change check. Folder removal and library resets never delete music. **Move to trash**, or **Move to Recycle Bin** on Windows, asks first and then moves the chosen music files, with the lyric files that belong to them, to the trash of the system. Automatic folder updates watch only registered roots and can be disabled.

## Stored Data

Its local data directory under Windows local app data or Linux XDG local data holds `library.sqlite3`, SQLite WAL/shared-memory files, a daily copy named `library-copy.sqlite3`, cached covers, chosen local artist, playlist and mix images, window positions and `startup.log`. The local startup log records version, platform and diagnostic errors; it is never uploaded. **Settings → About → Library data** shows the location; `MIXDIO_DATA_DIR` (or legacy `TREMORS_DATA_DIR`) overrides it for testing. The database stores paths, tags, lyrics, playlists, favorites, counts, preferences, queue IDs and playback position.

It also keeps a listening history: for each track you listen to for more than a few seconds, its title, artist and album, when it started, how long it played, and whether it counted as a play. The Listening page, play counts, smart mixes and song radio use it on your computer only. Entries remain after a track leaves your library. Turn it off with **Settings → Playback → Remember what I play**, or erase it, along with play counts, with **Clear history**. Resetting the library also erases it. Both also delete the daily copy, which returns on another day without what was erased. If Tremors Music, the app's earlier name, was used on the computer, its library is copied once, and the original stays where it was. If you replace a damaged library, the damaged file stays in the data directory under a name starting with `library-damaged` until you delete it.

## Desktop Integration

Opening a file while Mixdio runs passes its path to the running copy through a local pipe on Windows or a socket in the data directory on Linux. Files opened from outside the library are read to play them and are not added to it. The Windows installer adds Mixdio to the **Open with** list if chosen, and uninstalling removes it. The buttons under **Settings → About** open a page in your browser; the app itself requests nothing.

Desktop media controls expose current-track metadata to Windows SMTC or the local Linux session bus. Artwork references are local file URLs; the app does not fetch remote artwork.

## Your Choices

Removing the executable leaves library data in your user profile. The Windows uninstaller deletes it as well if you turn on **Forget my library too**. Music files stay either way. Reset controls erase application records without deleting music. To erase all app data, close the app and remove the displayed data directory. Copying it backs up the library, but music paths must remain valid. **Settings → Backup** also saves a local curation archive containing playlists, favorites, play counts and listening history, preferences, music paths, and chosen artwork. It excludes the music files and is never uploaded. Restore can map a moved folder, adds playlists that are not there yet, and merges curation.

## Build and Website Requests

Dependency downloads happen when building, separately from normal app use. See [LICENSE.md](LICENSE.md).

The project website reads public release information and statistics from GitHub. These requests are separate from the desktop app, which operates offline.
