//! The music packs bring for their own maps, left in its packs until a night on the map starts.

use std::collections::BTreeMap;
use std::sync::Arc;

use last_harvest_game::{NIGHT_MUSIC, map_music};
use last_harvest_pack::{self as pack, Home, Pak};

use crate::samples::Files;

/// One file of a song, its bytes held only where its pack can't be read again.
#[derive(Clone)]
enum Track {
    In(Home, String),
    Held(Arc<[u8]>),
}

impl Track {
    fn read(&self) -> Option<Arc<[u8]>> {
        match self {
            Track::In(home, path) => home.read(path).map(Into::into),
            Track::Held(bytes) => Some(bytes.clone()),
        }
    }
}

/// Each map's song by the map's id, its layers in the order of `NIGHT_MUSIC`.
#[derive(Clone, Default)]
pub struct Songs(BTreeMap<String, [Option<Track>; NIGHT_MUSIC.len()]>);

impl Songs {
    /// Takes the songs in `pak` over these. Music of its own takes the place of them all, and a song's first layer
    /// of the whole song.
    pub fn take_from(&mut self, pak: &mut Pak) {
        let home = pak.home().cloned();
        let own = pak.get(&format!("{}music.ogg", pack::SOUNDS)).is_some();
        let names = pak.names(pack::SOUNDS).into_iter();
        let songs = names.filter(|n| layer(n).is_some()).collect::<Vec<_>>();
        let files = songs.into_iter().filter_map(|n| {
            let path = format!("{}{n}", pack::SOUNDS);
            let bytes = pak.take(&path)?;
            let track = match &home {
                Some(home) => Track::In(home.clone(), path),
                None => Track::Held(bytes.into()),
            };
            Some((n, track))
        });
        self.lay(own, files.collect());
    }

    /// `take_from` for the loose files of a sounds folder.
    pub fn take_from_files(&mut self, files: &mut Files) {
        let own = files.iter().any(|(n, _)| n == "music.ogg");
        let (songs, rest) = std::mem::take(files)
            .into_iter()
            .partition::<Files, _>(|(n, _)| layer(n).is_some());
        *files = rest;
        let held = songs.into_iter().map(|(n, b)| (n, Track::Held(b.into())));
        self.lay(own, held.collect());
    }

    fn lay(&mut self, own: bool, files: Vec<(String, Track)>) {
        if own {
            self.0.clear();
        }
        for (name, _) in &files {
            if let Some((map, 0)) = layer(name) {
                self.0.remove(map);
            }
        }
        for (name, track) in files {
            if let Some((map, i)) = layer(&name) {
                self.0.entry(map.to_string()).or_default()[i] = Some(track);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn has(&self, map: &str) -> bool {
        self.0.get(map).is_some_and(|song| song[0].is_some())
    }

    /// Reads the layers of `map`'s song, or None without its first.
    pub fn read(&self, map: &str) -> Option<[Option<Arc<[u8]>>; NIGHT_MUSIC.len()]> {
        let song = self.0.get(map)?;
        let mut read = [const { None }; NIGHT_MUSIC.len()];
        for (slot, track) in read.iter_mut().zip(song) {
            *slot = track.as_ref().and_then(Track::read);
        }
        read[0].is_some().then_some(read)
    }
}

/// The map and the layer a sound file is music for.
fn layer(file: &str) -> Option<(&str, usize)> {
    map_music(file.strip_suffix(".ogg")?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lay(songs: &mut Songs, files: &[(&str, u8)]) -> Files {
        let named = files.iter().map(|(n, b)| (format!("{n}.ogg"), vec![*b]));
        let mut files = named.collect();
        songs.take_from_files(&mut files);
        files
    }

    fn read(songs: &Songs, map: &str) -> Option<[Option<u8>; 3]> {
        Some(songs.read(map)?.map(|l| l.map(|b| b[0])))
    }

    #[test]
    fn a_later_song_takes_the_place_of_a_maps_whole_song_and_music_of_all() {
        let mut songs = Songs::default();
        let rest = lay(
            &mut songs,
            &[
                ("music", 1),
                ("shot", 2),
                ("music.pond", 3),
                ("music.pond-near", 4),
                ("music.hill", 5),
                ("music.moor-swarm", 6),
            ],
        );
        let rest: Vec<String> = rest.into_iter().map(|(n, _)| n).collect();
        assert_eq!(rest, ["music.ogg", "shot.ogg"]);
        assert_eq!(read(&songs, "pond"), Some([Some(3), Some(4), None]));
        assert!(!songs.has("moor") && songs.read("moor").is_none());

        lay(&mut songs, &[("music.hill-near", 7)]);
        assert_eq!(read(&songs, "hill"), Some([Some(5), Some(7), None]));
        lay(&mut songs, &[("music.pond", 8)]);
        assert_eq!(read(&songs, "pond"), Some([Some(8), None, None]));
        lay(&mut songs, &[("music", 9), ("music.moor", 10)]);
        assert!(!songs.has("pond") && !songs.has("hill"));
        assert_eq!(read(&songs, "moor"), Some([Some(10), None, None]));
    }
}
