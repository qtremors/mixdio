# Mixdio Changelog

## [0.3.1] - 2026-12-30

- Made **Shuffle** start with a different track each time. It kept the first one of the page, so the same song always came first. With repeat, the order is new after every round, also when shuffle is on and nothing is queued.
- Opened albums, artists, and playlists on every click. A hand that moved by three pixels while clicking started to drag them instead.
- Played HE-AAC, surround, Main, LTP, and low-delay AAC in `.m4a`, `.mp4`, and `.aac` files, which failed or were silent.
- Added True Audio (`.tta`), AU (`.au`, `.snd`), Wave64 (`.w64`), and WAV files beyond 4 GB (RF64 and BW64), and found `.m4r`, `.weba`, `.wave`, and `.bwf` files when scanning.
- Read every file as what it contains, also DSD, Monkey's Audio, and True Audio with the wrong ending. A track that cannot be played is skipped, also if it is the first one, and the message names its kind of sound instead of its path.
- Replaced every field for typing the path of a folder with the folder dialog of the system: for adding a folder, relocating one, and restoring a backup. **Settings → Library** adds folders too.
- Added buttons to show or hide lyrics and what plays next in fullscreen. Ctrl + L and Ctrl + Q, and the buttons of the player, now hide them as well, and **Settings → Appearance** keeps the choice.
- Let the menu in the notification area turn the mini player off as well as on, and added shuffle and favorite to it, each with a check mark.
- Removed every underline.
- Gave **Settings** and **About** the whole page: cards stand side by side in wide windows and below each other in narrow ones. About shows what your library holds, and Library lists every format Mixdio plays.
- Laid out **Music folders**, the check-up, the search page, and the editors for tags and lyrics to use wide windows in the same way.
- Kept albums whole whose files do not name an album artist. One guest on a track split them, and compilations fell apart into as many albums as artists. The tags of files stay as they are.
- Listed albums on the pages of artists that only the album credits, such as Various Artists.
- Let the filter of every page understand the rules of searches, such as `genre:jazz`.
- Added **Start radio** to albums, artists, genres, playlists, and folders, **Copy artist and title** to tracks, and editing tags and measuring loudness to artists and genres.
- Added F2 to edit the tags of what is selected or rename a playlist, and F5 to look for new music. Shortcuts for playback and pages also work while a field has the focus.
- Added a button that leads onward to empty playlists, favorites, and the queue.
- Said why a built-in mix is empty instead of offering to edit it.
- Made the labels of buttons that are not available readable, and let notices about warnings go after a while. The warnings stay in **Music folders**.
- Fixed the installer script, which some versions of NSIS refused.

## [0.3.0] - 2026-12-30

- Brought over the library of Tremors Music, the app's earlier name: folders, tracks, playlists, favorites, play counts, settings, and the queue. The Windows installer finds the earlier app, keeps its choices, and offers to replace it.
- Drew covers for playlists, mixes, and albums that have none. **Choose a cover…** in their menu offers twelve styles with endless variations, or a picture of your own.
- Put covers of playlists together from one to nine of their albums, in six arrangements and any order. They follow when the playlist changes, and look the same on every page and in the sidebar. Backups keep every choice.
- Gave the Windows installer and uninstaller the look of the app, in fewer steps, and let the uninstaller forget the library too if asked.
- Added a `.deb` package for Linux, and to the archive a script that installs Mixdio for one user, with its menu entry and icon.
- Added **Settings → About** with the version, the license, the licenses of everything included, and the details that help with a report.
- Found music that was added, changed, or removed while Mixdio was closed when it starts, without a word if nothing changed.
- Read files whose name ends in the wrong format by what they contain, and kept tracks whose tags are damaged. Both were left out of the library. Tags of `.oga` files are read and edited too.
- Counted removed tracks in the result of a scan.
- Made the whole of every text field react to a click. Above and below the text, a click marked the field but typing had no effect.
- Let **Reset all sound settings** be undone.
- Gave the titles on the page of an album more room: its cover and format are shown once at the top, not again in every row.
- Said in plain words what happens to the sound in the signal path, and showed `>=` in the examples of rules the way it is typed.
- Fixed double spaces in lyrics that are timed by word.
- Made the icon sharp at every size, and the window title say Mixdio.
- Gave scanning, measuring loudness, saving tags, and moving files a panel of a fixed size, with a progress bar, a count, and the file at hand. **Cancel** stays in one place; it used to move with the length of every file name.
- Stopped measuring loudness as soon as it is cancelled, not after the track at hand.
- Kept buttons in place while the label beside them changes, such as **Save** and **Saving…**, and while the number of selected tracks grows.
- Offered examples of rules on the search page, each one click away.
- Replaced slogans on Home, Search, and empty pages with text that says what is there or what to do.
- Shortened the hint of the search field, and renamed the page **DSP & EQ** to **Equalizer**.
- Kept messages of the system out of the local log, so that it shows what matters.
- Kept the folder names of the computer that builds Mixdio out of the program.
- Wrote the website anew, with a tour of the player, and lyrics, a search, and playlist covers to try.
- Gave buttons, fields, and choices one height wherever they stand side by side, and lined up text, icons, covers, and buttons on every page and in every dialog. In the small sidebar, the logo now stands above the icons.
- Kept every icon of the sidebar in its place when the names come and go.
- Let everything light up smoothly under the pointer, and at once. Rows and covers changed color abruptly, and some buttons not at all.
- Drew new sliders with a knob that is easy to take hold of. Volume and the position in the track show theirs under the pointer. Balance, preamp, speed, and the bands of the equalizer fill from their neutral place.
- Made scrolling with the wheel flow from step to step, and let covers fade in when they are read.
- Opened pages without a pause, and slid the mark of a chosen tab to its new place.
- Faded what scrolls below the player, which stood out beneath its edge.
- Kept a track paused when its position is changed right after Mixdio opens. It started to play.
- Kept the buttons of long dialogs in view while their content scrolls, and moved those for saving tags and lyrics to the top of their page.
- Quieted the hearts and menus in lists until the pointer is on their row.
- Kept lines of lyrics from wrapping differently when they are sung.
- Showed pages without content alike, in the same place.
- Named the kinds of pictures in tags in words.
- Said in plain words that a sound output does not work. The details are in the log.
- Hid the hint of a button once it is pressed. It could stay where the button had been.
- Folded the groups in the sidebar by keyboard, and showed the focus on red buttons.
- Pointed every link at the new home of the project, `qtremors/mixdio`, and left its source code out of the downloads. GitHub offers it for every version.

