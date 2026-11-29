//! Where sprites are read from and saved to: the sprites folder on this machine, or a server's over HTTP.

use crate::history::Commit;
use crate::sprite::Sprite;
use last_harvest_sound::Pcm;

pub trait Store {
    /// Every sprite to choose from, with whether each has a saved copy.
    fn names(&self) -> Vec<(String, bool)>;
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

    fn save_table(&self, _file: &str, _text: &str) -> Result<(), String> {
        Err("the game's data files aren't kept here".into())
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
            (last_harvest_game::valid_sound_group(group) && !LOOPS.contains(&group))
                .then(|| group.to_string())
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
        Vec<(&'static str, Frame)>,
        u8,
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
        let optional = optional
            .into_iter()
            .filter(|(on, ..)| carving && *on)
            .map(|(_, file, r)| (file, cut(r)))
            .collect();
        let views = carving.then(|| [cut([0, fh, fw, vh]), cut([fw, fh, fh, vh])]);
        Some((p.text, frames, views, optional, p.detail))
    }

    /// A file of a prop's sprite, as `Store::read` hands it out: a frame, a view, or its text.
    pub fn file(bytes: &[u8], file: &str) -> Option<Vec<u8>> {
        let (text, frames, views, optional, detail) = pictures(bytes)?;
        if file == sprite::CARD_FILE {
            return Some(text.into_bytes());
        }
        if file == sprite::DETAIL_FILE {
            return (detail > 1).then(|| format!("{detail}\n").into_bytes());
        }
        if let Some((_, f)) = optional.iter().find(|(n, _)| *n == file) {
            return Some(sprite::encode_png(f));
        }
        if file == sprite::CLEAR_FILE {
            let f = last_harvest_game::prop_fields(&text).ok()?;
            return (!f.clear.is_empty()).then(|| {
                f.clear
                    .iter()
                    .map(|&[r, g, b]| format!("{}\n", sprite::hex([r, g, b, 255])))
                    .collect::<String>()
                    .into_bytes()
            });
        }
        if file == last_harvest_game::paint::FILE {
            let text = last_harvest_game::prop_fields(&text).ok()?.paint.text();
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
        let max = last_harvest_game::PROP_MAX_FRAME as usize;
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
        let (sw, vh) = (
            fields.sheet_w(w as u32, h as u32) as usize,
            fields.views as usize,
        );
        let mut sheet = vec![0u8; sw * (h + vh) * 4];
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
        prop::write_at(
            &last_harvest_game::prop_text(&fields),
            sprite.detail,
            sw as u32,
            (h + vh) as u32,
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
            fh + fields.views,
            &p.sheet,
        )
    }

    pub fn blank(id: &str) -> last_harvest_game::PropFields {
        last_harvest_game::PropFields {
            id: id.into(),
            frames: 1,
            fps: 0.0,
            open: 0,
            stand: None,
            by_views: None,
            views: 0,
            footprint: false,
            roof: false,
            north: false,
            west: false,
            clear: Vec::new(),
            cover: true,
            hp: 0.0,
            broken: false,
            alpha: Vec::new(),
            paint: Default::default(),
        }
    }
}

/// Enemy cards as the editor sees them: one PNG per card, opened as six part sprites of three frames each.
pub mod cards {
    use last_harvest_pack::card;

    use crate::sprite::{self, CARD_PART_FRAMES, CardKind, Frame, Sprite};
    use last_harvest_game::worn::{self, Worn};

    /// A card's text and its six rows of frames: walking front, side and back, then flash, hurt and dead, blank
    /// when the card has no dead row.
    pub fn rows(kind: CardKind, bytes: &[u8]) -> Option<(String, [Vec<Frame>; 6])> {
        let c = card::read_as(kind, "card", bytes).ok()?;
        let [w, h] = c.frame.map(|v| v as usize);
        let walk = match kind {
            CardKind::Enemy => last_harvest_game::card_fields(&c.text).map_or(3, |f| f.walk),
            CardKind::Player => CARD_PART_FRAMES,
        };
        let cols = walk.max(3);
        let have = c.sheet.len() / (w * cols * h * 4);
        let cell = |col: usize, row: usize| {
            if row >= have {
                return Frame::blank(w, h);
            }
            let px = (0..h)
                .flat_map(|y| (0..w).map(move |x| ((row * h + y) * w * cols + col * w + x) * 4))
                .map(|i| [c.sheet[i], c.sheet[i + 1], c.sheet[i + 2], c.sheet[i + 3]])
                .collect();
            Frame { w, h, px }
        };
        let rows = std::array::from_fn(|row| {
            (0..if row < 3 { walk } else { CARD_PART_FRAMES })
                .map(|col| cell(col, row))
                .collect()
        });
        Some((c.text, rows))
    }

    /// Where a card's walking rows wear a ready grenade, one list per facing; empty where it doesn't say.
    fn worn(kind: CardKind, bytes: &[u8]) -> [Vec<Worn>; 3] {
        let text = card::read_as(kind, "card", bytes)
            .map(|c| c.worn)
            .unwrap_or_default();
        worn::parse_card(&text).unwrap_or_default()
    }

    /// A file of a card's part, as `Store::read` hands it out: a frame of the part's row, the card's text, or where a
    /// player's walking part wears its grenade.
    pub fn file(bytes: &[u8], name: &str, file: &str) -> Option<Vec<u8>> {
        let kind = sprite::card_kind(name)?;
        let (text, rows) = rows(kind, bytes)?;
        if file == sprite::CARD_FILE {
            return Some(text.into_bytes());
        }
        let (_, row) = sprite::card_part(name)?;
        if file == sprite::DETAIL_FILE {
            let d = card::read_as(kind, "card", bytes).ok()?.detail;
            return (d > 1).then(|| format!("{d}\n").into_bytes());
        }
        if file == sprite::WORN_FILE {
            let facing = worn(kind, bytes)
                .into_iter()
                .nth(row)
                .filter(|w| !w.is_empty())?;
            return Some(format!("{}\n", worn::spec(&facing)).into_bytes());
        }
        let k: usize = file.strip_suffix(".png")?.parse().ok()?;
        rows[row].get(k).map(sprite::encode_png)
    }

    /// The card with one part's frames and the card's text written in; a card that doesn't exist yet starts from
    /// the template. A part at a new detail redraws the rest of the card at it, a part of a new size resizes the rest
    /// to match, and a walking part with a new number of frames gives the other two walking parts as many, repeating
    /// their last frame or dropping the extra.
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
        let walking = row < 3 && kind == CardKind::Enemy;
        let fits = if walking {
            (1..=last_harvest_game::MAX_WALK).contains(&part.frames.len())
        } else {
            part.frames.len() == CARD_PART_FRAMES
        };
        if !fits || part.frames.iter().any(|f| (f.w, f.h) != (w, h)) {
            return Err(format!(
                "an enemy's walking part has 1 to {} frames and every other part {CARD_PART_FRAMES}, all one size",
                last_harvest_game::MAX_WALK
            ));
        }
        let most = last_harvest_game::card_frame_most(part.detail) as usize;
        if w > most || h > most {
            return Err(format!(
                "a card's frames are at most {most}x{most} pixels at detail {}",
                part.detail
            ));
        }
        let was = existing
            .and_then(|b| card::read_as(kind, "card", b).ok())
            .map_or(1, |c| c.detail);
        let mut facings = existing
            .map(|b| worn(kind, b))
            .unwrap_or_default()
            .map(|f| sprite::redetailed_worn(&f, was, part.detail));
        if kind == CardKind::Player && row < 3 {
            facings[row] = part.worn.clone();
        }
        let mut rows = match existing {
            Some(bytes) => {
                rows(kind, bytes)
                    .ok_or("the saved card can't be read, so saving would lose its other parts")?
                    .1
            }
            None => {
                let t = sprite::card_template();
                std::array::from_fn(|r| {
                    t[r * CARD_PART_FRAMES..(r + 1) * CARD_PART_FRAMES].to_vec()
                })
            }
        };
        for f in rows.iter_mut().flatten().filter(|_| was != part.detail) {
            *f = f.redetailed(was, part.detail);
        }
        for f in rows.iter_mut().flatten() {
            if (f.w, f.h) != (w, h) {
                *f = f.resized(w, h);
            }
        }
        let walk = if row < 3 {
            part.frames.len()
        } else {
            rows[0].len()
        };
        for r in rows.iter_mut().take(3) {
            let last = r.last().cloned().unwrap_or_else(|| Frame::blank(w, h));
            r.resize(walk, last);
        }
        rows[row] = part.frames.clone();
        let text = match kind {
            CardKind::Enemy => last_harvest_game::set_card_field(
                text,
                "walk",
                (walk != 3).then(|| walk.to_string()).as_deref(),
            ),
            CardKind::Player => text.to_string(),
        };
        let cols = walk.max(3);
        let dead = rows[5].iter().any(|f| f.px.iter().any(|p| p[3] >= 128));
        let height = if dead { 6 } else { 5 };
        let mut sheet = vec![0u8; w * cols * h * height * 4];
        for (r, frames) in rows.iter().take(height).enumerate() {
            for (col, f) in frames.iter().enumerate() {
                for y in 0..h {
                    for x in 0..w {
                        let i = ((r * h + y) * w * cols + col * w + x) * 4;
                        sheet[i..i + 4].copy_from_slice(&f.px[y * w + x]);
                    }
                }
            }
        }
        let bytes = card::write_as(
            kind,
            &text,
            &worn::card_text(&facings),
            part.detail,
            (w * cols) as u32,
            (h * height) as u32,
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
                    if c.frame[0] > 64 || c.frame[1] > 64 {
                        return Err(
                            "its frames are over 64 pixels, more than the game takes".into()
                        );
                    }
                    return Ok((kind, id));
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

#[cfg(test)]
mod tests {
    use super::cards::{from_text, to_text};
    use crate::sprite::{self, Frame, Sprite};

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
            detail: 1,
            alpha: Vec::new(),
            worn: Vec::new(),
            name: "PROP_POST".into(),
            frames: vec![frame.clone(); 2],
            views: None,
            footprint: None,
            roof: None,
            north: None,
            west: None,
            top: None,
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
    fn a_carved_prop_keeps_its_top_and_north_and_west_views() {
        let dot = |w, h, x, c: u8| {
            let mut f = Frame::blank(w, h);
            f.set(x, 0, [c, c, c, 255]);
            f
        };
        let s = Sprite {
            name: "PROP_STACK".into(),
            worn: Vec::new(),
            detail: 1,
            alpha: Vec::new(),
            frames: vec![dot(4, 3, 0, 1)],
            views: Some([dot(4, 5, 1, 2), dot(3, 5, 2, 3)]),
            footprint: None,
            roof: Some(dot(4, 3, 3, 4)),
            north: Some(dot(4, 5, 0, 5)),
            west: Some(dot(3, 5, 1, 6)),
            top: None,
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
    fn identify_tells_enemy_and_player_cards_apart() {
        use super::cards::identify;
        use crate::sprite::CardKind;
        use last_harvest_pack::card::{Kind, write_as};
        let sheet = vec![0u8; 24 * 40 * 4];
        let enemy = write_as(Kind::Enemy, "[bat]", "", 1, 24, 40, 5, &sheet).unwrap();
        let player = write_as(Kind::Player, "[jo]\nname Jo", "", 1, 24, 40, 5, &sheet).unwrap();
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
            1,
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

        fn card_path(&self, name: &str) -> Option<PathBuf> {
            let (kind, id) = (sprite::card_kind(name)?, sprite::card_id(name)?);
            Some(self.folder(kind).join(format!("{id}{}", kind.extension())))
        }

        /// Maps keep to a `maps` folder beside the cards.
        fn maps(&self) -> PathBuf {
            self.cards.with_file_name("maps")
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
            self.cards
                .with_file_name("props")
                .join(format!("{id}{}", last_harvest_pack::prop::EXTENSION))
        }

        /// The PNG a card's part or a prop lives in, which git keeps whole.
        fn packed_path(&self, name: &str) -> Option<PathBuf> {
            props::id(name)
                .map(|id| self.prop_path(&id))
                .or_else(|| self.card_path(name))
        }

        fn prop_ids(&self) -> Vec<String> {
            let found = std::fs::read_dir(self.cards.with_file_name("props"))
                .into_iter()
                .flatten()
                .flatten();
            let ids = found.filter_map(|e| {
                e.file_name()
                    .into_string()
                    .ok()?
                    .strip_suffix(last_harvest_pack::prop::EXTENSION)
                    .map(str::to_string)
            });
            let mut ids: Vec<String> = ids
                .filter(|id| last_harvest_game::valid_map_id(id))
                .collect();
            ids.sort();
            ids
        }

        fn ids(&self, kind: CardKind) -> Vec<String> {
            let found = std::fs::read_dir(self.folder(kind))
                .into_iter()
                .flatten()
                .flatten();
            found
                .filter_map(|e| {
                    e.file_name()
                        .into_string()
                        .ok()?
                        .strip_suffix(kind.extension())
                        .map(str::to_string)
                })
                .collect()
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
            let found = std::fs::read_dir(self.maps())
                .into_iter()
                .flatten()
                .flatten();
            let ids = found.filter_map(|e| {
                e.file_name()
                    .into_string()
                    .ok()?
                    .strip_suffix(last_harvest_game::MAP_EXTENSION)
                    .map(str::to_string)
            });
            let mut ids: Vec<String> = ids
                .filter(|id| last_harvest_game::valid_map_id(id))
                .collect();
            ids.sort();
            ids
        }

        fn read_map(&self, id: &str) -> Option<String> {
            let ok = last_harvest_game::valid_map_id(id);
            ok.then(|| {
                std::fs::read_to_string(
                    self.maps()
                        .join(format!("{id}{}", last_harvest_game::MAP_EXTENSION)),
                )
                .ok()
            })
            .flatten()
        }

        fn save_map(&self, id: &str, text: &str) -> Result<(), String> {
            if !last_harvest_game::valid_map_id(id) {
                return Err(format!("{id} can't name a map"));
            }
            std::fs::create_dir_all(self.maps()).map_err(|e| e.to_string())?;
            std::fs::write(
                self.maps()
                    .join(format!("{id}{}", last_harvest_game::MAP_EXTENSION)),
                text,
            )
            .map_err(|e| e.to_string())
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

        /// Writes a data file beside the catalog, which the game's build takes in, once the game would read it as
        /// its own.
        fn save_table(&self, file: &str, text: &str) -> Result<(), String> {
            if let Some(path) = self.farm_path(file) {
                last_harvest_game::check_table(file, text)?;
                std::fs::create_dir_all(path.parent().unwrap_or(&self.cards))
                    .map_err(|e| e.to_string())?;
                return std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()));
            }
            last_harvest_game::check_own_table(file, text)?;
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
            let path = self
                .maps()
                .join(format!("{id}{}", last_harvest_game::MAP_EXTENSION));
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))
        }
    }
}
