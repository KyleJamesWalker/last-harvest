//! Hand-made maps: opened from the list as `MAP_<ID>`, drawn from above on the canvas by the game's own map
//! drawing, and painted with ground, props, fences, the spawn and home.

use last_harvest_game::art::Art;
use last_harvest_game::{
    MapSource, PROP_MAX_HP, PropFields, PropLine, SCREEN_H, SCREEN_W, map_sky,
};

use super::*;

pub(super) const TILE: f32 = 16.0;

/// Files by name, or by their path in a pack.
type Files = Vec<(String, Vec<u8>)>;

/// What the picker offers: players' props as packed for the previews, then the game's own, each with its sprite
/// name, walk-through rows and a frame to show.
fn pickable() -> Vec<(String, usize, Option<Art>)> {
    let own = last_harvest_game::map_props().iter().map(|k| {
        (
            k.name.to_string(),
            k.open,
            last_harvest_game::art::ALL
                .iter()
                .find(|(a, _)| *a == k.name)
                .map(|(_, f)| f[0]),
        )
    });
    let players = last_harvest_game::named_props()
        .into_iter()
        .map(|p| (p.name, p.open, p.frames.first().copied()));
    players.chain(own).collect()
}

/// What a press on the map does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapTool {
    Paint,
    Prop,
    Move,
    Erase,
    Fence,
    Spawn,
    Home,
}

const MAP_TOOLS: [(MapTool, &str); 7] = [
    (MapTool::Paint, "Ground"),
    (MapTool::Prop, "Prop"),
    (MapTool::Move, "Move"),
    (MapTool::Erase, "Erase"),
    (MapTool::Fence, "Fence"),
    (MapTool::Spawn, "Spawn"),
    (MapTool::Home, "Home"),
];
const MAP_SIZE: [usize; 2] = [72, 54];
/// The prop picker: thumbnails across and rows shown, and where it starts.
const PICK_ACROSS: usize = 4;
const PICK_ROWS: usize = 4;
const PICK_TOP: f32 = 194.0;
const HINT_Y: f32 = 174.0;
const PICK_CELL: f32 = 57.0;
const SIZE_Y: f32 = 470.0;
/// The map page's farm row, under Randomize.
const FARM_Y: f32 = SIZE_Y + 112.0;
const SKY_Y: f32 = FARM_Y + 36.0;
/// The most zoom, in screen pixels to a map pixel.
const MAX_SCALE: f32 = 4.0;
/// Where a prop's hit points and cover show: the selected one's under Move, and an open prop's sprite's under
/// the palette, which keeps this many rows for them.
const TOUGH_Y: f32 = PICK_TOP + 30.0;
/// Where the selected prop's walk-through rows, frame and pace go under Move, a row apart.
const LINE_Y: f32 = TOUGH_Y + 100.0;
const LINE_ROW: f32 = 36.0;
pub(super) const PROP_PALETTE_ROWS: usize = 4;
/// A player's prop packed for the previews: its fields, how many pictures it packed before its 3D copies, how many
/// copies, and its detail.
pub(super) type MapProp = (PropFields, usize, usize, Detail);

/// The ground and farm the previews lay, and the players' props packed to stand on it.
#[derive(Default)]
pub(super) struct Land {
    /// Whether every prop is here, for a page that can place or name any, rather than only those the farm names.
    all: bool,
    /// The ground and farm the mod changes, then those of the farm the map page lays out with.
    pub(super) texts: [Option<String>; 4],
    /// Each prop's name and bytes, as kept.
    kept: Vec<(String, Vec<u8>)>,
    pub(super) frames: Vec<Frame>,
    pub(super) props: Vec<MapProp>,
    pub(super) tops: Vec<(usize, usize)>,
    pub(super) backs: Vec<(usize, usize)>,
    /// The page whose own pictures left the props no room.
    crowded: Option<String>,
}

impl Land {
    /// What `of` says of each prop, for each of its packed pictures.
    pub(super) fn by_place<T: Clone>(&self, of: impl Fn(&MapProp) -> T) -> Vec<T> {
        let each = |p: &MapProp| std::iter::repeat_n(of(p), (p.1 + p.2) * p.0.paint.copies());
        self.props.iter().flat_map(each).collect()
    }

    pub(super) fn alpha(&self) -> Vec<f32> {
        let mut out = Vec::new();
        for (f, n, copies, _) in &self.props {
            for _ in 0..f.paint.copies() {
                out.extend((0..n + copies).map(|i| {
                    if i < f.frames as usize {
                        last_harvest_game::alpha::of_frame(&f.alpha, i)
                    } else {
                        1.0
                    }
                }));
            }
        }
        out
    }
}

/// The place of each prop's frames among those packed for the previews, with its Top strip's, which is its last.
pub(super) fn tops_at(props: &[MapProp]) -> Vec<(usize, usize)> {
    let (mut at, mut out) = (0, Vec::new());
    for (f, n, copies, _) in props {
        for _ in 0..f.paint.copies() {
            if f.top > 0 {
                out.extend((0..f.frames as usize).map(|i| (at + i, at + n - 1)));
            }
            at += n + copies;
        }
    }
    out
}

/// The place of each prop's frames among those packed for the previews, with what each shows from behind, which are
/// before any Top strip.
pub(super) fn backs_at(props: &[MapProp]) -> Vec<(usize, usize)> {
    let (mut at, mut out) = (0, Vec::new());
    for (f, n, copies, _) in props {
        let frames = f.frames as usize;
        for _ in 0..f.paint.copies() {
            if f.back {
                let first = at + n - (f.top > 0) as usize - frames;
                out.extend((0..frames).map(|i| (at + i, first + i)));
            }
            at += n + copies;
        }
    }
    out
}

pub(super) const PROP_HP_Y: f32 = 440.0;
const PROP_OPEN_Y: f32 = 470.0;
const PROP_COVER_Y: f32 = 406.0;

pub(super) struct MapEdit {
    pub id: String,
    pub src: MapSource,
    tool: MapTool,
    ground: u8,
    prop: usize,
    picket: bool,
    pick_scroll: usize,
    /// The map pixel at the canvas's top-left, and screen pixels to a map pixel.
    cam: [f32; 2],
    scale: f32,
    stroke: bool,
    /// The last tile painted, which a shift-click draws a line from.
    last_tile: Option<[usize; 2]>,
    /// The prop being moved, by its place in the list, and the tile it was grabbed by, from its top-left.
    grab: Option<(usize, [usize; 2])>,
    /// The prop Move last picked up or that was last placed, by its place in the list, whose hit points and cover
    /// show.
    selected: Option<usize>,
    fence_from: Option<[usize; 2]>,
    pan_from: Option<[f32; 2]>,
    hover: Option<[usize; 2]>,
    undo: Vec<MapSource>,
    redo: Vec<MapSource>,
    /// The map as the press now held found it.
    pressed: Option<MapSource>,
    pub dirty: bool,
    /// The map's text as last loaded or saved.
    saved: String,
    /// The previews need the map built again.
    pub changed: bool,
    /// The tile the previews look at.
    pub focus: [usize; 2],
    pub(super) problem: Option<String>,
    /// Which farms paint the codes the ground in use lacks, for a map that plays.
    painters: Option<String>,
    /// Each farm kept here that has its own ground, with that ground's text, and all of them at once, read when a map
    /// first needs it.
    farms: Vec<(String, String)>,
    every_ground: Option<last_harvest_game::EveryGround>,
    /// How many farms Randomize has laid out, so each press gives a new one.
    rolls: u64,
}

impl MapEdit {
    fn new(id: &str, src: MapSource, farms: Vec<(String, String)>) -> Self {
        let focus = src.spawn;
        let mut m = Self {
            id: id.into(),
            saved: src.to_text(),
            src,
            tool: MapTool::Paint,
            ground: b'g',
            prop: 0,
            picket: false,
            pick_scroll: 0,
            cam: [0.0; 2],
            scale: 1.0,
            stroke: false,
            last_tile: None,
            grab: None,
            selected: None,
            fence_from: None,
            pan_from: None,
            hover: None,
            undo: Vec::new(),
            redo: Vec::new(),
            pressed: None,
            dirty: false,
            changed: true,
            focus,
            problem: None,
            painters: None,
            farms,
            every_ground: None,
            rolls: 0,
        };
        m.fit();
        m.check();
        m
    }

    /// Zooms out to the whole map, centred on the canvas.
    fn fit(&mut self) {
        let [w, h] = self.src.size.map(|v| v as f32 * TILE);
        self.scale = (CANVAS.w / w).min(CANVAS.h / h);
        self.cam = [
            (w - CANVAS.w / self.scale) / 2.0,
            (h - CANVAS.h / self.scale) / 2.0,
        ];
    }

    /// The tile under a point on the pane, if it's on the map.
    fn tile_at(&self, p: [f32; 2]) -> Option<[usize; 2]> {
        let x = (p[0] - CANVAS.x) / self.scale + self.cam[0];
        let y = (p[1] - CANVAS.y) / self.scale + self.cam[1];
        let [w, h] = self.src.size;
        (x >= 0.0 && y >= 0.0 && (x / TILE) < w as f32 && (y / TILE) < h as f32)
            .then(|| [(x / TILE) as usize, (y / TILE) as usize])
    }

    /// Where a tile's top-left lands on the pane.
    pub(super) fn screen(&self, [x, y]: [usize; 2]) -> [f32; 2] {
        [
            CANVAS.x + (x as f32 * TILE - self.cam[0]) * self.scale,
            CANVAS.y + (y as f32 * TILE - self.cam[1]) * self.scale,
        ]
    }

    fn remember(&mut self) {
        self.undo_to(self.src.clone());
    }

    fn undo_to(&mut self, was: MapSource) {
        self.undo.push(was);
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn edited(&mut self) {
        self.dirty = self.src.to_text() != self.saved;
        self.changed = true;
        self.check();
    }

    pub(super) fn unkept(&mut self) {
        self.saved.clear();
        self.dirty = true;
    }

    /// What would keep the game from loading the map as it stands. Like the game, it takes the ground of any farm.
    fn check(&mut self) {
        let file = format!("{}{}", self.id, last_harvest_game::MAP_EXTENSION);
        let check = || last_harvest_game::check_map(&file, self.src.to_text());
        let ground = last_harvest_game::map_ground();
        let mut missing: Vec<u8> = Vec::new();
        for c in &self.src.ground {
            if !missing.contains(c) && !ground.iter().any(|(code, _)| code == c) {
                missing.push(*c);
            }
        }
        let checked = if missing.is_empty() || self.farms.is_empty() {
            check()
        } else {
            let all = *self.every_ground.get_or_insert_with(|| {
                let texts: Vec<String> = self.farms.iter().map(|(_, t)| t.clone()).collect();
                last_harvest_game::EveryGround::read(&texts)
            });
            last_harvest_game::with_ground(all, check)
        };
        self.problem = checked
            .err()
            .map(|e| e.trim_start_matches(&format!("{file}: ")).to_string());
        self.painters = (self.problem.is_none() && !missing.is_empty())
            .then(|| self.painters_of(&missing, ground.first().map_or("", |(_, name)| name)));
    }

    /// Which farms paint `codes`, which show as `else_shown` on any other.
    fn painters_of(&self, codes: &[u8], else_shown: &str) -> String {
        let mut ids: Vec<&str> = Vec::new();
        for code in codes {
            let has = |text: &str| {
                let t = crate::table::Table::new("ground.txt", text);
                t.sections().iter().any(|s| s.as_bytes() == [*code])
            };
            let first = self.farms.iter().find(|(_, text)| has(text));
            if let Some((id, _)) = first.filter(|(id, _)| !ids.contains(&id.as_str())) {
                ids.push(id);
            }
        }
        let some = |all: Vec<String>, most: usize| match all.len().checked_sub(most) {
            None | Some(0) => all.join(", "),
            Some(more) => format!("{} and {more} more", all[..most].join(", ")),
        };
        let (farms, have) = match ids.len() {
            1 => ("farm", "has"),
            _ => ("farms", "have"),
        };
        let shows = if codes.len() == 1 { "it's" } else { "they're" };
        format!(
            "Only the {farms} {} {have} ground {}: on any other, as here, {shows} {else_shown}",
            some(ids.iter().map(|id| id.to_string()).collect(), 2),
            some(codes.iter().map(|&c| (c as char).to_string()).collect(), 5),
        )
    }

    /// Paints the tile, and for a road the tiles either side of it across the road, so a stroke lays all three lanes.
    fn paint(&mut self, [x, y]: [usize; 2]) {
        let [w, h] = self.src.size;
        let across: &[[i32; 2]] = match self.ground {
            b'v' => &[[-1, 0], [0, 0], [1, 0]],
            b'h' => &[[0, -1], [0, 0], [0, 1]],
            _ => &[[0, 0]],
        };
        let mut changed = false;
        for [dx, dy] in across {
            let (tx, ty) = (x as i32 + dx, y as i32 + dy);
            if (0..w as i32).contains(&tx) && (0..h as i32).contains(&ty) {
                let i = ty as usize * w + tx as usize;
                changed |= self.src.ground[i] != self.ground;
                self.src.ground[i] = self.ground;
            }
        }
        self.last_tile = Some([x, y]);
        if changed {
            self.edited();
        }
    }

    /// Paints every tile on the straight line from `a` to `b`.
    fn paint_line(&mut self, a: [usize; 2], b: [usize; 2]) {
        let (dx, dy) = (b[0] as i32 - a[0] as i32, b[1] as i32 - a[1] as i32);
        let steps = dx.abs().max(dy.abs()).max(1);
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let at = [
                (a[0] as f32 + dx as f32 * t).round() as usize,
                (a[1] as f32 + dy as f32 * t).round() as usize,
            ];
            self.paint(at);
        }
    }