## [0.2.9] - 2026-12-29

- Fixed the daily safety copy of the library on Windows. It was never written there.
- Kept music playing while its tags, lyrics, artwork, or loudness are saved. Playback paused before.
- Moved music files to the trash or the Recycle Bin from the menu of tracks and albums, or with the Delete key. Lyric files beside them go along. Files on a drive without a trash stay on Linux, and Windows asks before it erases them.
- Selected all copies but the best with one button on the page of duplicate tracks, which now shows where in the music folders each copy is.
- Kept the favorite, play count, and playlists of a renamed file when copies of it exist. They could go to a copy that was deleted.
- Drew the effect of the equalizer as a curve. The frequencies named below the old one were not where they belong.
- Put a fader or slider of the sound settings back with a double click, and named the types of parametric filters in words.
- Deleted a playlist or moved files to the trash with Enter when asked.
- Showed one button to add a folder on each page instead of two, and only the name beside the logo.
- Split the equalizer, page views, media controls, and recognizing moved files into smaller files.

## [0.2.8] - 2026-12-29

- Made editing the tags of several files show its progress, with a button to cancel it. Everything else keeps working meanwhile; it had to wait until all files were saved before.
- Saved tags and lyrics with Ctrl+S, and tags with Enter. The cursor stays where it was, and **Revert** drops unsaved changes.
- Named the track on the pages that edit its tags and lyrics.
- Showed failed saves of lyrics as errors. They appeared in green.
- Made Enter submit the fields for folders and for the shortest length. A path that cannot be added stays in its field, with the reason beside it, and may be written in quotes or start with `~`.
- Marked music folders that cannot be found, and offered to relocate them with a folder picker.
- Restored backups from other computers and systems with a suggested place for every folder, and showed how many tracks were found before anything is restored. Backups can hold up to 128 MB, and one with much artwork no longer refuses to be restored.
- Listed the warnings of the last scan under **Music folders**, and let their notice be closed.
- Kept the output open between tracks while the chosen device is not connected. It was opened again for every track. The settings now say that the device is missing.
- Looked for output devices in the background, and only when they are shown.
- Played directly to 24-bit and 8-bit devices on Linux.
- Said in plain words that a file was moved or its drive is not connected.
- Made search faster in large libraries, and showed how many tracks the artists and albums it finds have.
- Opened the menu of a selection made with Ctrl+A by keyboard.
- Split reading and writing of backups, work on many files, rows, searches, and outputs into smaller files.

## [0.2.7] - 2026-12-29

- Made scrolling through long lists smoother. Each step takes the interface a third less time, because only the list is drawn again, not the sidebar, the dock, and the side panel, and because its rows are lighter.
- Opened menus with the Menu key or Shift+F10, for the selection, a focused cover, or a link in the sidebar.
- Let menus appear smoothly, and stopped the hint of a button from covering the menu it opened.
- Kept pages from scrolling behind an open menu.
- Kept the filter field in its place when nothing matches.
- Added a button to clear the search. Escape clears it too, and pressed again returns to the page before.
- Added Ctrl+J to find the playing track in the current list, or on its album.
- Described empty pages in words instead of "0 tracks · 0 s".
- Split the page header, the listening page, the key bindings, and the selection into smaller files.

## [0.2.6] - 2026-12-29

- Made music follow the output on Windows. It moves along when another device becomes the default, such as headphones that were just connected, and returns to the chosen device when that comes back.
- Made playback pause and keep its place when its device is disconnected, instead of going on aloud elsewhere. Play continues on the device that is there.
- Recovered by itself when the sound stops although the device is still there, for example after the computer slept or the format of the device was changed.
- Let other apps use the device while music is paused in exclusive mode. It stayed locked until Mixdio was stopped or closed.
- Gave the volume control a curve that fits hearing, so that half way sounds about half as loud. It did almost nothing in its upper half before. Saved volumes sound as loud as they did.
- Made the mouse wheel, page keys, and the arrows of shelves on Home glide to their destination instead of jumping. Reduced motion turns that off.
- Added a compact sidebar with icons only, with Ctrl+B or the button beside Back. Narrow windows use it by themselves, so Mixdio now fits into half of a smaller screen.
- Showed the artwork of playlists in the sidebar.
- Showed the name of each music folder and how much music it holds.
- Shared the room of wide windows between titles, artists, albums, and genres instead of giving all of it to titles.
- Named the page **Folders** like its link, and wrote the start page and totals in plainer words.

