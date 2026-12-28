//! The editor and its two previews, as both the native window and the web page lay them out: the editing pane
//! on the left and the 2.5D view above the map on the right, each 4:3 like the device's screens.

use last_harvest_game::art::{self, ATLAS_W};
use last_harvest_game::{Align, Canvas, SCREEN_H, SCREEN_W, Showcase, night_minutes};

use crate::editor::Editor;
use crate::store::Store;

const SHOWCASE_SEED: u64 = 7;
/// Radians the 2.5D view turns per pane unit dragged.
const TURN: f32 = 0.005;
/// How near and far the 2.5D view comes, as the player's distance from the sprite; below zero they pass it.
const NEAREST: f32 = -12.0;
const FARTHEST: f32 = 200.0;
/// The 2.5D view's switch for the player, as x, y, w, h in the pane.
const PLAYER_SWITCH: [f32; 4] = [SCREEN_W - 300.0, 8.0, 290.0, 48.0];
/// The switch under it for a player facing's ready grenade, shown only for a sprite that wears one.
const GRENADE_SWITCH: [f32; 4] = [SCREEN_W - 300.0, 64.0, 290.0, 48.0];
/// The slider for the time of night in the 2.5D view, which lights the map too.
const NIGHT_BAR: [f32; 4] = [16.0, 122.0, 548.0, 48.0];
/// The map's switch that puts the sprite back where it started, shown once it has moved.
const START_SWITCH: [f32; 4] = [SCREEN_W - 300.0, 64.0, 290.0, 48.0];
/// How far a press on the map strays before it drags the sprite, in pane units.
const STRAY: f32 = 16.0;
/// How near the map's edge a carried sprite comes before the map scrolls, in pane units.
const MAP_EDGE: f32 = 40.0;
/// Pane units a second the map scrolls for each one the pointer is past there, and the most it does.
const MAP_SCROLL: f32 = 5.0;
const MAP_SCROLL_MOST: f32 = 900.0;
/// Room the web page leaves for its toolbar, in CSS pixels: under the panes, or beside them on a phone held sideways.
const TOOLBAR: f32 = 180.0;
const BESIDE: f32 = 220.0;
/// A window with a shorter side than this, in CSS pixels, is a phone's.
const PHONE: f32 = 540.0;
/// The panes on a phone: the tall layout with the editing pane at three quarters size.
const PHONE_PANES: [f32; 2] = [768.0, 864.0];

/// How the web page fits a window, in CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    /// The panes' size, for `Studio::panes`.
    pub panes: [f32; 2],
    /// The part of the panes the canvas shows, smaller than them on a phone.
    pub view: [f32; 2],
    /// Whether the toolbar goes beside the canvas rather than under it.
    pub beside: bool,
}

impl Page {
    /// A tablet's or a computer's window fits the panes whole with the toolbar under them, a wide window twice
    /// as wide as tall and a tall one 8 by 9. Whole on a phone they would draw at a third of their size, so it
    /// shows part of them, near a tablet's size.
    pub fn fit([w, h]: [f32; 2]) -> Self {
        if w.min(h) < PHONE {
            let beside = w > h;
            let room = if beside {
                [w - BESIDE, h]
            } else {
                [w, h - TOOLBAR]
            };
            let view = [0, 1].map(|i| room[i].floor().clamp(100.0, PHONE_PANES[i]));
            return Self {
                panes: PHONE_PANES,
                view,
                beside,
            };
        }
        let room = (h - TOOLBAR).max(200.0);
        let panes = if h > w {
            let w = w.min(room * 8.0 / 9.0).floor();
            [w, (w * 9.0 / 8.0).floor()]
        } else {
            let w = w.min(room * 8.0 / 3.0).floor();
            [w, (w / 2.0).min(room).floor()]
        };
        Self {
            panes,
            view: panes,
            beside: false,
        }
    }

    /// Whether the canvas shows only part of the panes, which two fingers then scroll.
    pub fn scrolls(&self) -> bool {
        self.view != self.panes
    }