    /// The last prop covering the tile, by its place in the list.
    fn prop_at(&self, [x, y]: [usize; 2]) -> Option<usize> {
        self.src.props.iter().rposition(|(_, p)| {
            let [px, py, pw, ph] = p.rect();
            (px..px + pw).contains(&x) && (py..py + ph).contains(&y)
        })
    }

    /// Moves a prop so its top-left sits on `to`.
    fn move_prop(&mut self, i: usize, to: [usize; 2]) {
        let Some((_, p)) = self.src.props.get_mut(i) else {
            return;
        };
        let at = match p {
            PropLine::Sprite { at, .. } => at,
            PropLine::Fence { rect, .. } => {
                let [x, y, ..] = rect;
                if [*x, *y] != to {
                    (rect[0], rect[1]) = (to[0], to[1]);
                    self.edited();
                }
                return;
            }
        };
        if *at != to {
            *at = to;
            self.edited();
        }
    }

    /// Takes off the last prop covering the tile; true if one was there.
    fn erase(&mut self, at: [usize; 2]) -> bool {
        self.prop_at(at).map(|i| self.src.props.remove(i)).is_some()
    }

    /// The selected prop's line, if it's still there.
    fn selected_line(&self) -> Option<&PropLine> {
        self.selected
            .and_then(|i| self.src.props.get(i))
            .map(|(_, p)| p)
    }

    /// Changes the selected prop's line, as one step to undo.
    fn retough(&mut self, change: impl FnOnce(&mut PropLine)) {
        let Some(i) = self.selected.filter(|&i| i < self.src.props.len()) else {
            return;
        };
        self.remember();
        change(&mut self.src.props[i].1);
        self.edited();
    }

    fn fence_rect(&self, to: [usize; 2]) -> Option<[usize; 4]> {
        let from = self.fence_from?;
        let (x0, x1) = (from[0].min(to[0]), from[0].max(to[0]));
        let (y0, y1) = (from[1].min(to[1]), from[1].max(to[1]));
        Some([x0, y0, x1 - x0 + 1, y1 - y0 + 1])
    }
}

impl Editor {
    pub(super) fn is_prop(&self) -> bool {
        crate::store::props::id(&self.sprite.name).is_some()
    }

    /// The open prop's text, read.
    pub(super) fn open_prop_fields(&self) -> Option<PropFields> {
        self.sprite
            .card
            .as_deref()
            .filter(|_| self.is_prop())
            .and_then(|t| last_harvest_game::prop_fields(t).ok())
    }

    /// Changes the open prop's text, its frame count kept to its frames so a broken frame always has one.
    pub(super) fn edit_prop(&mut self, change: impl FnOnce(&mut PropFields)) {
        let Some(mut f) = self.open_prop_fields() else {
            return;
        };
        change(&mut f);
        f.frames = (self.sprite.frames.len() as u32).clamp(1, last_harvest_game::PROP_MAX_FRAMES);
        f.broken &= f.frames > 1;
        self.sprite.card = Some(last_harvest_game::prop_text(&f));
        self.dirty = true;
        self.changed = true;
    }

    /// An open prop's Cover, Broken frame and hit point buttons, under the palette.
    pub(super) fn prop_buttons(
        &self,
        push: &mut impl FnMut(f32, f32, f32, f32, Action, &str, bool),
    ) {
        let Some(f) = self.open_prop_fields() else {
            return;
        };
        push(
            SIDE_X,
            PROP_COVER_Y,
            114.0,
            30.0,
            Action::Cover,
            "Cover",
            f.cover,
        );
        push(
            SIDE_X + 118.0,
            PROP_COVER_Y,
            114.0,
            30.0,
            Action::Broken,
            "Broken frame",
            f.broken,
        );
        push(
            SIDE_X + 130.0,
            PROP_HP_Y,
            46.0,
            30.0,
            Action::Hp(-1),
            "-",
            false,
        );
        push(
            SIDE_X + 182.0,
            PROP_HP_Y,
            46.0,
            30.0,
            Action::Hp(1),
            "+",
            false,
        );
        let blocks = match (f.blocks, f.open) {
            (Some(b), _) => format!("Blocks {}", last_harvest_game::prop_blocks_text(b)),
            (None, 0) => "Blocks every row".into(),
            (None, 1) => "Top row open".into(),
            (None, n) => format!("Top {n} rows open"),
        };
        push(
            SIDE_X,
            PROP_OPEN_Y,
            126.0,
            30.0,
            Action::Ask(Ask::Blocks),
            &blocks,
            f.blocks.is_some(),
        );
        push(
            SIDE_X + 130.0,
            PROP_OPEN_Y,
            46.0,
            30.0,
            Action::Open(-1),
            "-",
            false,
        );
        push(
            SIDE_X + 182.0,
            PROP_OPEN_Y,
            46.0,
            30.0,
            Action::Open(1),
            "+",
            false,
        );
    }

    /// Finds the land the open page's previews lay, keeping the last one while the store holds the same.
    pub(super) fn find_land(&mut self) {
        let all = self.shows_props();
        let crowded = self.land.crowded.as_ref();
        if !self.land_stale.take()
            && self.land.all == all
            && crowded.is_none_or(|page| *page == self.sprite.name)
        {
            return;
        }
        let farm = |ground| {
            let file = last_harvest_game::farm_file(self.map_farm.as_ref()?, ground);
            self.changed_table(&file)
        };
        let texts = [
            self.changed_table("ground.txt"),
            self.changed_table("farm.txt"),
            farm(true),
            farm(false),
        ];
        let named: std::collections::HashSet<&str> = texts
            .iter()
            .flatten()
            .flat_map(|t| t.lines())
            .flat_map(|l| l.split('#').next().unwrap_or("").split_whitespace())
            .filter(|w| w.starts_with(last_harvest_game::PROP_PREFIX))
            .collect();
        let kept: Vec<(String, Vec<u8>)> = self
            .names
            .iter()
            .filter(|(n, _)| all || named.contains(n.as_str()))
            .filter_map(|(n, _)| {
                let id = crate::store::props::id(n)?;
                Some((n.clone(), self.store.prop_bytes(&id)?))
            })
            .collect();
        let was = &self.land;
        if was.crowded.is_none() && (was.all, &was.texts, &was.kept) == (all, &texts, &kept) {
            return;
        }
        let (frames, props) = self.prop_surfaces(&kept);
        self.land = Rc::new(Land {
            all,
            texts,
            kept,
            tops: tops_at(&props),
            backs: backs_at(&props),
            frames,
            props,
            crowded: None,
        });
    }

    /// Leaves the props out of the open page's previews, as its own pictures take the room.
    pub fn crowd_out_props(&mut self) {
        self.land = Rc::new(Land {
            all: self.land.all,
            texts: self.land.texts.clone(),
            crowded: Some(self.sprite.name.clone()),
            ..Default::default()
        });
    }

    /// The players' props `kept`, to pack for the previews: their frames, then the footprint, roof and views of one that
    /// stands by them, as `PropFields::stand_by` takes them, its backs and its Top strip, then the frames again without
    /// the colors it clears in 3D, in turn and all again for each coat, and each one's fields, how many it packed before
    /// those copies, how many copies, and its detail.
    fn prop_surfaces(&self, kept: &[(String, Vec<u8>)]) -> (Vec<Frame>, Vec<MapProp>) {
        let (mut frames, mut props) = (Vec::new(), Vec::new());
        for (name, _) in kept {
            let Some(s) = self.store.load(name) else {
                continue;
            };
            let Some(mut f) = s
                .card
                .as_deref()
                .and_then(|t| last_harvest_game::prop_fields(t).ok())
            else {
                continue;
            };
            f.frames = s.frames.len() as u32;
            let views = s.views.filter(|_| f.by_views.is_some());
            let has = |on: bool, fr: Option<Frame>| fr.filter(|_| views.is_some() && on);
            let (footprint, roof, north, west) = (
                has(f.footprint, s.footprint),
                has(f.roof, s.roof),
                has(f.north, s.north),
                has(f.west, s.west),
            );
            (f.footprint, f.roof, f.north, f.west) = (
                footprint.is_some(),
                roof.is_some(),
                north.is_some(),
                west.is_some(),
            );
            let before: Vec<Frame> = footprint.into_iter().chain(roof).collect();
            let after: Vec<Frame> = north.into_iter().chain(west).collect();
            let views: Vec<Frame> = views.into_iter().flatten().collect();
            let strip = s.top.filter(|_| f.top > 0);
            f.top = strip.as_ref().map_or(0, |t| t.h as u32);
            let cleared = |fr: &Frame| Frame {
                px: fr
                    .px
                    .iter()
                    .map(|p| {
                        if p[3] > 0 && f.clear.contains(&[p[0], p[1], p[2]]) {
                            CLEAR
                        } else {
                            *p
                        }
                    })
                    .collect(),
                ..fr.clone()
            };
            f.back = s.backs.iter().any(Option::is_some);
            let seen = |(k, front): (usize, &Frame)| match s.backs.get(k) {
                Some(Some(back)) => back.seen_behind(&cleared(front)),
                _ => cleared(front).mirrored(),
            };
            let backs: Vec<Frame> = if f.back {
                s.frames.iter().enumerate().map(seen).collect()
            } else {
                Vec::new()
            };
            let packed = s.frames.len()
                + before.len()
                + views.len()
                + after.len()
                + backs.len()
                + strip.iter().len();
            let copies: Vec<Frame> = if f.clear.is_empty() {
                Vec::new()
            } else {
                s.frames.iter().map(cleared).collect()
            };
            let group: Vec<Frame> = s
                .frames
                .iter()
                .chain(&before)
                .chain(&views)
                .chain(&after)
                .chain(&backs)
                .chain(&strip)
                .chain(&copies)
                .cloned()
                .collect();
            let paint = &f.paint;
            frames.extend(
                (0..paint.copies()).flat_map(|k| group.iter().map(move |fr| fr.in_coat(paint, k))),
            );
            props.push((f, packed, copies.len(), s.detail));
        }
        (frames, props)
    }

    /// Tells the game which packed arts are which player's prop, so maps place them by name, and checks the open
    /// map again now they can; none of it while the land is the one the game has. Returns each art with the copy the 3D
    /// view stands up in its place.
    pub(super) fn register_props(&mut self) -> Vec<(Art, Art)> {
        let mut at = 0;
        let (mut named, mut solids) = (Vec::new(), Vec::new());
        for (f, n, copies, _) in &self.land.props {
            let Some(all) = self.prop_arts.get(at..at + (n + copies) * f.paint.copies()) else {
                break;
            };
            let coats = all
                .chunks(n + copies)
                .map(|arts| {
                    let (arts, cleared) = arts.split_at(*n);
                    solids.extend(arts.iter().copied().zip(cleared.iter().copied()));
                    let (mut f, frames) = (f.clone(), (f.frames as usize).min(*n));
                    f.stand_by(&arts[frames..]);
                    (arts[..frames].to_vec(), f.stand)
                })
                .collect();
            named.push((f.clone(), coats));
            at += all.len();
        }
        let shows = self.shows_props();
        if !shows && Rc::ptr_eq(&self.land, &self.laid) {
            return solids;
        }
        last_harvest_game::set_props(named);
        // A crop or a farm of players' props stands only once they are set.
        self.install_land();
        if shows {
            self.check_map();
        }
        solids
    }