## [0.2.5] - 2026-12-29

- Added crossfade between tracks, from 3 to 12 seconds. Tracks that follow each other on an album stay as they are.
- Added going to an entry by typing the first letters of its name, in every list and grid.
- Fixed seeking that landed beside the chosen place: up to five seconds away in MKA and WebM files, and up to an eighth of a second in MP3, AAC, and Ogg files. It is now exact in every format.
- Fixed the short silence that encoders put around AAC and Opus tracks being played, which left gaps in albums. The length of MKA and WebM files is now known.
- Fixed silence after going back in the last moments of an M4A or MKA file.
- Fixed noise in DSD playback, and the end of incomplete DSD files playing as long silence.
- Stopped damaged WAV, AIFF, and CAF files from silencing the player until it was restarted.
- Skipped tracks that cannot be played, such as those on a disconnected drive, instead of stopping at the first one.
- Applied loudness settings to the current track at once.
- Loaded lyrics and most tags only when needed. Large libraries open faster and use less memory.
- Added `lyrics:yes` and `lyrics:no` to search, and lyrics to the rules of smart mixes.
- Fixed pages and dialogs that scrolled into empty space, and scroll bars that went on behind the dock.
- Joined selected rows that touch into one block.
- Described settings, the signal path, and themes in plainer words, and left out what is unknown from track details.
- Grouped the digits of large numbers.

## [0.2.4] - 2026-12-28

- Made volume, pause, equalizer, seeking, and skipping act at once instead of after the sound that was already buffered, and without clicks.
- Changed the title and position with the music when tracks follow each other without a gap. They changed a moment too early.
- Fixed the last few milliseconds of resampled tracks being cut, and resampled albums losing their wave between tracks.
- Made Mixdio sleep until something happens instead of checking several times per second. Clicks, media keys, and finished work show sooner, and it uses less processor time, above all while idle or minimized.
- Added motion that answers to what you do: the side panel slides, dialogs and messages fade in and out, artwork and its color blend into those of the next track, and buttons and cards respond while pressed. All of it can be interrupted, and reduced motion turns it off.
- Made favorites, playlists, and settings work while the library is scanned.
- Made renamed and moved files keep their favorites, play counts, playlists, lyric timing, and place in the queue.
- Stopped a disconnected drive that leaves an empty folder behind from emptying the library.
- Added a copy of the library, renewed each day. If the library is ever damaged, the page that says so offers to go back to the copy, to try again, or to start fresh.
- Made search ignore accents, so `bjork` finds Björk. Sorting and filters do the same.
- Fixed a playlist with one missing file that could not be exported. Tracks of an album in a single file with a CUE sheet can now be exported and come back in place.
- Fixed restoring a backup twice adding every playlist again.
- Read playlists, CUE sheets, and lyrics that older Windows programs saved.
- Read titles, covers, and disc numbers of DSD files in more encodings, and folder artwork in any case, under more names, and as WebP.
- Fixed lyrics with an `[offset:]` moving the wrong way, repeated lines highlighting the wrong words, and word times in square brackets showing as text.
- Checked the result of editing several files as strictly as that of editing one, before the original is replaced.
- Kept all other settings when a single one cannot be read.
- Added the width of each band to the parametric equalizer.
- Made the app and its installer smaller.

## [0.2.3] - 2026-12-24

- Added opening music from the desktop. Files, folders, CUE sheets, and M3U playlists opened with Mixdio play right away, whether or not the library has them. Their menu offers to add the folder to the library.
- Limited Mixdio to one running copy. Opening another file plays it in the window that is already there.
- Added a mini player with Ctrl+Shift+M or its button in the dock. It shows artwork, controls, seeking, and volume in a small window, which stays on top and remembers its place on Windows.
- Added **Keep playing when closed** on Windows, off by default. Mixdio then stays in the notification area, with a menu to show it, open the mini player, control playback, and quit.
- Added command line options to queue files and to play, pause, skip, or stop the running player, and playback actions to the menu of the Linux launcher.
- Added choices to the Windows installer: a desktop shortcut, Mixdio in the **Open with** list of audio files, and a menu entry for folders. File associations stay as they are. Setup now waits for a running Mixdio to be closed.
- Rebuilt editing the tags of several files. Fields show what the files share or which values differ, only changed fields are written, a tag can be removed from every file, and one cover can be set for all.
- Fixed editing several files writing every shared field again, and leaving that page without a warning about unsaved changes.
- Added Jump back in, Picked for today, and Your artists to Home, with up to 20 collections on each shelf. Their arrows now move by a whole view.
- Described the built-in smart mixes in plain words instead of their rules.
- Released artwork memory while the window is minimized or hidden.
- Dropped audio files now play even if the library does not have them.
- Fixed a disc number of 0 on MP3 files that only have a total number of discs, and dark switch knobs that were hard to see.
- Fixed the window showing other colors and an empty library for a moment at startup.
- Fixed a library that cannot be opened looking like an empty one. The page now says so and names the file.
- Gave the window its own icon on Linux.
- Gave the Windows installer Mixdio's own artwork.