    /// `scroll`, the panes' offset under the canvas, kept to where the canvas stays on them.
    pub fn clamp(&self, scroll: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|i| scroll[i].clamp(0.0, (self.panes[i] - self.view[i]).max(0.0)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Edit,
    View,
    Map,
}

pub struct Studio {
    pub editor: Editor,
    showcase: Showcase,
    /// The packed texture with the sprite being edited drawn into the scratch area.
    atlas: Vec<u8>,
    yaw: f32,
    distance: f32,
    zoom: f32,
    /// The map's zoom as a pinch leaves it, before rounding to whole steps.
    map_lens: f32,
    /// The pane a press began in, which keeps the pointer until it lets go.
    held: Option<Pane>,
    /// Minutes after dusk the previews are lit as, and whether its slider is being dragged.
    night: f32,
    on_bar: bool,
    /// How far the sprite has moved over the map from where it started, in map pixels.
    moved: [f32; 2],
    carry: Option<Carry>,
    /// How the previews' labels say to move them.
    pub hints: [&'static str; 2],
    /// Whether the player stands in the previews.
    player: bool,
    /// Whether the previews show the ready grenade on a sprite that wears one.
    grenade: bool,
    /// Whether the previews show a hand-made map rather than the quiet farm.
    on_map: bool,
    /// The ground code whose patch the previews show in place of a map, while its data page is open.
    patch: Option<Patch>,
    /// The light on the open data page, as edited.
    light: Option<Lit>,
    /// Whether the color last opened there is the dawn's, with the time of night it was opened at and the time it set.
    turned: Option<(bool, f32, f32)>,
    /// The quarter of the horizon the view last turned to, for a sky.
    quarter: Option<usize>,
}

impl Studio {
    pub fn new(store: Box<dyn Store>, name: &str) -> Self {
        Self {
            editor: Editor::new(store, name),
            showcase: Showcase::new(SHOWCASE_SEED),
            atlas: art::pixels().to_vec(),
            yaw: Showcase::yaw(),
            distance: 48.0,
            zoom: 2.0,
            map_lens: 2.0,
            held: None,
            night: 0.0,
            on_bar: false,
            moved: [0.0; 2],
            carry: None,
            hints: [
                "drag to turn, scroll to move closer",
                "drag the sprite about, scroll to zoom",
            ],
            player: true,
            grenade: true,
            on_map: false,
            patch: None,
            light: None,
            turned: None,
            quarter: None,
        }
    }

    /// Which pane a point falls in, for a window `size` wide and tall, and where in that pane's 1024x768 canvas.
    pub fn locate(size: [f32; 2], [x, y]: [f32; 2]) -> (Pane, [f32; 2]) {
        let panes = Self::panes(size);
        let (cx, cy) = (x.clamp(0.0, size[0] - 1.0), y.clamp(0.0, size[1] - 1.0));
        let at = panes
            .iter()
            .position(|&[px, py, pw, ph]| cx >= px && cy >= py && cx < px + pw && cy < py + ph)
            .unwrap_or_else(|| {
                let off = |&[px, py, pw, ph]: &[f32; 4]| {
                    let (dx, dy) = (cx - cx.clamp(px, px + pw), cy - cy.clamp(py, py + ph));
                    dx * dx + dy * dy
                };
                (0..panes.len())
                    .min_by(|&a, &b| off(&panes[a]).total_cmp(&off(&panes[b])))
                    .unwrap_or(0)
            });
        let pane = [Pane::Edit, Pane::View, Pane::Map][at];
        let [px, py, pw, ph] = panes[pane as usize];
        (pane, [(x - px) / pw * SCREEN_W, (y - py) / ph * SCREEN_H])
    }

    /// `p` in `pane`'s 1024x768 canvas, even when it lies outside the pane.
    pub fn in_pane(size: [f32; 2], pane: Pane, p: [f32; 2]) -> [f32; 2] {
        let [x, y, w, h] = Self::panes(size)[pane as usize];
        [(p[0] - x) / w * SCREEN_W, (p[1] - y) / h * SCREEN_H]
    }

    /// Where a move to `p` lands: in the pane a press is held in, even past its edge, else the pane under it.
    pub fn locate_move(&self, size: [f32; 2], p: [f32; 2]) -> (Pane, [f32; 2]) {
        match self.held {
            Some(pane) => (pane, Self::in_pane(size, pane, p)),
            None => Self::locate(size, p),
        }
    }

    /// The editing pane, the 2.5D view and the map as x, y, w, h from the top-left of a window `size` big, each four
    /// wide by three tall and the previews at least half the editing pane's size. The previews go down the right, side by
    /// side on the right, or side by side underneath: whichever shows the most.
    pub fn panes([w, h]: [f32; 2]) -> [[f32; 4]; 3] {
        let shape = SCREEN_H / SCREEN_W;
        let tall = h / shape;
        let stacked = {
            let edit = (w / 1.5).min(tall);
            let side = (w - edit).min(tall / 2.0);
            ([edit, side], [[edit, 0.0], [edit, side * shape]])
        };
        let beside = {
            let edit = (w / 2.0).min(tall);
            let side = ((w - edit) / 2.0).min(tall);
            ([edit, side], [[edit, 0.0], [edit + side, 0.0]])
        };
        let under = {
            let edit = w.min(tall / 1.5);
            let side = (w / 2.0).min(tall - edit);
            ([edit, side], [[0.0, edit * shape], [side, edit * shape]])
        };
        let shown = |&([edit, side], _): &([f32; 2], _)| edit * edit + side * side;
        let ([edit, side], at) = [beside, under].into_iter().fold(stacked, |best, next| {
            if shown(&next) > shown(&best) {
                next
            } else {
                best
            }
        });
        let preview = |[x, y]: [f32; 2]| [x, y, side, side * shape];
        [
            [0.0, 0.0, edit, edit * shape],
            preview(at[0]),
            preview(at[1]),
        ]
    }

    /// Moves time on; returns the art texture when the sprite changed, for the renderer to upload.
    pub fn tick(&mut self, dt: f32) -> Option<&[u8]> {
        self.editor.tick(dt);
        self.scroll_map(dt);
        let packed = std::mem::take(&mut self.editor.changed);
        if packed {
            self.pack();
        }
        if let Some(kill) = self.editor.strike.take()
            && let Some(figure) = self.editor.figure()
        {
            if kill {
                self.showcase
                    .kill(figure, self.editor.cause, self.editor.death())
            } else {
                self.showcase.hurt(figure)
            }
        }
        let land_changed = self.editor.take_land_change();
        if let Some(focus) = self.editor.take_map_change() {
            if let Err(e) = self.showcase.show_map(self.editor.map_source()) {
                self.editor.say(e);
            }
            self.showcase.look_at(focus);
            (self.on_map, self.patch) = (true, None);
        } else if self.editor.ground_patch().is_some() {
            self.show_patch(packed, land_changed);
        } else if (self.on_map || land_changed) && !self.editor.shows_map() {
            let _ = self.showcase.show_map(None);
            self.moved = [0.0; 2];
            (self.on_map, self.patch) = (false, None);
        }
        self.show_light();
        self.showcase.lie(self.editor.lying_figure());
        self.showcase.show_crop(self.editor.crop_preview());
        self.showcase
            .swing(last_harvest_game::swing_shown(&self.editor.sprite.name));
        self.showcase.show(
            self.editor.shown(),
            self.editor.stand(),
            self.editor.shown_fps(),
        );
        self.showcase
            .show_sky(self.editor.live_sky(), self.editor.live_sun());
        let quarter = self.editor.sky_quarter();
        if quarter != self.quarter {
            self.quarter = quarter;
            if let Some(q) = quarter {
                self.yaw = (q as f32 + 0.5) * std::f32::consts::FRAC_PI_2;
            }
        }
        art::set_live_detail(self.editor.live_detail());
        art::set_live_alpha(self.editor.live_alpha());
        art::set_live_style(self.editor.live_style());
        art::set_live_tops(self.editor.live_tops());
        art::set_live_backs(self.editor.live_backs());
        let (worn, wears) = self.editor.live_worn();
        last_harvest_game::art::set_live_worn(worn);
        self.showcase.wear_grenade(wears && self.grenade);
        self.showcase.show_player(self.player && !self.on_map);
        self.showcase.at_night(self.night);
        self.showcase.update(dt, self.yaw, self.distance);
        packed.then_some(&self.atlas[..])
    }

    /// Shows a patch of the ground code on the data page as its lines stand, built again when they change or, with
    /// `packed`, the props they name do. `land_changed` is a farm under it that needs laying again. One the game wouldn't read leaves the last that it would.
    fn show_patch(&mut self, packed: bool, land_changed: bool) {
        let Some((text, code)) = self.editor.ground_patch() else {
            return;
        };
        let same = |p: &Patch| p.code == code && p.text == text;
        if !packed && !land_changed && self.patch.as_ref().is_some_and(same) {
            return;
        }
        let last = self.patch.take().filter(|p| p.code == code);
        let went = self.showcase.show_ground(text, code).or_else(|e| {
            let alone = self.editor.section_alone().ok_or(e)?;
            self.showcase.show_ground(&alone, code)
        });
        if went.is_err() && last.is_none() && (self.on_map || land_changed) {
            let _ = self.showcase.show_map(None);
        }
        self.on_map = went.is_ok() || last.is_some_and(|p| p.shown);
        self.moved = [0.0; 2];
        self.patch = Some(Patch {
            text: text.to_string(),
            code,
            shown: self.on_map,
            fault: went.err(),
        });
    }

    /// Sees the previews in the light on the data page as it stands, by the time of night of the color being set. One the
    /// game wouldn't read leaves the last that it would.
    fn show_light(&mut self) {
        let Some(text) = self.editor.light_text() else {
            if self.light.take().is_some() {
                self.showcase.show_light(None);
            }
            if let Some((_, was, set)) = self.turned.take()
                && self.night == set
            {
                self.night = was;
            }
            return;
        };
        let page = &self.editor.sprite.name;
        if self.light.as_ref().is_some_and(|l| l.page != *page) {
            self.light = None;
            self.showcase.show_light(None);
        }
        if self.light.as_ref().is_none_or(|l| l.text != text) {
            let fault = match last_harvest_game::Light::read(&text) {
                Ok(light) => {
                    self.showcase.show_light(Some(light));
                    None
                }
                Err(e) => Some(
                    e.split_once(": ")
                        .map_or(e.clone(), |(_, why)| why.to_string()),
                ),
            };
            let page = page.clone();
            self.light = Some(Lit { page, text, fault });
        }
        let Some(dawn) = self.editor.sets_dawn() else {
            return;
        };
        if self.turned.is_none_or(|(to, ..)| to != dawn) {
            let was = self.turned.map_or(self.night, |(_, was, _)| was);
            let night = if dawn { night_minutes() } else { 0.0 };
            self.set_night(night);
            self.turned = Some((dawn, was, self.night));
        }
    }

    /// What the map pane says of the patch or the light it shows.
    fn patch_label(&self) -> Option<String> {
        if let Some(l) = &self.light {
            return Some(match &l.fault {
                None => "The light as edited".into(),
                Some(why) => format!("The light before the last change: {why}"),
            });
        }
        let p = self.patch.as_ref()?;
        let code = p.code as char;
        Some(match (&p.fault, p.shown) {
            (None, _) => format!("A patch of [{code}] as edited"),
            (Some(why), true) => format!("[{code}] before the last change: {why}"),
            (Some(why), false) => format!("[{code}] can't show: {why}"),
        })
    }

    /// Draws the sprite's frames into the scratch area and points the live sprites at them.
    fn pack(&mut self) {
        // The scratch area, then the rows below every sprite for what it can't hold, then any sheet still free.
        let below = usize::from(art::unused_top()) + 1;
        // No picture crosses from one sheet to the next.
        let sheet = art::ATLAS_H as usize;
        let all_w = ATLAS_W as usize;
        let mut spaces = vec![art::SCRATCH.rect().map(usize::from)];
        spaces.extend((below / sheet..art::SHEETS).map(|k| {
            let top = below.max(k * sheet);
            [0, top, all_w, (k + 1) * sheet - top]
        }));
        self.atlas.truncate(art::pixels().len());
        for &[sx, sy, sw, sh] in &spaces {
            for row in self.atlas[sy * all_w * 4..].chunks_mut(all_w * 4).take(sh) {
                row[sx * 4..(sx + sw) * 4].fill(0);
            }
        }
        let mut rects = Vec::new();
        let mut shelves = vec![[0; 3]; spaces.len()];
        let surfaces = self.editor.surfaces();
        for f in &surfaces {
            let spot = spaces
                .iter()
                .zip(&mut shelves)
                .find_map(|(&[sx, sy, sw, sh], at)| {
                    let [mut x, mut y, mut shelf] = *at;
                    if x + f.w > sw {
                        (x, y, shelf) = (0, y + shelf + 1, 0);
                    }
                    if f.w > sw || y + f.h > sh {
                        return None;
                    }
                    *at = [x + f.w + 1, y, shelf.max(f.h)];
                    Some([sx + x, sy + y])
                });
            let Some([x, y]) = spot else { break };
            let sheets = (y + f.h).div_ceil(sheet) * art::SHEET;
            if self.atlas.len() < sheets {
                self.atlas.resize(sheets, 0);
            }
            for (row, px) in f.px.chunks_exact(f.w.max(1)).enumerate() {
                let i = ((y + row) * all_w + x) * 4;
                self.atlas[i..i + f.w * 4].copy_from_slice(px.as_flattened());
            }
            rects.push([x as u16, y as u16, f.w as u16, f.h as u16]);
        }
        if rects.len() < surfaces.len() {
            let props = self.editor.props_packed();
            if (1..surfaces.len()).contains(&props) {
                self.editor.crowd_out_props();
                return self.pack();
            }
            self.editor
                .say("Too big to preview whole: the frames and views are more than the texture has room for");
        }
        let live = art::set_live(rects, self.atlas.clone());
        self.editor.set_live(live);
    }

    /// The editing pane, the 2.5D view and the map, in the order `panes` places them.
    pub fn canvases(&self) -> [Canvas; 3] {
        let mut edit = Canvas::default();
        if let Some((cam, scale)) = self.editor.map_view() {
            self.showcase.plan(&mut edit, cam, scale);
        }
        self.editor.draw(&mut edit);
        let mut view = self.showcase.top();
        view.label(
            format!("2.5D view: {}", self.hints[0]),
            16.0,
            12.0,
            30.0,
            [1.0, 1.0, 1.0, 0.85],
            Align::Left,
        );
        if let Some(n) = self.showcase.quads().filter(|_| !self.on_map) {
            view.rect(8.0, SCREEN_H - 56.0, 760.0, 48.0, [0.0, 0.0, 0.0, 0.5]);
            view.label(
                format!(
                    "3D: {n} quads, {} vertices; about half face the camera",
                    4 * n
                ),
                16.0,
                SCREEN_H - 48.0,
                28.0,
                [1.0, 1.0, 1.0, 0.9],
                Align::Left,
            );
        }
        let [x, y, w, h] = PLAYER_SWITCH;
        view.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.5]);
        let label = if self.player {
            "Player: shown"
        } else {
            "Player: hidden"
        };
        view.label(
            label,
            x + w / 2.0,
            y + 8.0,
            28.0,
            [1.0, 1.0, 1.0, 0.9],
            Align::Center,
        );
        let [x, y, w, h] = NIGHT_BAR;
        view.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.5]);
        let at = x + w * (self.night / night_minutes()).clamp(0.0, 1.0);
        view.rect(x, y, at - x, h, [1.0, 0.75, 0.3, 0.25]);
        view.rect(at - 3.0, y, 6.0, h, [1.0, 1.0, 1.0, 0.9]);
        view.label(
            self.night_label(),
            x + w / 2.0,
            y + 8.0,
            28.0,
            [1.0, 1.0, 1.0, 0.9],
            Align::Center,
        );
        for b in self.editor.style_switches() {
            let r = b.rect;
            view.rect(r.x, r.y, r.w, r.h, [0.0, 0.0, 0.0, 0.5]);
            view.label(
                b.label,
                r.x + r.w / 2.0,
                r.y + 12.0,
                28.0,
                [1.0, 1.0, 1.0, 0.9],
                Align::Center,
            );
        }
        if self.editor.live_worn().1 {
            let [x, y, w, h] = GRENADE_SWITCH;
            view.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.5]);
            let label = if self.grenade {
                "Grenade: shown"
            } else {
                "Grenade: hidden"
            };
            view.label(
                label,
                x + w / 2.0,
                y + 8.0,
                28.0,
                [1.0, 1.0, 1.0, 0.9],
                Align::Center,
            );
        }
        let mut map = self
            .showcase
            .map(self.zoom, self.carry.as_ref().map(|c| c.from));
        map.label(
            format!("Map at {}x the game's scale: {}", self.zoom, self.hints[1]),
            16.0,
            12.0,
            30.0,
            [1.0, 1.0, 1.0, 0.85],
            Align::Left,
        );
        if let Some(line) = self.patch_label() {
            let (x, w) = (16.0, SCREEN_W - 32.0);
            let size = (28.0 * w / last_harvest_game::text_width(&line, 28.0)).min(28.0);
            map.label(line, x, 48.0, size, [1.0, 1.0, 1.0, 0.85], Align::Left);
        }
        if self.moved != [0.0; 2] && !self.on_map {
            let [x, y, w, h] = START_SWITCH;
            map.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.5]);
            map.label(
                "Back to start",
                x + w / 2.0,
                y + 8.0,
                28.0,
                [1.0, 1.0, 1.0, 0.9],
                Align::Center,
            );
        }
        [edit, view, map]
    }

    pub fn press(&mut self, pane: Pane, p: [f32; 2], right: bool, shift: bool) {
        if pane != Pane::Edit && self.editor.tap_away() {
            return;
        }
        let [x, y, w, h] = PLAYER_SWITCH;
        if pane == Pane::View && (x..x + w).contains(&p[0]) && (y..y + h).contains(&p[1]) {
            self.player = !self.player;
            return;
        }
        let [x, y, w, h] = GRENADE_SWITCH;
        if pane == Pane::View
            && self.editor.live_worn().1
            && (x..x + w).contains(&p[0])
            && (y..y + h).contains(&p[1])
        {
            self.grenade = !self.grenade;
            return;
        }
        if pane == Pane::View && self.editor.press_switch(p) {
            return;
        }
        let [x, y, w, h] = START_SWITCH;
        if pane == Pane::Map
            && self.moved != [0.0; 2]
            && !self.on_map
            && (x..x + w).contains(&p[0])
            && (y..y + h).contains(&p[1])
        {
            self.step(self.moved.map(|v| -v));
            self.moved = [0.0; 2];
            return;
        }
        self.held = Some(pane);
        if pane == Pane::Map && !self.on_map {
            self.carry = self.showcase.shown_at().map(|from| Carry {
                from,
                press: p,
                to: None,
            });
        }
        let [x, y, w, h] = NIGHT_BAR;
        if pane == Pane::View && (x..x + w).contains(&p[0]) && (y..y + h).contains(&p[1]) {
            self.on_bar = true;
            self.slide_night(p[0]);
        }
        if pane == Pane::Edit {
            self.editor.mouse_down(p, right, shift);
        }
    }

    /// The pointer moved to `p` in `pane`, by `dx` pane units across.
    pub fn motion(&mut self, pane: Pane, p: [f32; 2], dx: f32) {
        match self.held {
            Some(Pane::View) if self.on_bar => self.slide_night(p[0]),
            Some(Pane::View) => self.yaw += dx * TURN,
            Some(Pane::Map) => self.drag_sprite(p),
            _ if pane == Pane::Edit => self.editor.drag(p),
            _ => {}
        }
    }

    /// Turns the 2.5D view by `yaw` radians and moves it `closer` units in, as a drag and a scroll there would.
    pub fn turn_view(&mut self, yaw: f32, closer: f32) {
        self.yaw += yaw;
        self.distance = (self.distance - closer).clamp(NEAREST, FARTHEST);
    }

    /// Lights the previews as `minutes` after dusk, up to dawn.
    pub fn set_night(&mut self, minutes: f32) {
        self.night = minutes.clamp(0.0, night_minutes());
    }

    /// Sets the time of night from `x` in the 2.5D view, in steps of ten seconds.
    fn slide_night(&mut self, x: f32) {
        let minutes = (x - NIGHT_BAR[0]) / NIGHT_BAR[2] * night_minutes();
        self.set_night((minutes * 6.0).round() / 6.0);
    }

    fn night_label(&self) -> String {
        let clock = |minutes: f32| {
            let s = (minutes * 60.0).round() as u32;
            format!("{}:{:02}", s / 60, s % 60)
        };
        format!("Night: {} of {}", clock(self.night), clock(night_minutes()))
    }

    /// Moves the sprite `by` map pixels, as far as the map goes.
    pub fn step(&mut self, by: [f32; 2]) {
        self.moving(|s| s.walk(by));
    }

    /// Moves the sprite as far over the map as the pointer, now at `p`, has come since its press.
    fn drag_sprite(&mut self, p: [f32; 2]) {
        let Some(c) = &mut self.carry else { return };
        let by = [p[0] - c.press[0], p[1] - c.press[1]];
        if c.to.is_none() && by[0].hypot(by[1]) < STRAY {
            return;
        }
        c.to = Some([SCREEN_W / 2.0 + by[0], SCREEN_H / 2.0 + by[1]]);
        self.place_carried();
    }

    fn place_carried(&mut self) {
        if let Some((from, to)) = self.carry.as_ref().and_then(|c| Some((c.from, c.to?))) {
            let zoom = self.zoom;
            self.moving(|s| s.place(inside(to), zoom, from));
        }
    }

    /// Scrolls the map toward a sprite dragged to its edge or past it.
    fn scroll_map(&mut self, dt: f32) {
        let Some((from, to)) = self.carry.as_ref().and_then(|c| Some((c.from, c.to?))) else {
            return;
        };
        let held = inside(to);
        let by = [0, 1].map(|i| {
            ((to[i] - held[i]) * MAP_SCROLL).clamp(-MAP_SCROLL_MOST, MAP_SCROLL_MOST) * dt
        });
        if by == [0.0; 2] {
            return;
        }
        let was = self.showcase.shown_at();
        let scrolled = Showcase::scrolled(from, by, self.zoom);
        self.center_map(scrolled);
        self.place_carried();
        // Where the sprite is stopped by the map's end, so is the map.
        if let (Some(was), Some(now)) = (was, self.showcase.shown_at()) {
            self.center_map([0, 1].map(|i| {
                if now[i] == was[i] {
                    from[i]
                } else {
                    scrolled[i]
                }
            }));
        }
    }

    fn center_map(&mut self, from: [f32; 2]) {
        if let Some(c) = &mut self.carry {
            c.from = from;
        }
    }

    fn moving(&mut self, go: impl FnOnce(&mut Showcase)) {
        let was = self.showcase.shown_at();
        go(&mut self.showcase);
        if let (Some(was), Some(now)) = (was, self.showcase.shown_at()) {
            self.moved = [0, 1].map(|i| self.moved[i] + now[i] - was[i]);
        }
    }

    pub fn release(&mut self) {
        self.carry = None;
        self.held = None;
        self.on_bar = false;
        self.editor.mouse_up();
    }

    /// Two fingers spreading `factor` times further apart about `center` in `pane`, and moving by `pan`.
    pub fn pinch(&mut self, pane: Pane, center: [f32; 2], factor: f32, pan: [f32; 2]) {
        match pane {
            Pane::Edit => self.editor.zoom_canvas(center, factor, pan),
            Pane::View => {
                self.distance = (self.distance - 40.0 * (factor - 1.0)).clamp(NEAREST, FARTHEST)
            }
            Pane::Map => {
                self.map_lens = (self.map_lens * factor).clamp(1.0, 6.0);
                self.zoom = self.map_lens.round();
            }
        }
    }

    /// A scroll of `dy` lines over `p` in `pane`.
    pub fn wheel(&mut self, pane: Pane, p: [f32; 2], dy: f32) {
        match pane {
            Pane::Edit => self.editor.wheel(p, dy),
            Pane::View => self.distance = (self.distance - dy * 6.0).clamp(NEAREST, FARTHEST),
            Pane::Map => {
                self.zoom = (self.zoom + dy.signum()).clamp(1.0, 6.0);
                self.map_lens = self.zoom;
            }
        }
    }
}