    /// The open map's file, every player's prop it places or its ground and farm name, its sky, and the mod's own
    /// `ground.txt`, as saved, for Export; None with a word why.
    pub fn export_map(&mut self) -> Option<(String, Files)> {
        let m = self.map.as_ref()?;
        if m.dirty {
            self.say("Save the map first: Export gives the saved copy");
            return None;
        }
        let id = m.id.clone();
        let text = self.store.read_map(&id)?;
        let ext = last_harvest_game::MAP_EXTENSION;
        let mut files = vec![(
            format!("{}{id}{ext}", last_harvest_pack::MAPS),
            text.into_bytes(),
        )];
        let ground = self
            .store
            .read_table("ground.txt")
            .filter(|t| last_harvest_game::built_in_table("ground.txt") != Some(t.as_str()));
        let mut placed: Vec<String> = m
            .src
            .props
            .iter()
            .filter_map(|(_, p)| {
                if let PropLine::Sprite { name, .. } = p {
                    Some(name.clone())
                } else {
                    None
                }
            })
            .chain(m.src.sky.clone())
            .collect();
        if let Some(t) = &ground {
            let table = crate::table::Table::new("ground.txt", t);
            let used =
                |code: &String| code.len() == 1 && m.src.ground.contains(&code.as_bytes()[0]);
            let crops = table.sections().into_iter().filter(used).flat_map(|code| {
                table
                    .entries(&code)
                    .into_iter()
                    .filter(|e| super::tables::sprites_in("ground.txt", &e.key) > 0)
            });
            placed.extend(crops.flat_map(|e| {
                e.value
                    .split_whitespace()
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            }));
        }
        let farm: Files = self
            .map_farm
            .iter()
            .flat_map(|id| {
                [
                    last_harvest_game::farm_file(id, false),
                    last_harvest_game::farm_file(id, true),
                ]
            })
            .filter_map(|f| Some((f.clone(), self.store.read_table(&f)?.into_bytes())))
            .collect();
        for (_, text) in &farm {
            let text = String::from_utf8_lossy(text);
            let words = text
                .lines()
                .flat_map(|l| l.split('#').next().unwrap_or("").split_whitespace());
            placed.extend(
                words
                    .filter(|w| w.starts_with(last_harvest_game::PROP_PREFIX))
                    .map(str::to_string),
            );
        }
        let mut missing = Vec::new();
        for name in &placed {
            let Some(pid) = crate::store::props::id(name) else {
                continue;
            };
            let file = format!(
                "{}{pid}{}",
                last_harvest_pack::PROPS,
                last_harvest_pack::prop::EXTENSION
            );
            if files.iter().any(|(f, _)| *f == file) {
                continue;
            }
            match self.store.prop_bytes(&pid) {
                Some(bytes) => files.push((file, bytes)),
                None => missing.push(name.clone()),
            }
        }
        let props = files.len() - 1;
        let with = if props == 0 {
            String::new()
        } else {
            format!(" with {props} prop{}", if props == 1 { "" } else { "s" })
        };
        let with = if ground.is_some() {
            format!(
                "{with}{} its ground.txt",
                if props == 0 { " with" } else { " and" }
            )
        } else {
            with
        };
        files.extend(self.table_to_pack("ground.txt"));
        let with = if farm.is_empty() {
            with
        } else {
            format!(
                "{with}{} the farm {}",
                if with.is_empty() { " with" } else { " and" },
                self.map_farm.as_deref().unwrap_or_default()
            )
        };
        files.extend(farm);
        let note = if missing.is_empty() {
            String::new()
        } else {
            format!("; not kept here: {}", missing.join(", "))
        };
        self.say(format!(
            "Exported {id}{with} as {id}.pak: put it in the game's data/mods{note}"
        ));
        Some((format!("{id}.pak"), files))
    }

    /// The open prop's file and PNG as saved, for Export; None with a word why.
    pub fn export_prop(&mut self) -> Option<(String, Vec<u8>)> {
        let id = crate::store::props::id(&self.sprite.name)?;
        if self.unsaved() {
            self.say("Save the prop first: Export gives the saved copy");
            return None;
        }
        let bytes = self.store.prop_bytes(&id)?;
        let file = format!("{id}{}", last_harvest_pack::prop::EXTENSION);
        self.say(format!("Exported {file}"));
        Some((file, bytes))
    }

    /// Every saved map and player's prop by its path in a pack, for Export all.
    pub fn all_maps_and_props(&self) -> Files {
        let maps = self.store.map_ids().into_iter().filter_map(|id| {
            let text = self.store.read_map(&id)?;
            Some((
                format!(
                    "{}{id}{}",
                    last_harvest_pack::MAPS,
                    last_harvest_game::MAP_EXTENSION
                ),
                text.into_bytes(),
            ))
        });
        let props = self
            .names
            .iter()
            .filter_map(|(n, _)| crate::store::props::id(n))
            .filter_map(|id| {
                let bytes = self.store.prop_bytes(&id)?;
                Some((
                    format!(
                        "{}{id}{}",
                        last_harvest_pack::PROPS,
                        last_harvest_pack::prop::EXTENSION
                    ),
                    bytes,
                ))
            });
        // A data file goes along only where the mod changed it, so the game's own carries on elsewhere.
        let tables = self.table_files().into_iter();
        let tables = tables.filter_map(|file| self.table_to_pack(&file));
        maps.chain(props)
            .chain(tables)
            .chain(self.store.sprite_files())
            .collect()
    }

    /// Takes in props by file name; returns the first.
    pub(super) fn import_props(&mut self, props: &Files, took: &mut Took) -> Option<String> {
        let mut first = None;
        for (file, bytes) in props {
            let read = last_harvest_pack::prop::read(file, bytes)
                .and_then(|p| last_harvest_game::prop_fields(&p.text));
            let id = read.map(|f| f.id);
            let kept = |id: &String| self.store.prop_bytes(id).is_some();
            let existed = id.as_ref().is_ok_and(kept);
            match id.and_then(|id| self.store.put_prop(&id, bytes).map(|()| id)) {
                Ok(id) => {
                    let name = crate::store::props::name(&id);
                    took.one(["prop", "props"], name.clone());
                    if existed {
                        took.replaced.push(name.clone());
                    }
                    first.get_or_insert(name);
                }
                Err(e) => took.left(file, &e),
            }
        }
        first
    }

    /// Takes in maps by file name, as written, which may paint the ground of any farm kept here; returns the first.
    pub(super) fn import_maps(&mut self, maps: &Files, took: &mut Took) -> Option<String> {
        let mut first = None;
        for (file, bytes) in maps {
            let id = file
                .strip_suffix(last_harvest_game::MAP_EXTENSION)
                .unwrap_or(file);
            let kept = std::str::from_utf8(bytes)
                .map_err(|_| "not text".to_string())
                .and_then(|text| {
                    if !last_harvest_game::valid_map_id(id) {
                        return Err("a map's file name is lowercase letters, digits and _".into());
                    }
                    self.parse_map(text)?;
                    let existed = self.store.read_map(id).is_some();
                    self.store.save_map(id, text).map(|()| existed)
                });
            match kept {
                Ok(existed) => {
                    let name = format!("{}{}", sprite::MAP_PREFIX, id.to_ascii_uppercase());
                    took.one(["map", "maps"], name.clone());
                    if existed {
                        took.replaced.push(name.clone());
                    }
                    first.get_or_insert(name);
                }
                Err(e) => took.left(file, &e),
            }
        }
        first
    }

    /// Reads a map that paints the game's ground or any farm's kept here.
    fn parse_map(&self, text: &str) -> Result<MapSource, String> {
        MapSource::parse(text).or_else(|e| {
            let grounds: Vec<String> = self.farm_grounds().into_iter().map(|(_, t)| t).collect();
            let all = last_harvest_game::EveryGround::read(&grounds);
            last_harvest_game::with_ground(all, || MapSource::parse(text)).map_err(|_| e)
        })
    }

    /// Each farm kept here that has its own ground, with that ground's text.
    pub(super) fn farm_grounds(&self) -> Vec<(String, String)> {
        let ground = |id: String| {
            let text = self
                .store
                .read_table(&last_harvest_game::farm_file(&id, true))?;
            Some((id, text))
        };
        self.store
            .farm_ids()
            .into_iter()
            .filter_map(ground)
            .collect()
    }

    /// Paints with the farm whose ground the map `text` needs, where the farm in use doesn't have it.
    fn pick_map_farm(&mut self, text: &str) {
        if MapSource::parse(text).is_ok() {
            return;
        }
        let was = self.map_farm.clone();
        for (id, _) in self.farm_grounds() {
            self.map_farm = Some(id);
            self.use_map_farm();
            if MapSource::parse(text).is_ok() {
                return;
            }
        }
        self.map_farm = was;
        self.use_map_farm();
    }

    pub(super) fn map_id_of(name: &str) -> Option<String> {
        let id = name.strip_prefix(sprite::MAP_PREFIX)?.to_ascii_lowercase();
        last_harvest_game::valid_map_id(&id).then_some(id)
    }

    /// Every name for the list: the store's sprites, then its maps.
    pub(super) fn all_names(&self) -> Vec<(String, bool)> {
        self.land_stale.set(true);
        let mut names = self.store.names();
        names.extend(self.store.map_ids().into_iter().map(|id| {
            (
                format!("{}{}", sprite::MAP_PREFIX, id.to_ascii_uppercase()),
                true,
            )
        }));
        names.extend(self.data_names());
        names.extend(self.sound_names());
        self.group(&mut names);
        names
    }

    /// Puts the names that list under one heading together, the game's own first. A prop's is by the data file that draws
    /// it.
    pub(super) fn group(&self, names: &mut [(String, bool)]) {
        let mut homes = std::collections::HashMap::new();
        for (file, home) in sprite::PROP_USES {
            let texts = [self.store.read_table(file), self.store.store_table(file)];
            for line in texts.iter().flatten().flat_map(|t| t.lines()) {
                let words = line.split('#').next().unwrap_or("").split_whitespace();
                for w in words.filter(|w| w.starts_with(last_harvest_game::PROP_PREFIX)) {
                    homes.entry(w.to_string()).or_insert(home);
                }
            }
        }
        *self.prop_homes.borrow_mut() = homes;
        let mut order: Vec<&str> = Vec::new();
        for (n, _) in names.iter() {
            let home = self.section(n);
            if !order.contains(&home) {
                order.push(home);
            }
        }
        names.sort_by_cached_key(|(n, _)| order.iter().position(|h| *h == self.section(n)));
    }

