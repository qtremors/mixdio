-- SPDX-License-Identifier: GPL-3.0-only
-- A small library as Tremors Music 0.1.0 made it. Only paths, times, and the picture were filled in.
PRAGMA foreign_keys=OFF;
PRAGMA user_version=3;
BEGIN TRANSACTION;
CREATE TABLE playlist_entries(
                id INTEGER PRIMARY KEY,
                playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
                position INTEGER NOT NULL
            );
INSERT INTO "playlist_entries" VALUES(1,1,12,1);
INSERT INTO "playlist_entries" VALUES(2,1,10,0);
INSERT INTO "playlist_entries" VALUES(3,1,10,2);
CREATE TABLE playlists(id INTEGER PRIMARY KEY, name TEXT NOT NULL);
INSERT INTO "playlists" VALUES(1,'Evenings');
CREATE TABLE roots(path TEXT PRIMARY KEY);
INSERT INTO "roots" VALUES('/music');
CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
INSERT INTO "settings" VALUES('preferences','{"volume":0.7,"shuffle":true,"repeat":"All","light_theme":true,"accent":"Blue","show_artwork":true,"watch_folders":true,"replay_gain":false,"sort":"Title","descending":false}');
INSERT INTO "settings" VALUES('session','{"song_ids":[12,10],"order":[0,1],"cursor":0,"position":12.5}');
CREATE TABLE songs (
                id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, title TEXT NOT NULL,
                artist TEXT NOT NULL, album TEXT NOT NULL, album_artist TEXT NOT NULL,
                genre TEXT NOT NULL, year INTEGER, track INTEGER, disc INTEGER,
                duration REAL NOT NULL, cover TEXT, favorite INTEGER NOT NULL DEFAULT 0,
                play_count INTEGER NOT NULL DEFAULT 0, added_at INTEGER NOT NULL, last_played INTEGER
            , metadata TEXT NOT NULL DEFAULT '{}');
INSERT INTO "songs" VALUES(8,'/music/Nora Vance/Cedar & Strings/01 - Rain on Pine.wav','Rain on Pine','Nora Vance','Cedar & Strings','Nora Vance','Indie Folk',2024,1,1,25.0,NULL,0,0,1792450800,NULL,'{"file_size":4410244,"modified_ns":1798550563243848784,"sidecar_modified_ns":1798550563825582654,"bitrate":1411,"sample_rate":44100,"channels":2,"bit_depth":16,"format":"WAV","lyrics":"[00:01.00]Soft rain falling on the cedar roof\n[00:07.50]Open strings hum in the quiet room\n[00:14.50]Lantern light steady through the dusk\n","tags":{}}');
INSERT INTO "songs" VALUES(10,'/music/Aether & Pulse/Midnight Frequencies/02 - Glass Resonance.wav','Glass Resonance','Aether & Pulse','Midnight Frequencies','Aether & Pulse','Electronic',2025,2,1,25.0,NULL,0,0,1792450800,NULL,'{"file_size":4410262,"modified_ns":1798550562493757384,"sidecar_modified_ns":0,"bitrate":1411,"sample_rate":44100,"channels":2,"bit_depth":16,"format":"WAV","lyrics":"","tags":{}}');
INSERT INTO "songs" VALUES(12,'/music/Aether & Pulse/Midnight Frequencies/01 - Neon Horizon.wav','Neon Horizon','Aether & Pulse','Midnight Frequencies','Aether & Pulse','Electronic',2025,1,1,26.0,'{covers}/5ee1d3fe4ac14b57.png',1,3,1792450800,1792454400,'{"file_size":4586658,"modified_ns":1798550562417193011,"sidecar_modified_ns":1798550563825426058,"bitrate":1411,"sample_rate":44100,"channels":2,"bit_depth":16,"format":"WAV","lyrics":"[00:00.50]<00:00.50>City <00:01.40>lights <00:02.20>across <00:03.10>the <00:03.80>glass\n[00:05.50]<00:05.50>Static <00:06.60>fading <00:07.80>into <00:08.90>gold\n[00:11.00]<00:11.00>Every <00:12.00>signal <00:13.20>holds <00:14.20>the <00:15.00>night\n[00:17.50]<00:17.50>Drift <00:18.80>beyond <00:20.20>the <00:21.20>quiet <00:22.40>line\n","tags":{}}');
CREATE INDEX songs_artist ON songs(artist);
CREATE INDEX songs_album ON songs(album_artist, album);
CREATE INDEX playlist_order ON playlist_entries(playlist_id,position);
COMMIT;