/// A farm's light on its data page, as the previews last read it.
struct Lit {
    page: String,
    text: String,
    /// Why the game wouldn't read the text.
    fault: Option<String>,
}

/// The ground code the previews show a patch of.
struct Patch {
    /// Its file's text when last built.
    text: String,
    code: u8,
    shown: bool,
    /// Why the game wouldn't read the text.
    fault: Option<String>,
}

/// A press on the map, dragging the sprite over it.
struct Carry {
    /// Where the map stays centered meanwhile, in map pixels.
    from: [f32; 2],
    press: [f32; 2],
    /// Where the drag has the sprite's middle, in pane units; None until the press strays.
    to: Option<[f32; 2]>,
}

/// `p` kept off the map pane's edge.
fn inside(p: [f32; 2]) -> [f32; 2] {
    [
        p[0].clamp(MAP_EDGE, SCREEN_W - MAP_EDGE),
        p[1].clamp(MAP_EDGE, SCREEN_H - MAP_EDGE),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Key;
    use crate::store::FsStore;

    /// Held by each test that packs the live sprites, which the whole process shares.
    fn packing() -> std::sync::MutexGuard<'static, ()> {
        crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn a_tap_on_another_pane_closes_the_naming_box_and_does_nothing_else() {
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-ask-{}", std::process::id()));
        let mut s = Studio::new(
            Box::new(FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        s.editor.key(Key::Char('n'));
        assert!(s.editor.wants_text());
        let [x, y, w, h] = PLAYER_SWITCH;
        s.press(Pane::View, [x + w / 2.0, y + h / 2.0], false, false);
        assert!(
            !s.editor.wants_text() && s.player,
            "the box closes and the switch stays as it was"
        );
    }

    #[test]
    fn the_view_hides_the_player_on_a_tap_and_comes_closer_without_them() {
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-test-{}", std::process::id()));
        let mut s = Studio::new(
            Box::new(FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        let [x, y, w, h] = PLAYER_SWITCH;
        s.press(Pane::View, [x + w / 2.0, y + h / 2.0], false, false);
        assert!(
            !s.player && s.held.is_none(),
            "a tap on the switch, not a drag"
        );
        for _ in 0..40 {
            s.wheel(Pane::View, [500.0, 400.0], 1.0);
        }
        assert_eq!(s.distance, NEAREST);
        assert!(s.distance < 0.0, "past where the player would stand");
    }

    #[test]
    fn the_night_slider_sets_the_time_without_turning_the_view() {
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-night-{}", std::process::id()));
        let mut s = Studio::new(
            Box::new(FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "SKINNY_FRONT",
        );
        let ([x, y, w, h], yaw) = (NIGHT_BAR, s.yaw);
        for b in s.editor.style_switches() {
            assert!(b.rect.y + b.rect.h <= y, "clear of the switches");
        }
        assert_eq!(s.night_label(), "Night: 0:00 of 10:00");
        s.press(Pane::View, [x + w / 2.0, y + h / 2.0], false, false);
        assert_eq!(s.night_label(), "Night: 5:00 of 10:00");
        s.motion(Pane::View, [x + w + 90.0, y + 200.0], 300.0);
        assert_eq!(s.night_label(), "Night: 10:00 of 10:00", "held at dawn");
        assert_eq!(s.yaw, yaw, "the view stays put");
        s.release();
        s.press(Pane::View, [500.0, 500.0], false, false);
        s.motion(Pane::View, [600.0, 500.0], 100.0);
        assert_ne!(s.yaw, yaw, "a drag elsewhere still turns it");
        assert_eq!(s.night_label(), "Night: 10:00 of 10:00");
    }

    #[test]
    fn a_drag_on_the_map_carries_the_sprite_and_the_switch_puts_it_back() {
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-move-{}", std::process::id()));
        let mut s = Studio::new(
            Box::new(FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        s.tick(1.0 / 60.0);
        let at = |s: &Studio| s.showcase.shown_at().unwrap();
        let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.01;
        let (start, middle) = (at(&s), [SCREEN_W / 2.0, SCREEN_H / 2.0]);
        s.press(Pane::Map, [200.0, 200.0], false, false);
        s.motion(Pane::Map, [204.0, 200.0], 4.0);
        s.release();
        assert!(near(at(&s), start), "a click moves nothing");
        s.press(Pane::Map, middle, false, false);
        s.motion(Pane::Map, [middle[0] + 90.0, middle[1]], 90.0);
        let once = at(&s);
        s.motion(Pane::Map, [middle[0] + 180.0, middle[1]], 90.0);
        let twice = at(&s);
        assert!(once[0] > start[0]);
        assert!(
            near(twice, [2.0 * once[0] - start[0], start[1]]),
            "it keeps under the pointer"
        );
        s.tick(0.1);
        assert!(near(at(&s), twice), "the map holds still");
        s.motion(Pane::Map, [SCREEN_W + 100.0, middle[1]], 0.0);
        let edge = at(&s);
        s.tick(0.1);
        let scrolled = at(&s);
        assert!(scrolled[0] > edge[0], "past the edge the map scrolls");
        for _ in 0..600 {
            s.tick(0.1);
        }
        let end = at(&s);
        s.motion(Pane::Map, middle, 0.0);
        assert!(
            at(&s)[0] < end[0],
            "it comes straight back from the map's end"
        );
        s.release();
        let [x, y, w, h] = START_SWITCH;
        s.press(Pane::Map, [x + w / 2.0, y + h / 2.0], false, false);
        assert!(near(at(&s), start));
    }

    #[test]
    fn a_player_facing_switches_its_grenade_in_the_previews_and_a_barrel_has_no_switch() {
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-grenade-{}", std::process::id()));
        let store = || {
            Box::new(FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            })
        };
        let [x, y, w, h] = GRENADE_SWITCH;
        let tap = [x + w / 2.0, y + h / 2.0];
        let mut s = Studio::new(store(), "BARREL");
        s.press(Pane::View, tap, false, false);
        assert!(
            s.grenade && s.held == Some(Pane::View),
            "no switch there, so a drag starts"
        );
        let mut s = Studio::new(store(), "PLAYER_SIDE");
        s.press(Pane::View, tap, false, false);
        assert!(!s.grenade && s.held.is_none());
        for b in s.editor.style_switches() {
            let r = b.rect;
            assert!(r.x + r.w <= x && r.y > 48.0, "clear of the other switches");
        }
    }

    #[test]
    fn the_view_steps_a_sprites_depth_and_outline_on_a_tap_in_one_place() {
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-style-{}", std::process::id()));
        for name in ["SCARECROW", "SKINNY_FRONT"] {
            let store = FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            };
            let mut s = Studio::new(Box::new(store), name);
            let labels = |s: &Studio| {
                let all = s.editor.style_switches().into_iter();
                all.map(|b| b.label).collect::<Vec<_>>()
            };
            assert_eq!(labels(&s), ["Depth: edge", "Outline: none"], "{name}");
            s.press(Pane::View, [150.0, 86.0], false, false);
            s.press(Pane::View, [430.0, 86.0], false, false);
            assert_eq!(labels(&s), ["Depth: black", "Outline: thin"], "{name}");
            assert!(s.held.is_none(), "{name}: taps, not drags");
        }
    }

    #[test]
    fn a_cards_dead_part_has_its_figure_to_lay_down() {
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-dead-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("enemies")).unwrap();
        let sheet: Vec<u8> = (0..16 * 3 * 16 * 5)
            .flat_map(|i| {
                if i % 7 == 0 {
                    [0; 4]
                } else {
                    [200, 100, 50, 255]
                }
            })
            .collect();
        let card = last_harvest_pack::card::write("[ghoul]\nname Ghoul", 48, 80, &sheet).unwrap();
        std::fs::write(dir.join("enemies/ghoul.enemy.png"), card).unwrap();
        let mut s = Studio::new(
            Box::new(FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "CARD_GHOUL_DEAD",
        );
        s.tick(0.1);
        s.tick(0.1);
        assert_eq!(s.editor.sprite.name, "CARD_GHOUL_DEAD");
        assert!(s.editor.dead_part());
        assert!(s.editor.figure().is_some(), "the figure was packed");
        assert!(
            s.editor.lying_figure().is_some_and(|f| f.dead.is_none()),
            "a blank dead part lies as the tipped hurt frame"
        );
    }

    #[test]
    fn a_map_with_more_props_than_the_scratch_area_holds_shows_them_all_and_opens_again() {
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-big-map-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("props")).unwrap();
        let sheet = [200, 40, 40, 255].repeat(3200 * 200);
        for k in 0..3 {
            let text = format!("[big{k}]\nframes 16\n");
            let png = last_harvest_pack::prop::write(&text, 3200, 200, &sheet).unwrap();
            std::fs::write(dir.join(format!("props/big{k}.prop.png")), png).unwrap();
        }
        let mut s = Studio::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        let frames = |name: &str| {
            let all = last_harvest_game::named_props();
            all.into_iter().find(|p| p.name == name).map(|p| p.frames)
        };
        s.editor.remote("POST", "/press", b"New");
        "map yard".chars().for_each(|c| s.editor.key(Key::Char(c)));
        s.editor.key(Key::Enter);
        s.editor.remote("POST", "/press", b"Save");
        s.tick(0.1);
        assert_eq!(
            s.atlas.len(),
            2 * art::SHEET,
            "on the sheet players' sprites take"
        );
        for k in 0..3 {
            let name = format!("PROP_BIG{k}");
            let art = frames(&name).expect("packed")[15];
            let [x, y, w, h] = art.rect().map(usize::from);
            let last = ((y + h - 1) * ATLAS_W as usize + x + w - 1) * 4;
            assert_eq!((w, h), (200, 200));
            assert_eq!(s.atlas[last..last + 4], [200, 40, 40, 255], "{name}");
        }
        assert_eq!(s.editor.remote("POST", "/open/BARREL", b"").0, 200);
        s.tick(0.1);
        assert!(frames("PROP_BIG0").is_none());
        assert_eq!(s.atlas.len(), art::SHEET);
        assert_eq!(s.editor.remote("POST", "/open/MAP_YARD", b"").0, 200);
        s.tick(0.1);
        assert!(frames("PROP_BIG2").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn any_page_stands_on_the_packs_own_farm_unless_its_pictures_need_the_room() {
        use crate::store::Store;
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-land-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("props")).unwrap();
        let keep = |id: &str, frames: u32, side: u32| {
            let sheet = [200, 40, 40, 255].repeat((frames * side * side) as usize);
            let text = format!("[{id}]\nframes {frames}\n");
            let png = last_harvest_pack::prop::write(&text, frames * side, side, &sheet).unwrap();
            std::fs::write(dir.join(format!("props/{id}.prop.png")), png).unwrap();
        };
        keep("sand", 1, 16);
        keep("spare", 1, 16);
        // As many as fill the texture but for less than one more's frames.
        let fit = |w: u16, h: u16| (usize::from(w) + 1) / 201 * ((usize::from(h) + 1) / 201);
        let [.., w, h] = art::SCRATCH.rect();
        let (across, down) = (ATLAS_W as u16, art::ATLAS_H as u16);
        let sheets = fit(across, down - art::unused_top() - 1) + fit(across, down);
        let bigs = (fit(w, h) + sheets) / 16;
        (0..bigs).for_each(|k| keep(&format!("big{k}"), 16, 200));
        let store = FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let own = store.read_table("ground.txt").unwrap();
        let sandy = own.replacen("art DIRT\n", "art PROP_SAND\n", 1);
        assert_ne!(sandy, own);
        let codes = ('A'..='Z').filter(|c| !own.contains(&format!("[{c}]")));
        let more = codes.take(bigs).enumerate();
        let more = more.map(|(k, c)| format!("\n[{c}]\nname Big\nart PROP_BIG{k}\ncell open\n"));
        let sandy = sandy + &more.collect::<String>();
        store.save_table("ground.txt", &sandy).unwrap();
        let mut s = Studio::new(Box::new(store), "BARREL");
        let sand = || {
            let all = last_harvest_game::named_props();
            all.iter()
                .find(|p| p.name == "PROP_SAND")
                .map(|p| p.frames[0])
        };
        let lays_sand = |s: &mut Studio, page: &str| {
            assert_eq!(
                s.editor.remote("POST", &format!("/open/{page}"), b"").0,
                200
            );
            s.tick(0.1);
            let [_, _, map] = s.canvases();
            sand().is_some_and(|sand| {
                map.shapes
                    .iter()
                    .any(|q| matches!(q, last_harvest_game::Shape::Art { art, .. } if *art == sand))
            })
        };
        for page in ["BARREL", "PROP_SPARE", "PROP_SAND", "HOUSE"] {
            assert!(lays_sand(&mut s, page), "{page}");
            assert_eq!(
                s.editor.props_packed(),
                1 + 16 * bigs,
                "only what the farm names"
            );
        }
        let open = s.editor.shown()[0].rect();
        assert_ne!(
            Some(open),
            sand().map(|a| a.rect()),
            "beside the farm's props"
        );
        s.editor.remote("POST", "/click?x=3&y=3", b"");
        s.tick(0.1);
        assert_eq!(
            s.editor.props_packed(),
            1 + 16 * bigs,
            "a stroke keeps them"
        );
        s.editor.key(Key::Undo);

        assert!(!lays_sand(&mut s, "PROP_BIG0"), "it needs their room");
        assert_eq!((s.editor.props_packed(), sand()), (0, None));
        assert_eq!(s.editor.shown()[0].rect()[2..], [200; 2]);
        assert!(lays_sand(&mut s, "BARREL"), "and gives it back");
        last_harvest_game::set_map_ground(&own).unwrap();
        last_harvest_game::set_props(Vec::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_open_crop_piece_stands_live_with_the_others_saved_in_both_previews() {
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-crop-{}", std::process::id()));
        let mut s = Studio::new(
            Box::new(FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "CORN_TOP",
        );
        s.tick(0.1);
        let crop = s.editor.crop_preview().expect("packed");
        let (top, middle, bottom) = crop.flat.clone();
        for (frames, name) in [
            (&top, "CORN_TOP"),
            (&middle, "CORN"),
            (&bottom, "CORN_BOTTOM"),
        ] {
            let packed = art::ALL.iter().find(|(n, _)| *n == name).unwrap().1;
            assert_eq!(frames.len(), packed.len(), "every frame of {name}");
        }
        assert_eq!(
            crop.standing,
            (top.clone(), bottom.clone(), bottom.clone()),
            "corn stands whole stalks in 3D"
        );
        assert!(
            crop.sway.degrees > 0.0 && crop.tall == 3,
            "tall, and swaying"
        );
        assert_eq!(top[0], s.editor.shown()[0], "the open sprite stands live");
        assert!(
            middle
                .iter()
                .chain(&bottom)
                .all(|a| a.0 as usize >= art::count() && !top.contains(a)),
            "the others packed from their saved frames"
        );
        let [_, view, map] = s.canvases();
        let drawn: Vec<art::Art> = map
            .shapes
            .iter()
            .filter_map(|sh| {
                if let last_harvest_game::Shape::Art { art, .. } = sh {
                    Some(*art)
                } else {
                    None
                }
            })
            .collect();
        assert!(
            [&top, &middle, &bottom]
                .iter()
                .all(|p| p.iter().any(|a| drawn.contains(a))),
            "the map stacks every piece"
        );
        assert!(view.cards.is_some_and(|c| !c.cards.is_empty()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_ground_codes_page_shows_a_patch_of_it_as_edited_and_leaves_the_games_ground() {
        let _live = packing();
        // Another test's thread may add codes of its own, but never this one.
        let untouched = || {
            let all = last_harvest_game::map_ground();
            all.iter().all(|(c, _)| *c != b'^')
        };
        for modding in [false, true] {
            let dir =
                std::env::temp_dir().join(format!("studio-patch-{modding}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("props")).unwrap();
            let sheet = [20, 60, 200, 255].repeat(32 * 16);
            let png = last_harvest_pack::prop::write("[deep]\nframes 2\n", 32, 16, &sheet);
            std::fs::write(dir.join("props/deep.prop.png"), png.unwrap()).unwrap();
            let store = FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            };
            let farm = "[^]\nname Sea\nart DIRT\n";
            crate::store::Store::save_table(&store, "farms/kd.ground.txt", farm).unwrap();
            let mut s = Studio::new(Box::new(store), "BARREL");
            if modding {
                s.editor.set_modding();
            }
            s.tick(0.1);
            let drawn = |s: &Studio, pane: usize| {
                let shapes = s.canvases()[pane].shapes.clone().into_iter();
                shapes
                    .filter_map(|sh| match sh {
                        last_harvest_game::Shape::Art { art, .. } => Some(art),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            let any = |s: &Studio, of: &[art::Art]| drawn(s, 2).iter().any(|a| of.contains(a));
            let line = |s: &mut Studio, l: &str| {
                assert_eq!(s.editor.remote("POST", "/press", b"Add line").0, 200);
                s.editor.set_text(l);
                s.editor.key(Key::Enter);
                s.tick(0.1);
            };
            for page in ["DATA_GROUND__67", "DATA_FARMS_KD_GROUND__5E"] {
                assert_eq!(
                    s.editor.remote("POST", &format!("/open/{page}"), b"").0,
                    200
                );
                s.tick(0.1);
                assert!(s.on_map && !any(&s, &art::PATH[..15]), "{page}");
                line(&mut s, "edge PATH");
                assert!(s.editor.unsaved() && any(&s, &art::PATH[..15]), "{page}");
                line(&mut s, "fps nope");
                assert!(any(&s, &art::PATH[..15]), "the last that reads stays");
                assert!(s.patch_label().unwrap().contains("fps is 0 to 60"));
                s.editor.key(Key::Undo);
                s.editor.key(Key::Undo);
                s.tick(0.1);
                assert!(!any(&s, &art::PATH[..15]), "undo shows too");

                s.editor.remote("POST", "/press", b"DataPick(1, 0)");
                assert_eq!(s.editor.remote("POST", "/press", b"PROP_DEEP").0, 200);
                line(&mut s, "fps 5");
                let deep = last_harvest_game::named_props()[0].frames;
                let seen: Vec<bool> = (0..4)
                    .map(|_| {
                        s.tick(0.2);
                        any(&s, &deep[..1])
                    })
                    .collect();
                assert!(any(&s, deep) && seen[0] != seen[1], "it plays: {seen:?}");
                assert!(untouched());
                s.editor.remote("POST", "/press", b"Revert");
            }
            assert_eq!(s.editor.remote("POST", "/open/BARREL", b"").0, 200);
            s.tick(0.1);
            assert!(!s.on_map && s.patch.is_none());
            assert!(untouched());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_light_page_lights_the_previews_as_typed_and_leaves_the_games_light() {
        let _live = packing();
        for modding in [false, true] {
            let dir =
                std::env::temp_dir().join(format!("studio-light-{modding}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let store = FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            };
            let farm = last_harvest_game::built_in_table("farm.txt").unwrap();
            let kd = farm.replace("\nfog 0.07 0.08 0.12", "\nfog 0.9 0.5 0.1");
            assert_ne!(kd, farm);
            crate::store::Store::save_table(&store, "farms/kd.txt", &kd).unwrap();
            let mut s = Studio::new(Box::new(store), "BARREL");
            if modding {
                s.editor.set_modding();
            }
            s.set_night(2.0);
            s.tick(0.1);
            let fog = |s: &Studio| s.canvases()[1].cards.as_ref().unwrap().fog;
            let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.001);
            let games = fog(&s);
            for (page, own) in [
                ("DATA_FARM_LIGHT", games),
                ("DATA_FARMS_KD_LIGHT", [0.9, 0.5, 0.1]),
            ] {
                let post = |s: &mut Studio, path: &str, body: &str| {
                    let (status, _, said, _) = s.editor.remote("POST", path, body.as_bytes());
                    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&said));
                    s.tick(0.1);
                };
                post(&mut s, &format!("/open/{page}"), "");
                assert!(near(fog(&s), own), "{page}");
                assert!(!s.editor.unsaved());
                post(&mut s, "/press", "DataEdit(0)");
                assert_eq!(s.night, 0.0, "a night's color shows at night");
                post(&mut s, "/text", "0.2 0.4 0.6");
                assert!(near(fog(&s), [0.2, 0.4, 0.6]), "before Enter");
                post(&mut s, "/text", "0.2 0.4");
                assert!(near(fog(&s), [0.2, 0.4, 0.6]), "the last that reads stays");
                assert!(s.patch_label().unwrap().contains("fog is RED GREEN BLUE"));
                post(&mut s, "/key/escape", "");
                assert!(near(fog(&s), own), "{page}");
                post(&mut s, "/press", "DataTint(1)");
                post(&mut s, "/press", "DataHex");
                post(&mut s, "/text", "FF0033");
                assert_eq!(s.night, night_minutes(), "a dawn's color shows at dawn");
                assert!(near(fog(&s), [1.0, 0.0, 0.2]));
                post(&mut s, "/key/enter", "");
                assert!(s.editor.unsaved() && near(fog(&s), [1.0, 0.0, 0.2]));
                s.set_night(0.0);
                s.tick(0.1);
                assert!(near(fog(&s), own), "the slider still moves");
                post(&mut s, "/press", "Revert");
                post(&mut s, "/open/BARREL", "");
                assert!(near(fog(&s), games), "{page}");
                assert!(s.light.is_none() && s.patch_label().is_none());
                assert_eq!(s.night, 0.0, "a time set by hand stays");
                post(&mut s, &format!("/open/{page}"), "");
                s.set_night(2.0);
                post(&mut s, "/press", "DataTint(1)");
                post(&mut s, "/open/BARREL", "");
                assert_eq!(s.night, 2.0, "one the page set goes back");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn points_land_in_the_pane_under_them_wide_or_tall() {
        assert_eq!(
            Studio::locate([1536.0, 768.0], [512.0, 384.0]),
            (Pane::Edit, [512.0, 384.0])
        );
        assert_eq!(
            Studio::locate([1536.0, 768.0], [1280.0, 576.0]),
            (Pane::Map, [512.0, 384.0])
        );
        assert_eq!(
            Studio::locate([800.0, 900.0], [400.0, 300.0]),
            (Pane::Edit, [512.0, 384.0])
        );
        assert_eq!(
            Studio::locate([800.0, 900.0], [200.0, 750.0]),
            (Pane::View, [512.0, 384.0])
        );
        assert_eq!(
            Studio::locate([800.0, 900.0], [600.0, 750.0]),
            (Pane::Map, [512.0, 384.0])
        );
        assert_eq!(
            Studio::locate([1536.0, 768.0], [1600.0, 100.0]).0,
            Pane::View,
            "past the window's edge, the pane nearest"
        );
    }

    #[test]
    fn the_panes_keep_their_shape_inside_any_window_and_never_overlap() {
        let sizes = [
            [1536.0, 768.0],
            [1924.0, 517.0],
            [2560.0, 720.0],
            [1000.0, 900.0],
            [800.0, 900.0],
            [500.0, 1400.0],
            [400.0, 300.0],
        ];
        for [w, h] in sizes {
            let panes = Studio::panes([w, h]);
            for (i, &[x, y, pw, ph]) in panes.iter().enumerate() {
                assert!(
                    (pw / ph - SCREEN_W / SCREEN_H).abs() < 0.01,
                    "{w}x{h}: {panes:?}"
                );
                assert!(
                    x >= 0.0 && y >= 0.0 && x + pw <= w + 0.1 && y + ph <= h + 0.1,
                    "{w}x{h}: {panes:?}"
                );
                assert!(pw + 0.1 >= panes[0][2] / 2.0, "{w}x{h}: {panes:?}");
                for &[x2, y2, w2, h2] in &panes[i + 1..] {
                    assert!(
                        x + pw <= x2 + 0.1
                            || x2 + w2 <= x + 0.1
                            || y + ph <= y2 + 0.1
                            || y2 + h2 <= y + 0.1,
                        "{w}x{h}: {panes:?}"
                    );
                }
            }
        }
        let [_, view, map] = Studio::panes([1924.0, 517.0]);
        assert!(
            view[1] == map[1] && view[2] > 600.0,
            "side by side when there's room"
        );
    }

    #[test]
    fn a_phone_shows_part_of_the_panes_near_a_tablets_size_and_scrolls_them() {
        let tablet = Page::fit([1180.0, 820.0]);
        assert_eq!(
            tablet,
            Page {
                panes: [1180.0, 590.0],
                view: [1180.0, 590.0],
                beside: false
            }
        );
        assert!(!tablet.scrolls());
        assert_eq!(Page::fit([820.0, 1180.0]).panes, [820.0, 922.0]);
        assert!(
            !Page::fit([1280.0, 600.0]).scrolls(),
            "a short computer window still shows the panes whole"
        );
        let upright = Page::fit([390.0, 844.0]);
        assert_eq!(
            upright,
            Page {
                panes: PHONE_PANES,
                view: [390.0, 664.0],
                beside: false
            }
        );
        let sideways = Page::fit([844.0, 390.0]);
        assert_eq!(
            sideways,
            Page {
                panes: PHONE_PANES,
                view: [624.0, 390.0],
                beside: true
            }
        );
        for page in [upright, sideways] {
            assert!(page.scrolls());
            let edit = Studio::panes(page.panes)[Pane::Edit as usize];
            assert!(
                edit[2] / SCREEN_W >= 0.75,
                "the editing pane draws at three quarters size"
            );
            assert_eq!(page.clamp([-5.0, -5.0]), [0.0, 0.0]);
            let end = page.clamp([1e4, 1e4]);
            assert_eq!(
                [0, 1].map(|i| end[i] + page.view[i]),
                page.panes,
                "scrolled to the end, the canvas ends with the panes"
            );
        }
        assert_eq!(
            Studio::locate(sideways.panes, [700.0, 700.0]).0,
            Pane::Map,
            "the previews stay under the editing pane"
        );
    }

    #[test]
    fn a_held_press_keeps_its_pane_past_the_edge() {
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-held-{}", std::process::id()));
        let mut s = Studio::new(
            Box::new(FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        s.press(Pane::Edit, [500.0, 700.0], false, false);
        let (pane, p) = s.locate_move([800.0, 900.0], [400.0, 650.0]);
        assert_eq!(
            pane,
            Pane::Edit,
            "a stroke dragged down onto the previews stays a stroke"
        );
        assert!(p[1] > SCREEN_H);
        s.release();
        assert_eq!(s.locate_move([800.0, 900.0], [400.0, 650.0]).0, Pane::Map);
    }

    #[test]
    fn the_view_counts_the_quads_the_sprite_draws() {
        let _live = packing();
        let dir = std::env::temp_dir().join(format!("studio-quads-{}", std::process::id()));
        let mut s = Studio::new(
            Box::new(FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        let count = |s: &mut Studio| {
            s.tick(0.0);
            let [_, view, _] = s.canvases();
            view.shapes.iter().find_map(|sh| match sh {
                last_harvest_game::Shape::Text { text, .. } => text
                    .strip_prefix("3D: ")?
                    .split(' ')
                    .next()?
                    .parse::<usize>()
                    .ok(),
                _ => None,
            })
        };
        assert!(
            count(&mut s).is_some_and(|n| n > 1),
            "a barrel stands as a solid of many quads"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