    /// The heading `name` lists under.
    pub(super) fn section(&self, name: &str) -> &'static str {
        let home = self.prop_homes.borrow().get(name).copied();
        home.unwrap_or_else(|| sprite::section(name))
    }

    /// `name` as the editor shows it: a prop without its prefix, unless one of the game's sprites has that name.
    pub(super) fn shown_name<'a>(&self, name: &'a str) -> &'a str {
        name.strip_prefix(last_harvest_game::PROP_PREFIX)
            .filter(|n| !self.names.iter().any(|(m, _)| m == n))
            .unwrap_or(name)
    }

    /// Opens a map from the store; true if `name` is one.
    pub(super) fn open_map(&mut self, name: &str) -> bool {
        let Some(id) = Self::map_id_of(name) else {
            return false;
        };
        let Some(text) = self.store.read_map(&id) else {
            return false;
        };
        self.pick_map_farm(&text);
        match self.parse_map(&text) {
            Ok(src) => self.start_map(name, &id, src),
            Err(e) => self.say(format!("{name} can't be opened: {e}")),
        }
        true
    }

    fn start_map(&mut self, name: &str, id: &str, src: MapSource) {
        self.map = Some(MapEdit::new(id, src, self.farm_grounds()));
        (self.data, self.data_link) = (None, None);
        self.leave_sound();
        self.sprite = Sprite {
            detail: Detail::PLAIN,
            alpha: Vec::new(),
            style: Default::default(),
            worn: Vec::new(),
            name: name.into(),
            frames: vec![Frame::blank(32, 32)],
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
        self.frame = 0;
        self.view = None;
        self.stats = false;
        self.selection = None;
        self.undo.clear();
        self.redo.clear();
        self.dirty = false;
        self.stand_touched = false;
        self.changed = true;
    }

    /// Makes a new map of dirt for `name` and saves it, so it lists.
    pub(super) fn make_map(&mut self, name: &str) {
        let Some(id) = Self::map_id_of(name) else {
            return self.say(format!(
                "A map's name is MAP_ then up to {} letters, digits and _",
                last_harvest_game::PLAYER_ID_MAX
            ));
        };
        if self.store.read_map(&id).is_some() {
            return self.say(format!("{name} already exists"));
        }
        if self.holds_new(Ask::New, name) {
            return;
        }
        let title: String = id
            .split('_')
            .filter(|w| !w.is_empty())
            .map(|w| w[..1].to_ascii_uppercase() + &w[1..])
            .collect::<Vec<_>>()
            .join(" ");
        let src = MapSource::new(&title, MAP_SIZE);
        if let Err(e) = self.store.save_map(&id, &src.to_text()) {
            return self.say(format!("Couldn't make {name}: {e}"));
        }
        self.ask = None;
        self.names = self.all_names();
        self.start_map(name, &id, src);
        self.reveal();
        self.say(format!(
            "Made {name}: paint ground, place props, and set the spawn and home"
        ));
    }

    pub(super) fn save_map(&mut self) {
        let Some(m) = &mut self.map else { return };
        let text = m.src.to_text();
        match self.store.save_map(&m.id, &text) {
            Ok(()) => {
                (m.saved, m.dirty) = (text, false);
                let note = match &m.problem {
                    Some(p) => format!(
                        "Saved {}, but the game will leave it out: {p}",
                        self.sprite.name
                    ),
                    None if self.modding => {
                        format!("Saved {}. Export all to play it.", self.sprite.name)
                    }
                    None => format!("Saved {}. Restart the game to play it.", self.sprite.name),
                };
                self.say(note);
            }
            Err(e) => self.say(format!("Save failed: {e}")),
        }
    }

    /// The map's view for the canvas: the map pixel at the pane's top-left and the scale, for drawing it there.
    pub fn map_view(&self) -> Option<([f32; 2], f32)> {
        let m = self.map.as_ref().filter(|_| !self.picturing())?;
        Some((
            [m.cam[0] - CANVAS.x / m.scale, m.cam[1] - CANVAS.y / m.scale],
            m.scale,
        ))
    }

    pub fn open_map_id(&self) -> Option<String> {
        self.map.as_ref()?;
        Self::map_id_of(&self.sprite.name)
    }

    /// The open map, for the previews to build.
    pub fn map_source(&self) -> Option<&MapSource> {
        self.map.as_ref().map(|m| &m.src)
    }

    /// Whether the previews need the map built again since last asked, and the tile they look at.
    pub fn take_map_change(&mut self) -> Option<[usize; 2]> {
        if self.picturing() {
            return None;
        }
        let m = self.map.as_mut()?;
        let changed = std::mem::take(&mut m.changed);
        changed.then_some(m.focus)
    }

    /// Whether the previews show the open map.
    pub fn shows_map(&self) -> bool {
        self.map.is_some() && !self.picturing()
    }

    /// Has the previews build the open map again.
    pub(super) fn redraw_map(&mut self) {
        if let Some(m) = &mut self.map {
            m.changed = true;
        }
    }

    pub fn map_focus(&self) -> Option<[usize; 2]> {
        self.map.as_ref().map(|m| m.focus)
    }

    pub(super) fn map_buttons(
        &self,
        m: &MapEdit,
        push: &mut impl FnMut(f32, f32, f32, f32, Action, &str, bool),
    ) {
        for (i, (a, l)) in [
            (Action::Ask(Ask::New), "New"),
            (Action::Revert, "Revert"),
            (Action::Save, "Save"),
        ]
        .into_iter()
        .enumerate()
        {
            push(
                614.0 + i as f32 * 102.0,
                8.0,
                94.0,
                34.0,
                a,
                l,
                a == Action::Save && m.dirty,
            );
        }
        if !self.modding {
            push(
                512.0,
                8.0,
                94.0,
                34.0,
                Action::Delete,
                "Delete",
                self.delete_armed > 0.0,
            );
        }
        for (i, (t, l)) in MAP_TOOLS.into_iter().enumerate() {
            push(
                SIDE_X + (i % 3) as f32 * 79.0,
                52.0 + (i / 3) as f32 * 38.0,
                74.0,
                32.0,
                Action::MapTool(t),
                l,
                m.tool == t,
            );
        }
        match m.tool {
            MapTool::Paint => {
                for (i, (code, l)) in last_harvest_game::map_ground().into_iter().enumerate() {
                    push(
                        SIDE_X + (i % 3) as f32 * 79.0,
                        PICK_TOP + (i / 3) as f32 * 34.0,
                        74.0,
                        30.0,
                        Action::Ground(code),
                        &l,
                        m.ground == code,
                    );
                }
            }
            MapTool::Prop => {
                let count = pickable().len();
                for k in 0..PICK_ACROSS * PICK_ROWS {
                    let i = m.pick_scroll * PICK_ACROSS + k;
                    if i < count {
                        let (x, y) = (
                            SIDE_X + (k % PICK_ACROSS) as f32 * PICK_CELL,
                            PICK_TOP + (k / PICK_ACROSS) as f32 * PICK_CELL,
                        );
                        push(
                            x,
                            y,
                            PICK_CELL - 4.0,
                            PICK_CELL - 4.0,
                            Action::PickProp(i),
                            "",
                            m.prop == i,
                        );
                    }
                }
                if count > PICK_ACROSS * PICK_ROWS {
                    let y = PICK_TOP + PICK_ROWS as f32 * PICK_CELL + 2.0;
                    push(SIDE_X, y, 114.0, 30.0, Action::PickPage(-1), "<", false);
                    push(
                        SIDE_X + 118.0,
                        y,
                        114.0,
                        30.0,
                        Action::PickPage(1),
                        ">",
                        false,
                    );
                }
            }
            MapTool::Fence => {
                push(
                    SIDE_X,
                    PICK_TOP,
                    114.0,
                    30.0,
                    Action::Picket(false),
                    "Rail",
                    !m.picket,
                );
                push(
                    SIDE_X + 118.0,
                    PICK_TOP,
                    114.0,
                    30.0,
                    Action::Picket(true),
                    "Picket",
                    m.picket,
                );
            }
            MapTool::Move => {
                if let Some(p) = m.selected_line() {
                    let (_, cover) = p.hp_and_cover();
                    push(
                        SIDE_X + 130.0,
                        TOUGH_Y,
                        46.0,
                        30.0,
                        Action::Hp(-1),
                        "-",
                        false,
                    );
                    push(
                        SIDE_X + 182.0,
                        TOUGH_Y,
                        46.0,
                        30.0,
                        Action::Hp(1),
                        "+",
                        false,
                    );
                    push(
                        SIDE_X,
                        TOUGH_Y + 36.0,
                        114.0,
                        30.0,
                        Action::Cover,
                        "Cover",
                        cover,
                    );
                    push(
                        SIDE_X + 118.0,
                        TOUGH_Y + 36.0,
                        114.0,
                        30.0,
                        Action::PropDefaults,
                        "Defaults",
                        false,
                    );
                    if matches!(p, PropLine::Sprite { .. }) {
                        for (i, (minus, plus)) in [
                            (Action::Open(-1), Action::Open(1)),
                            (Action::LineFrame(-1), Action::LineFrame(1)),
                            (Action::LineFps(-1), Action::LineFps(1)),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let y = LINE_Y + i as f32 * LINE_ROW;
                            push(SIDE_X + 130.0, y, 46.0, 30.0, minus, "-", false);
                            push(SIDE_X + 182.0, y, 46.0, 30.0, plus, "+", false);
                        }
                    }
                }
            }
            _ => {}
        }
        push(
            SIDE_X + 130.0,
            SIZE_Y,
            46.0,
            30.0,
            Action::MapSize(-4, 0),
            "-",
            false,
        );
        push(
            SIDE_X + 182.0,
            SIZE_Y,
            46.0,
            30.0,
            Action::MapSize(4, 0),
            "+",
            false,
        );
        push(
            SIDE_X + 130.0,
            SIZE_Y + 36.0,
            46.0,
            30.0,
            Action::MapSize(0, -4),
            "-",
            false,
        );
        push(
            SIDE_X + 182.0,
            SIZE_Y + 36.0,
            46.0,
            30.0,
            Action::MapSize(0, 4),
            "+",
            false,
        );
        push(
            SIDE_X,
            SIZE_Y + 76.0,
            114.0,
            30.0,
            Action::Randomize,
            "Randomize",
            false,
        );
        push(
            SIDE_X + 118.0,
            SIZE_Y + 76.0,
            114.0,
            30.0,
            Action::MapFit,
            "Fit view",
            false,
        );
        push(
            SIDE_X + 130.0,
            FARM_Y,
            46.0,
            30.0,
            Action::MapFarm(-1),
            "<",
            false,
        );
        push(
            SIDE_X + 182.0,
            FARM_Y,
            46.0,
            30.0,
            Action::MapFarm(1),
            ">",
            false,
        );
        for (x, d, l) in [(130.0, -1, "<"), (182.0, 1, ">")] {
            push(SIDE_X + x, SKY_Y, 46.0, 30.0, Action::MapSky(d), l, false);
        }
        push(
            SIDE_X,
            SKY_Y + 36.0,
            228.0,
            30.0,
            Action::NewSky,
            "New sky",
            false,
        );
    }

    /// Checks the open map again, and has the previews build it, once the ground, farms or props it uses change.
    fn check_map(&mut self) {
        let farms = self.map.as_ref().map(|_| self.farm_grounds());
        if let (Some(m), Some(farms)) = (&mut self.map, farms) {
            (m.farms, m.every_ground) = (farms, None);
            m.check();
            m.changed = true;
        }
    }

    /// Paints, checks and lays out maps with the map page's farm over the game's, or the game's alone.
    pub(super) fn use_map_farm(&mut self) {
        let read = self.read_map_farm();
        self.check_map();
        self.changed |= read;
    }

    /// Has the game read the map page's farm; false when it lays out with the game's, as before.
    pub(super) fn read_map_farm(&mut self) -> bool {
        let id = self
            .map_farm
            .clone()
            .filter(|id| self.store.farm_ids().contains(id));
        if id.is_none() && !std::mem::take(&mut self.farm_in_use) {
            return false;
        }
        self.farm_in_use = id.is_some();
        let read = |ground| {
            id.as_ref().and_then(|id| {
                self.store
                    .read_table(&last_harvest_game::farm_file(id, ground))
            })
        };
        let (farm, ground) = (read(false), read(true));
        if let Err(e) = last_harvest_game::use_farm_text(
            id.as_deref().unwrap_or(""),
            farm.as_deref(),
            ground.as_deref(),
        ) {
            _ = last_harvest_game::use_farm_text("", None, None);
            self.say(format!("Laying out with the game's farm: {e}"));
        }
        true
    }

    /// Carries out a map action; false if it isn't one.
    pub(super) fn map_act(&mut self, a: Action, shift: bool) -> bool {
        if let Action::MapFarm(d) = a {
            self.map_farm = super::step_farm(&self.store.farm_ids(), self.map_farm.as_deref(), d);
            self.land_stale.set(true);
            self.use_map_farm();
            let which = self
                .map_farm
                .as_deref()
                .map_or("the game's farm".to_string(), |id| format!("the farm {id}"));
            self.say(format!("Painting and Randomize use {which}"));
            return true;
        }
        let Some(m) = &mut self.map else { return false };
        match a {
            Action::MapTool(t) => m.tool = t,
            Action::Ground(code) => m.ground = code,
            Action::PickProp(i) => m.prop = i,
            Action::PickPage(d) => m.scroll_picker(d * PICK_ROWS as i32),
            Action::Picket(on) => m.picket = on,
            Action::MapFit => m.fit(),
            Action::Hp(d) => m.retough(|p| {
                let hp = p.hp_and_cover().0;
                p.tough_mut().hp = Some((hp + d as f32 * 10.0).clamp(0.0, PROP_MAX_HP));
            }),
            Action::Cover => m.retough(|p| {
                let cover = p.hp_and_cover().1;
                p.tough_mut().cover = Some(!cover);
            }),
            Action::PropDefaults => m.retough(|p| *p.tough_mut() = Default::default()),
            Action::Open(d) => m.retough(|p| {
                if let PropLine::Sprite { open, .. } = p {
                    *open = (*open as i32 + d).clamp(0, 64) as usize;
                }
            }),
            Action::LineFrame(d) => m.retough(|p| {
                let n = p.frame_count() as i32;
                if let PropLine::Sprite { frame, .. } = p {
                    // All of them animating sits between the last frame and the first.
                    let at = frame.map_or(n, |f| f as i32);
                    let next = (at + d).rem_euclid(n + 1);
                    *frame = (next < n).then_some(next as usize);
                }
            }),
            Action::LineFps(d) => m.retough(|p| {
                if let PropLine::Sprite { fps, .. } = p {
                    *fps = (*fps + d as f32).clamp(0.0, 60.0);
                }
            }),
            Action::Randomize => {
                m.remember();
                m.rolls += 1;
                let seed =
                    m.id.bytes()
                        .fold(m.rolls, |h, b| h.wrapping_mul(31).wrapping_add(b as u64));
                let before = m.src.size;
                m.src = MapSource::random(&m.src.name, m.src.size, seed);
                if m.src.size != before {
                    m.fit();
                }
                m.focus = m.src.spawn;
                m.edited();
                let [w, h] = m.src.size;
                let grown = if m.src.size != before {
                    format!(", grown to {w}x{h} to fit one")
                } else {
                    String::new()
                };
                self.say(format!(
                    "A random farm{grown}. Press again for another, or Undo to go back"
                ));
            }
            Action::MapSize(dw, dh) => {
                let by = if shift { 4 } else { 1 };
                m.remember();
                m.src = m.src.resized([dw * by, dh * by]);
                m.fit();
                m.edited();
                let [w, h] = m.src.size;
                self.say(format!("{w}x{h} tiles"));
            }
            Action::NewSky if m.dirty => self.say("Save the map first, then draw its sky"),
            Action::NewSky => {
                self.status = None;
                self.ask = Some((Ask::New, format!("{}_", map_sky::OWN)));
            }
            Action::MapSky(d) => {
                m.remember();
                let skies: Vec<String> = std::iter::once(map_sky::NONE.to_string())
                    .chain(map_sky::names())
                    .collect();
                m.src.sky = super::step_farm(&skies, m.src.sky.as_deref(), d);
                m.edited();
                let which = match m.src.sky.as_deref() {
                    None => "The farm's own sky".to_string(),
                    Some(map_sky::NONE) => "No sky, only fog".to_string(),
                    Some(s) => format!("The sky {s}"),
                };
                self.say(which);
            }
            Action::Save => self.save_map(),
            Action::Revert => {
                let name = self.sprite.name.clone();
                self.open_map(&name);
                self.say("Reverted to the last save");
            }
            _ => return false,
        }
        true
    }

    pub(super) fn map_down(&mut self, p: [f32; 2], right: bool, shift: bool) {
        let Some(m) = &mut self.map else { return };
        if right {
            m.pan_from = Some(p);
            return;
        }
        let Some(at) = m.tile_at(p) else { return };
        m.focus = at;
        m.changed = true;
        m.pressed = Some(m.src.clone());
        match m.tool {
            MapTool::Paint => {
                m.stroke = true;
                match m.last_tile.filter(|_| shift) {
                    Some(from) => m.paint_line(from, at),
                    None => m.paint(at),
                }
            }
            MapTool::Move => {
                m.selected = m.prop_at(at);
                if let Some(i) = m.selected {
                    let [x, y, ..] = m.src.props[i].1.rect();
                    m.grab = Some((i, [at[0] - x, at[1] - y]));
                }
            }
            MapTool::Prop => {
                if let Some((name, open, _)) = pickable().into_iter().nth(m.prop) {
                    m.src.props.push((
                        0,
                        PropLine::Sprite {
                            name,
                            at,
                            frame: None,
                            fps: 0.0,
                            open,
                            tough: Default::default(),
                        },
                    ));
                    m.selected = Some(m.src.props.len() - 1);
                    m.edited();
                }
            }
            MapTool::Erase => {
                m.stroke = true;
                if m.erase(at) {
                    m.edited();
                }
            }
            MapTool::Fence => m.fence_from = Some(at),
            MapTool::Spawn => {
                m.src.spawn = at;
                m.edited();
            }
            MapTool::Home => {
                m.src.home = at;
                m.edited();
            }
        }
    }

    pub(super) fn map_drag(&mut self, p: [f32; 2]) {
        let Some(m) = &mut self.map else { return };
        if let Some(from) = m.pan_from {
            m.cam = [
                m.cam[0] - (p[0] - from[0]) / m.scale,
                m.cam[1] - (p[1] - from[1]) / m.scale,
            ];
            m.pan_from = Some(p);
            return;
        }
        m.hover = m.tile_at(p);
        if let (Some((i, by)), Some(at)) = (m.grab, m.hover) {
            m.move_prop(
                i,
                [at[0].saturating_sub(by[0]), at[1].saturating_sub(by[1])],
            );
            return;
        }
        let Some(at) = m.hover.filter(|_| m.stroke) else {
            return;
        };
        match m.tool {
            MapTool::Paint => match m.last_tile {
                Some(from) if from != at => m.paint_line(from, at),
                _ => m.paint(at),
            },
            MapTool::Erase => {
                let erased = m.erase(at);
                if erased {
                    m.edited();
                }
            }
            _ => {}
        }
    }

    pub(super) fn map_up(&mut self) {
        let Some(m) = &mut self.map else { return };
        if let Some(rect) = m.hover.and_then(|to| m.fence_rect(to)) {
            let [_, _, w, h] = rect;
            if w >= 4 && h >= 3 {
                let gate = Some(((w - 2) / 2).clamp(1, w - 3));
                m.src.props.push((
                    0,
                    PropLine::Fence {
                        picket: m.picket,
                        rect,
                        gate,
                        tough: Default::default(),
                    },
                ));
                m.selected = Some(m.src.props.len() - 1);
                m.edited();
            } else {
                self.say("Drag a fence at least 4 tiles wide and 3 tall");
            }
        }
        let Some(m) = &mut self.map else { return };
        if let Some(was) = m.pressed.take().filter(|was| *was != m.src) {
            m.undo_to(was);
        }
        m.stroke = false;
        m.grab = None;
        m.fence_from = None;
        m.pan_from = None;
    }

    /// Scrolls the prop picker over it, else zooms the map about the point.
    pub(super) fn map_wheel(&mut self, p: [f32; 2], dy: f32) {
        let Some(m) = &mut self.map else { return };
        if m.tool == MapTool::Prop
            && p[0] >= SIDE_X
            && (PICK_TOP..PICK_TOP + PICK_ROWS as f32 * PICK_CELL).contains(&p[1])
        {
            m.scroll_picker(dy.signum() as i32);
        } else if CANVAS.contains(p) {
            m.zoom(p, if dy < 0.0 { 1.25 } else { 0.8 });
        }
    }

    /// Two fingers over the map: zoom about `center` and pan by `pan`.
    pub(super) fn map_pinch(&mut self, center: [f32; 2], factor: f32, pan: [f32; 2]) {
        let Some(m) = &mut self.map else { return };
        m.zoom(center, factor);
        m.cam = [m.cam[0] - pan[0] / m.scale, m.cam[1] - pan[1] / m.scale];
    }

    pub(super) fn map_key(&mut self, key: Key) -> bool {
        let Some(m) = &mut self.map else { return false };
        match key {
            Key::Undo | Key::Redo => {
                let (from, to) = if key == Key::Undo {
                    (&mut m.undo, &mut m.redo)
                } else {
                    (&mut m.redo, &mut m.undo)
                };
                if let Some(prev) = from.pop() {
                    to.push(std::mem::replace(&mut m.src, prev));
                    m.edited();
                    self.status = None;
                }
            }
            Key::Save => self.save_map(),
            Key::Left | Key::Right | Key::Up | Key::Down => {
                let step = 4.0 * TILE;
                let d = match key {
                    Key::Left => [-step, 0.0],
                    Key::Right => [step, 0.0],
                    Key::Up => [0.0, -step],
                    _ => [0.0, step],
                };
                m.cam = [m.cam[0] + d[0], m.cam[1] + d[1]];
            }
            _ => return false,
        }
        true
    }

    /// The map pane: masks where the map spills past the canvas, then its marks, the list and the tools.
    pub(super) fn draw_map(&self, c: &mut Canvas, m: &MapEdit) {
        let bg = c.clear;
        c.rect(0.0, 0.0, SCREEN_W, CANVAS.y, bg);
        c.rect(0.0, 0.0, CANVAS.x, SCREEN_H, bg);
        c.rect(CANVAS.x + CANVAS.w, 0.0, SCREEN_W, SCREEN_H, bg);
        c.rect(0.0, CANVAS.y + CANVAS.h, SCREEN_W, SCREEN_H, bg);
        let tile = TILE * m.scale;
        let mark = |c: &mut Canvas, at: [usize; 2], label: &str, color: Color| {
            let [x, y] = m.screen(at);
            if CANVAS.contains([x + tile / 2.0, y + tile / 2.0]) {
                c.rect(x, y, tile, tile, [color[0], color[1], color[2], 0.45]);
                c.label(
                    label,
                    x + tile / 2.0,
                    y + tile / 2.0 - 9.0,
                    18.0,
                    TEXT,
                    Align::Center,
                );
            }
        };
        mark(c, m.src.spawn, "S", [0.3, 0.6, 1.0, 1.0]);
        mark(c, m.src.home, "H", [0.3, 0.9, 0.4, 1.0]);
        if let Some([x, y, w, h]) = m
            .selected_line()
            .filter(|_| m.tool == MapTool::Move)
            .map(PropLine::rect)
        {
            let ([sx, sy], (w, h)) = (m.screen([x, y]), (w as f32 * tile, h as f32 * tile));
            let pick = [0.45, 0.8, 1.0, 1.0];
            for [rx, ry, rw, rh] in [
                [sx, sy, w, 2.0],
                [sx, sy + h - 2.0, w, 2.0],
                [sx, sy, 2.0, h],
                [sx + w - 2.0, sy, 2.0, h],
            ] {
                c.rect(rx, ry, rw, rh, pick);
            }
        }
        if let Some(at) = m.hover {
            let [x, y] = m.screen(at);
            let (w, h) = match (m.tool, m.fence_rect(at)) {
                (MapTool::Fence, Some([fx, fy, fw, fh])) => {
                    let [sx, sy] = m.screen([fx, fy]);
                    c.rect(
                        sx,
                        sy,
                        fw as f32 * tile,
                        fh as f32 * tile,
                        [1.0, 0.85, 0.3, 0.25],
                    );
                    (0.0, 0.0)
                }
                (MapTool::Prop, _) => {
                    let name = pickable()
                        .into_iter()
                        .nth(m.prop)
                        .map_or_else(String::new, |(n, _, _)| n);
                    let probe = PropLine::Sprite {
                        name,
                        at,
                        frame: None,
                        fps: 0.0,
                        open: 0,
                        tough: Default::default(),
                    };
                    let [_, _, pw, ph] = probe.rect();
                    (pw as f32 * tile, ph as f32 * tile)
                }
                _ => (tile, tile),
            };
            if w > 0.0 && CANVAS.contains([x + 1.0, y + 1.0]) {
                c.rect(x, y, w, 2.0, HOT);
                c.rect(x, y + h - 2.0, w, 2.0, HOT);
                c.rect(x, y, 2.0, h, HOT);
                c.rect(x + w - 2.0, y, 2.0, h, HOT);
            }
        }
        c.rect(LIST.x, LIST.y, LIST.w, LIST.h, PANEL);
        self.draw_list(c);
        self.draw_title(c, m.dirty);
        let picks = pickable();
        for b in self.buttons() {
            let r = b.rect;
            c.rect(r.x, r.y, r.w, r.h, if b.on { HOT } else { BUTTON });
            if let Action::PickProp(i) = b.action {
                if let Some(a) = picks.get(i).and_then(|(_, _, a)| *a) {
                    thumbnail(c, r, a, 1.0, 3.0);
                }
                continue;
            }
            b.write_name(c, 18.0);
        }
        let what = match m.tool {
            MapTool::Paint => "Drag to paint; Shift-click: a line".to_string(),
            MapTool::Move => "Drag a prop or fence to move it".to_string(),
            MapTool::Prop => format!(
                "{}: click to place",
                picks.get(m.prop).map_or("", |(n, _, _)| n.as_str())
            ),
            MapTool::Erase => "Click a prop to take it off".to_string(),
            MapTool::Fence => "Drag a rectangle; the gate goes mid-bottom".to_string(),
            MapTool::Spawn => "Click where the player starts".to_string(),
            MapTool::Home => "Click the tile they run back to at dawn".to_string(),
        };
        c.label(what, SIDE_X, HINT_Y, 15.0, DIM, Align::Left);
        if let Some(p) = m.selected_line().filter(|_| m.tool == MapTool::Move) {
            let [x, y, ..] = p.rect();
            let what = match p {
                PropLine::Sprite { name, .. } => name.clone(),
                PropLine::Fence { picket, .. } => if *picket {
                    "Picket fence"
                } else {
                    "Rail fence"
                }
                .to_string(),
            };
            c.label(
                format!("{what} at {x} {y}"),
                SIDE_X,
                PICK_TOP + 4.0,
                16.0,
                TEXT,
                Align::Left,
            );
            let (hp, _) = p.hp_and_cover();
            c.label(
                if hp > 0.0 {
                    format!("HP {hp}")
                } else {
                    "Won't break".into()
                },
                SIDE_X,
                TOUGH_Y + 5.0,
                18.0,
                TEXT,
                Align::Left,
            );
            let own = p.tough() == Default::default();
            c.label(
                if own {
                    "As its sprite says"
                } else {
                    "Set on this map"
                },
                SIDE_X,
                TOUGH_Y + 74.0,
                15.0,
                DIM,
                Align::Left,
            );
            if let PropLine::Sprite {
                frame, fps, open, ..
            } = p
            {
                let lines = [
                    match open {
                        0 => "Blocks every row".to_string(),
                        n => format!("Top {n} open"),
                    },
                    match frame {
                        Some(f) => format!("Frame {} of {}", f + 1, p.frame_count()),
                        None if p.coat_count() > 1 => "Any coat".to_string(),
                        None => "All frames".to_string(),
                    },
                    if *fps > 0.0 {
                        format!("{fps} fps")
                    } else {
                        "Its own pace".to_string()
                    },
                ];
                for (i, line) in lines.into_iter().enumerate() {
                    c.label(
                        line,
                        SIDE_X,
                        LINE_Y + i as f32 * LINE_ROW + 6.0,
                        16.0,
                        TEXT,
                        Align::Left,
                    );
                }
            }
        }
        let [w, h] = m.src.size;
        c.label(
            format!("Width {w}"),
            SIDE_X,
            SIZE_Y + 6.0,
            17.0,
            TEXT,
            Align::Left,
        );
        c.label(
            format!("Height {h}"),
            SIDE_X,
            SIZE_Y + 42.0,
            17.0,
            TEXT,
            Align::Left,
        );
        c.label(
            format!("Farm {}", self.map_farm.as_deref().unwrap_or("game's")),
            SIDE_X,
            FARM_Y + 6.0,
            17.0,
            TEXT,
            Align::Left,
        );
        let sky = m.src.sky.as_deref().unwrap_or("farm's");
        let sky = sky.trim_start_matches("PROP_").trim_start_matches("SKY_");
        c.label(
            format!("Sky {}", sky.to_lowercase()),
            SIDE_X,
            SKY_Y + 6.0,
            17.0,
            TEXT,
            Align::Left,
        );
        let at = m
            .hover
            .map_or(String::new(), |[x, y]| format!("Tile {x} {y}   "));
        c.label(
            format!("{at}Right-drag or arrows: move   Scroll or pinch: zoom"),
            CANVAS.x,
            CANVAS.y + CANVAS.h + 12.0,
            16.0,
            DIM,
            Align::Left,
        );
        let (line, color) = match &m.problem {
            Some(p) => (
                format!("The game would leave it out: {p}"),
                [1.0, 0.5, 0.45, 1.0],
            ),
            None => (
                match &m.painters {
                    Some(who) => format!("Ready to play. {who}"),
                    None => "Ready to play".to_string(),
                },
                [0.5, 0.9, 0.55, 1.0],
            ),
        };
        let mut y = CANVAS.y + CANVAS.h + 36.0;
        for part in wrap(&line, 70).into_iter().take(2) {
            c.label(part, CANVAS.x, y, 16.0, color, Align::Left);
            y += 20.0;
        }
        if let Some((text, _)) = self.status_now() {
            for part in wrap(text, 70).into_iter().take(2) {
                c.label(part, CANVAS.x, y + 4.0, 16.0, TEXT, Align::Left);
                y += 20.0;
            }
        }
        self.draw_questions(c);
    }
}