## [0.2.2] - 2026-12-24

- Added selection to every list and grid. Click selects, Ctrl and Shift extend, Ctrl+A takes everything, arrow keys move, Enter plays or opens, and Delete removes from playlists and the queue. A double-click anywhere on a row plays it.
- Added a bar for the selection above the dock with play, play next, queue, playlist, favorite, and remove.
- Added menus to albums, artists, genres, playlists, smart mixes, and folders, on covers, rows, the sidebar, and their own pages. Track menus work by right-click everywhere, including the dock and Up Next, and link to each artist of a track.
- Added dragging. Tracks and collections can be dropped on playlists and into the queue, playlists and the queue can be reordered, and folders, audio files, and playlist files can be dropped on the window.
- Added a dialog for adding to playlists that filters, creates, and shows where tracks already are.
- Added a filter for the current page with Ctrl+F, separate from searching the library. F11 alone now opens fullscreen.
- Added a Forward button, mouse side buttons, and Alt+Right. Going back also restores the filter.
- Added Recently added to the sidebar, made its playlist and mix sections fold, and made it reachable with the keyboard.
- Made the title and artist in the dock open the album and artist. The volume responds to the mouse wheel and shows its level, and the time can count down.
- Playing rows can pause, the window title names the track, and Play with an empty queue starts the current page.
- Added removal buttons and dragging to Up Next.
- Added disc headings to albums with several discs, and headings to search results, which now also find playlists and genres.
- Added a theme that follows the system, a sleep timer for the end of the current track, and a window that reopens at its last size.
- Added shortcuts for shuffle, repeat, favorite, new playlist, and settings. Up and Down now move through lists, and Ctrl with them changes the volume.
- Gathered the actions of each page into Play, Shuffle, Select, and one menu.
- Fixed Date created, which listed playlists by name, and playlist artwork with repeated or empty tiles.
- Named the playlist when asking to delete it, and shortened messages after scans, imports, and exports.

## [0.2.1] - 2026-12-23

- Added five layouts to every page that lists music: large covers, covers, small covers, a list, and a compact list. Each page remembers its own layout and order.
- Added sorting to every page. Tracks can be ordered by title, artist, album artist, album, genre, composer, year, length, date added, last played, play count, favorites, sound quality, bitrate, format, file size, or location, and collections by name, artist, year, tracks, albums, length, plays, and dates. Every order can be reversed, and entries without a value come last.
- Made list headings clickable to sort, and added a choice of columns to track lists: artist, album, genre, year, plays, last played, date added, file size, and format. Columns fold away when space runs out.
- Made the interface respond faster to the pointer. The sidebar, dock, side panel, and every row and cover now redraw on their own instead of together.
- Limited how often Windows is sent accessibility details, because other running programs could make movement stutter.
- Rebuilt the dock as one solid surface floating over the page, without the shadow and strip behind it. Pages scroll underneath and end clear of it.
- Rebuilt fullscreen as two equal halves, artwork and controls on the left and lyrics on the right, both centered. Without lyrics, the artwork takes the middle.
- Kept the current lyric line in the middle with smooth scrolling. Other lines fade with distance, and a button returns to the current line after scrolling away.
- Moved lyric editing and timing behind a lyric options button, so they no longer appear by default.
- Added a play button on covers and collection rows, and right-click menus on track covers.
- Grouped the track menu, and added removal from playlists and the queue to it. Buttons to move and remove tracks appear only while pointing at a row.
- Replaced outlined playback, skip, and favorite icons with solid ones, and showed long totals in hours and days.
- Moved notices from a bar that shifted the page to a small message above the dock.
- Stopped Up Next from repeating the current track, made artists round in lists, and moved list scrollbars away from row buttons.

## [0.2.0] - 2026-12-23

- Added a Listening page with listening time, plays, streaks, activity by day and hour, and top tracks, artists, and albums for the last 7 days, 30 days, 12 months, or all time.
- Changed what counts as a play. A track now counts after half of it or four minutes, so skipping through songs no longer changes Most played. History can be turned off or cleared in Settings, and is included in backups.
- Added song radio. Choose **Start radio** in a track's menu for a varied queue of related music from your library.
- Added Autoplay, off by default, which continues with similar music when the queue ends.
- Added Library check-up, which finds duplicate tracks, split albums, and missing artists, track numbers, artwork, genres, and years. It lists the affected tracks ready for batch editing and never changes files.
- Added undo for deleted playlists and smart mixes, removed playlist tracks, and queue changes, through a button in the notice or Ctrl+Z.
- Extended smart mixes and search with `OR`, exclusion with `-`, `sort:`, `limit:`, ages such as `added<30d` and `lastplayed>6m`, lengths such as `duration<4m`, and `cover:missing` and `folder:`.
- Rebuilt the smart mix dialog with more one-click rules, a syntax guide, and a preview. Mixes can now be edited, and a search can be saved as a mix. Added the Daily Mix and Forgotten Favorites mixes.
- Added queue actions to save the queue as a playlist, remove repeats, and clear upcoming tracks. Up Next shows the time remaining.
- Added **Show in folder** to the track menu, and a list of keyboard shortcuts on F1 or `?`.
- Fixed playback stopping with an audio device error when the computer was briefly too busy. It now continues.
- Added shuffle, repeat, exact seeking, and album artist, genre, and track number to Linux desktop media controls. They no longer wake the computer 100 times a second, or announce the position every second.
- Made the application file smaller by embedding only the icons and logo size it uses and optimizing the whole program together, and reduced background activity while paused or idle. The sound device can now sleep a few seconds after playback pauses.
- Placed dialog buttons side by side at the lower right, and made Enter save a smart mix.
- Fixed the Windows version failing to build. Its exclusive output now uses the format and buffer size the device accepts, and reports a device that stops responding.
- Fixed CUE tracks from lossless files missing from lossless and hi-res counts, badges, and mixes.
- Fixed new smart mixes occasionally sharing an identity with an existing one, so that deleting one removed both.

