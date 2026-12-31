//! Where sprites are read from and saved to: the sprites folder on this machine, or a server's over HTTP.

use crate::history::Commit;
use crate::sprite::Sprite;
use last_harvest_sound::Pcm;

pub trait Store {
    /// Every sprite to choose from, with whether each has a saved copy.
    fn names(&self) -> Vec<(String, bool)>;
    /// Whether a save that went well so far is still being written.
    fn writing(&self) -> bool {
        false
    }
    /// Whether what was last saved under one of the mod editor's keys couldn't be written after all.
    fn unkept(&self, _key: &str) -> bool {
        false
    }
    /// A file in a sprite's folder.
    fn read(&self, name: &str, file: &str) -> Option<Vec<u8>>;
    fn save(&self, sprite: &Sprite) -> Result<(), String>;
    /// How a sprite stands, as `sprite::read_stand` finds it.
    fn stand(&self, name: &str) -> Option<String>;
    fn save_stand(&self, name: &str, how: &str) -> Result<(), String>;
    /// The commits that touched a sprite, newest first, and whether its files differ from the last;
    /// None when the sprites aren't in a git repository.
    fn history(&self, name: &str) -> Option<(Vec<Commit>, bool)>;
    /// A file of a sprite's folder as it was at a commit.
    fn version(&self, id: &str, name: &str, file: &str) -> Option<Vec<u8>>;

    /// Takes in a card's PNG from elsewhere, as the mod editor's Import does, and returns its front part's name.
    fn import_card(&self, _file: &str, _bytes: &[u8]) -> Result<String, String> {
        Err("cards are added to the enemies and players folders here".into())
    }

    /// The PNG as saved of the card the part `name` belongs to, for the mod editor's Export.
    fn card_bytes(&self, _name: &str) -> Option<Vec<u8>> {
        None
    }

    /// Every card kept here, by its file name, such as `ghoul.enemy.png`, for the mod editor's Export all.
    fn all_cards(&self) -> Vec<(String, Vec<u8>)> {
        Vec::new()
    }

    /// An enemy card's own death sound, as its file name such as `kill-ghoul.ogg` and its bytes: inside the card's
    /// PNG on this machine, beside it in the browser.
    fn card_sound(&self, _id: &str) -> Option<(String, Vec<u8>)> {
        None
    }

    fn set_card_sound(&self, _id: &str, _file: &str, _bytes: &[u8]) -> Result<(), String> {
        Err("a card's death sound goes in the sounds folder here".into())
    }

    fn remove_card_sound(&self, _id: &str) -> Result<(), String> {
        Err("a card's death sound goes in the sounds folder here".into())
    }

    /// Every card's own death sound by file name, for the mod editor's Export all.
    fn all_sounds(&self) -> Vec<(String, Vec<u8>)> {
        Vec::new()
    }

    /// The sound groups among the game's sounds that a weapon's `sound` can name, as `sound_groups` finds them.
    fn sound_groups(&self) -> Vec<String> {
        Vec::new()
    }

    /// The sound files kept here, such as `groan-2.ogg`: the game's on this machine, the mod's in the browser.
    fn sound_files(&self) -> Vec<String> {
        Vec::new()
    }

    fn read_sound(&self, _file: &str) -> Option<Vec<u8>> {
        None
    }

    /// The name Export all gives the pack, as typed; blank for none.
    fn pack_name(&self) -> String {
        String::new()
    }

    fn keep_pack_name(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }

    /// The manifest of the pack the work here was opened from.
    fn pack_manifest(&self) -> Option<String> {
        None
    }

    fn keep_pack_manifest(&self, _text: &str) -> Result<(), String> {
        Ok(())
    }

    /// What the pack the work came from held of a data file kept whole here: the sections it adds, or its lines of
    /// `strings.txt`.
    fn pack_part(&self, _file: &str) -> Option<String> {
        None
    }

    fn keep_pack_part(&self, _file: &str, _text: Option<&str>) -> Result<(), String> {
        Ok(())
    }

    /// Takes in a pack's sounds by file name, an enemy card's death sound beside its card; says how each went.
    fn import_sounds(&self, files: &[(String, Vec<u8>)]) -> Vec<Result<(), String>> {
        let no = || Err("sounds go in the sounds folder here".into());
        files.iter().map(|_| no()).collect()
    }

    /// Whether the sound `name` is the game's own, which can be heard here but not edited.
    fn plays_only(&self, _name: &str) -> bool {
        false
    }

    /// Swaps the sound that `save_sound` kept in its save number `save` for the Ogg made from it since; false when
    /// it has gone or been saved over.
    fn swap_ogg(&self, _name: &str, _save: u32, _ogg: &[u8]) -> bool {
        false
    }

    /// Keeps the sound a recipe made as `<name>.ogg`, in place of any other file of that name, and the recipe
    /// beside its takes; returns the file name written.
    fn save_sound(&self, _name: &str, _recipe: &str, _pcm: &Pcm) -> Result<String, String> {
        Err("sounds can't be kept here".into())
    }

    /// Removes a sound's file and its recipe.
    fn delete_sound(&self, _name: &str) -> Result<(), String> {
        Err("sounds can't be kept here".into())
    }

    /// Every sound that has a recipe, by name.
    fn recipe_names(&self) -> Vec<String> {
        Vec::new()
    }

    fn recipe(&self, _name: &str) -> Option<String> {
        None
    }

    /// Every take kept here, by id.
    fn take_ids(&self) -> Vec<String> {
        Vec::new()
    }

    /// A take's sound, as FLAC.
    fn read_take(&self, _id: &str) -> Option<Vec<u8>> {
        None
    }

    /// A take's tags, credit, license and note, as `TakeMeta` writes them.
    fn take_meta(&self, _id: &str) -> Option<String> {
        None
    }

    /// Keeps a take: its FLAC, or the one kept already with None, and its words.
    fn save_take(&self, _id: &str, _flac: Option<&[u8]>, _meta: &str) -> Result<(), String> {
        Err("takes can't be kept here".into())
    }

    fn delete_take(&self, _id: &str) -> Result<(), String> {
        Err("takes can't be kept here".into())
    }

    /// Removes the card the part `name` belongs to for good, as the mod editor's Delete does.
    fn delete_card(&self, _name: &str) -> Result<(), String> {
        Err("cards are removed from the enemies and players folders here".into())
    }

    /// Every change to the game's own sprites, by its path in a pack, for the mod editor's Export all.
    fn sprite_files(&self) -> Vec<(String, Vec<u8>)> {
        Vec::new()
    }

    /// Takes in a pack's changes to the game's own sprites, by their paths in it; returns the sprites changed.
    fn import_sprites(&self, _files: &[(String, Vec<u8>)]) -> Result<Vec<String>, String> {
        Err("the game's sprites are saved to the sprites folder here".into())
    }

    /// Drops the change to the game's sprite `name`, as the mod editor's Delete does.
    fn delete_change(&self, _name: &str) -> Result<(), String> {
        Err("the game's sprites go back by deleting their folder here".into())
    }

    /// Removes a player's prop for good, by id.
    fn delete_prop(&self, _id: &str) -> Result<(), String> {
        Err("props are removed from the props folder here".into())
    }

    /// Removes everything kept here, as the mod editor's New pack does.
    fn clear_all(&self) -> Result<(), String> {
        Err("only the browser keeps a pack to clear".into())
    }

    /// Removes a hand-made map for good, by id.
    fn delete_map(&self, _id: &str) -> Result<(), String> {
        Err("maps are removed from the maps folder here".into())
    }

    /// Every hand-made map kept here, by id.
    fn map_ids(&self) -> Vec<String> {
        Vec::new()
    }

    /// A player's prop's PNG, by id.
    fn prop_bytes(&self, _id: &str) -> Option<Vec<u8>> {
        None
    }

    /// Keeps a prop's PNG, as Import does.
    fn put_prop(&self, _id: &str, _bytes: &[u8]) -> Result<(), String> {
        Err("props aren't kept here".into())
    }

    /// A map's text, by id.
    fn read_map(&self, _id: &str) -> Option<String> {
        None
    }

    fn save_map(&self, _id: &str, _text: &str) -> Result<(), String> {
        Err("maps aren't kept here".into())
    }

    /// One of the game's data files, such as `tuning.txt`, as kept here: the game's own until one is saved.
    fn read_table(&self, file: &str) -> Option<String> {
        last_harvest_game::built_in_table(file).map(str::to_string)
    }

    /// What only the store builds add to a data file.
    fn store_table(&self, _file: &str) -> Option<String> {
        None
    }

    /// Checks a data file's text as saving it here does; errors name the line.
    fn check_table(&self, file: &str, text: &str) -> Result<(), String> {
        last_harvest_game::check_table(file, text)
    }

    fn save_table(&self, _file: &str, _text: &str) -> Result<(), String> {
        Err("the game's data files aren't kept here".into())
    }

    /// Keeps a pack's data files, each checked beside the others; says how each went.
    fn save_tables(&self, files: &[(String, String)]) -> Vec<Result<(), String>> {
        files.iter().map(|(f, t)| self.save_table(f, t)).collect()
    }

    /// The farms a player card can pick that are kept here, by id, sorted: each a `farms/<id>.txt`, a
    /// `farms/<id>.ground.txt` or both, read and saved as data files.
    fn farm_ids(&self) -> Vec<String> {
        Vec::new()
    }

    /// Removes a farm's data file for good, as a farm's Delete does; one that isn't kept is no matter.
    fn delete_table(&self, _file: &str) -> Result<(), String> {
        Err("farms aren't kept here".into())
    }

    /// The Lospec palette called `name`, as its `.hex` file, fetched where this machine can reach lospec.com.
    fn lospec(&self, _name: &str) -> Result<String, String> {
        Err("This editor can't reach lospec.com: download the palette's .hex file there and load it with Palette file".into())
    }