/// Draws a sprite's frame to fit a picker's button, at most `most` times its size.
pub(super) fn thumbnail(c: &mut Canvas, r: Rect, a: Art, alpha: f32, most: f32) {
    let s = ((r.w - 8.0) / a.w().max(a.h())).min(most);
    c.rect(
        r.x + 2.0,
        r.y + 2.0,
        r.w - 4.0,
        r.h - 4.0,
        [0.22, 0.22, 0.25, 1.0],
    );
    c.art(
        a,
        r.x + (r.w - a.w() * s) / 2.0,
        r.y + (r.h - a.h() * s) / 2.0,
        s,
        false,
        [1.0, 1.0, 1.0, alpha],
    );
}

/// Breaks `text` into lines of at most `width` characters, between words.
pub(super) fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().unwrap();
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(word.to_string());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

impl MapEdit {
    /// Moves the prop picker `rows` rows on, or back for fewer than none, within what it holds.
    fn scroll_picker(&mut self, rows: i32) {
        let last = pickable()
            .len()
            .div_ceil(PICK_ACROSS)
            .saturating_sub(PICK_ROWS);
        self.pick_scroll = (self.pick_scroll as i32 + rows).clamp(0, last as i32) as usize;
    }

    fn zoom(&mut self, about: [f32; 2], factor: f32) {
        let fit = (CANVAS.w / (self.src.size[0] as f32 * TILE))
            .min(CANVAS.h / (self.src.size[1] as f32 * TILE));
        let scale = (self.scale * factor).clamp(fit.min(1.0) * 0.8, MAX_SCALE);
        let at = [
            (about[0] - CANVAS.x) / self.scale + self.cam[0],
            (about[1] - CANVAS.y) / self.scale + self.cam[1],
        ];
        self.cam = [
            at[0] - (about[0] - CANVAS.x) / scale,
            at[1] - (about[1] - CANVAS.y) / scale,
        ];
        self.scale = scale;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::FsStore;

    fn store(dir: &std::path::Path) -> Box<FsStore> {
        Box::new(FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        })
    }