## [0.1.9] - 2026-12-22

- Made scanning several times faster by reading files in parallel. New music appears while a scan runs, progress shows how many files remain, and cancelling keeps the tracks already read.
- Added album sorting by title, artist, year, or date added. Library lists now ignore letter case and order numbers by value, so "Volume 2" comes before "Volume 10".
- Stopped volume changes, favorites, playlist edits, and settings from reloading the whole library, and made search, sorting, and large queues faster.
- Made the side-panel lyrics scroll with the song. Scrolling away pauses following until the current line is back in view.
- Reduced processor use during playback by redrawing only when the clock, seek bar, or lyrics visibly change.
- Fixed song titles disappearing from track tables when the side panel was open or the window was small. Artist, album, format, and move columns now fold away as space runs out, with artist and album shown under the title, and table headers line up with their columns.
- Limited artwork memory. Covers are decoded at the size they are shown and released after they leave the screen, so browsing a large album grid no longer keeps every cover in memory.
- Made the Up Next panel draw only the visible tracks, so opening it with a very large queue is instant. It opens at the playing track.
- Moved artwork colour analysis off the interface thread, and corrected artwork colours after switching between light and dark themes.
- Added Move up and Move down to the track menu in playlists and the queue.
- Gave text fields visible borders, tightened collection cards, moved Playlists above Smart Mixes in the sidebar, and made finished status messages clear themselves. Errors and warnings stay until dismissed.
- Cleaned up the output device list by hiding ALSA conversion plugins, removing duplicates, and replacing meaningless rate limits with readable descriptions.

## [0.1.8] - 2026-12-21

- Renamed the application, workspace (`mixdio-app/`), Cargo crates (`mixdio`, `mixdio-core`), desktop binary (`mixdio` / `mixdio.exe`), brand icons (`Mixdio.{svg,png,ico}`), and packaging artifacts from **Tremors Music** to **Mixdio**.
- Updated window titles, `Mixdio STUDIO` sidebar wordmark, Settings footer, OS media controls (`display_name = "Mixdio"`, `dbus_name = "mixdio"`), Windows version resources, NSIS installer, Linux `.desktop` entry, documentation, and landing page.
- Switched default local data directory to `Mixdio` with `MIXDIO_DATA_DIR` (retaining legacy `TREMORS_DATA_DIR` fallback) and `.mixdio-backup` curation archives (continuing to accept legacy `.tremors-backup` archives on restore).
- Bundled offline OFL typography (`Manrope` + `JetBrains Mono` in `assets/fonts/`), warm-neutral Obsidian Dark / Pure OLED / Crisp Light tonal surfaces with subtle hairlines, elevated artwork shadows, pill navigation and segmented controls, and solid white slider thumbs.
- Added pure-Rust dominant artwork color extraction (`extract_cover_hsl`) driving dynamic color-washed album/artist/playlist heroes, ambient fullscreen listening mode, and a floating bottom Now Playing dock with a shape-morphing Play/Pause transport button.
- Added a collapsible 320 px right-side `Up Next` / `Lyrics` inspector drawer with responsive Home card reflow, upgraded the 10-band Graphic EQ to vertical studio console faders, and unified dialogs, folders, filters, selection bars, and metadata/lyric editors under the new visual system.
- Added a standalone zero-dependency demo library generator (`mixdio-app/scripts/generate-demo-library.py`) creating tagged lossless, Hi-Res 24/96, DSD64, CUE sheet, procedural album art, and synced LRC/TTML lyric fixtures for screenshots and offline testing.

## [0.1.7] - 2026-12-21

- Redesigned the desktop shell into the Refined Dark Studio layout with an edge-to-edge 84 px bottom Now Playing dock (centered circular transport, wide seek bar, clickable gold/emerald Signal Path badge, DSP/EQ shortcut indicator, and right-aligned utility controls) plus a transient dismissible status bar.
- Redesigned the 236 px sidebar with `Tremors STUDIO` branding, distinct iconography per section, a 3 px left primary accent rail, Smart Mixes above the fold, and lossless library telemetry footer.
- Upgraded Album, Artist, Playlist, and Smart Mix headers into editorial hero cards with format summaries, album-wide `Edit album tags` and `Scan ReplayGain` actions, and streamlined the top search/action bar.
- Aligned track tables with uppercase sticky column headers (`#`, `TITLE`, `ARTIST`, `ALBUM`, `FORMAT`, `TIME`), non-truncating Hi-Res gold and lossless format pills, per-track ReplayGain scan and CUE edit guards, studio Home quick cards (with Hi-Res Audio shortcut), max-width Music folders cards, and bottom-docked Fullscreen mode.