    /// The saved copy if there is one, else the packed frames.
    fn load(&self, name: &str) -> Option<Sprite> {
        Sprite::load_from(name, |file| self.read(name, file))
    }
}

/// The farms among data files' paths, by id, sorted, each once.
/// The groups that sound files make, sorted: `shot` for `shot.ogg` and `shot-2.wav`. The long loops are left out.
pub fn sound_groups<S: AsRef<str>>(files: impl IntoIterator<Item = S>) -> Vec<String> {
    const LOOPS: [&str; 2] = ["music", "ambience"];
    let mut groups: Vec<String> = files
        .into_iter()
        .filter_map(|f| {
            let stem = f
                .as_ref()
                .strip_suffix(".ogg")
                .or_else(|| f.as_ref().strip_suffix(".wav"))?;
            let group = stem
                .rsplit_once('-')
                .filter(|(_, n)| n.parse::<u32>().is_ok())
                .map_or(stem, |(g, _)| g);
            let streams = LOOPS.contains(&group) || last_harvest_game::sound_loops(group);
            (last_harvest_game::valid_sound_group(group) && !streams).then(|| group.to_string())
        })
        .collect();
    groups.sort();
    groups.dedup();
    groups
}

pub fn farm_ids(files: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut ids: Vec<String> = files
        .into_iter()
        .filter_map(|f| last_harvest_game::farm_of_file(&f).map(|(id, _)| id.to_string()))
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Players' props as the editor sees them: one PNG each, opened as a sprite `PROP_<ID>` whose text rides along
/// as its card text.
pub mod props {
    use std::cell::RefCell;
    use std::rc::Rc;

    use last_harvest_game::detail::Detail;
    use last_harvest_pack::prop;

    use crate::sprite::{self, Frame, Sprite};

    /// The id a prop's sprite name carries, such as `rusty_tank` for `PROP_RUSTY_TANK`.
    pub fn id(name: &str) -> Option<String> {
        let id = name
            .strip_prefix(last_harvest_game::PROP_PREFIX)?
            .to_ascii_lowercase();
        last_harvest_game::valid_map_id(&id).then_some(id)
    }

    pub fn name(id: &str) -> String {
        format!(
            "{}{}",
            last_harvest_game::PROP_PREFIX,
            id.to_ascii_uppercase()
        )
    }

    /// A prop's pictures as the editor's frames: its text, its frames, its south and east views, the optional
    /// pictures it has, by the file each saves as, and its detail.
    type Pictures = (
        String,
        Vec<Frame>,
        Option<[Frame; 2]>,
        Vec<(String, Frame)>,
        Detail,
    );

    fn pictures(bytes: &[u8]) -> Option<Pictures> {
        let p = prop::read("prop", bytes).ok()?;
        let f = last_harvest_game::prop_fields(&p.text).ok()?;
        let [fw, fh] = p.frame;
        let sw = f.sheet_w(fw, fh) as usize;
        let cut = |[x0, y0, w, h]: [u32; 4]| {
            let (x0, y0, w, h) = (x0 as usize, y0 as usize, w as usize, h as usize);
            let px = (0..h)
                .flat_map(|y| (0..w).map(move |x| ((y0 + y) * sw + x0 + x) * 4))
                .map(|i| [p.sheet[i], p.sheet[i + 1], p.sheet[i + 2], p.sheet[i + 3]])
                .collect();
            Frame { w, h, px }
        };
        let frames = (0..f.frames).map(|k| cut([k * fw, 0, fw, fh])).collect();
        let (carving, vh) = (f.views > 0, f.views);
        let (roof_x, north_x) = ((f.frames + f.footprint as u32) * fw, fw + fh);
        let optional = [
            (
                f.footprint,
                sprite::FOOTPRINT_FILE,
                [f.frames * fw, 0, fw, fh],
            ),
            (f.roof, sprite::ROOF_FILE, [roof_x, 0, fw, fh]),
            (f.north, sprite::NORTH_FILE, [north_x, fh, fw, vh]),
            (
                f.west,
                sprite::WEST_FILE,
                [north_x + f.north as u32 * fw, fh, fh, vh],
            ),
        ];
        let strip = (f.top > 0).then(|| (sprite::TOP_FILE.into(), cut([0, fh + vh, fw, f.top])));
        let backs = (0..f.frames)
            .filter(|_| f.back)
            .map(|k| (k, cut([k * fw, fh + vh + f.top, fw, fh])))
            .filter(|(_, b)| b.px.iter().any(|p| p[3] > 0))
            .map(|(k, b)| (sprite::back_file(k as usize), b));
        let optional = optional
            .into_iter()
            .filter(|(on, ..)| carving && *on)
            .map(|(_, file, r)| (file.to_string(), cut(r)))
            .chain(strip)
            .chain(backs)
            .collect();
        let views = carving.then(|| [cut([0, fh, fw, vh]), cut([fw, fh, fh, vh])]);
        Some((p.text, frames, views, optional, p.detail))
    }

    type Kept = (Vec<u8>, Rc<Pictures>);

    thread_local! {
        static LAST: RefCell<Option<Kept>> = const { RefCell::new(None) };
    }

    /// A prop's pictures, kept until another's are read: opening one reads each of its files from the same bytes.
    pub(super) fn opened(bytes: &[u8]) -> Option<Rc<Pictures>> {
        LAST.with_borrow_mut(|last| {
            if let Some((b, prop)) = last
                && b == bytes
            {
                return Some(prop.clone());
            }
            let prop = Rc::new(pictures(bytes)?);
            *last = Some((bytes.to_vec(), prop.clone()));
            Some(prop)
        })
    }

    /// A file of a prop's sprite, as `Store::read` hands it out: a frame, a view, or its text.
    pub fn file(bytes: &[u8], file: &str) -> Option<Vec<u8>> {
        let prop = opened(bytes)?;
        let (text, frames, views, optional, detail) = &*prop;
        if file == sprite::CARD_FILE {
            return Some(text.clone().into_bytes());
        }
        if file == sprite::DETAIL_FILE {
            return Some(format!("{}\n", detail.name()).into_bytes());
        }
        if let Some((_, f)) = optional.iter().find(|(n, _)| *n == file) {
            return Some(sprite::encode_png(f));
        }
        if file == sprite::CLEAR_FILE {
            let f = last_harvest_game::prop_fields(text).ok()?;
            return (!f.clear.is_empty()).then(|| {
                f.clear
                    .iter()
                    .map(|&[r, g, b]| format!("{}\n", sprite::hex([r, g, b, 255])))
                    .collect::<String>()
                    .into_bytes()
            });
        }
        if file == last_harvest_game::paint::FILE {
            let text = last_harvest_game::prop_fields(text).ok()?.paint.text();
            return (!text.is_empty()).then(|| text.into_bytes());
        }
        if let Some(v) = sprite::VIEW_FILES.iter().position(|n| *n == file) {
            return views.as_ref().map(|v2| sprite::encode_png(&v2[v]));
        }
        let k: usize = file.strip_suffix(".png")?.parse().ok()?;
        frames.get(k).map(sprite::encode_png)
    }

    /// How a prop stands, as its text says, for `Store::stand`.
    pub fn stand(bytes: &[u8]) -> Option<String> {
        let text = prop::read("prop", bytes).ok()?.text;
        text.lines()
            .find_map(|l| l.trim().strip_prefix("stand ").map(str::to_string))
    }

    /// A prop's PNG from the sprite's frames, views and text, its frame count set to theirs.
    pub fn from_sprite(sprite: &Sprite) -> Result<Vec<u8>, String> {
        let id = id(&sprite.name).ok_or("not a prop")?;
        let first = sprite.frames.first().ok_or("a prop has a frame")?;
        let (w, h, n) = (first.w, first.h, sprite.frames.len());
        let max = sprite.detail.frame_most() as usize;
        if sprite.frames.iter().any(|f| (f.w, f.h) != (w, h))
            || w > max
            || h > max
            || n > last_harvest_game::PROP_MAX_FRAMES as usize
        {
            return Err(format!(
                "a prop's frames are one size, at most {max} pixels a side, and {} at most",
                last_harvest_game::PROP_MAX_FRAMES
            ));
        }
        let mut fields = sprite
            .card
            .as_deref()
            .and_then(|t| last_harvest_game::prop_fields(t).ok())
            .unwrap_or_else(|| blank(&id));
        fields.id = id;
        fields.frames = n as u32;
        fields.broken &= n > 1;
        fields.clear = sprite
            .clear_in_3d
            .iter()
            .map(|&[r, g, b, _]| [r, g, b])
            .collect();
        fields.paint = sprite.paint.clone();
        let views = sprite
            .views
            .as_ref()
            .filter(|[s, e]| (s.w, e.w, s.h) == (w, h, e.h) && s.h <= max);
        fields.views = views.map_or(0, |v| v[0].h as u32);
        // Each optional picture keeps its size, and none is packed without views.
        fn sized(f: &Option<Frame>, size: Option<(usize, usize)>) -> Option<&Frame> {
            f.as_ref().filter(|f| Some((f.w, f.h)) == size)
        }
        let (top, vh) = (views.map(|_| (w, h)), views.map(|v| v[0].h));
        let (footprint, roof) = (sized(&sprite.footprint, top), sized(&sprite.roof, top));
        let (north, west) = (
            sized(&sprite.north, vh.map(|vh| (w, vh))),
            sized(&sprite.west, vh.map(|vh| (h, vh))),
        );
        (fields.footprint, fields.roof, fields.north, fields.west) = (
            footprint.is_some(),
            roof.is_some(),
            north.is_some(),
            west.is_some(),
        );
        if views.is_none() {
            fields.by_views = None;
        }
        let strip = (sprite.top.as_ref()).filter(|t| t.w == w && (1..=max).contains(&t.h));
        fields.top = strip.map_or(0, |t| t.h as u32);
        let sw = fields.sheet_w(w as u32, h as u32) as usize;
        let vh = fields.views as usize;
        let back = |k: usize| sprite.back(k).filter(|b| (b.w, b.h) == (w, h));
        fields.back = (0..n).any(|k| back(k).is_some());
        let down = fields.sheet_h(h as u32) as usize;
        let mut sheet = vec![0u8; sw * down * 4];
        let mut put = |f: &Frame, x0: usize, y0: usize| {
            for y in 0..f.h {
                for x in 0..f.w {
                    let i = ((y0 + y) * sw + x0 + x) * 4;
                    sheet[i..i + 4].copy_from_slice(&f.px[y * f.w + x]);
                }
            }
        };
        for (k, f) in sprite
            .frames
            .iter()
            .chain(footprint)
            .chain(roof)
            .enumerate()
        {
            put(f, k * w, 0);
        }
        if let Some([south, east]) = views {
            put(south, 0, h);
            put(east, w, h);
        }
        if let Some(f) = north {
            put(f, w + h, h);
        }
        if let Some(f) = west {
            put(f, w + h + north.map_or(0, |_| w), h);
        }
        if let Some(f) = strip {
            put(f, 0, h + vh);
        }
        for (k, f) in (0..n).filter_map(|k| Some((k, back(k)?))) {
            put(f, k * w, h + vh + fields.top as usize);
        }
        prop::write_at(
            &last_harvest_game::prop_text(&fields),
            sprite.detail,
            sw as u32,
            down as u32,
            &sheet,
        )
    }

    /// The prop with its stand set from how the editor writes one; carving and turning need the views saved first.
    pub fn with_stand(bytes: &[u8], how: &str) -> Result<Vec<u8>, String> {
        let p = prop::read("prop", bytes)?;
        let mut fields = last_harvest_game::prop_fields(&p.text)?;
        let views = format!("\nviews {}", fields.views.max(1));
        let stand = last_harvest_game::prop_fields(&format!("[{}]\nstand {how}{views}", fields.id))
            .map_err(|_| {
                "a prop stands as a prop, slab, figure, ground, carve or turned".to_string()
            })?;
        if stand.by_views.is_some() && fields.views == 0 {
            return Err("draw its views before it stands by them".into());
        }
        (fields.stand, fields.by_views) = (stand.stand, stand.by_views);
        let [fw, fh] = p.frame;
        prop::write_at(
            &last_harvest_game::prop_text(&fields),
            p.detail,
            fields.sheet_w(fw, fh),
            fields.sheet_h(fh),
            &p.sheet,
        )
    }

    pub fn blank(id: &str) -> last_harvest_game::PropFields {
        last_harvest_game::PropFields {
            id: id.into(),
            frames: 1,
            fps: 0.0,
            open: 0,
            blocks: None,
            stand: None,
            by_views: None,
            views: 0,
            top: 0,
            back: false,
            footprint: false,
            roof: false,
            north: false,
            west: false,
            clear: Vec::new(),
            cover: true,
            hp: 0.0,
            broken: false,
            alpha: Vec::new(),
            style: Default::default(),
            paint: Default::default(),
        }
    }
}

/// Cards as the editor sees them: one PNG per card, opened as a part sprite for each row of its sheet.
pub mod cards {
    use std::cell::RefCell;
    use std::rc::Rc;

    use last_harvest_game::detail::Detail;
    use last_harvest_game::{Depth, FIGURE_DEPTH};
    use last_harvest_pack::card;

    use crate::sprite::{self, CARD_ATTACK, CARD_PART_FRAMES, CardKind, Frame, Sprite};
    use last_harvest_game::worn::{self, Worn};

    /// A card's text, its rows of frames by `sprite::card_parts`, and each row's Top strip, where drawn: walking front,
    /// side and back, then flash, hurt and dead, then an enemy's attacks or a player's shooting; blank where the card
    /// has no such row.
    pub(super) type Rows = (String, Vec<Vec<Frame>>, Vec<Option<Frame>>);

    pub(super) fn rows(kind: CardKind, bytes: &[u8]) -> Option<Rows> {
        let c = card::read_as(kind, "card", bytes).ok()?;
        let [w, h] = c.frame.map(|v| v as usize);
        let cols = card::shape(kind, &c.text).ok()?.cols as usize;
        let (walk, attack) = match kind {
            CardKind::Enemy => {
                let f = last_harvest_game::card_fields(&c.text).ok()?;
                (f.walk, f.attack)
            }
            // The shooting rows are as long as the walk, drawn or not.
            CardKind::Player => {
                let f = last_harvest_game::player_fields(&c.text).ok()?;
                (f.walk, f.walk)
            }
        };
        let tall = strip_rows(&c.text, c.detail);
        let have = c.sheet.len() / (w * cols * (h + tall) * 4);
        let cut = |x0: usize, y0: usize, h: usize| {
            let px = (0..h)
                .flat_map(|y| (0..w).map(move |x| ((y0 + y) * w * cols + x0 + x) * 4))
                .map(|i| [c.sheet[i], c.sheet[i + 1], c.sheet[i + 2], c.sheet[i + 3]])
                .collect();
            Frame { w, h, px }
        };
        let cell = |col: usize, row: usize| {
            if row < have {
                cut(col * w, row * h, h)
            } else {
                Frame::blank(w, h)
            }
        };
        let parts = sprite::card_parts(kind).len();
        let rows = (0..parts)
            .map(|row| {
                let across = match row {
                    0..3 => walk,
                    CARD_ATTACK.. if attack > 0 => attack,
                    _ => CARD_PART_FRAMES,
                };
                (0..across).map(|col| cell(col, row)).collect()
            })
            .collect();
        let strips = (0..parts)
            .map(|row| {
                let strip = (row < have && tall > 0).then(|| cut(0, have * h + row * tall, tall));
                strip.filter(drawn)
            })
            .collect();
        Some((c.text, rows, strips))
    }

    /// How many rows each Top strip of a card with this text has; 0 when it has none.
    fn strip_rows(text: &str, detail: Detail) -> usize {
        if Depth::painted_in(text) {
            FIGURE_DEPTH as usize * usize::from(detail.texels)
        } else {
            0
        }
    }

    /// Where a card's walking rows wear a ready grenade, one list per facing; empty where it doesn't say.
    fn worn(kind: CardKind, bytes: &[u8]) -> [Vec<Worn>; 3] {
        let text = card::read_as(kind, "card", bytes)
            .map(|c| c.worn)
            .unwrap_or_default();
        worn::parse_card(&text).unwrap_or_default()
    }

    pub(super) struct Opened {
        rows: Rows,
        detail: Detail,
        worn: [Vec<Worn>; 3],
    }

    type Kept = (CardKind, Vec<u8>, Rc<Opened>);

    thread_local! {
        static LAST: RefCell<Option<Kept>> = const { RefCell::new(None) };
    }

    /// A card as read, kept until another is: a page reads every file of all its parts from the same bytes.
    pub(super) fn opened(kind: CardKind, bytes: &[u8]) -> Option<Rc<Opened>> {
        LAST.with_borrow_mut(|last| {
            if let Some((k, b, card)) = last
                && (*k, b.as_slice()) == (kind, bytes)
            {
                return Some(card.clone());
            }
            let card = Rc::new(Opened {
                rows: rows(kind, bytes)?,
                detail: card::read_as(kind, "card", bytes).ok()?.detail,
                worn: worn(kind, bytes),
            });
            *last = Some((kind, bytes.to_vec(), card.clone()));
            Some(card)
        })
    }

    /// A file of a card's part, as `Store::read` hands it out: a frame of the part's row, its Top strip, the card's
    /// text, or where a player's walking part wears its grenade.
    pub fn file(bytes: &[u8], name: &str, file: &str) -> Option<Vec<u8>> {
        let kind = sprite::card_kind(name)?;
        let card = opened(kind, bytes)?;
        let (text, rows, strips) = &card.rows;
        if file == sprite::CARD_FILE {
            return Some(text.clone().into_bytes());
        }
        let (_, row) = sprite::card_part(name)?;
        if file == sprite::DETAIL_FILE {
            return Some(format!("{}\n", card.detail.name()).into_bytes());
        }
        if file == sprite::WORN_FILE {
            let facing = card.worn.get(row).filter(|w| !w.is_empty())?;
            return Some(format!("{}\n", worn::spec(facing)).into_bytes());
        }
        if file == sprite::TOP_FILE {
            return strips[row].as_ref().map(sprite::encode_png);
        }
        let k: usize = file.strip_suffix(".png")?.parse().ok()?;
        rows[row].get(k).map(sprite::encode_png)
    }

    fn drawn(f: &Frame) -> bool {
        f.px.iter().any(|p| p[3] >= 128)
    }

    /// The card with one part's frames and the card's text written in; a card that doesn't exist yet starts from
    /// the template. A part at a new detail redraws the rest of the card at it, a part of a new size resizes the rest
    /// to match, and a walking or attack part with a new number of frames gives the other two of its kind as many,
    /// repeating their last frame or dropping the extra; a player's walking and shooting parts all have as many. A
    /// card whose attack or shooting parts are all blank has none, and one whose depth isn't painted drops its Top
    /// strips.
    pub fn with_part(existing: Option<&[u8]>, part: &Sprite) -> Result<Vec<u8>, String> {
        let (id, row) = sprite::card_part(&part.name).ok_or("not a card's part")?;
        let kind = sprite::card_kind(&part.name).ok_or("not a card's part")?;
        let text = part.card.as_deref().ok_or("a card needs its text")?;
        let card_id = match kind {
            CardKind::Enemy => last_harvest_game::card_fields(text)?.id,
            CardKind::Player => last_harvest_game::player_fields(text)?.id,
        };
        if card_id != id {
            return Err(format!(
                "the card's id is [{card_id}], but {} needs [{id}]",
                part.name
            ));
        }
        let first = part.frames.first().ok_or("a card's part has frames")?;
        let (w, h) = (first.w, first.h);
        let walking = !(3..CARD_ATTACK).contains(&row);
        let most_walk = sprite::card_walk_most(kind);
        let fits = if walking {
            (1..=most_walk).contains(&part.frames.len())
        } else {
            part.frames.len() == CARD_PART_FRAMES
        };
        if !fits || part.frames.iter().any(|f| (f.w, f.h) != (w, h)) {
            return Err(format!(
                "{} parts have 1 to {most_walk} frames and every other part {CARD_PART_FRAMES}, all one size",
                match kind {
                    CardKind::Enemy => "an enemy's walking and attack",
                    CardKind::Player => "a player's walking and shooting",
                }
            ));
        }
        if !last_harvest_game::card_takes(part.detail) {
            return Err("a card's detail is at most 2x".into());
        }
        let most = last_harvest_game::card_frame_most(part.detail) as usize;
        if w > most || h > most {
            return Err(format!(
                "a card's frames are at most {most}x{most} pixels at detail {}x",
                part.detail.name()
            ));
        }
        let was = existing
            .and_then(|b| card::read_as(kind, "card", b).ok())
            .map_or(Detail::HALF, |c| c.detail);
        let mut facings = existing
            .map(|b| worn(kind, b))
            .unwrap_or_default()
            .map(|f| {
                f.into_iter()
                    .map(|w| w.at_detail(was, part.detail))
                    .collect()
            });
        if kind == CardKind::Player && row < 3 {
            facings[row] = part.worn.clone();
        }
        let (mut rows, mut strips) = match existing {
            Some(bytes) => {
                let (_, rows, strips) = rows(kind, bytes)
                    .ok_or("the saved card can't be read, so saving would lose its other parts")?;
                (rows, strips)
            }
            None => {
                let t = sprite::card_template();
                let parts = sprite::card_parts(kind).len();
                let rows = (0..parts)
                    .map(|r| {
                        t.chunks(CARD_PART_FRAMES).nth(r).map_or_else(
                            || vec![Frame::blank(w, h); CARD_PART_FRAMES],
                            <[_]>::to_vec,
                        )
                    })
                    .collect();
                (rows, vec![None; parts])
            }
        };
        strips[row] = None;
        let old = rows.iter_mut().flatten().chain(strips.iter_mut().flatten());
        for f in old.filter(|_| was != part.detail) {
            *f = f.redetailed(was, part.detail);
        }
        for f in rows.iter_mut().flatten() {
            if (f.w, f.h) != (w, h) {
                *f = f.resized(w, h);
            }
        }
        strips[row] = part.top.clone();
        if !(3..CARD_ATTACK).contains(&row) {
            let mine = |r: usize| {
                !(3..CARD_ATTACK).contains(&r) && (kind == CardKind::Player || (r < 3) == (row < 3))
            };
            for (_, r) in rows.iter_mut().enumerate().filter(|(r, _)| mine(*r)) {
                let last = r.last().cloned().unwrap_or_else(|| Frame::blank(w, h));
                r.resize(part.frames.len(), last);
            }
        }
        rows[row] = part.frames.clone();
        let drawn = |r: &Vec<Frame>| r.iter().any(drawn);
        let walk = rows[0].len();
        let attack = match rows.get(CARD_ATTACK..) {
            Some(r) if r.iter().any(drawn) => r[0].len(),
            _ => 0,
        };
        let count = |on: bool, n: usize| on.then(|| n.to_string());
        let text =
            last_harvest_game::set_card_field(text, "walk", count(walk != 3, walk).as_deref());
        let text = match kind {
            CardKind::Enemy => last_harvest_game::set_card_field(
                &text,
                "attack",
                count(attack > 0, attack).as_deref(),
            ),
            CardKind::Player => {
                last_harvest_game::set_card_field(&text, "shoot", (attack > 0).then_some(""))
            }
        };
        let cols = walk.max(attack).max(3);
        let height = match drawn(&rows[5]) {
            _ if attack > 0 => 9,
            true => 6,
            false => 5,
        };
        let tall = strip_rows(&text, part.detail);
        let mut sheet = vec![0u8; w * cols * (h + tall) * height * 4];
        let mut put = |f: &Frame, x0: usize, y0: usize| {
            for (y, line) in f.px.chunks_exact(w).enumerate() {
                let i = ((y0 + y) * w * cols + x0) * 4;
                sheet[i..i + w * 4].copy_from_slice(line.as_flattened());
            }
        };
        for (r, frames) in rows[..height].iter().enumerate() {
            for (col, f) in frames.iter().enumerate() {
                put(f, col * w, r * h);
            }
        }
        for (r, strip) in strips[..height].iter().enumerate() {
            if let Some(f) = strip.as_ref().filter(|_| tall > 0) {
                let f = f.resized(w, f.h).with_rows(tall);
                put(&f, 0, height * h + r * tall);
            }
        }
        let bytes = card::write_as(
            kind,
            &text,
            &worn::card_text(&facings),
            part.detail,
            (w * cols) as u32,
            ((h + tall) * height) as u32,
            height as u32,
            &sheet,
        )?;
        card::with_sound(
            &bytes,
            existing
                .and_then(|b| card::sound(b).ok().flatten())
                .map(|(_, s)| s),
        )
    }

    pub use last_harvest_pack::browser::{from_text, to_text};

    /// The part names of every card of `kind` among `ids`, each with a saved copy, sorted by card.
    pub fn listing(kind: CardKind, mut ids: Vec<String>) -> Vec<(String, bool)> {
        ids.sort();
        ids.iter()
            .filter_map(|id| sprite::card_names_of(kind, id))
            .flatten()
            .map(|n| (n, true))
            .collect()
    }

    /// A card's kind and id, read from a PNG and the name it came with: the name's ending when it has one, else
    /// whichever kind its text is.
    pub fn identify(file: &str, bytes: &[u8]) -> Result<(CardKind, String), String> {
        let kinds = match CardKind::of(file) {
            Some(k) => vec![k],
            None => vec![CardKind::Enemy, CardKind::Player],
        };
        let mut last = String::new();
        for kind in kinds {
            match card::read_as(kind, file, bytes) {
                Ok(c) => {
                    let id = match kind {
                        CardKind::Enemy => last_harvest_game::card_fields(&c.text)?.id,
                        CardKind::Player => last_harvest_game::player_fields(&c.text)?.id,
                    };
                    return Ok((kind, id));
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

/// The mod editor's changes to the game's own sprites, kept as the files of a pack's `sprites/<NAME>/` folder: the
/// frames, the Top strip and the backs when drawn, `stand.txt`, `depth.txt` and `outline.txt` when they differ from the game's,
/// and `clear.txt`.
pub mod own {
    use last_harvest_game::art::{self, Art};
    use last_harvest_pack::browser::{SPRITE_KEY, from_text, to_text};
    use last_harvest_pack::{
        CLEAR_FILE, DEPTH_FILE, DETAIL_FILE, OUTLINE_FILE, SPRITES, STAND_FILE,
    };

    use crate::sprite::{self, Frame, Sprite, TOP_FILE};

    /// Text kept by key, as the browser's local storage keeps it.
    pub trait Keyed {
        fn get(&self, key: &str) -> Option<String>;
        fn set(&self, key: &str, value: &str) -> Result<(), String>;
        fn remove(&self, key: &str) -> Result<(), String>;
        fn keys(&self) -> Vec<String>;
    }

    /// The game's sprite `name`'s frames, if it has one by that name.
    pub fn frames(name: &str) -> Option<&'static [Art]> {
        art::ALL
            .iter()
            .find(|(n, _)| *n == name && *n != "SCRATCH")
            .map(|(_, f)| *f)
    }

    fn key(name: &str, file: &str) -> String {
        format!("{SPRITE_KEY}{name}/{file}")
    }

    /// A file kept for the game's sprite `name`.
    pub fn read(keyed: &dyn Keyed, name: &str, file: &str) -> Option<Vec<u8>> {
        from_text(&keyed.get(&key(name, file))?)
    }

    /// Every game sprite with its change: the catalog, with whether each has one.
    pub fn names(keyed: &dyn Keyed) -> Vec<(String, bool)> {
        let changed = changed(keyed);
        art::ALL
            .iter()
            .filter(|(n, _)| *n != "SCRATCH")
            .map(|(n, _)| (n.to_string(), changed.iter().any(|c| c == n)))
            .collect()
    }

    fn changed(keyed: &dyn Keyed) -> Vec<String> {
        let mut names: Vec<String> = keyed
            .keys()
            .iter()
            .filter_map(|k| Some(k.strip_prefix(SPRITE_KEY)?.split_once('/')?.0.to_string()))
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// The change as last saved, its frames blank where the game's own are kept: the mod editor never copies the
    /// game's pixels into a mod.
    pub fn load(keyed: &dyn Keyed, name: &str) -> Option<Sprite> {
        let arts = frames(name)?;
        let mut sprite = Sprite::load_from(name, |file| read(keyed, name, file))?;
        let kept = |file: &str| read(keyed, name, file).is_some();
        sprite.detail = match read(keyed, name, DETAIL_FILE) {
            Some(_) => sprite.detail,
            // Drawn by an editor from before the finer grid.
            None if kept("0.png") || kept(TOP_FILE) || !sprite.backs.is_empty() => {
                last_harvest_game::untagged_detail(name)
            }
            None => arts[0].detail(),
        };
        if !kept("0.png") {
            let k = f32::from(sprite.detail.texels);
            let blank = |a: &Art| Frame::blank((a.w() * k) as usize, (a.h() * k) as usize);
            sprite.frames = arts.iter().map(blank).collect();
        }
        sprite.style = sprite.style.or(arts[0].style());
        Some(sprite)
    }

    /// Keeps the frames, the Top strip and the backs, unless blank, `clear.txt`, and a style that differs from the game's.
    pub fn save(keyed: &dyn Keyed, sprite: &Sprite) -> Result<(), String> {
        let name = &sprite.name;
        let arts = frames(name).ok_or_else(|| format!("the game has no sprite {name}"))?;
        let painted = |f: &Frame| f.px.iter().any(|p| p[3] > 0);
        let (drawn, strip) = (
            sprite.frames.iter().any(painted),
            sprite.top.iter().any(painted),
        );
        let back = |k: usize| sprite.back(k).is_some_and(painted);
        let behind = (0..sprite.frames.len()).any(back);
        for k in keyed.keys() {
            let file = k.strip_prefix(&key(name, ""));
            if file.is_some_and(|f| {
                f.ends_with(".png")
                    || [CLEAR_FILE, DEPTH_FILE, OUTLINE_FILE, DETAIL_FILE].contains(&f)
            }) {
                keyed.remove(&k)?;
            }
        }
        for (file, bytes) in sprite.files() {
            let png = file
                .strip_suffix(".png")
                .is_some_and(|n| n.parse::<usize>().is_ok());
            let detail = file == DETAIL_FILE && (drawn || strip || behind);
            let back = sprite::back_of(&file).is_some_and(back);
            if (png && drawn) || (file == TOP_FILE && strip) || back || file == CLEAR_FILE || detail
            {
                keyed.set(&key(name, &file), &to_text(&bytes))?;
            }
        }
        let (style, was) = (sprite.style, arts[0].style());
        let depth = (style.depth != was.depth).then(|| style.depth().name());
        let outline = (style.outline != was.outline).then(|| style.outline().name());
        for (file, name_of) in [(DEPTH_FILE, depth), (OUTLINE_FILE, outline)] {
            if let Some(v) = name_of {
                keyed.set(&key(name, file), &to_text(format!("{v}\n").as_bytes()))?;
            }
        }
        Ok(())
    }

    /// How the game's sprite stands, as changed, else as the game stands it.
    pub fn stand(keyed: &dyn Keyed, name: &str) -> Option<String> {
        read(keyed, name, STAND_FILE)
            .and_then(|b| String::from_utf8(b).ok())
            .map(|t| t.trim().to_string())
            .or_else(|| Some(sprite::stand_text(frames(name)?.first()?.stand()?)))
    }

    /// Keeps a stand that differs from the game's; one the same drops the change.
    pub fn save_stand(keyed: &dyn Keyed, name: &str, how: &str) -> Result<(), String> {
        let arts = frames(name).ok_or_else(|| format!("the game has no sprite {name}"))?;
        let own = arts[0].stand().map(sprite::stand_text);
        if own.as_deref() == Some(how) {
            return keyed.remove(&key(name, STAND_FILE));
        }
        if sprite::parse_stand(how).is_none() {
            return Err(
                "a mod can stand the game's sprites as a prop, fold, slab, figure or ground".into(),
            );
        }
        keyed.set(
            &key(name, STAND_FILE),
            &to_text(format!("{how}\n").as_bytes()),
        )
    }

    /// Every change, by its path in a pack.
    pub fn files(keyed: &dyn Keyed) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<(String, Vec<u8>)> = keyed
            .keys()
            .iter()
            .filter_map(|k| {
                let path = k.strip_prefix(SPRITE_KEY)?;
                Some((format!("{SPRITES}{path}"), read_key(keyed, k)?))
            })
            .collect();
        files.sort();
        files
    }

    fn read_key(keyed: &dyn Keyed, k: &str) -> Option<Vec<u8>> {
        from_text(&keyed.get(k)?)
    }

    /// Takes in a pack's changes, by their paths in it, each sprite's replacing what was kept; returns the sprites.
    pub fn import(keyed: &dyn Keyed, files: &[(String, Vec<u8>)]) -> Result<Vec<String>, String> {
        let pak = last_harvest_pack::Pak::from_files(files.to_vec());
        let names: Vec<String> = pak
            .sprites()
            .into_iter()
            .map(|change| change.map(|c| c.name))
            .collect::<Result<_, _>>()?;
        for name in &names {
            delete(keyed, name)?;
        }
        for (path, bytes) in files {
            if let Some(rest) = path.strip_prefix(SPRITES) {
                keyed.set(&format!("{SPRITE_KEY}{rest}"), &to_text(bytes))?;
            }
        }
        Ok(names)
    }

    /// Drops the change, so the game's own sprite comes back.
    pub fn delete(keyed: &dyn Keyed, name: &str) -> Result<(), String> {
        for k in keyed
            .keys()
            .iter()
            .filter(|k| k.starts_with(&key(name, "")))
        {
            keyed.remove(k)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::cards::{from_text, to_text};
    use super::{cards, props};
    use crate::sprite::{self, Frame, Sprite};
    use last_harvest_pack::card::Kind;
    use std::rc::Rc;

    #[derive(Default)]
    struct Mem(std::cell::RefCell<std::collections::BTreeMap<String, String>>);

    impl super::own::Keyed for Mem {
        fn get(&self, key: &str) -> Option<String> {
            self.0.borrow().get(key).cloned()
        }
        fn set(&self, key: &str, value: &str) -> Result<(), String> {
            self.0.borrow_mut().insert(key.into(), value.into());
            Ok(())
        }
        fn remove(&self, key: &str) -> Result<(), String> {
            self.0.borrow_mut().remove(key);
            Ok(())
        }
        fn keys(&self) -> Vec<String> {
            self.0.borrow().keys().cloned().collect()
        }
    }

    #[test]
    fn a_card_or_prop_is_decoded_once_for_all_its_files_and_again_once_it_changes() {
        let sheet = |c: u8| [c, 0, 0, 255].repeat(24 * 40 * 16);
        let enemy = |c| {
            last_harvest_pack::card::write("[big]\nname Big\n", 72, 80, &sheet(c)[..72 * 80 * 4])
                .unwrap()
        };
        let prop = |c| {
            last_harvest_pack::prop::write("[jar]\nframes 2\n", 16, 8, &sheet(c)[..16 * 8 * 4])
                .unwrap()
        };
        let red = |png: &[u8]| sprite::decode_png(png).unwrap().px[0][0];
        let (a, b) = (enemy(10), enemy(20));
        let front = |bytes: &[u8]| red(&cards::file(bytes, "CARD_BIG_FRONT", "0.png").unwrap());
        let first = cards::opened(Kind::Enemy, &a).unwrap();
        assert_eq!(front(&a), 10);
        assert!(Rc::ptr_eq(&first, &cards::opened(Kind::Enemy, &a).unwrap()));
        assert_eq!((front(&b), front(&a)), (20, 10));
        let (a, b) = (prop(10), prop(20));
        let first = props::opened(&a).unwrap();
        assert_eq!(red(&props::file(&a, "1.png").unwrap()), 10);
        assert!(Rc::ptr_eq(&first, &props::opened(&a).unwrap()));
        assert_eq!(red(&props::file(&b, "1.png").unwrap()), 20);
        assert_eq!(red(&props::file(&a, "1.png").unwrap()), 10);
    }

    #[test]
    fn a_change_to_a_games_sprite_keeps_only_what_the_mod_set_and_packs_as_the_game_reads_it() {
        use super::own;
        use last_harvest_game::Stand;
        let mem = Mem::default();
        let (name, car) = *last_harvest_game::art::ALL
            .iter()
            .find(|(_, f)| matches!(f[0].stand(), Some(Stand::Prop { .. } | Stand::Slab { .. })))
            .unwrap();
        let file = |f: &str| format!("sprites/{name}/{f}");
        let [_, _, w, h] = car[0].rect();
        let mut sprite = own::load(&mem, name).unwrap();
        assert_eq!(
            (sprite.frames.len(), sprite.frames[0].w, sprite.frames[0].h),
            (car.len(), w as usize, h as usize),
            "blank at the game's size"
        );
        assert!(
            sprite.frames.iter().all(|f| f.px.iter().all(|p| p[3] == 0)),
            "never the game's pixels"
        );
        let games = own::stand(&mem, name).unwrap();
        assert_eq!(
            Some(games.as_str()),
            car[0].stand().map(sprite::stand_text).as_deref()
        );

        let half = Some(last_harvest_game::Outline::Thin);
        sprite.style.outline = half;
        own::save(&mem, &sprite).unwrap();
        assert_eq!(
            own::files(&mem),
            [(file("outline.txt"), b"thin\n".to_vec())]
        );
        assert_eq!(own::load(&mem, name).unwrap().style.outline, half);
        sprite.style = car[0].style();
        sprite.clear_in_3d = vec![[0x5A, 0x6E, 0x3C, 255]];
        own::save(&mem, &sprite).unwrap();
        own::save_stand(&mem, name, "ground").unwrap();
        let paths =
            |mem: &Mem| -> Vec<String> { own::files(mem).into_iter().map(|(p, _)| p).collect() };
        assert_eq!(
            paths(&mem),
            [file("clear.txt"), file("stand.txt")],
            "blank frames keep the game's"
        );
        assert_eq!(
            own::names(&mem)
                .iter()
                .filter(|(_, changed)| *changed)
                .count(),
            1
        );

        sprite.frames[0].set(0, 0, [0x5A, 0x6E, 0x3C, 255]);
        own::save(&mem, &sprite).unwrap();
        own::save_stand(&mem, name, &games).unwrap();
        assert_eq!(
            paths(&mem),
            (0..car.len())
                .map(|i| file(&format!("{i}.png")))
                .chain([file("clear.txt"), file("detail.txt")])
                .collect::<Vec<_>>(),
            "the game's own stand needs no stand.txt"
        );
        assert!(own::save_stand(&mem, name, "carve").is_err());

        let pak = last_harvest_pack::Pak::from_files(own::files(&mem));
        let read = pak.sprites().remove(0).unwrap();
        assert_eq!(read.name, name);
        assert_eq!(read.frames[0].0, [w as u32, h as u32]);
        assert_eq!(read.clear.as_deref(), Some("#5A6E3C\n"));

        let other = Mem::default();
        assert_eq!(own::import(&other, &own::files(&mem)).unwrap(), [name]);
        assert_eq!(
            own::files(&other),
            own::files(&mem),
            "Import takes back what Export gave"
        );
        let reopened = own::load(&other, name).unwrap();
        assert_eq!(reopened.frames[0].get(0, 0), Some([0x5A, 0x6E, 0x3C, 255]));

        own::delete(&other, name).unwrap();
        assert!(own::files(&other).is_empty());
    }

    #[test]
    fn a_prop_keeps_its_views_and_stands_by_them() {
        let mut frame = Frame::blank(4, 3);
        frame.set(1, 1, [9, 9, 9, 255]);
        let (mut south, mut east, mut footprint) =
            (Frame::blank(4, 5), Frame::blank(3, 5), Frame::blank(4, 3));
        south.set(0, 4, [1, 2, 3, 255]);
        east.set(2, 0, [4, 5, 6, 255]);
        footprint.set(3, 2, [7, 8, 9, 255]);
        let blank = Sprite {
            detail: last_harvest_game::detail::Detail::HALF,
            alpha: Vec::new(),
            style: Default::default(),
            worn: Vec::new(),
            name: "PROP_POST".into(),
            frames: vec![frame.clone(); 2],
            views: None,
            footprint: None,
            roof: None,
            north: None,
            west: None,
            top: None,
            backs: Vec::new(),
            card: None,
            clear_in_3d: Vec::new(),
            paint: Default::default(),
        };
        assert!(
            super::props::with_stand(&super::props::from_sprite(&blank).unwrap(), "carve")
                .unwrap_err()
                .contains("views")
        );
        let s = Sprite {
            views: Some([south.clone(), east.clone()]),
            footprint: Some(footprint.clone()),
            ..blank
        };
        let bytes =
            super::props::with_stand(&super::props::from_sprite(&s).unwrap(), "turned").unwrap();
        let back = Sprite::from_files(
            "PROP_POST",
            &[
                "0.png",
                "1.png",
                "south.png",
                "east.png",
                "footprint.png",
                sprite::CARD_FILE,
            ]
            .map(|f| (f.to_string(), super::props::file(&bytes, f).unwrap())),
        )
        .unwrap();
        assert_eq!(
            (&back.frames, &back.views, &back.footprint),
            (&vec![frame; 2], &Some([south, east]), &Some(footprint))
        );
        assert_eq!(super::props::stand(&bytes).as_deref(), Some("turned"));
        let cleared = Sprite {
            clear_in_3d: vec![[9, 9, 9, 255]],
            ..back
        };
        let bytes = super::props::from_sprite(&cleared).unwrap();
        assert_eq!(
            super::props::file(&bytes, sprite::CLEAR_FILE).as_deref(),
            Some(&b"#090909\n"[..]),
            "the prop's text keeps its colors cleared in 3D"
        );
        let paint = last_harvest_game::paint::parse("paint 090909\ncoat 4A6FA5").unwrap();
        let bytes = super::props::from_sprite(&Sprite {
            paint: paint.clone(),
            ..cleared
        })
        .unwrap();
        let back = Sprite::from_files(
            "PROP_POST",
            &["0.png", "1.png", last_harvest_game::paint::FILE]
                .map(|f| (f.to_string(), super::props::file(&bytes, f).unwrap())),
        )
        .unwrap();
        assert_eq!(back.paint, paint, "and its coats");
    }

    #[test]
    fn a_prop_keeps_a_back_for_each_frame_that_has_one() {
        let dot = |c: u8| {
            let mut f = Frame::blank(4, 3);
            f.set(i32::from(c) % 4, 1, [c, c, c, 255]);
            f
        };
        let s = Sprite {
            name: "PROP_SIGN".into(),
            worn: Vec::new(),
            detail: last_harvest_game::detail::Detail::HALF,
            style: Default::default(),
            alpha: Vec::new(),
            frames: vec![dot(1), dot(2), dot(3)],
            views: None,
            footprint: None,
            roof: None,
            north: None,
            west: None,
            top: Some(Frame::blank(4, 2)),
            backs: vec![Some(dot(5)), None, Some(dot(7))],
            card: None,
            clear_in_3d: Vec::new(),
            paint: Default::default(),
        };
        let bytes =
            super::props::with_stand(&super::props::from_sprite(&s).unwrap(), "prop 2").unwrap();
        let read = |f: &str| super::props::file(&bytes, f);
        let back = Sprite::load_from("PROP_SIGN", read).unwrap();
        assert_eq!((&back.frames, &back.backs), (&s.frames, &s.backs));
        assert_eq!(back.top, s.top);
        let plain = Sprite {
            backs: Vec::new(),
            ..s
        };
        let bytes = super::props::from_sprite(&plain).unwrap();
        let text = super::props::file(&bytes, sprite::CARD_FILE).unwrap();
        assert!(!String::from_utf8(text).unwrap().contains("back"));
    }

    #[test]
    fn a_carved_prop_keeps_its_top_and_north_and_west_views() {
        let dot = |w, h, x, c: u8| {
            let mut f = Frame::blank(w, h);
            f.set(x, 0, [c, c, c, 255]);
            f
        };
        let s = Sprite {
            name: "PROP_STACK".into(),
            worn: Vec::new(),
            detail: last_harvest_game::detail::Detail::HALF,
            style: Default::default(),
            alpha: Vec::new(),
            frames: vec![dot(4, 3, 0, 1)],
            views: Some([dot(4, 5, 1, 2), dot(3, 5, 2, 3)]),
            footprint: None,
            roof: Some(dot(4, 3, 3, 4)),
            north: Some(dot(4, 5, 0, 5)),
            west: Some(dot(3, 5, 1, 6)),
            top: None,
            backs: Vec::new(),
            card: None,
            clear_in_3d: Vec::new(),
            paint: Default::default(),
        };
        let bytes =
            super::props::with_stand(&super::props::from_sprite(&s).unwrap(), "carve").unwrap();
        let files = [
            "0.png",
            "south.png",
            "east.png",
            sprite::ROOF_FILE,
            sprite::NORTH_FILE,
            sprite::WEST_FILE,
            sprite::CARD_FILE,
        ];
        let back = Sprite::from_files(
            "PROP_STACK",
            &files.map(|f| (f.to_string(), super::props::file(&bytes, f).unwrap())),
        )
        .unwrap();
        assert_eq!(
            (&back.views, &back.roof, &back.north, &back.west),
            (&s.views, &s.roof, &s.north, &s.west)
        );
        assert!(super::props::file(&bytes, sprite::FOOTPRINT_FILE).is_none());
    }

    #[test]
    fn base64_round_trips_every_length() {
        for n in 0..10 {
            let bytes: Vec<u8> = (0..n).map(|i| (i * 37 + 200) as u8).collect();
            assert_eq!(from_text(&to_text(&bytes)), Some(bytes));
        }
        assert_eq!(to_text(b"Man"), "TWFu");
        assert_eq!(to_text(b"Ma"), "TWE=");
        assert_eq!(from_text("TQ=="), Some(b"M".to_vec()));
        assert_eq!(from_text("T!=="), None);
        assert_eq!(from_text("===="), None);
    }

    #[test]
    fn drawing_an_attack_part_gives_a_card_attacks_and_clearing_them_takes_them_away() {
        use super::cards::{file, rows, with_part};
        use crate::sprite::{CardKind, Frame, Sprite, card_names_of};
        let text = "[bat]\nhp 5\n";
        let part = |name: &str, frames: Vec<Frame>| {
            let mut s = Sprite::load_from("KID_FRONT", |_| None).unwrap();
            (s.name, s.frames, s.card) = (name.into(), frames, Some(text.into()));
            s
        };
        let solid = |n: usize| {
            let px = vec![[90, 60, 40, 255]; 64];
            vec![Frame { w: 8, h: 8, px }; n]
        };
        let plain = with_part(None, &part("CARD_BAT_FRONT", solid(3))).unwrap();
        let read = |b: &[u8]| rows(CardKind::Enemy, b).unwrap();
        assert!(!read(&plain).0.contains("attack"));
        let armed = with_part(Some(&plain), &part("CARD_BAT_ATKSIDE", solid(5))).unwrap();
        let (text_now, r, _) = read(&armed);
        assert_eq!(last_harvest_game::card_fields(&text_now).unwrap().attack, 5);
        assert_eq!(
            r.iter().map(Vec::len).collect::<Vec<_>>(),
            [3, 3, 3, 3, 3, 3, 5, 5, 5]
        );
        assert!(file(&armed, "CARD_BAT_ATKBACK", "4.png").is_some());
        let walked = with_part(Some(&armed), &part("CARD_BAT_SIDE", solid(4))).unwrap();
        let r = read(&walked).1;
        assert_eq!(
            (r[0].len(), r[7].len()),
            (4, 5),
            "the walk's count is its own"
        );
        assert_eq!(r[7], solid(5), "and the attack stays");
        let cleared = with_part(
            Some(&walked),
            &part("CARD_BAT_ATKSIDE", vec![Frame::blank(8, 8); 5]),
        )
        .unwrap();
        assert!(!read(&cleared).0.contains("attack"));
        assert_eq!(card_names_of(CardKind::Player, "jo").unwrap().len(), 9);
        assert!(crate::sprite::card_part("PLAYER_CARD_JO_ATKSIDE").is_none());
    }

    #[test]
    fn identify_tells_enemy_and_player_cards_apart() {
        use super::cards::identify;
        use crate::sprite::CardKind;
        use last_harvest_game::detail::Detail;
        use last_harvest_pack::card::{Kind, write_as};
        let sheet = vec![0u8; 24 * 40 * 4];
        let enemy = write_as(Kind::Enemy, "[bat]", "", Detail::PLAIN, 24, 40, 5, &sheet).unwrap();
        let player = write_as(
            Kind::Player,
            "[jo]\nname Jo",
            "",
            Detail::PLAIN,
            24,
            40,
            5,
            &sheet,
        )
        .unwrap();
        assert_eq!(
            identify("x.png", &enemy),
            Ok((CardKind::Enemy, "bat".into()))
        );
        assert_eq!(
            identify("download.png", &player),
            Ok((CardKind::Player, "jo".into()))
        );
        assert!(
            identify("jo.enemy.png", &player).is_err(),
            "a name's ending is believed"
        );
        let modded = write_as(
            Kind::Player,
            "[jo]\nstart normal urumi",
            "",
            Detail::PLAIN,
            24,
            40,
            5,
            &sheet,
        )
        .unwrap();
        assert_eq!(
            identify("jo.player.png", &modded),
            Ok((CardKind::Player, "jo".into())),
            "a weapon the mod's own data adds"
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use fs::FsStore;

#[cfg(not(target_arch = "wasm32"))]
mod fs {
    use std::path::PathBuf;

    use last_harvest_sound::Pcm;

    use super::{Store, cards, props};
    use crate::history::{Commit, Repo};
    use crate::sprite::{self, CardKind, Sprite};

    /// The sprites folder, the game's catalog and the enemy cards folder on this machine.
    pub struct FsStore {
        pub dir: PathBuf,
        pub catalog: PathBuf,
        pub cards: PathBuf,
    }

    impl Default for FsStore {
        fn default() -> Self {
            let dir = sprite::folder();
            Self {
                cards: dir.with_file_name("enemies"),
                dir,
                catalog: sprite::catalog_file(),
            }
        }
    }

    impl FsStore {
        /// Enemy cards keep to `cards`, and player cards to a `players` folder beside it.
        fn folder(&self, kind: CardKind) -> PathBuf {
            match kind {
                CardKind::Enemy => self.cards.clone(),
                CardKind::Player => self.cards.with_file_name("players"),
            }
        }

        /// `path`, a file in a folder beside the cards, or the store build's own under `steam` when that has it.
        fn owned(&self, path: PathBuf) -> PathBuf {
            let steam = self.steam(&path);
            steam.filter(|p| p.is_file()).unwrap_or(path)
        }

        /// Where `path` would be under the `steam` folder beside the cards, which no free build packs.
        fn steam(&self, path: &std::path::Path) -> Option<PathBuf> {
            let beside = path.strip_prefix(self.cards.parent()?).ok()?;
            Some(self.cards.with_file_name("steam").join(beside))
        }

        /// The names of the files in `folder` and in its twin under `steam`.
        fn files(&self, folder: PathBuf) -> impl Iterator<Item = String> {
            [self.steam(&folder), Some(folder)]
                .into_iter()
                .flatten()
                .filter_map(|dir| std::fs::read_dir(dir).ok())
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
        }

        fn card_path(&self, name: &str) -> Option<PathBuf> {
            let (kind, id) = (sprite::card_kind(name)?, sprite::card_id(name)?);
            Some(self.owned(self.folder(kind).join(format!("{id}{}", kind.extension()))))
        }

        /// Maps keep to a `maps` folder beside the cards.
        fn maps(&self) -> PathBuf {
            self.cards.with_file_name("maps")
        }

        fn map_path(&self, id: &str) -> PathBuf {
            let file = format!("{id}{}", last_harvest_game::MAP_EXTENSION);
            self.owned(self.maps().join(file))
        }

        /// A farm's data file, in a `farms` folder beside the cards.
        fn farm_path(&self, file: &str) -> Option<PathBuf> {
            last_harvest_game::farm_of_file(file)?;
            Some(
                self.cards
                    .with_file_name("farms")
                    .join(file.strip_prefix(last_harvest_game::FARM_DIR)?),
            )
        }

        /// Props keep to a `props` folder beside the cards.
        fn prop_path(&self, id: &str) -> PathBuf {
            self.owned(
                self.cards
                    .with_file_name("props")
                    .join(format!("{id}{}", last_harvest_pack::prop::EXTENSION)),
            )
        }

        /// The PNG a card's part or a prop lives in, which git keeps whole.
        fn packed_path(&self, name: &str) -> Option<PathBuf> {
            props::id(name)
                .map(|id| self.prop_path(&id))
                .or_else(|| self.card_path(name))
        }

        fn prop_ids(&self) -> Vec<String> {
            let ids = self
                .files(self.cards.with_file_name("props"))
                .filter_map(|f| {
                    f.strip_suffix(last_harvest_pack::prop::EXTENSION)
                        .map(str::to_string)
                });
            let mut ids: Vec<String> = ids
                .filter(|id| last_harvest_game::valid_map_id(id))
                .collect();
            ids.sort();
            ids.dedup();
            ids
        }

        fn ids(&self, kind: CardKind) -> Vec<String> {
            let mut ids: Vec<String> = self
                .files(self.folder(kind))
                .filter_map(|f| f.strip_suffix(kind.extension()).map(str::to_string))
                .collect();
            ids.sort();
            ids.dedup();
            ids
        }

        /// Sound files keep to a `sounds` folder beside the sprites, and takes and recipes to `sounds-src`.
        fn sounds(&self) -> PathBuf {
            self.dir.with_file_name("sounds")
        }

        fn sounds_src(&self) -> PathBuf {
            self.dir.with_file_name("sounds-src")
        }

        fn take_path(&self, id: &str, ext: &str) -> Option<PathBuf> {
            last_harvest_sound::valid_id(id)
                .then(|| self.sounds_src().join("takes").join(format!("{id}.{ext}")))
        }

        fn recipe_path(&self, name: &str) -> Option<PathBuf> {
            last_harvest_sound::valid_id(name)
                .then(|| self.sounds_src().join(format!("{name}.txt")))
        }

        /// The file names in `dir` ending in `ext`, without it, that are good ids, sorted.
        fn stems(dir: &std::path::Path, ext: &str) -> Vec<String> {
            let found = std::fs::read_dir(dir).into_iter().flatten().flatten();
            let mut out: Vec<String> = found
                .filter_map(|e| {
                    let name = e.file_name().into_string().ok()?;
                    name.strip_suffix(ext).map(str::to_string)
                })
                .filter(|s| last_harvest_sound::valid_id(s))
                .collect();
            out.sort();
            out
        }

        fn enemy_path(&self, id: &str) -> PathBuf {
            self.folder(CardKind::Enemy)
                .join(format!("{id}{}", CardKind::Enemy.extension()))
        }

        /// Writes an enemy card's own death sound into its saved PNG, or takes it out with None.
        fn put_sound(&self, id: &str, sound: Option<&[u8]>) -> Result<(), String> {
            let path = self.enemy_path(id);
            let bytes = std::fs::read(&path).map_err(|_| "save the card first".to_string())?;
            std::fs::write(&path, last_harvest_pack::card::with_sound(&bytes, sound)?)
                .map_err(|e| format!("{}: {e}", path.display()))
        }
    }

    impl Store for FsStore {
        fn sound_files(&self) -> Vec<String> {
            let found = std::fs::read_dir(self.sounds())
                .into_iter()
                .flatten()
                .flatten();
            let mut out: Vec<String> = found
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|f| f.ends_with(".ogg") || f.ends_with(".wav"))
                .filter(|f| last_harvest_sound::valid_id(&f[..f.len() - 4]))
                .collect();
            out.sort();
            out
        }

        fn read_sound(&self, file: &str) -> Option<Vec<u8>> {
            let stem = file
                .strip_suffix(".ogg")
                .or_else(|| file.strip_suffix(".wav"))?;
            last_harvest_sound::valid_id(stem)
                .then(|| std::fs::read(self.sounds().join(file)).ok())
                .flatten()
        }

        fn save_sound(&self, name: &str, recipe: &str, pcm: &Pcm) -> Result<String, String> {
            let path = self
                .recipe_path(name)
                .ok_or("a sound's name is lowercase letters, digits, - and _")?;
            let ogg = last_harvest_sound::ogg(pcm, 0.5)?;
            for dir in [self.sounds(), self.sounds_src()] {
                std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            let file = format!("{name}.ogg");
            let out = self.sounds().join(&file);
            std::fs::write(&out, ogg).map_err(|e| format!("{}: {e}", out.display()))?;
            let _ = std::fs::remove_file(self.sounds().join(format!("{name}.wav")));
            std::fs::write(&path, recipe).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(file)
        }

        fn delete_sound(&self, name: &str) -> Result<(), String> {
            let path = self.recipe_path(name).ok_or("not a sound's name")?;
            let _ = std::fs::remove_file(path);
            for ext in ["ogg", "wav"] {
                let _ = std::fs::remove_file(self.sounds().join(format!("{name}.{ext}")));
            }
            Ok(())
        }

        fn recipe_names(&self) -> Vec<String> {
            Self::stems(&self.sounds_src(), ".txt")
        }

        fn recipe(&self, name: &str) -> Option<String> {
            std::fs::read_to_string(self.recipe_path(name)?).ok()
        }

        fn take_ids(&self) -> Vec<String> {
            Self::stems(&self.sounds_src().join("takes"), ".flac")
        }

        fn read_take(&self, id: &str) -> Option<Vec<u8>> {
            std::fs::read(self.take_path(id, "flac")?).ok()
        }

        fn take_meta(&self, id: &str) -> Option<String> {
            std::fs::read_to_string(self.take_path(id, "txt")?).ok()
        }

        fn save_take(&self, id: &str, flac: Option<&[u8]>, meta: &str) -> Result<(), String> {
            let audio = self
                .take_path(id, "flac")
                .ok_or("a take's name is lowercase letters, digits, - and _")?;
            let words = self.take_path(id, "txt").ok_or("not a take's name")?;
            let dir = self.sounds_src().join("takes");
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            match flac {
                Some(bytes) => std::fs::write(&audio, bytes)
                    .map_err(|e| format!("{}: {e}", audio.display()))?,
                None if !audio.exists() => return Err(format!("there's no take {id}")),
                None => {}
            }
            std::fs::write(&words, meta).map_err(|e| format!("{}: {e}", words.display()))
        }

        fn delete_take(&self, id: &str) -> Result<(), String> {
            for ext in ["flac", "txt"] {
                if let Some(p) = self.take_path(id, ext) {
                    let _ = std::fs::remove_file(p);
                }
            }
            Ok(())
        }

        fn sound_groups(&self) -> Vec<String> {
            let found = std::fs::read_dir(self.dir.with_file_name("sounds"))
                .into_iter()
                .flatten()
                .flatten();
            super::sound_groups(found.filter_map(|e| e.file_name().into_string().ok()))
        }

        fn names(&self) -> Vec<(String, bool)> {
            let mut names = sprite::catalog(&self.dir);
            for kind in [CardKind::Enemy, CardKind::Player] {
                names.extend(cards::listing(kind, self.ids(kind)));
            }
            names.extend(self.prop_ids().iter().map(|id| (props::name(id), true)));
            names
        }

        fn read(&self, name: &str, file: &str) -> Option<Vec<u8>> {
            if let Some(id) = props::id(name) {
                return props::file(&std::fs::read(self.prop_path(&id)).ok()?, file);
            }
            match self.card_path(name) {
                Some(path) => cards::file(&std::fs::read(path).ok()?, name, file),
                None => std::fs::read(self.dir.join(name).join(file)).ok(),
            }
        }

        fn save(&self, sprite: &Sprite) -> Result<(), String> {
            if let Some(id) = props::id(&sprite.name) {
                return self.put_prop(&id, &props::from_sprite(sprite)?);
            }
            let Some(path) = self.card_path(&sprite.name) else {
                return sprite.save(&self.dir);
            };
            let bytes = cards::with_part(std::fs::read(&path).ok().as_deref(), sprite)?;
            let dir = path.parent().unwrap_or(&self.cards);
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))
        }

        fn stand(&self, name: &str) -> Option<String> {
            if sprite::card_id(name).is_some() {
                return Some("figure".into());
            }
            if let Some(id) = props::id(name) {
                return props::stand(&std::fs::read(self.prop_path(&id)).ok()?);
            }
            sprite::read_stand(&self.dir, &self.catalog, name)
        }

        fn save_stand(&self, name: &str, how: &str) -> Result<(), String> {
            if sprite::card_id(name).is_some() {
                return Ok(());
            }
            if let Some(id) = props::id(name) {
                let bytes = std::fs::read(self.prop_path(&id)).map_err(|e| e.to_string())?;
                return self.put_prop(&id, &props::with_stand(&bytes, how)?);
            }
            sprite::save_stand(&self.dir, &self.catalog, name, how)
        }

        fn history(&self, name: &str) -> Option<(Vec<Commit>, bool)> {
            let Some(path) = self.packed_path(name) else {
                let repo = Repo::open(&self.dir)?;
                return Some((repo.log(name), repo.changed(name)));
            };
            let file = path.file_name()?.to_str()?;
            let repo = Repo::open(path.parent()?)?;
            Some((repo.log(file), repo.changed(file)))
        }

        fn version(&self, id: &str, name: &str, file: &str) -> Option<Vec<u8>> {
            let Some(path) = self.packed_path(name) else {
                return Repo::open(&self.dir)?.read(id, name, file);
            };
            let bytes = Repo::open(path.parent()?)?.show(id, path.file_name()?.to_str()?)?;
            if props::id(name).is_some() {
                props::file(&bytes, file)
            } else {
                cards::file(&bytes, name, file)
            }
        }

        fn lospec(&self, name: &str) -> Result<String, String> {
            if !last_harvest_game::paint::lospec_name(name) {
                return Err(format!("{name} can't name a Lospec palette"));
            }
            // The .json, since lospec.com never answers a .hex for a name it doesn't know.
            let url = format!("https://lospec.com/palette-list/{name}.json");
            let out = std::process::Command::new("curl")
                .args(["-sSfL", "--max-time", "10", &url])
                .output()
                .map_err(|e| format!("curl: {e}"))?;
            if !out.status.success() {
                return Err(format!(
                    "Lospec has no palette called {name}, or isn't answering"
                ));
            }
            let json = String::from_utf8_lossy(&out.stdout);
            let list = json
                .split_once("\"colors\":[")
                .and_then(|(_, rest)| rest.split_once(']'))
                .map(|(list, _)| list)
                .ok_or_else(|| format!("{url} lists no colors"))?;
            Ok(list
                .split(',')
                .map(|c| format!("{}\n", c.trim().trim_matches('"')))
                .collect())
        }

        fn import_card(&self, file: &str, bytes: &[u8]) -> Result<String, String> {
            let (kind, id) = cards::identify(file, bytes)?;
            let names = sprite::card_names_of(kind, &id)
                .ok_or_else(|| format!("its id [{id}] needs to be letters, digits and _"))?;
            let dir = self.folder(kind);
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let path = dir.join(format!("{id}{}", kind.extension()));
            std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(names[0].clone())
        }

        fn card_bytes(&self, name: &str) -> Option<Vec<u8>> {
            std::fs::read(self.card_path(name)?).ok()
        }

        fn card_sound(&self, id: &str) -> Option<(String, Vec<u8>)> {
            let bytes = std::fs::read(self.enemy_path(id)).ok()?;
            let (ext, sound) = last_harvest_pack::card::sound(&bytes).ok()??;
            Some((format!("kill-{id}.{ext}"), sound.to_vec()))
        }

        fn set_card_sound(&self, id: &str, _file: &str, bytes: &[u8]) -> Result<(), String> {
            self.put_sound(id, Some(bytes))
        }

        fn remove_card_sound(&self, id: &str) -> Result<(), String> {
            self.put_sound(id, None)
        }

        fn prop_bytes(&self, id: &str) -> Option<Vec<u8>> {
            last_harvest_game::valid_map_id(id)
                .then(|| std::fs::read(self.prop_path(id)).ok())
                .flatten()
        }

        fn put_prop(&self, id: &str, bytes: &[u8]) -> Result<(), String> {
            if !last_harvest_game::valid_map_id(id) {
                return Err(format!("{id} can't name a prop"));
            }
            last_harvest_pack::prop::read(id, bytes)?;
            let path = self.prop_path(id);
            std::fs::create_dir_all(path.parent().unwrap_or(&self.cards))
                .map_err(|e| e.to_string())?;
            std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))
        }

        fn map_ids(&self) -> Vec<String> {
            let ids = self.files(self.maps()).filter_map(|f| {
                f.strip_suffix(last_harvest_game::MAP_EXTENSION)
                    .map(str::to_string)
            });
            let mut ids: Vec<String> = ids
                .filter(|id| last_harvest_game::valid_map_id(id))
                .collect();
            ids.sort();
            ids.dedup();
            ids
        }

        fn read_map(&self, id: &str) -> Option<String> {
            let ok = last_harvest_game::valid_map_id(id);
            ok.then(|| std::fs::read_to_string(self.map_path(id)).ok())
                .flatten()
        }

        fn save_map(&self, id: &str, text: &str) -> Result<(), String> {
            if !last_harvest_game::valid_map_id(id) {
                return Err(format!("{id} can't name a map"));
            }
            std::fs::create_dir_all(self.maps()).map_err(|e| e.to_string())?;
            std::fs::write(self.map_path(id), text).map_err(|e| e.to_string())
        }

        fn read_table(&self, file: &str) -> Option<String> {
            if let Some(path) = self.farm_path(file) {
                return std::fs::read_to_string(path).ok();
            }
            last_harvest_game::built_in_table(file)?;
            std::fs::read_to_string(self.catalog.with_file_name(file))
                .ok()
                .or_else(|| last_harvest_game::built_in_table(file).map(str::to_string))
        }

        fn store_table(&self, file: &str) -> Option<String> {
            let add = self.cards.with_file_name("steam").join("add");
            std::fs::read_to_string(add.join(file)).ok()
        }

        fn check_table(&self, file: &str, text: &str) -> Result<(), String> {
            if self.farm_path(file).is_some() {
                return last_harvest_game::check_table(file, text);
            }
            last_harvest_game::check_own_table(file, text)?;
            last_harvest_game::check_effect_names_beside(file, text, |f| self.read_table(f))
        }

        /// Writes a data file beside the catalog, which the game's build takes in, once the game would read it as
        /// its own.
        fn save_table(&self, file: &str, text: &str) -> Result<(), String> {
            self.check_table(file, text)?;
            if let Some(path) = self.farm_path(file) {
                std::fs::create_dir_all(path.parent().unwrap_or(&self.cards))
                    .map_err(|e| e.to_string())?;
                return std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()));
            }
            let path = self.catalog.with_file_name(file);
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
        }

        fn delete_card(&self, name: &str) -> Result<(), String> {
            let path = self.card_path(name).ok_or("not a card")?;
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))
        }

        fn delete_prop(&self, id: &str) -> Result<(), String> {
            let name = props::name(id);
            if !last_harvest_game::valid_map_id(id)
                || last_harvest_game::art::ALL.iter().any(|(n, _)| *n == name)
            {
                return Err(format!("{name} is the game's own"));
            }
            let path = self.prop_path(id);
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))
        }

        fn farm_ids(&self) -> Vec<String> {
            let found = std::fs::read_dir(self.cards.with_file_name("farms"))
                .into_iter()
                .flatten()
                .flatten();
            let files = found
                .filter_map(|e| e.file_name().into_string().ok())
                .map(|n| format!("{}{n}", last_harvest_game::FARM_DIR));
            super::farm_ids(files)
        }

        fn delete_table(&self, file: &str) -> Result<(), String> {
            let path = self
                .farm_path(file)
                .ok_or_else(|| format!("{file} isn't a farm's"))?;
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    Err(format!("{}: {e}", path.display()))
                }
                _ => Ok(()),
            }
        }

        fn delete_map(&self, id: &str) -> Result<(), String> {
            if !last_harvest_game::valid_map_id(id) {
                return Err(format!("{id} can't name a map"));
            }
            let path = self.map_path(id);
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))
        }
    }
}