    fn click(e: &mut Editor, at: [usize; 2]) {
        let p = e.map.as_ref().unwrap().screen(at);
        let half = TILE * e.map.as_ref().unwrap().scale / 2.0;
        e.mouse_down([p[0] + half, p[1] + half], false, false);
        e.mouse_up();
    }

    fn new_map(dir: &str) -> Editor {
        let dir = std::env::temp_dir().join(format!("lh-{dir}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(store(&dir), "BARREL");
        e.act(Action::Ask(Ask::New), false);
        "map pen".chars().for_each(|ch| e.key(Key::Char(ch)));
        e.key(Key::Enter);
        e
    }

    #[test]
    fn a_map_draws_the_question_it_asks() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut e = new_map("map-asks");
        let shows = |e: &Editor, words: &str| {
            let mut c = Canvas::default();
            e.draw(&mut c);
            c.shapes.iter().any(|s| {
                matches!(s, last_harvest_game::Shape::Text { text, .. } if text.contains(words))
            })
        };
        assert!(!shows(&e, "has unsaved changes"));
        click(&mut e, [10, 10]);
        e.switch_to("CORN".into());
        assert!(shows(&e, "has unsaved changes"));
        e.key(Key::Escape);
        e.act(Action::Ask(Ask::New), false);
        assert!(shows(&e, &e.ask_title(Ask::New)));
    }

    #[test]
    fn a_click_that_changes_nothing_takes_no_undo_step() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut e = new_map("map-no-step");
        let steps = |e: &Editor| {
            let m = e.map.as_ref().unwrap();
            (m.undo.len(), m.redo.len())
        };
        e.act(Action::MapTool(MapTool::Prop), false);
        click(&mut e, [10, 10]);
        click(&mut e, [20, 20]);
        assert_eq!(steps(&e), (2, 0));
        e.key(Key::Undo);
        e.act(Action::MapTool(MapTool::Move), false);
        click(&mut e, [10, 10]);
        assert!(e.map.as_ref().unwrap().selected.is_some());
        e.act(Action::MapTool(MapTool::Erase), false);
        click(&mut e, [30, 30]);
        assert_eq!(steps(&e), (1, 1), "neither click changed the map");
        click(&mut e, [10, 10]);
        assert_eq!(steps(&e), (2, 0));
    }