## [0.1.6] - 2026-12-21

- Rebuilt Settings into a tabbed, max-width studio layout (`Audio Output`, `DSP & EQ`, `Playback`, `Library`, `Appearance`, `Backup`) with live DAC/interface selection, Shared vs. Exclusive output mode switching, Rubato Sinc resampler presets, and one-click offline EBU R128 ReplayGain album scanning.
- Added the live Audio Signal Path Inspector modal displaying Source, ReplayGain, 64-bit DSP, Sample Rate Conversion, Output DAC, and clipped-sample telemetry with gold/emerald quality indicators.
- Added the New Smart Mix modal with quick audiophile query chips and live library match counts, plus redesigned DSD/hi-res technical Track Details cards with modal click-occlusion protection.
- Added the Batch Metadata Editor page pre-populated with shared tags across selected tracks, plus studio bulk selection actions for batch tag editing and ReplayGain scanning.

## [0.1.5] - 2026-12-21

- Added offline EBU R128 (`-18 LUFS`) + 4× true-peak track and album ReplayGain scanning and atomic tag writing (`ebur128` + `lofty`) via `LibraryCommand::ScanReplayGain` with live progress events.
- Added built-in and custom offline Smart Mixes (`Hi-Res Audio`, `Lossless Archive`, `Unplayed`, `Needs ReplayGain`) and structured audiophile query DSL evaluation (`hires:`, `lossless:`, `dsd:`, `cue:`, `format:`, `rate>=`, `bits>=`, `rg:missing`, `year>=`) across browsing and search.
- Added multi-value artist and genre library indexing, batch metadata patching (`BatchMetadataPatch` / `apply_batch_patch`) preserving untouched tags and track numbers, and end-to-end audiophile integration tests.
- Built the 64-bit DSP & Equalizer studio panel featuring a live 24-bar biquad frequency response curve, 10-band Graphic EQ + Harman preset, Parametric EQ band editor, AutoEQ `.txt` import, BS2B crossfeed selector, soft-knee limiter toggle, and Refined Dark Studio / Pure OLED / Crisp Light surface palette tokens.

## [0.1.4] - 2026-12-21

- Replaced `rodio` with a pure-Rust universal audio decoding and output pipeline (`symphonia` 0.6, `symphonia-opus`, `symphonia-codec-wavpack`, `ape-decoder`, `rubato`, `cpal`, and Windows `wasapi`) supporting FLAC, ALAC, WAV, AIFF/AIFC, CAF, WavPack, Monkey's Audio (`.ape`), DSD (`.dsf`/`.dff`), Opus, Ogg Vorbis, MP1/MP2/MP3, AAC/M4A, MKA/WebM, and single-file CUE sheets.
- Added pure-Rust DSD64–DSD512 parsing and 64-bit Blackman-Harris windowed-sinc FIR decimation, bounded CUE virtual-track scanning and segment seeking, multi-value artist/genre tag splitting, and extended composer/label/catalog metadata fields.
- Added Rubato windowed-sinc resampling (`Fast`, `High`, `Ultra` presets), output DAC device enumeration, Shared vs. Exclusive / Direct Rate output mode with automatic DAC sample-rate switching, and live `SignalPath` playback telemetry.
- Upgraded the 64-bit DSP engine with arbitrary Parametric EQ (`Peak`, `LowShelf`, `HighShelf`, `LowPass`, `HighPass`), AutoEQ / Equalizer APO `.txt` preset parsing, BS2B headphone crossfeed (`Subtle`, `Chu Moy`, `Jan Meier`), soft-knee peak limiting with clip counting, and bit-perfect bypass.

## [0.1.3] - 2026-12-07

- Bumped the workspace version to 0.1.3 and resolved audited playback, DSP, metadata, lyric, persistence, UI accessibility, Windows backend, and packaging issues tracked in `TASKS.md`.
- Eliminated audio seek deadlocks and speed-scaled seek offsets via worker-thread seeking, normalized mixed-format gapless joins, upgraded EQ filters to `f64` with non-finite input sanitization and phase preservation, and hardened sleep timer and ReplayGain edge cases.
- Fixed Windows file-sharing errors in atomic metadata saves, empty-tag and duplicate-tag round trips, UTF-8 BOM and bounded linear TTML parsing, and sidecar lyric handling.
- Migrated SQLite tables to `AUTOINCREMENT` IDs, added lossless filesystem path encoding, ordered shutdown saves, hardened folder watching, corrupt cover recovery, compact base64 backups, M3U import/export, and large-library hot paths.
- Fixed Windows SMTC cover URLs, Linux MPRIS volume sync and quit guard, keyboard focus/shortcut conflicts, accessibility labels, Light/OLED theme contrast, Windows VSync/clipboard/IME safety, NSIS `/D=` overrides, build scripts, and website copy.

## [0.1.2] - 2026-10-22

- Standardized text fields at 38 px, search at 32 px, and shared padded text areas; corrected the line-height/padding mismatch that clipped glyphs and prevented form controls from shrinking in flex layouts.

- Reduced the persistent player from 84 to 64 px and the toolbar to 48 px; aligned content insets, tightened collection headers, and added a short reduced-motion-aware entry lift.
- Added indexed folder browsing and subtree playback, plus bulk selection for queue, playlist, and favorite actions.
- Added versioned local curation backups with restore review, folder mapping, custom artwork, optional preferences, and transactional curation merging.
- Added predecoded gapless track handoffs, 10-band EQ with presets, preamp, balance, track/album ReplayGain selection, and linked tempo/pitch speed control.
- Added enhanced LRC word highlighting, common TTML timing, paired translation lines, per-track lyric offsets, and a conflict-aware local sidecar editor with draft protection.
- Kept curation archives, lyric documents/parsing, audio processing/sources/device ownership, selection, and sound/editor controls in dedicated modules.

- Audited the running desktop with a larger synthetic library and fixed independent shelf scrolling, keyboard scrolling, and restoration of browsing positions, search queries, and artist view selection.
- Added visible scrollbars and variable-height virtualized lyric rows, manual scrolling with resumed following, and remeasurement when the highlighted lyric changes.
- Added keyboard activation and focus styling to collection cards, trapped dialog focus, restored valid focus after menu dialogs, and protected unsaved metadata drafts when closing a window.
- Aligned queue and playlist reorder controls, bounded long collection headings, and stopped modal wheel input from scrolling the background.

## [0.1.1] - 2026-10-22

- Added native metadata editing for supported text tags, embedded lyrics, and artwork, with format-specific fields, unsaved-change guards, file conflict checks, and validated atomic saves.
- Added a sleep timer with optional track completion and a final fade; UTF-8 M3U/M3U8 import/export preserves relative paths, order, and duplicate entries.
- Added recently played, folder-cover fallback, local artist/playlist artwork overrides, excluded folders, and a minimum-duration filter that preserves library records.
- Added a true-black OLED theme and reduced-motion preference; refined page, dialog, fullscreen, artwork, hover, and pressed interactions.
- Kept metadata reading/writing, playlist file handling, timer logic, worker operations, picker requests, and feature views in separate modules.

- Added a local library Home page with recently added albums, albums ranked by play count, and personal playlists.
- Redesigned the desktop shell with grouped sidebar navigation, a persistent top player, and global library search.
- Added responsive artwork galleries, circular artist cards, collection headers, and Play and Shuffle actions.
- Refined song tables with compact alternating rows, linked artist and album columns, current-track highlights, and menus for track actions.
- Added playlist creation and renaming dialogs, playlist option menus, and page-specific empty states; reorganized appearance and playback settings into sections.
- Added Albums and Songs views within artist pages, including compilation albums, and scrollbars for long collections.
- Preserved transport controls and status feedback in fullscreen; opening another page returns to the library layout.
- Refined light and dark palettes; new libraries use a red accent while saved appearance preferences remain in effect.

## [0.1.0] - 2026-10-10

- **Native Desktop App:** Added a native Rust GPUI application for Windows and Linux.
- **Music Library:** Browse songs, albums, artists, genres, favorites, recently added, and most played, with global search and sorting.
- **Folders:** Scan incrementally, watch for changes, cancel scans, relocate folders, and clean unused artwork without modifying music files.
- **Queues And Playlists:** Save queues and positions, play next, preserve duplicate entries, and reorder tracks with buttons or drag-and-drop. Reopening restores playback paused.
- **Lyrics And Appearance:** Read local plain and timed lyrics, seek by lyric line, use fullscreen playback, and choose light or dark themes and accents.
- **Desktop Playback:** Added ReplayGain with peak limiting, Windows media controls, and Linux MPRIS integration.
- **Fresh Library:** Use `Tremors Music` and `library.sqlite3` for a new local library.
- **Windows Distribution:** Embedded release shaders, reduced executable size, removed an unnecessary ICU import, and added startup error dialogs and local diagnostic logs.
- **Packages:** Added a minimal per-user Windows installer with the app and license/source notices, smaller portable Windows ZIP, native Linux archives, separate matching source downloads with dependency notices, and SHA-256 checksums.
- **Documentation:** Consolidated development, testing, and verification status in root documents, added Linux build and installation instructions for Debian/Ubuntu, Arch, and Fedora, summarized earlier releases, retained a dedicated privacy policy, and included the complete GPL text in `LICENSE.md`.
- **Website:** Added a single music-focused landing page with an OLED black design, credits, FAQs, and live GitHub release information, stars, forks, and download counts.
- **Developer Credits:** Added the Tremors avatar to the website and removed its white bottom edge.
- **Version Labels:** Keep the app's displayed version, Windows executable resources, and package names aligned with Cargo.

The native application uses GNU GPL v3 only.

---

The 0.0.x entries below document source checkpoints reconstructed on 2026-10-20, including platform sources and dependency-lock records distributed across the commits. The complete desktop application and locked dependency graph are assembled at 0.1.0, which retains its original release date above.

## [0.0.9] - 2026-10-20