    #[test]
    fn a_new_map_left_as_it_was_made_is_still_there() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut e = new_map("map-untouched");
        assert!(!e.unsaved() && e.names.contains(&("MAP_PEN".into(), true)));
        e.switch_to("CORN".into());
        assert_eq!(e.sprite.name, "CORN", "nothing to ask about");
        e.switch_to("MAP_PEN".into());
        assert_eq!(e.open_map_id().as_deref(), Some("pen"));
        assert!(e.map.is_some());
    }

    #[test]
    fn a_long_ground_name_keeps_to_its_button_at_a_size_to_read() {
        let button = |label: &str| Button {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 74.0,
                h: 30.0,
            },
            action: Action::Ground(b'w'),
            label: label.into(),
            on: false,
        };
        let lines = |label: &str| {
            let mut c = Canvas::default();
            button(label).write_name(&mut c, 18.0);
            let texts = c.shapes.into_iter().filter_map(|s| match s {
                last_harvest_game::Shape::Text { text, size, .. } => Some((text.to_string(), size)),
                _ => None,
            });
            texts.collect::<Vec<_>>()
        };
        assert_eq!(lines("Dirt"), [("Dirt".into(), 18.0)]);
        let long = lines("Shallows over white sand");
        assert_eq!(long.len(), 2);
        assert_eq!(long[0].0, "Shallows");
        assert!(long[1].0.starts_with("over") && long[1].0.ends_with("..."));
        for (text, size) in long.iter().chain(&lines("Unbreakableandlong")) {
            assert_eq!(*size, LABEL_LEAST);
            assert!(last_harvest_game::text_width(text, *size) <= 74.0, "{text}");
        }
    }

    #[test]
    fn a_new_map_paints_places_fences_and_saves() {
        let dir = std::env::temp_dir().join(format!("lh-maps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(store(&dir), "BARREL");
        e.act(Action::Ask(Ask::New), false);
        "map old farm".chars().for_each(|ch| e.key(Key::Char(ch)));
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, "MAP_OLD_FARM");
        assert!(
            dir.join("maps/old_farm.map.txt").exists(),
            "New writes the map so it lists"
        );
        assert!(
            e.names.iter().any(|(n, _)| n == "MAP_OLD_FARM")
                && sprite::section("MAP_OLD_FARM") == sprite::MAP_SECTION
        );
        assert!(
            e.surfaces().is_empty(),
            "no sprite to pack while a map is open"
        );

        e.act(Action::MapTool(MapTool::Paint), false);
        e.act(Action::Ground(b'g'), false);
        click(&mut e, [10, 10]);
        assert_eq!(e.map.as_ref().unwrap().src.ground[10 * 72 + 10], b'g');
        e.act(Action::MapTool(MapTool::Prop), false);
        e.act(Action::MapTool(MapTool::Prop), false);
        e.act(Action::PickPage(1), false);
        assert_eq!(
            e.map.as_ref().unwrap().pick_scroll,
            PICK_ROWS,
            "> turns a page"
        );
        assert!(
            e.buttons().iter().any(|b| b.action == Action::PickPage(-1)),
            "and < is there to turn back"
        );
        e.act(Action::PickPage(-5), false);
        assert_eq!(
            e.map.as_ref().unwrap().pick_scroll,
            0,
            "no further back than the start"
        );
        let house = pickable()
            .iter()
            .position(|(n, _, _)| n == "HOUSE")
            .unwrap();
        e.act(Action::PickProp(house), false);
        click(&mut e, [5, 5]);
        e.act(Action::MapTool(MapTool::Spawn), false);
        click(&mut e, [20, 20]);
        e.act(Action::MapTool(MapTool::Fence), false);
        let m = e.map.as_ref().unwrap();
        let (from, to) = (m.screen([30, 30]), m.screen([36, 34]));
        e.mouse_down([from[0] + 1.0, from[1] + 1.0], false, false);
        e.drag([to[0] + 1.0, to[1] + 1.0]);
        e.mouse_up();
        let m = e.map.as_ref().unwrap();
        assert_eq!(
            m.src.props.last().map(|(_, p)| p.rect()),
            Some([30, 30, 7, 5])
        );
        assert!(m.dirty && m.problem.is_none(), "{:?}", m.problem);
        e.key(Key::Undo);
        assert_eq!(
            e.map.as_ref().unwrap().src.props.len(),
            1,
            "undo takes the fence back off"
        );
        e.key(Key::Redo);

        e.act(Action::MapTool(MapTool::Paint), false);
        e.act(Action::Ground(b'v'), false);
        click(&mut e, [50, 5]);
        let p = e.map.as_ref().unwrap().screen([50, 15]);
        e.mouse_down([p[0] + 1.0, p[1] + 1.0], false, true);
        e.mouse_up();
        let g = &e.map.as_ref().unwrap().src.ground;
        assert!(
            (5..=15).all(|y| (49..=51).all(|x| g[y * 72 + x] == b'v')),
            "a shift-click road runs all the way, three lanes wide"
        );
        assert_eq!(g[16 * 72 + 50], b'.');
        e.act(Action::Ground(b'.'), false);
        click(&mut e, [60, 40]);
        let p = e.map.as_ref().unwrap().screen([60, 44]);
        e.mouse_down([p[0] + 1.0, p[1] + 1.0], false, true);
        e.mouse_up();

        e.act(Action::MapTool(MapTool::Move), false);
        let m = e.map.as_ref().unwrap();
        let (from, to) = (m.screen([6, 6]), m.screen([12, 9]));
        e.mouse_down([from[0] + 1.0, from[1] + 1.0], false, false);
        e.drag([to[0] + 1.0, to[1] + 1.0]);
        e.mouse_up();
        assert_eq!(
            e.map.as_ref().unwrap().src.props[0].1.rect()[..2],
            [11, 8],
            "the house moves by where it was grabbed"
        );
        e.key(Key::Undo);
        assert_eq!(
            e.map.as_ref().unwrap().src.props[0].1.rect()[..2],
            [5, 5],
            "one undo puts it back"
        );
        e.key(Key::Redo);
        e.key(Key::Undo);

        e.act(Action::Save, false);
        let saved =
            MapSource::parse(&std::fs::read_to_string(dir.join("maps/old_farm.map.txt")).unwrap())
                .unwrap();
        assert_eq!(
            (
                saved.spawn,
                saved.props.len(),
                saved.ground[10 * 72 + 10],
                saved.name.as_str()
            ),
            ([20, 20], 2, b'g', "Old Farm")
        );
        assert!(!e.unsaved());

        e.act(Action::MapSize(-4, 4), false);
        assert_eq!(e.map.as_ref().unwrap().src.size, [68, 58]);
        e.act(Action::MapSize(4, 0), true);
        assert_eq!(
            e.map.as_ref().unwrap().src.size,
            [84, 58],
            "Shift steps by 16"
        );
        e.key(Key::Undo);
        e.act(Action::MapTool(MapTool::Home), false);
        let walled = e.map.as_ref().unwrap().src.size[0] - 1;
        click(&mut e, [walled, 5]);
        assert!(
            e.map
                .as_ref()
                .unwrap()
                .problem
                .as_deref()
                .is_some_and(|p| p.contains("home")),
            "a home on the edge is a problem"
        );
        let before = e.map.as_ref().unwrap().src.clone();
        e.act(Action::Randomize, false);
        let m = e.map.as_ref().unwrap();
        assert!(
            m.src.props.len() > 20 && m.problem.is_none() && m.src.size == [68, 58],
            "a whole farm that plays, at the map's size"
        );
        e.act(Action::Randomize, false);
        assert_ne!(
            e.map.as_ref().unwrap().src,
            before,
            "another press, another farm"
        );
        e.key(Key::Undo);
        e.key(Key::Undo);
        assert_eq!(
            e.map.as_ref().unwrap().src,
            before,
            "undo goes back to the hand-made map"
        );

        let again = Editor::new(store(&dir), "MAP_OLD_FARM");
        assert_eq!(
            again.map.as_ref().map(|m| m.src.props.len()),
            Some(2),
            "opens straight onto a map"
        );
        e.switch_to("BARREL".into());
        e.decide(Choice::Discard);
        assert!(
            e.map.is_none() && e.sprite.name == "BARREL",
            "a sprite opens in place of the map"
        );
    }
}

#[cfg(test)]
mod tough_tests {
    use super::*;
    use crate::store::FsStore;