- **Windows Packaging:** Added per-user installer and portable ZIP tooling and shader compilation scripts.
- **Linux Packaging:** Added native archive packaging and a desktop launcher.
- **Source And Integrity:** Added corresponding-source archives, dependency notices, and SHA-256 checksum generation.
- **Website:** Added the static product site with responsive layouts, FAQs, privacy information, and GitHub release statistics.

## [0.0.8] - 2026-10-20

- **Appearance Settings:** Added controls for light and dark themes, seven accents, and song-list artwork visibility.
- **Library Preferences:** Added folder-watching and ReplayGain options, artwork cleanup, and library reset controls.
- **Desktop Integration:** Added Windows SMTC and Linux MPRIS publication for current-track metadata and playback state.
- **Regression Coverage:** Added checks for saved sessions, folder updates, relocation, embedded lyrics, ReplayGain, and artwork cleanup.

## [0.0.7] - 2026-10-20

- **Player Controls:** Added the complete transport bar, seek and volume sliders, shuffle, repeat, and playback shortcuts.
- **Lyrics Views:** Added plain and timed lyric presentation, active-line highlighting, automatic scrolling, and line seeking.
- **Fullscreen Player:** Added artwork, track information, lyrics, and controls in an immersive layout.

## [0.0.6] - 2026-10-20

- **Library Views:** Added song lists, album and artist galleries, genres, favorites, recently added, and most-played views.
- **Search And Sorting:** Added search and sort controls, grouped search results, and album and artist navigation.
- **Playlists And Queues:** Added sidebar workflows, row menus, duplicate-entry actions, and drag-and-drop reordering.
- **Folder Management:** Added folder views, relocation and removal dialogs, scan diagnostics, and confirmation overlays.

## [0.0.5] - 2026-10-20

- **Desktop Foundation:** Added GPUI window setup, application state, worker-event handling, and navigation source modules.
- **Playback Coordination:** Connected queue selection, playback transitions, saved positions, and parsed lyric caching.
- **Startup Diagnostics:** Added local logging, panic reporting, native error dialogs, and application resources.
- **Input:** Added folder-picker handling and desktop keyboard-action definitions.

## [0.0.4] - 2026-10-20

- **Library Worker:** Added background commands and events for scanning, playlists, preferences, and playback-state persistence.
- **Folder Watching:** Added recursive watches, debounced incremental scans, scan cancellation, and folder relocation commands.
- **Browsing Models:** Added window-independent library projections, search ranking, sorting, and playlist and queue row identities.
- **Worker Recovery:** Added checks for command failures, scan progress, and cancellation followed by another scan.

## [0.0.3] - 2026-10-20

- **Audio Playback:** Added the audio worker, streaming decoding, pause and resume, seeking, volume, and device-error recovery.
- **Queue Management:** Added duplicate-safe ordering, Play next, reordering, shuffle, repeat, and saved-session restoration.
- **Lyric Timing:** Added LRC timestamp parsing, offsets, multiple timestamps, and active-line selection.
- **ReplayGain:** Added track-gain calculation with peak limiting and invalid-tag handling.

## [0.0.2] - 2026-10-20

- **Music Scanning:** Added local metadata extraction, supported-format detection, and embedded artwork caching.
- **Incremental Updates:** Added file and lyric-sidecar fingerprints to skip unchanged tracks while preserving existing user data.
- **Scan Safety:** Added cancellation, traversal warnings, and safeguards against pruning records after incomplete scans.
- **Format Coverage:** Added original audio fixtures and checks for decoding, seeking, metadata, and reusable artwork.

## [0.0.1] - 2026-10-20

- **Rust Foundation:** Established the Rust 2024 workspace, pinned toolchain, shared models, and desktop scaffold.
- **Local Library:** Added SQLite storage, local data paths, preferences, favorites, play counts, and playlist persistence.
- **Data Integrity:** Preserved duplicate playlist entries and added persistence regression tests.

## Earlier Releases

Tremors Music began as a FastAPI and React application, was adapted into a Tauri desktop application, and was later rewritten in Rust with GPUI. The Rust edition restarts versioning at 0.1.0. The milestones below belong to the earlier web and Tauri editions.

Earlier releases introduced local scanning and metadata, multi-format playback, shuffle and repeat, smart playlists, synced local lyrics, and a fullscreen player. Later updates improved album and artist views, context menus, lazy artwork loading, and playback stability.

The desktop edition added Tauri packaging with a bundled Python backend, custom branding, and Windows installers. Follow-up updates improved scan cancellation, queue synchronization, lyrics rendering, background resource use, accessibility, startup reliability, and security.

- **1.0.0 - FastAPI And React:** Established local library scanning, metadata, playback controls, browsing, playlists, timed lyrics, themes, and fullscreen playback.
- **1.5.0 - Library And Lyrics Improvements:** Improved album and artist context menus, lazy artwork loading, local-only lyrics, and fullscreen playback stability.
- **2.0.0 - Tauri Desktop Edition:** Added a Tauri shell around the React interface and bundled Python backend, with Windows installers and application branding.
- **2.0.1 - Playback And Desktop Reliability:** Improved background resource use and lyric rendering; corrected backend startup, scan cancellation, lyric loading feedback, and shuffled queue synchronization; tightened local API and desktop security settings.
- **2.0.2 - Library Management And Polish:** Added folder path editing and unused artwork cleanup; improved scanner polling, lyric detection, playback state consistency, notifications, and accessibility labels.