    #[test]
    fn move_picks_a_prop_whose_hit_points_and_cover_it_sets() {
        let dir = std::env::temp_dir().join(format!("lh-tough-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        e.act(Action::Ask(Ask::New), false);
        "map pen".chars().for_each(|ch| e.key(Key::Char(ch)));
        e.key(Key::Enter);
        let m = e.map.as_mut().unwrap();
        m.src.props.push((
            0,
            PropLine::Fence {
                picket: false,
                rect: [30, 30, 7, 5],
                gate: Some(2),
                tough: Default::default(),
            },
        ));
        e.act(Action::MapTool(MapTool::Move), false);
        let line = |e: &Editor| e.map.as_ref().unwrap().src.props[0].1.clone();
        e.act(Action::Hp(1), false);
        assert_eq!(
            line(&e).tough(),
            Default::default(),
            "nothing picked, nothing set"
        );
        let p = e.map.as_ref().unwrap().screen([30, 32]);
        e.mouse_down([p[0] + 1.0, p[1] + 1.0], false, false);
        e.mouse_up();
        assert!(
            e.buttons().iter().any(|b| b.action == Action::PropDefaults),
            "the picked fence's settings show"
        );
        e.act(Action::Hp(1), false);
        e.act(Action::Cover, false);
        assert_eq!(line(&e).hp_and_cover(), (50.0, true));
        e.act(Action::Save, false);
        let saved = std::fs::read_to_string(dir.join("maps/pen.map.txt")).unwrap();
        assert!(
            saved.contains("fence rail 30 30 7 5 gate 2 hp 50 cover yes"),
            "{saved}"
        );
        e.key(Key::Undo);
        assert_eq!(
            line(&e).hp_and_cover(),
            (50.0, false),
            "each press undoes on its own"
        );
        e.act(Action::PropDefaults, false);
        assert_eq!(line(&e).tough(), Default::default());
    }

    #[test]
    fn move_sets_a_props_walk_through_rows_frame_and_pace() {
        let dir = std::env::temp_dir().join(format!("lh-line-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        e.act(Action::Ask(Ask::New), false);
        "map yard".chars().for_each(|ch| e.key(Key::Char(ch)));
        e.key(Key::Enter);
        let m = e.map.as_mut().unwrap();
        let sign = PropLine::Sprite {
            name: "SIGN".into(),
            at: [30, 30],
            frame: None,
            fps: 0.0,
            open: 0,
            tough: Default::default(),
        };
        let n = sign.frame_count();
        m.src.props.push((0, sign));
        m.selected = Some(0);
        e.act(Action::MapTool(MapTool::Move), false);
        e.map.as_mut().unwrap().selected = Some(0);
        let b = e.buttons();
        let apart = |x: &Button, y: &Button| {
            x.rect.x + x.rect.w <= y.rect.x
                || y.rect.x + y.rect.w <= x.rect.x
                || x.rect.y + x.rect.h <= y.rect.y
                || y.rect.y + y.rect.h <= x.rect.y
        };
        assert!(
            b.iter()
                .enumerate()
                .all(|(i, x)| b.iter().skip(i + 1).all(|y| apart(x, y))),
            "no two buttons overlap"
        );
        for a in [
            Action::Open(1),
            Action::LineFrame(1),
            Action::LineFps(1),
            Action::LineFps(1),
        ] {
            e.act(a, false);
        }
        let PropLine::Sprite {
            frame, fps, open, ..
        } = e.map.as_ref().unwrap().src.props[0].1.clone()
        else {
            unreachable!()
        };
        assert_eq!((frame, fps, open), (Some(0), 2.0, 1));
        e.act(Action::LineFrame(-1), false);
        let PropLine::Sprite { frame, .. } = e.map.as_ref().unwrap().src.props[0].1.clone() else {
            unreachable!()
        };
        assert_eq!(frame, None, "back before the first frame, they all animate");
        assert!(n > 1);
    }
}

#[cfg(test)]
pub(super) mod prop_tests {
    use super::*;
    use crate::store::FsStore;

    fn store(dir: &std::path::Path) -> Box<FsStore> {
        Box::new(FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        })
    }

    fn new(e: &mut Editor, name: &str) {
        e.act(Action::Ask(Ask::New), false);
        name.chars().for_each(|ch| e.key(Key::Char(ch)));
        e.key(Key::Enter);
    }

    #[test]
    fn a_maps_props_show_their_backs_in_the_previews() {
        let dir = std::env::temp_dir().join(format!("lh-prop-backs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(store(&dir), "BARREL");
        new(&mut e, "prop sign");
        let of = |c: [u8; 4]| Frame {
            w: 16,
            h: 24,
            px: vec![c; 16 * 24],
        };
        let (front, back) = (of([200, 40, 40, 255]), of([9, 9, 9, 255]));
        e.sprite.frames = vec![front.clone(); 2];
        e.sprite.top = Some(Frame::blank(16, 3));
        e.sprite.set_back(1, Some(back.clone()));
        e.dirty = true;
        e.act(Action::Save, false);
        new(&mut e, "map sign farm");
        let frames = e.surfaces();
        assert_eq!(frames.len(), 5, "two frames, their backs and the strip");
        e.prop_arts = (0..5).map(Art).collect();
        let look = |all: Vec<Option<Art>>, k: usize| all[k].map(|a| frames[a.0 as usize].clone());
        assert_eq!(look(e.live_backs(), 0), Some(front.mirrored()));
        assert_eq!(look(e.live_backs(), 1), Some(back));
        assert_eq!(look(e.live_tops(), 1).map(|f| f.h), Some(3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Held by a test that sets the props or the farm every test shares, or packs the live sprites.
    pub static SETS_PROPS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_pack_with_added_effects_and_a_path_of_a_prop_imports_and_exports_whole() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("lh-path-prop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = crate::disk::open(&dir, Vec::new()).unwrap();
        let mut e = Editor::new(Box::new(store), "");
        e.set_modding();
        let powerups = format!(
            "{}\n[test_gun]\nkind weapon\nicon WHITE\ndoes gun\nbullet test_shot\n",
            last_harvest_game::built_in_table("powerups.txt").unwrap()
        );
        let planks =
            last_harvest_pack::prop::write("[planks]\nframes 16\n", 256, 16, &[255; 256 * 16 * 4]);
        let mut map = last_harvest_game::MapSource::new("Pier", [40, 40]);
        map.ground[5] = b'k';
        let files = vec![
            ("powerups.txt".to_string(), powerups.into_bytes()),
            (
                "add/effects.txt".into(),
                b"[test_shot]\nlength 9\n".to_vec(),
            ),
            (
                "add/ground.txt".into(),
                b"[k]\nart PROP_PLANKS\ncell path\n".to_vec(),
            ),
            ("props/planks.prop.png".into(), planks.unwrap()),
            ("maps/pier.map.txt".into(), map.to_text().into_bytes()),
        ];
        crate::modpack::import(
            &mut e,
            "pier.pak",
            &crate::modpack::pack_of("pier", files).unwrap(),
        );
        let said = e.said().unwrap_or_default().to_string();
        assert!(
            said.contains("Imported") && !said.contains("left out"),
            "{said}"
        );
        let live = 1..=e.surfaces().len() as u16;
        e.set_live(live.map(Art).collect());
        assert!(!e.said().unwrap_or_default().contains("ground.txt:"));
        let pack = crate::modpack::export_all(&mut e).unwrap();
        let pak = last_harvest_pack::Pak::read(std::io::Cursor::new(pack.bytes)).unwrap();
        assert_eq!(pak.check_mod(), Ok(()));
        for (file, section) in [
            ("add/effects.txt", "[test_shot]"),
            ("powerups.txt", "[test_gun]"),
            ("add/ground.txt", "[k]"),
        ] {
            let text = std::str::from_utf8(pak.get(file).unwrap()).unwrap();
            assert!(text.contains(section), "{file}");
        }
        last_harvest_game::set_map_ground(last_harvest_game::built_in_table("ground.txt").unwrap())
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_map_exports_every_sprite_its_ground_names_and_a_pack_keeps_the_lines() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("lh-ground-sprites-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mod_editor = |dir: &std::path::Path| {
            let mut e = Editor::new(Box::new(crate::disk::open(dir, Vec::new()).unwrap()), "");
            e.set_modding();
            e
        };
        let mut e = mod_editor(&dir);
        for (id, n) in [("shore", 16), ("nook", 4), ("stalk", 1)] {
            let text = format!("[{id}]\nframes {n}\n");
            let png = last_harvest_pack::prop::write(&text, 4 * n as u32, 4, &vec![255; 64 * n]);
            e.store.put_prop(id, &png.unwrap()).unwrap();
        }
        let sea = "[~]\nname Sea\nart SOIL\nedge PROP_SHORE w\ncorner PROP_NOOK\ncrop CORN CORN CORN\ncrop_3d CORN PROP_STALK CORN\n";
        let own = last_harvest_game::built_in_table("ground.txt").unwrap();
        e.store
            .save_table("ground.txt", &format!("{own}\n{sea}"))
            .unwrap();
        new(&mut e, "map coast");
        e.map.as_mut().unwrap().src.ground[5] = b'~';
        let (name, files) = e.export_map().unwrap();
        let bytes = crate::modpack::pack_of(&name, files).unwrap();

        let mut fresh = mod_editor(&dir.join("elsewhere"));
        crate::modpack::import(&mut fresh, &name, &bytes);
        let live = 1..=fresh.surfaces().len() as u16;
        fresh.set_live(live.map(Art).collect());
        let again = crate::modpack::export_all(&mut fresh).unwrap();
        for bytes in [bytes, again.bytes] {
            let pak = last_harvest_pack::Pak::read(std::io::Cursor::new(bytes)).unwrap();
            assert_eq!(pak.check_mod(), Ok(()));
            for id in ["shore", "nook", "stalk"] {
                assert!(pak.get(&format!("props/{id}.prop.png")).is_some(), "{id}");
            }
            let ground = std::str::from_utf8(pak.get("ground.txt").unwrap()).unwrap();
            assert!(ground.contains("edge PROP_SHORE w\ncorner PROP_NOOK\n"));
        }
        last_harvest_game::set_props(Vec::new());
        last_harvest_game::set_map_ground(own).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_map_with_a_players_prop_exports_and_imports_whole() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("lh-props-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(store(&dir), "BARREL");
        new(&mut e, "prop beacon");
        assert_eq!(
            (e.sprite.name.as_str(), sprite::section("PROP_BEACON")),
            ("PROP_BEACON", sprite::PROP_SECTION)
        );
        let mut px = vec![[200, 40, 40, 255]; 16 * 24];
        px[..16].fill([9, 9, 9, 255]);
        e.sprite.frames = vec![Frame { w: 16, h: 24, px }; 2];
        e.sprite.clear_in_3d = vec![[9, 9, 9, 255]];
        e.act(Action::Fps(1), false);
        e.dirty = true;
        e.act(Action::Save, false);
        let saved = last_harvest_pack::prop::read(
            "b",
            &std::fs::read(dir.join("props/beacon.prop.png")).unwrap(),
        )
        .unwrap();
        assert_eq!(saved.frame, [16, 24]);
        assert!(
            saved.text.contains("frames 2") && saved.text.contains("fps 7"),
            "{}",
            saved.text
        );

        new(&mut e, "map beacon farm");
        let frames = e.surfaces();
        assert_eq!(
            frames.len(),
            4,
            "the prop's frames pack for the previews, then their 3D copies"
        );
        assert!(
            frames[2].px[..16].iter().all(|p| p[3] == 0) && frames[2].px[16] == [200, 40, 40, 255],
            "a copy drops only the cleared colors"
        );
        assert_eq!(
            e.land
                .props
                .iter()
                .map(|(_, n, copies, _)| (*n, *copies))
                .collect::<Vec<_>>(),
            [(2, 2)]
        );
        assert_eq!(
            e.live_detail(),
            [Detail::PLAIN; 4],
            "each of a prop's pictures at its detail"
        );
        e.set_live(vec![Art(1), Art(2), Art(3), Art(4)]);
        assert!(
            e.map.as_ref().unwrap().problem.is_none(),
            "registering the props checks the map again"
        );
        let picks = pickable();
        let at = picks
            .iter()
            .position(|(n, _, _)| n == "PROP_BEACON")
            .expect("the picker offers it");
        e.act(Action::MapTool(MapTool::Prop), false);
        e.act(Action::PickProp(at), false);
        let p = e.map.as_ref().unwrap().screen([10, 10]);
        e.mouse_down([p[0] + 1.0, p[1] + 1.0], false, false);
        e.mouse_up();
        assert!(
            e.map.as_ref().unwrap().problem.is_none(),
            "{:?}",
            e.map.as_ref().unwrap().problem
        );
        e.act(Action::Save, false);
        let (pak, files) = e.export_map().unwrap();
        assert_eq!(pak, "beacon_farm.pak");
        let paths: Vec<&str> = files.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(paths, ["maps/beacon_farm.map.txt", "props/beacon.prop.png"]);

        let other = dir.join("elsewhere");
        let mut fresh = Editor::new(store(&other), "BARREL");
        let take = |dir: &str| {
            files
                .iter()
                .filter(|(f, _)| f.starts_with(dir))
                .map(|(f, b)| (f[dir.len()..].to_string(), b.clone()))
                .collect::<Vec<_>>()
        };
        let what = Incoming {
            maps: take("maps/"),
            props: take("props/"),
            ..Default::default()
        };
        fresh.import_all("beacon_farm.pak", what);
        assert_eq!(fresh.sprite.name, "MAP_BEACON_FARM", "the map opens");
        assert!(
            other.join("props/beacon.prop.png").exists()
                && other.join("maps/beacon_farm.map.txt").exists()
        );
        assert!(fresh.names.iter().any(|(n, _)| n == "PROP_BEACON"));
    }

    #[test]
    fn a_map_of_a_farms_own_ground_names_the_farm_and_isnt_left_out() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("lh-farm-codes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for modding in [false, true] {
            let mut e = Editor::new(store(&dir.join(modding.to_string())), "BARREL");
            if modding {
                e.set_modding();
            }
            for (farm, ground) in [("kd", "[K]\nname Cane\n"), ("sea", "[^]\nname Sea\n")] {
                let file = last_harvest_game::farm_file(farm, true);
                e.store.save_table(&file, ground).unwrap();
            }
            new(&mut e, "map cane");
            e.act(Action::MapFarm(1), false);
            let m = e.map.as_mut().unwrap();
            m.src.ground[5] = b'K';
            m.edited();
            assert_eq!((&m.problem, &m.painters), (&None, &None), "kd is in use");
            e.act(Action::MapFarm(-1), false);
            assert_eq!(e.map_farm, None);
            let says = |e: &Editor| {
                let mut c = Canvas::default();
                e.draw(&mut c);
                let lines = c.shapes.into_iter().filter_map(|s| match s {
                    last_harvest_game::Shape::Text { text, y, .. } if y > CANVAS.y + CANVAS.h => {
                        Some(text)
                    }
                    _ => None,
                });
                lines.collect::<Vec<_>>().join(" ")
            };
            let said = says(&e);
            assert!(
                said.contains(
                    "Ready to play. Only the farm kd has ground K: on any other, as here, it's Dirt"
                ),
                "{said}"
            );
            assert!(
                !last_harvest_game::map_ground()
                    .iter()
                    .any(|(c, _)| *c == b'K')
            );
            e.act(Action::Save, false);
            assert!(!e.said().unwrap().contains("leave it out"));

            let m = e.map.as_mut().unwrap();
            m.src.ground[6] = b'^';
            m.edited();
            assert!(says(&e).contains("Only the farms kd, sea have ground K, ^: on any other"));
            let m = e.map.as_mut().unwrap();
            m.src.ground[7] = b'?';
            m.edited();
            let said = says(&e);
            assert!(
                said.contains("The game would leave it out:")
                    && said.contains("? isn't a ground code"),
                "{said}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_farm_is_made_given_its_own_ground_and_picked_by_a_map_and_a_player() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("lh-farms-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(store(&dir), "DATA_FARM_FIELDS");
        let typed = |e: &mut Editor, ask: Ask, text: &str| {
            e.act(Action::Ask(ask), false);
            text.chars().for_each(|ch| e.key(Key::Char(ch)));
            e.key(Key::Enter);
        };
        typed(&mut e, Ask::Farm, "kd");
        assert!(
            dir.join("farms/kd.txt").exists(),
            "New farm writes it so it lists"
        );
        assert_eq!(
            (e.sprite.name.as_str(), sprite::section(&e.sprite.name)),
            ("DATA_FARMS_KD_FIELDS", "Data/farms")
        );
        typed(&mut e, Ask::Farm, "kd");
        assert!(e.status.as_ref().is_some_and(|s| s.0.contains("already")));

        assert!(e.open_table("DATA_GROUND__63"));
        typed(&mut e, Ask::FarmGround, "kd");
        assert!(
            e.open_table("DATA_FARMS_KD_GROUND__63"),
            "the farm's ground lists with the corn in it"
        );
        typed(&mut e, Ask::Copy, "K");
        e.act(Action::Save, false);
        let ground = std::fs::read_to_string(dir.join("farms/kd.ground.txt")).unwrap();
        assert!(ground.contains("[c]") && ground.contains("[K]"), "{ground}");

        e.open("BARREL");
        new(&mut e, "map cane");
        let has = |code: u8| {
            last_harvest_game::map_ground()
                .iter()
                .any(|(c, _)| *c == code)
        };
        assert!(!has(b'K'));
        for (modding, next) in [(true, "Export all"), (false, "Restart the game")] {
            e.modding = modding;
            e.act(Action::Save, false);
            let said = &e.status.as_ref().unwrap().0;
            assert_eq!(*said, format!("Saved MAP_CANE. {next} to play it."));
        }
        e.act(Action::MapFarm(1), false);
        let painted = has(b'K');
        e.act(Action::MapFarm(1), false);
        assert!(
            painted && !has(b'K'),
            "the map page paints with the farm it picks, then the game's again"
        );

        new(&mut e, "player card kd");
        e.act(Action::PlayerFarm(-1), false);
        assert_eq!(
            last_harvest_game::player_fields(e.sprite.card.as_deref().unwrap())
                .unwrap()
                .farm
                .as_deref(),
            Some("kd")
        );
        e.act(Action::PlayerFarm(1), false);
        assert_eq!(
            last_harvest_game::player_fields(e.sprite.card.as_deref().unwrap())
                .unwrap()
                .farm,
            None,
            "and back to the game's"
        );

        assert!(e.open_table("DATA_FARMS_KD_GROUND__4B"));
        e.act(Action::Delete, false);
        assert!(
            dir.join("farms/kd.ground.txt").exists(),
            "the first press only asks"
        );
        e.act(Action::Delete, false);
        assert!(!dir.join("farms/kd.ground.txt").exists() && e.none_open());
        assert_eq!(e.store.farm_ids(), ["kd"], "the farm's rules stay");
    }
}
