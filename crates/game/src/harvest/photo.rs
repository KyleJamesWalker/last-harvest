//! Photo mode: the paused run held still, horde and all, while the camera turns, zooms and rises round the player,
//! or walks off on its own through the frozen night.

// Drawing only: nothing here may feed Harvest::update, so std's float functions are fine.
#![allow(clippy::disallowed_methods)]

use super::juice::{CORPSE_FALL, Corpse};
use super::map::TILE;
use super::{Facing, Flow, Harvest, ME, PAUSE_PHOTO, Zombie, len, map_scale, norm, sub, view3d};
use crate::art::{self, Art, Stand};
use crate::icon::Orbit;
use crate::scene3d::CardScene;
use crate::{Align, Buttons, Canvas, Color, Frame, Input, SCREEN_H, SCREEN_W, Sfx};

const MIN_ZOOM: f32 = 1.0;
const GUIDE: Color = [1.0, 1.0, 0.6, 0.6];
const HELP: Color = [0.85, 0.85, 0.9, 1.0];
/// How far through the night, 0 to 1, as the sky counts toward dawn.
const TIMES: [(&str, f32); 5] = [
    ("Midnight", 0.0),
    ("Small hours", 0.3),
    ("First light", 0.55),
    ("Daybreak", 0.8),
    ("Dawn", 1.0),
];
/// Where the fog starts and where it is whole, as fractions of the view's reach; None leaves the run's own.
const FOGS: [(&str, Option<[f32; 2]>); 5] = [
    ("Clear", Some([0.8, 1.0])),
    ("Thin", Some([0.55, 1.0])),
    ("Usual", None),
    ("Thick", Some([0.2, 0.7])),
    ("Pea soup", Some([0.03, 0.4])),
];
const USUAL_FOG: usize = 2;
/// The lantern's reach, times the run's own.
const LANTERNS: [(&str, f32); 5] = [
    ("Out", 0.0),
    ("Dim", 0.5),
    ("Usual", 1.0),
    ("Bright", 1.6),
    ("Blazing", 2.5),
];
const USUAL_LANTERN: usize = 2;

/// How far ahead of the player the camera looks, in map pixels, and the zombies R2 picks from round there.
const FOCUS: f32 = 4.0 * TILE;
const PICKS: usize = 8;
const PICK_REACH: f32 = 16.0 * TILE;
/// How fast the cross where props drop slides, in map pixels a second, and how far from the player it goes.
const PLACE_SPEED: f32 = 6.0 * TILE;
const PLACE_REACH: f32 = 12.0 * TILE;
/// Radians a second Left or Right turns a posed zombie, and Up or Down a dropped prop.
const POSE_TURN: f32 = 3.0;
/// How far behind the player the camera stands, in map pixels.
const BACK: f32 = view3d::CAMERA_BACK * TILE;
/// The game's props R2 drops, by name and sprite; players' props loaded follow them, and then a choice that takes
/// back the one dropped last.
const PROPS: [(&str, &str); 21] = [
    ("Barrier", "BARRIER"),
    ("Barrel", "BARREL"),
    ("Tank", "TANK"),
    ("Hay bale", "HAY"),
    ("Haystack", "HAY_STACK"),
    ("Scarecrow", "SCARECROW"),
    ("Tombstone", "TOMBSTONE"),
    ("Sign", "SIGN"),
    ("Mailbox", "MAILBOX"),
    ("Skull fence", "SKULL_FENCE"),
    ("Dead tree", "DEAD_TREE"),
    ("Tall tree", "TALL_TREE"),
    ("Stump", "STUMP"),
    ("Log", "LOG"),
    ("Bush", "BUSH"),
    ("Corpse", "CORPSE"),
    ("Gas pump", "GAS_PUMP"),
    ("Tractor", "TRACTOR"),
    ("Truck", "TRUCK"),
    ("Car", "CAR_H"),
    ("Wreck", "WRECK_H"),
];

/// The photo mode setting R2 changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Setting {
    Time,
    Fog,
    Lantern,
    Pose,
    Props,
    Place,
    Walk,
}

impl Setting {
    const ALL: [Self; 7] = [
        Self::Time,
        Self::Fog,
        Self::Lantern,
        Self::Pose,
        Self::Props,
        Self::Place,
        Self::Walk,
    ];

    fn next(self) -> Self {
        Self::ALL[(Self::ALL.iter().position(|&s| s == self).unwrap_or(0) + 1) % Self::ALL.len()]
    }
}

#[derive(Clone)]
pub(super) struct Photo {
    /// The player's heading, which the camera turns back to on leaving.
    heading: f32,
    guides: bool,
    setting: Setting,
    /// An index into TIMES, or None for the run's own time.
    time: Option<usize>,
    fog: usize,
    lantern: usize,
    /// The zombie being posed, by its place in the frozen horde.
    picked: Option<usize>,
    /// Each posed zombie as the run left it, put back on leaving.
    posed: Vec<(usize, Zombie)>,
    /// The posed zombies lying dead, each drawn as a corpse laid after the run's own.
    lying: Vec<usize>,
    /// How many corpses the run had, so photo mode's own come off on leaving.
    corpses: usize,
    /// Up (-1) or Down (1) held last frame, so a held push steps one frame.
    pushed: i8,
    /// The props R2 can drop, by name and sprite.
    choices: Vec<(String, Art)>,
    /// The one R2 drops, an index into `choices`, or past them to take back the last dropped.
    prop: usize,
    /// Left (-1) or Right (1) held last frame, so a held push chooses once.
    swung: i8,
    /// Props dropped into the picture, last dropped last; never in the run's map.
    props: Vec<Dropped>,
    /// Where the next prop drops, in map pixels, once moved; else where the camera looks.
    spot: Option<[f32; 2]>,
    /// The props dropped in a row since the cross last moved.
    row: Option<Row>,
    /// Where the camera stands on the ground, in map pixels, once walked away from the player.
    walk: Option<[f32; 2]>,
}

/// A row of props dropped one after another across a camera looking along `yaw`: its right and left ends, and the
/// side being filled, 0 for the right and 1 for the left.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    ends: [[f32; 2]; 2],
    side: usize,
    yaw: f32,
}

/// A prop photo mode dropped: its place in the choices, its sprite and how that stands, the middle of its foot in map
/// pixels, and how far it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Dropped {
    kind: usize,
    art: Art,
    stand: Stand,
    at: [f32; 2],
    angle: f32,
}

/// The first frame of a sprite by name, or a blank where a mod's art lacks it.
fn sprite(name: &str) -> Art {
    art::ALL
        .iter()
        .find(|(n, _)| *n == name)
        .and_then(|(_, f)| f.first().copied())
        .unwrap_or(art::WHITE)
}

/// What R2 can drop: the game's props, then each player's prop loaded that stands in 3D, by its first frame.
fn choices() -> Vec<(String, Art)> {
    let own = PROPS.iter().map(|&(name, s)| (name.to_string(), sprite(s)));
    let theirs = super::props::props()
        .into_iter()
        .filter_map(|n| Some((prop_title(&n.name), *n.frames.first()?)));
    own.chain(theirs.filter(|&(_, a)| draws(a))).collect()
}

/// `PROP_RUSTY_TANK` as "Rusty tank".
fn prop_title(name: &str) -> String {
    let words = name
        .strip_prefix(super::props::PREFIX)
        .unwrap_or(name)
        .replace('_', " ")
        .to_lowercase();
    let mut chars = words.chars();
    chars
        .next()
        .map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

/// Whether sprite `a` stands in the 3D view once dropped.
fn draws(a: Art) -> bool {
    let mut cards = Vec::new();
    if a != art::WHITE && a.w() > 0.0 && a.h() > 0.0 {
        view3d::dropped(
            &mut cards,
            glam::Vec3::new(0.0, 2.0, 4.0),
            a,
            view3d::drop_stand(a),
            [0.0; 2],
            0.0,
        );
    }
    !cards.is_empty()
}

/// Which way a push of `v` points: -1, 0 or 1.
fn push_of(v: f32) -> i8 {
    if v < -0.5 { -1 } else { (v > 0.5) as i8 }
}

impl Photo {
    fn new(heading: f32) -> Self {
        Self {
            heading,
            guides: true,
            setting: Setting::Time,
            time: None,
            fog: USUAL_FOG,
            lantern: USUAL_LANTERN,
            picked: None,
            posed: Vec::new(),
            lying: Vec::new(),
            corpses: 0,
            pushed: 0,
            choices: choices(),
            prop: 0,
            swung: 0,
            props: Vec::new(),
            spot: None,
            row: None,
            walk: None,
        }
    }

    /// Steps the chosen setting to its next value, after the last back round to the first.
    fn change(&mut self) {
        match self.setting {
            Setting::Time => {
                self.time = match self.time {
                    None => Some(0),
                    Some(i) if i + 1 < TIMES.len() => Some(i + 1),
                    Some(_) => None,
                }
            }
            Setting::Fog => self.fog = (self.fog + 1) % FOGS.len(),
            Setting::Lantern => self.lantern = (self.lantern + 1) % LANTERNS.len(),
            Setting::Pose | Setting::Props | Setting::Place | Setting::Walk => {}
        }
    }

    /// Drops the chosen prop at `at`, its front toward a camera looking along `yaw`, or takes back the last.
    fn drop_prop(&mut self, at: [f32; 2], yaw: f32) {
        if let Some(&(_, art)) = self.choices.get(self.prop) {
            self.props.push(Dropped {
                kind: self.prop,
                art,
                stand: view3d::drop_stand(art),
                at,
                angle: yaw + std::f32::consts::FRAC_PI_2,
            });
        } else {
            self.props.pop();
        }
    }

    /// Drops the chosen prop at the cross, or where the camera looks, and steps the cross past the row's end on the
    /// side being filled, the camera's right first; where `keep` holds that back, past the other end, and where both
    /// are held back it stays.
    fn drop_at_mark(&mut self, focus: [f32; 2], yaw: f32, keep: impl Fn([f32; 2]) -> [f32; 2]) {
        let (at, before) = (self.spot.unwrap_or(focus), self.props.len());
        self.drop_prop(at, yaw);
        let Some(d) = self.props.get(before) else {
            return;
        };
        let step = d.art.w().max(d.art.h()).max(TILE) + TILE / 2.0;
        let mut row = self.row.filter(|r| r.yaw == yaw).unwrap_or(Row {
            ends: [at; 2],
            side: 0,
            yaw,
        });
        row.ends[row.side] = at;
        let past = |row: &Row| {
            let (from, k) = (row.ends[row.side], if row.side == 0 { 1.0 } else { -1.0 });
            let next = keep([
                from[0] - yaw.sin() * step * k,
                from[1] + yaw.cos() * step * k,
            ]);
            (len(sub(next, from)) > step / 2.0).then_some(next)
        };
        let next = past(&row).or_else(|| {
            row.side = 1 - row.side;
            past(&row)
        });
        (self.spot, self.row) = (Some(next.unwrap_or(at)), Some(row));
    }

    /// Slides the cross by `[x, y]` of the stick or d-pad for `dt` seconds, Up away from a camera looking along `yaw`.
    fn slide_mark(
        &mut self,
        [x, y]: [f32; 2],
        dt: f32,
        focus: [f32; 2],
        yaw: f32,
        keep: impl Fn([f32; 2]) -> [f32; 2],
    ) {
        if x == 0.0 && y == 0.0 {
            return;
        }
        let (at, (s, c), v) = (self.spot.unwrap_or(focus), yaw.sin_cos(), PLACE_SPEED * dt);
        (self.spot, self.row) = (
            Some(keep([
                at[0] + (-s * x - c * y) * v,
                at[1] + (c * x - s * y) * v,
            ])),
            None,
        );
    }

    /// Walks the camera `ahead` and `aside` (-1 to 1, right) for `dt` seconds along a view looking along `yaw`, from
    /// where it stands behind the player at `pos` if it hasn't walked yet, kept on a map `size` pixels across.
    fn step_walk(
        &mut self,
        [aside, ahead]: [f32; 2],
        dt: f32,
        pos: [f32; 2],
        yaw: f32,
        size: [f32; 2],
    ) {
        if aside == 0.0 && ahead == 0.0 {
            return;
        }
        let (s, c) = yaw.sin_cos();
        let at = self.walk.unwrap_or([pos[0] - c * BACK, pos[1] - s * BACK]);
        let v = crate::tuning::tuning().photo_walk * dt;
        let to = [
            at[0] + (c * ahead - s * aside) * v,
            at[1] + (s * ahead + c * aside) * v,
        ];
        self.walk =
            Some([0, 1].map(|k| to[k].clamp(TILE / 2.0, (size[k] - TILE / 2.0).max(TILE / 2.0))));
    }

    /// Chooses the next prop on a fresh push of `x` left or right, and turns the last dropped by `turn` radians.
    fn handle_prop(&mut self, x: f32, turn: f32) {
        let push = push_of(x);
        if push != 0 && push != self.swung {
            let n = self.choices.len() + 1;
            self.prop = (self.prop + if push < 0 { n - 1 } else { 1 }) % n;
        }
        self.swung = push;
        if let Some(d) = self.props.last_mut() {
            d.angle += turn;
        }
    }

    /// The time of night photo mode sets, if any.
    pub(super) fn night(&self) -> Option<f32> {
        self.time.map(|i| TIMES[i].1)
    }

    /// Thins or thickens the fog and turns the lantern up or down.
    fn light(&self, scene: &mut CardScene) {
        if let Some([near, far]) = FOGS[self.fog].1 {
            let reach = scene.fog_range[1];
            scene.fog_range = [near * reach, far * reach];
        }
        scene.light_range = (scene.light_range * LANTERNS[self.lantern].1).max(0.01);
    }

    /// Each setting and its value in two lines, the chosen one in brackets; `posing` names the picked zombie, `place`
    /// says where the next prop drops and `walk` where the camera stands.
    fn settings_lines(&self, posing: &str, place: &str, walk: &str) -> [String; 2] {
        let time = self.time.map_or("Now", |i| TIMES[i].0);
        let prop = self
            .choices
            .get(self.prop)
            .map_or("Take back", |p| p.0.as_str());
        let props = format!("{prop} ({} in)", self.props.len());
        let rows = [
            (Setting::Time, "Time", time),
            (Setting::Fog, "Fog", FOGS[self.fog].0),
            (Setting::Lantern, "Lantern", LANTERNS[self.lantern].0),
            (Setting::Pose, "Pose", posing),
            (Setting::Props, "Props", props.as_str()),
            (Setting::Place, "Place", place),
            (Setting::Walk, "Walk", walk),
        ];
        let rows: Vec<String> = rows
            .iter()
            .map(|&(s, name, value)| {
                if s == self.setting {
                    format!("[{name}: {value}]")
                } else {
                    format!("{name}: {value}")
                }
            })
            .collect();
        [rows[..3].join("  "), rows[3..].join("  ")]
    }
}

/// What photo mode opened over a replay's night set aside, put back on leaving so the night plays on as recorded.
pub(super) struct Over {
    seen: super::PlayerId,
    menu: Option<usize>,
    photo: Option<Photo>,
    paused_by: super::PlayerId,
    zoom: f32,
    lift: f32,
    device: Device,
}

/// The screen photo mode's guides are for: one screen, the touch photo keys shown, photos saved, and taps taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Device {
    pub one_screen: bool,
    pub touch_keys: bool,
    pub saves_photos: bool,
    pub taps: bool,
}

impl Harvest {
    fn device(&self) -> Device {
        Device {
            one_screen: self.single,
            touch_keys: self.touch_keys,
            saves_photos: self.saves_photos,
            taps: self.taps,
        }
    }

    /// Fields set directly: the setters would tape them and clear one-screen aiming, which the replay checks.
    pub(super) fn set_device(&mut self, d: Device) {
        (self.single, self.touch_keys, self.saves_photos, self.taps) =
            (d.one_screen, d.touch_keys, d.saves_photos, d.taps);
    }

    /// Opens photo mode over a replay's night as player `seen` saw it, its guides laid out for `device`.
    pub(super) fn open_photo_over(&mut self, seen: super::PlayerId, device: Device) -> Over {
        let over = Over {
            seen,
            menu: self.menu,
            photo: self.photo.take(),
            paused_by: self.paused_by,
            zoom: self.zoom,
            lift: self.lift,
            device: self.device(),
        };
        self.set_device(device);
        self.paused_by = seen;
        self.relabel(seen);
        self.open_photo();
        self.relabel(seen);
        over
    }

    /// A frame of photo mode over a replay's night; once it's left, puts back what `over` set aside and gives None.
    pub(super) fn photo_over(
        &mut self,
        over: Over,
        input: &Input,
        dt: f32,
        sounds: &mut Vec<Sfx>,
    ) -> (Flow, Option<Over>) {
        let mut flow = Flow::default();
        self.relabel(over.seen);
        self.photo(input, dt, sounds, &mut flow);
        self.relabel(over.seen);
        if self.photo.is_some() {
            return (flow, Some(over));
        }
        (self.menu, self.photo, self.paused_by, self.zoom, self.lift) =
            (over.menu, over.photo, over.paused_by, over.zoom, over.lift);
        self.set_device(over.device);
        (flow, None)
    }

    /// The night drawn as `over`'s player sees it in photo mode.
    pub(super) fn draw_photo_over(&mut self, over: &Over, f: &mut Frame, clean: bool) {
        self.relabel(over.seen);
        self.draw(f, clean);
        self.relabel(over.seen);
    }

    pub(super) fn open_photo(&mut self) {
        self.menu = None;
        self.photo = Some(Photo {
            corpses: self.juice.corpses.len(),
            ..Photo::new(self.players[self.paused_by].view_yaw)
        });
    }

    pub fn in_photo(&self) -> bool {
        self.photo.is_some()
    }

    /// Hides or shows the guides, where the platform can't save a capture and the player takes their own.
    pub fn toggle_guides(&mut self) {
        self.tape_set(super::replay::Set::Guides);
        if let Some(p) = &mut self.photo {
            p.guides = !p.guides;
        }
    }

    /// Whether R1 or a tap takes a capture the app saves; else it hides the guides.
    pub fn set_saves_photos(&mut self, on: bool) {
        self.tape_set(super::replay::Set::SavesPhotos(on));
        self.saves_photos = on;
    }

    /// Whether the screen takes taps, so the guides offer them.
    pub fn set_taps(&mut self, on: bool) {
        self.tape_set(super::replay::Set::Taps(on));
        self.taps = on;
    }

    /// Whether the on-screen photo keys show, so the guides name them.
    pub fn set_touch_keys(&mut self, on: bool) {
        self.tape_set(super::replay::Set::TouchKeys(on));
        self.touch_keys = on;
    }

    /// Left and Right turn round the player, Up and Down zoom, and with L1 held raise or lower the camera; L2 chooses
    /// a setting and R2 changes it; R1 or a tap asks for a capture, and B or Start goes back to the pause menu.
    /// Posing, R2 picks a zombie, and Left and Right turn it and Up and Down step its frame. With props, R2 drops one
    /// on the cross, Left and Right choose which, Up and Down turn the last and Y takes it back; on Place the d-pad or
    /// stick slides the cross. Walking, Up and Down or the stick walk the camera and Left and Right turn it, and X
    /// brings it back to the player. Nothing else moves.
    pub(super) fn photo(&mut self, input: &Input, dt: f32, sounds: &mut Vec<Sfx>, flow: &mut Flow) {
        let (focus, yaw, pos, size) = (
            self.focus(),
            self.me().view_yaw,
            self.anchor(),
            [self.map.width_px(), self.map.height_px()],
        );
        let me = self.me().pos;
        let keep = |at| within(at, pos, size);
        let Some(p) = &mut self.photo else { return };
        if input.pressed.any(Buttons::B | Buttons::START) {
            (self.players[ME].view_yaw, self.zoom, self.lift) = (p.heading, 1.0, 0.0);
            for (i, z) in std::mem::take(&mut p.posed) {
                self.zombies[i] = z;
            }
            self.juice.corpses.truncate(p.corpses);
            self.photo = None;
            self.menu = Some(PAUSE_PHOTO);
            sounds.push(Sfx::Tick(0));
            return;
        }
        if input.pressed.contains(Buttons::L2) {
            p.setting = p.setting.next();
            sounds.push(Sfx::Tick(3));
        }
        let posing = p.setting == Setting::Pose;
        let propping = p.setting == Setting::Props;
        let placing = p.setting == Setting::Place;
        let walking = p.setting == Setting::Walk;
        if walking && input.pressed.contains(Buttons::X) {
            p.walk = None;
            sounds.push(Sfx::Tick(0));
        }
        if (propping || placing) && input.pressed.contains(Buttons::Y) {
            p.props.pop();
            sounds.push(Sfx::Tick(0));
        }
        if placing && input.pressed.contains(Buttons::X) {
            (p.spot, p.row) = (None, None);
            sounds.push(Sfx::Tick(0));
        }
        if input.pressed.contains(Buttons::R2) {
            if propping || placing {
                p.drop_at_mark(focus, yaw, keep);
            } else if posing {
                let next = self.next_zombie();
                if let Some(p) = &mut self.photo {
                    p.picked = next;
                }
            } else {
                p.change();
            }
            sounds.push(Sfx::Tick(6));
        }
        let lifting = input.held.contains(Buttons::L1);
        let mut steer = *input;
        if let Some(i) = self
            .photo
            .as_ref()
            .and_then(|p| p.picked)
            .filter(|_| posing && !lifting)
        {
            let [x, y] = input.dir();
            self.pose(i, x * POSE_TURN * dt, y);
            // The turn strip still turns the camera.
            (steer.held, steer.stick) = (Buttons::NONE, [0.0; 2]);
        } else if let Some(p) = self.photo.as_mut().filter(|_| propping && !lifting) {
            let [x, y] = input.dir();
            p.handle_prop(x, -y * POSE_TURN * dt);
            (steer.held, steer.stick) = (Buttons::NONE, [0.0; 2]);
        } else if let Some(p) = self.photo.as_mut().filter(|_| placing && !lifting) {
            p.slide_mark(input.dir(), dt, focus, yaw, keep);
            (steer.held, steer.stick) = (Buttons::NONE, [0.0; 2]);
        } else if let Some(p) = self.photo.as_mut().filter(|_| walking && !lifting) {
            // The d-pad walks and turns; a stick walks and steps aside, and the turn strip or right stick turns.
            let pad =
                input.held.contains(Buttons::DOWN) as i32 - input.held.contains(Buttons::UP) as i32;
            p.step_walk(
                [
                    input.stick[0],
                    -(pad as f32 + input.stick[1]).clamp(-1.0, 1.0),
                ],
                dt,
                me,
                yaw,
                size,
            );
            (steer.held, steer.stick) = (input.held & (Buttons::LEFT | Buttons::RIGHT), [0.0; 2]);
        }
        let mut cam = Orbit {
            yaw: self.me().view_yaw,
            zoom: self.zoom,
            lift: self.lift,
        };
        cam.steer(&steer, dt, lifting, MIN_ZOOM);
        (self.me_mut().view_yaw, self.zoom, self.lift) = (cam.yaw, cam.zoom, cam.lift);
        flow.capture = input.pressed.contains(Buttons::R1) || input.touch_started;
    }

    /// Where the camera looks, on the ground ahead of the player or of the camera walked away.
    fn focus(&self) -> [f32; 2] {
        let at = self.anchor();
        [
            at[0] + self.eye().view_yaw.cos() * FOCUS,
            at[1] + self.eye().view_yaw.sin() * FOCUS,
        ]
    }

    /// Where the camera stands once walked away from the player, in map pixels; None for the view being drawn
    /// while another player takes a photo.
    pub(super) fn photo_walk(&self) -> Option<[f32; 2]> {
        self.photo.as_ref().filter(|_| !self.photo_by_other())?.walk
    }

    /// What the camera looks over, as the player is when it stands behind them: the player, or as far ahead of a
    /// walked camera.
    fn anchor(&self) -> [f32; 2] {
        let yaw = self.eye().view_yaw;
        self.photo_walk().map_or(self.eye().pos, |w| {
            [w[0] + yaw.cos() * BACK, w[1] + yaw.sin() * BACK]
        })
    }

    /// The few zombies in the picture nearest where the camera looks, nearest first.
    fn pickable(&self) -> Vec<usize> {
        let (focus, from) = (self.focus(), self.anchor());
        let view_proj = view3d::scene(self).view_proj;
        let shown = |z: &Zombie| {
            view3d::to_screen(view_proj, z.pos, 12.0).is_some_and(|([x, y], _)| {
                (0.0..SCREEN_W).contains(&x) && (0.0..SCREEN_H).contains(&y)
            })
        };
        let mut near: Vec<usize> = (0..self.zombies.len())
            .filter(|&i| {
                len(sub(self.zombies[i].pos, from)) < PICK_REACH && shown(&self.zombies[i])
            })
            .collect();
        near.sort_by(|&a, &b| {
            len(sub(self.zombies[a].pos, focus)).total_cmp(&len(sub(self.zombies[b].pos, focus)))
        });
        near.truncate(PICKS);
        near
    }

    /// The zombie after the picked one among those pickable, round to the first.
    fn next_zombie(&self) -> Option<usize> {
        let near = self.pickable();
        let picked = self.photo.as_ref()?.picked;
        let at = picked.and_then(|i| near.iter().position(|&j| j == i));
        near.get(at.map_or(0, |k| (k + 1) % near.len())).copied()
    }

    /// Turns zombie `i` by `turn` radians and steps it a frame on a fresh push of `y` up or down, through its walk
    /// and then its hurt, flash and dead frames, first keeping it as the run left it, in its walk.
    fn pose(&mut self, i: usize, turn: f32, y: f32) {
        let (Some(p), Some(z)) = (self.photo.as_mut(), self.zombies.get_mut(i)) else {
            return;
        };
        if !p.posed.iter().any(|q| q.0 == i) {
            p.posed.push((i, z.clone()));
            (z.flash, z.hurt, z.stagger) = (0.0, 0.0, 0.0);
        }
        let d = if len(z.dir) > 1e-4 {
            norm(z.dir)
        } else {
            [0.0, 1.0]
        };
        let (s, c) = turn.sin_cos();
        z.dir = [d[0] * c - d[1] * s, d[0] * s + d[1] * c];
        let push = push_of(y);
        if push != 0 && push != p.pushed {
            let walk = z.kind.stats().look.walk[Facing::Front.index()].len().max(1);
            let dead = p.lying.contains(&i);
            let now = if dead {
                walk + 2
            } else if z.flash > 0.0 {
                walk + 1
            } else if z.hurt > 0.0 {
                walk
            } else {
                z.step() % walk
            };
            let frames = walk + 3;
            let next = (now + if push < 0 { 1 } else { frames - 1 }) % frames;
            (z.flash, z.hurt) = (
                if next == walk + 1 { 1.0 } else { 0.0 },
                if next == walk { 1.0 } else { 0.0 },
            );
            p.lying.retain(|&j| j != i);
            if next == walk + 2 {
                p.lying.push(i);
            }
            if next < walk {
                let rate =
                    (crate::tuning::tuning().walk_fps * z.kind.stats().speed / 20.0).max(1e-3);
                z.anim = (next as f32 + 0.5) / rate;
            }
        }
        p.pushed = push;
        self.lay_corpses();
    }

    /// Lays each posed dead zombie after the run's own corpses, fallen over backward as the game lays its dead.
    fn lay_corpses(&mut self) {
        let Some(p) = &self.photo else { return };
        self.juice.corpses.truncate(p.corpses);
        for z in p.lying.iter().filter_map(|&i| self.zombies.get(i)) {
            let look = &z.kind.stats().look;
            let dir = if len(z.dir) > 1e-4 {
                norm(z.dir)
            } else {
                [0.0, 1.0]
            };
            let dead = look.dead.map(|d| (d, dir));
            self.juice.corpses.push(Corpse {
                art: look.hurt[Facing::Front.index()],
                dead,
                flip: false,
                pos: z.pos,
                z: 0.0,
                vel: [0.0; 2],
                vz: 0.0,
                fall: [-dir[0], -dir[1]],
                age: CORPSE_FALL,
                spin: 0.0,
            });
        }
    }

    /// Whether zombie `i` is posed dead, so it draws as its corpse.
    pub(super) fn lies_dead(&self, i: usize) -> bool {
        self.photo.as_ref().is_some_and(|p| p.lying.contains(&i))
    }

    /// Where the next prop drops: ahead where the camera looks, or how far out the cross is.
    fn placing(&self) -> String {
        match self.photo.as_ref().and_then(|p| p.spot) {
            Some(at) => format!("{:.0} tiles out", len(sub(at, self.anchor())) / TILE),
            None => "ahead".into(),
        }
    }

    /// Where on the bottom edge of the picture a point behind the camera shows, toward the side it is on.
    fn behind(&self, at: [f32; 2]) -> [f32; 2] {
        let off = norm(sub(at, self.anchor()));
        let right = off[1] * self.eye().view_yaw.cos() - off[0] * self.eye().view_yaw.sin();
        [SCREEN_W / 2.0 * (1.0 + right), SCREEN_H]
    }

    /// Where the camera stands: with the player, or how far from them it walked.
    fn walked(&self) -> String {
        match self.photo_walk() {
            Some(at) => format!("{:.0} tiles off", len(sub(at, self.eye().pos)) / TILE),
            None => "with you".into(),
        }
    }

    /// The picked zombie's name, or "none".
    fn posing(&self) -> &str {
        let picked = self.photo.as_ref().and_then(|p| p.picked);
        picked
            .and_then(|i| self.zombies.get(i))
            .map_or("none", |z| z.kind.stats().name.as_str())
    }

    /// The frozen 3D view with no HUD on top, and the map below; the guides show unless `clean`.
    pub(super) fn photo_frame(&self, f: &mut Frame, clean: bool) {
        let mut scene = view3d::scene(self);
        let photo = self.photo.as_ref();
        if let Some(p) = photo {
            p.light(&mut scene);
            for d in &p.props {
                view3d::dropped(&mut scene.cards, scene.eye, d.art, d.stand, d.at, d.angle);
            }
        }
        f.top.clear = [scene.fog[0], scene.fog[1], scene.fog[2], 1.0];
        let view_proj = scene.view_proj;
        f.top.cards = Some(scene);
        let c = &mut f.bottom;
        c.clear = [0.0, 0.0, 0.0, 1.0];
        let walk = self.photo_walk();
        let cam = walk.map_or_else(|| self.camera(), |w| self.camera_around(w));
        self.world(c, cam, map_scale(), self.map_tint(), false);
        self.view_cone_from(c, cam, walk.unwrap_or(self.eye().pos));
        if let Some(w) = walk {
            // The camera, walked away from the player.
            let at = [
                (w[0] - cam[0]) * map_scale(),
                (w[1] - 6.0 - cam[1]) * map_scale(),
            ];
            c.circle(at[0], at[1], 15.0, [0.0, 0.0, 0.0, 0.8]);
            c.circle(at[0], at[1], 10.0, GUIDE);
        }
        let Some(p) = photo.filter(|p| p.guides && !clean) else {
            return;
        };
        // The middle square, as the capture's square crop takes it.
        let side = self.canvas[0].min(self.canvas[1]);
        f.top.laid_out();
        outline(
            &mut f.top,
            (self.canvas[0] - side) / 2.0,
            (self.canvas[1] - side) / 2.0,
            side,
            GUIDE,
        );
        f.top.anchor([0.5, 0.5]);
        let picked = p
            .picked
            .filter(|_| p.setting == Setting::Pose)
            .and_then(|i| self.zombies.get(i).map(|z| (z, self.lies_dead(i))));
        let marked = match (p.setting, picked, p.props.last()) {
            (Setting::Pose, Some((z, true)), _) => Some((z.pos, 4.0)),
            (Setting::Pose, Some((z, false)), _) => Some((
                z.pos,
                z.art(Facing::Front).h() * if z.boss { 2.0 } else { 1.0 },
            )),
            (Setting::Props, _, Some(d)) => Some((d.at, d.art.h())),
            _ => None,
        };
        if let Some(([sx, sy], _)) =
            marked.and_then(|(at, tall)| view3d::to_screen(view_proj, at, tall + 6.0))
        {
            // A marker pointing down at the posed zombie's head, or the prop dropped last.
            for (i, w) in [18.0, 12.0, 6.0].into_iter().enumerate() {
                f.top
                    .rect(sx - w / 2.0, sy - 18.0 + i as f32 * 6.0, w, 6.0, GUIDE);
            }
        }
        let mark = matches!(p.setting, Setting::Props | Setting::Place)
            .then(|| p.spot.unwrap_or(self.focus()));
        if let Some(at) = mark {
            // A cross on the ground where the next prop drops, kept at the edge of the picture when out of it.
            cross(
                &mut f.top,
                view3d::to_screen(view_proj, at, 0.0).map_or_else(|| self.behind(at), |s| s.0),
            );
            cross(
                &mut f.bottom,
                [
                    (at[0] - cam[0]) * map_scale(),
                    (at[1] - cam[1]) * map_scale(),
                ],
            );
        }
        let shoot = crate::pad::hint(match (self.saves_photos, self.taps, self.touch_keys) {
            (true, _, true) => "Tap the picture: take a photo",
            (false, _, true) => "Tap the picture: hide these guides",
            (true, true, false) => "{R1} or tap: take a photo",
            (true, false, false) => "{R1}: take a photo",
            (false, true, false) => "{R1} or tap: hide these guides",
            (false, false, false) => "{R1}: hide these guides",
        });
        let take_back = p.prop == p.choices.len();
        let keys = crate::pad::hint(match (p.setting, picked, self.touch_keys) {
            (Setting::Pose, Some(_), false) => {
                "Left / Right: turn it   Up / Down: step its frame   {R2}: next zombie"
            }
            (Setting::Pose, None, false) => {
                "{R2}: pick the zombie nearest the middle   Left / Right: turn   Up / Down: zoom"
            }
            (Setting::Props, _, false) if take_back => {
                "{R2} or {Y}: take back the last prop   Left / Right: choose a prop"
            }
            (Setting::Props, _, false) => {
                "{R2}: drop on the cross   Left / Right: choose   Up / Down: turn   {Y}: take back"
            }
            (Setting::Place, _, false) if take_back => {
                "D-pad / stick: move the cross   {R2} or {Y}: take back the last prop   {X}: reset"
            }
            (Setting::Place, _, false) => {
                "D-pad / stick: move the cross   {R2}: drop it there   {X}: reset   {Y}: take back"
            }
            (Setting::Walk, _, false) => {
                "Up / Down or stick: walk   Left / Right: turn   {L1} + Up / Down: height   {X}: back to you"
            }
            (_, _, false) => "Left / Right: turn   Up / Down: zoom   {L1} + Up / Down: height",
            (Setting::Pose, Some(_), true) => {
                "Stick left / right: turn it   up / down: step its frame   Change: next zombie"
            }
            (Setting::Pose, None, true) => {
                "Change: pick the zombie nearest the middle   Stick: turn and zoom"
            }
            (Setting::Props, _, true) if take_back => {
                "Change: take back the last prop   Stick left / right: choose a prop"
            }
            (Setting::Props, _, true) => {
                "Change: drop on the cross   Stick left / right: choose   up / down: turn"
            }
            (Setting::Place, _, true) if take_back => {
                "Stick: move the cross   Change: take back the last prop   Reset: ahead"
            }
            (Setting::Place, _, true) => {
                "Stick: move the cross   Change: drop it there   Reset: back ahead"
            }
            (Setting::Walk, _, true) => {
                "Stick: walk   Turn strip: turn   Hold Height: raise or lower   Reset: back to you"
            }
            (_, _, true) => "Stick: turn and zoom   Hold Height, stick up / down: raise or lower",
        });
        let back = if self.touch_keys {
            format!("Setting: choose  Change: change   {shoot}   Back: leave")
        } else {
            format!(
                "{}{shoot}{}",
                crate::pad::hint("{L2}: choose  {R2}: change   "),
                crate::pad::hint("   {B} or {Start}: back")
            )
        };
        let [settings, more] = p.settings_lines(self.posing(), &self.placing(), &self.walked());
        let lines = ["PHOTO MODE".to_string(), keys, settings, more, back];
        // On one screen the help goes over the picture, where the guides already are.
        let (c, y) = if self.single {
            (&mut f.top, SCREEN_H - 184.0)
        } else {
            (&mut f.bottom, 40.0)
        };
        c.anchor(if self.single { [0.5, 1.0] } else { [0.5, 0.0] });
        c.rect(0.0, y - 10.0, SCREEN_W, 176.0, [0.0, 0.0, 0.0, 0.55]);
        for (i, line) in lines.iter().enumerate() {
            crate::menu::fit_label(
                c,
                line,
                SCREEN_W / 2.0,
                y + i as f32 * 32.0,
                26.0,
                SCREEN_W - 24.0,
                if i == 0 { GUIDE } else { HELP },
                Align::Center,
            );
        }
    }
}

/// `at` held within PLACE_REACH of `pos` and half a tile inside a map `size` pixels across and down.
fn within(at: [f32; 2], pos: [f32; 2], size: [f32; 2]) -> [f32; 2] {
    let off = sub(at, pos);
    let off = if len(off) > PLACE_REACH {
        norm(off).map(|v| v * PLACE_REACH)
    } else {
        off
    };
    [0, 1].map(|k| (pos[k] + off[k]).clamp(TILE / 2.0, (size[k] - TILE / 2.0).max(TILE / 2.0)))
}

/// A guide cross at `[x, y]`, held inside the screen.
fn cross(c: &mut Canvas, [x, y]: [f32; 2]) {
    let (x, y) = (
        x.clamp(12.0, SCREEN_W - 12.0),
        y.clamp(12.0, SCREEN_H - 12.0),
    );
    c.rect(x - 12.0, y - 2.0, 24.0, 4.0, GUIDE);
    c.rect(x - 2.0, y - 12.0, 4.0, 24.0, GUIDE);
}

/// A square outline two pixels thick.
fn outline(c: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
    c.rect(x, y, size, 2.0, color);
    c.rect(x, y + size - 2.0, size, 2.0, color);
    c.rect(x, y, 2.0, size, color);
    c.rect(x + size - 2.0, y, 2.0, size, color);
}

#[cfg(test)]
mod tests {
    use super::super::Harvest;
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn press(h: &mut Harvest, pressed: Buttons) -> Flow {
        h.update(
            &Input {
                pressed,
                ..Default::default()
            },
            DT,
            &mut Vec::new(),
        )
    }

    fn photo_mode(seed: u64) -> Harvest {
        let mut h = Harvest::new(seed);
        for _ in 0..120 {
            h.update(&Input::default(), DT, &mut Vec::new());
        }
        press(&mut h, Buttons::START);
        for _ in 0..PAUSE_PHOTO {
            press(&mut h, Buttons::DOWN);
        }
        press(&mut h, Buttons::A);
        h
    }

    #[test]
    fn the_pause_menu_opens_photo_mode_and_b_or_start_goes_back_to_it() {
        let mut h = photo_mode(3);
        assert!(h.in_photo() && h.menu.is_none());
        let heading = h.photo.as_ref().unwrap().heading;
        for _ in 0..30 {
            h.update(
                &Input {
                    held: Buttons::RIGHT | Buttons::UP,
                    ..Default::default()
                },
                DT,
                &mut Vec::new(),
            );
        }
        assert!(
            h.me().view_yaw != heading && h.zoom > 1.0,
            "the camera turns and zooms"
        );
        for _ in 0..30 {
            h.update(
                &Input {
                    held: Buttons::L1 | Buttons::UP,
                    ..Default::default()
                },
                DT,
                &mut Vec::new(),
            );
        }
        assert!(h.lift > 0.0, "L1 raises the camera");
        press(&mut h, Buttons::B);
        assert!(
            !h.in_photo() && h.menu == Some(PAUSE_PHOTO),
            "B goes back to the pause menu"
        );
        assert_eq!(
            (h.me().view_yaw, h.zoom, h.lift),
            (heading, 1.0, 0.0),
            "with the player's own view"
        );
        press(&mut h, Buttons::A);
        press(&mut h, Buttons::START);
        assert!(h.menu == Some(PAUSE_PHOTO), "and so does Start");
    }

    #[test]
    fn the_run_holds_still_in_photo_mode() {
        let mut h = photo_mode(4);
        let (t, pos, hp) = (h.t, h.me().pos, h.me().hp);
        let zombies: Vec<[f32; 2]> = h.zombies.iter().map(|z| z.pos).collect();
        assert!(!zombies.is_empty());
        for _ in 0..300 {
            h.update(
                &Input {
                    held: Buttons::LEFT | Buttons::A | Buttons::X,
                    ..Default::default()
                },
                DT,
                &mut Vec::new(),
            );
        }
        assert_eq!((h.t, h.me().pos, h.me().hp), (t, pos, hp));
        assert_eq!(
            h.zombies.iter().map(|z| z.pos).collect::<Vec<_>>(),
            zombies,
            "the horde stands where it was"
        );
    }

    #[test]
    fn r1_or_a_tap_asks_for_a_capture() {
        let mut h = photo_mode(5);
        assert!(!press(&mut h, Buttons::NONE).capture);
        assert!(press(&mut h, Buttons::R1).capture);
        let tap = Input {
            touch: Some([500.0, 300.0]),
            touch_started: true,
            ..Default::default()
        };
        assert!(h.update(&tap, DT, &mut Vec::new()).capture);
    }

    fn top_scene(h: &Harvest) -> CardScene {
        let mut f = Frame::default();
        h.photo_frame(&mut f, true);
        f.top.cards.unwrap()
    }

    #[test]
    fn l2_chooses_a_setting_and_r2_steps_it_round() {
        let mut h = photo_mode(7);
        let p = |h: &Harvest| {
            let p = h.photo.as_ref().unwrap();
            (p.setting, p.time, p.fog, p.lantern)
        };
        assert_eq!(p(&h), (Setting::Time, None, USUAL_FOG, USUAL_LANTERN));
        press(&mut h, Buttons::R2);
        assert_eq!(p(&h).1, Some(0));
        for _ in 0..TIMES.len() {
            press(&mut h, Buttons::R2);
        }
        assert_eq!(p(&h).1, None, "after Dawn comes the run's own time again");
        press(&mut h, Buttons::L2);
        press(&mut h, Buttons::R2);
        assert_eq!(p(&h), (Setting::Fog, None, USUAL_FOG + 1, USUAL_LANTERN));
        press(&mut h, Buttons::L2);
        press(&mut h, Buttons::R2);
        assert_eq!(
            p(&h),
            (Setting::Lantern, None, USUAL_FOG + 1, USUAL_LANTERN + 1)
        );
        press(&mut h, Buttons::L2);
        assert_eq!(p(&h).0, Setting::Pose);
        press(&mut h, Buttons::L2);
        assert_eq!(p(&h).0, Setting::Props);
        press(&mut h, Buttons::L2);
        assert_eq!(p(&h).0, Setting::Place);
        press(&mut h, Buttons::L2);
        assert_eq!(p(&h).0, Setting::Walk);
        press(&mut h, Buttons::L2);
        assert_eq!(
            p(&h).0,
            Setting::Time,
            "and L2 comes back round to the time"
        );
    }

    #[test]
    fn the_settings_light_the_frozen_view_and_leave_the_run_as_it_was() {
        let mut h = photo_mode(8);
        let (t, usual) = (h.t, top_scene(&h));
        assert_eq!(view3d::sky(&h).fog, usual.fog);
        let p = h.photo.as_mut().unwrap();
        p.time = Some(TIMES.len() - 1);
        p.fog = FOGS.iter().position(|f| f.0 == "Pea soup").unwrap();
        p.lantern = LANTERNS.iter().position(|l| l.0 == "Bright").unwrap();
        let set = top_scene(&h);
        assert!(
            set.fog[0] > usual.fog[0] && set.ambient[0] > usual.ambient[0],
            "dawn warms the sky"
        );
        assert!(set.fog_range[1] < usual.fog_range[1], "thick fog closes in");
        assert!(
            set.light_range > usual.light_range,
            "a brighter lantern reaches further"
        );
        h.photo.as_mut().unwrap().lantern = 0;
        assert!(
            top_scene(&h).light_range < 0.1,
            "and one put out lights nothing"
        );
        assert_eq!(h.t, t, "the run's clock never moves");
        press(&mut h, Buttons::B);
        let back = view3d::scene(&h);
        assert_eq!(
            (back.fog, back.fog_range, back.light_range),
            (usual.fog, usual.fog_range, usual.light_range),
            "leaving puts the run's own night back"
        );
        press(&mut h, Buttons::A);
        let p = h.photo.as_ref().unwrap();
        assert_eq!(
            (p.time, p.fog, p.lantern),
            (None, USUAL_FOG, USUAL_LANTERN),
            "and photo mode opens on it again"
        );
    }

    #[test]
    fn the_help_lists_the_settings_with_the_chosen_one_marked() {
        let mut h = photo_mode(9);
        press(&mut h, Buttons::L2);
        let text = help(&h);
        assert!(
            text.contains("L2: choose")
                && text.contains("[Fog: Usual]")
                && text.contains("Time: Now")
                && text.contains("Pose: none"),
            "{text}"
        );
    }

    fn help(h: &Harvest) -> String {
        let mut f = Frame::default();
        h.photo_frame(&mut f, false);
        let text = f.bottom.shapes.iter().chain(&f.top.shapes).filter_map(|s| {
            if let crate::Shape::Text { text, .. } = s {
                Some(text.clone())
            } else {
                None
            }
        });
        text.collect::<Vec<_>>().join("\n")
    }

    fn hold(h: &mut Harvest, held: Buttons, frames: usize) {
        for _ in 0..frames {
            h.update(
                &Input {
                    held,
                    ..Default::default()
                },
                DT,
                &mut Vec::new(),
            );
        }
    }

    /// Photo mode on the Pose setting with the zombie nearest the camera's focus picked.
    fn posing(seed: u64) -> Harvest {
        let mut h = photo_mode(seed);
        let nearest = h
            .zombies
            .iter()
            .map(|z| sub(z.pos, h.me().pos))
            .min_by(|a, b| len(*a).total_cmp(&len(*b)))
            .unwrap();
        h.me_mut().view_yaw = nearest[1].atan2(nearest[0]);
        for _ in 0..3 {
            press(&mut h, Buttons::L2);
        }
        assert_eq!(h.photo.as_ref().unwrap().setting, Setting::Pose);
        assert!(help(&h).contains("R2: pick"));
        press(&mut h, Buttons::R2);
        assert!(
            h.photo.as_ref().unwrap().picked.is_some(),
            "a zombie is near enough to pick"
        );
        h
    }

    #[test]
    fn r2_picks_the_zombies_nearest_the_cameras_focus_in_turn() {
        let mut h = posing(10);
        let first = h.photo.as_ref().unwrap().picked.unwrap();
        let near = h.pickable();
        assert_eq!(near[0], first, "the first is the nearest the focus");
        let scene = view3d::scene(&h);
        let ahead = |i: usize| view3d::to_screen(scene.view_proj, h.zombies[i].pos, 12.0).is_some();
        assert!(
            near.iter().all(|&i| ahead(i)),
            "and every pick is in front of the camera"
        );
        let mut seen = vec![first];
        for _ in 1..near.len() {
            press(&mut h, Buttons::R2);
            seen.push(h.photo.as_ref().unwrap().picked.unwrap());
        }
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(
            unique.len(),
            seen.len(),
            "each press picks another: {seen:?}"
        );
        press(&mut h, Buttons::R2);
        assert_eq!(
            h.photo.as_ref().unwrap().picked,
            Some(first),
            "and then round to the first"
        );
        assert!(help(&h).contains(&format!("[Pose: {}]", h.zombies[first].kind.stats().name)));
    }

    #[test]
    fn a_posed_zombie_turns_and_steps_its_frame_and_the_run_gets_it_back() {
        let mut h = posing(11);
        let i = h.photo.as_ref().unwrap().picked.unwrap();
        let before: Vec<([f32; 2], f32)> = h.zombies.iter().map(|z| (z.dir, z.anim)).collect();
        let yaw = h.me().view_yaw;
        hold(&mut h, Buttons::RIGHT, 20);
        assert_eq!(
            h.me().view_yaw,
            yaw,
            "Left and Right turn the zombie, not the camera"
        );
        assert!(
            len(sub(norm(h.zombies[i].dir), norm(before[i].0))) > 0.5,
            "the zombie turned"
        );
        let frames = frame_count(&h, i);
        let step = frame(&h, i);
        hold(&mut h, Buttons::UP, 10);
        assert_eq!(
            frame(&h, i),
            (step + 1) % frames,
            "a held Up steps one frame"
        );
        hold(&mut h, Buttons::NONE, 1);
        hold(&mut h, Buttons::DOWN, 1);
        hold(&mut h, Buttons::NONE, 1);
        hold(&mut h, Buttons::DOWN, 1);
        assert_eq!(
            frame(&h, i),
            (step + frames - 1) % frames,
            "and each Down one back"
        );
        let mut f = Frame::default();
        h.photo_frame(&mut f, true);
        assert!(f.top.shapes.is_empty(), "the capture has no marker");
        press(&mut h, Buttons::B);
        let after: Vec<([f32; 2], f32)> = h.zombies.iter().map(|z| (z.dir, z.anim)).collect();
        assert_eq!(
            after, before,
            "leaving gives the run its horde back as it was"
        );
    }

    /// How many frames Up and Down step a posed zombie through: its walk, then hurt, flash and dead.
    fn frame_count(h: &Harvest, i: usize) -> usize {
        h.zombies[i].kind.stats().look.walk[Facing::Front.index()].len() + 3
    }

    /// Which of those zombie `i` shows.
    fn frame(h: &Harvest, i: usize) -> usize {
        let (z, walk) = (&h.zombies[i], frame_count(h, i) - 3);
        if h.lies_dead(i) {
            walk + 2
        } else if z.flash > 0.0 {
            walk + 1
        } else if z.hurt > 0.0 {
            walk
        } else {
            z.step() % walk
        }
    }

    #[test]
    fn down_from_the_walk_lays_a_posed_zombie_dead_as_the_game_lays_its_corpses_and_leaving_stands_it_up()
     {
        let mut h = posing(25);
        let i = h.photo.as_ref().unwrap().picked.unwrap();
        let (corpses, frames) = (h.juice.corpses.len(), frame_count(&h, i));
        let step = frame(&h, i);
        for _ in 0..=step {
            hold(&mut h, Buttons::DOWN, 1);
            hold(&mut h, Buttons::NONE, 1);
        }
        assert_eq!(
            frame(&h, i),
            frames - 1,
            "Down past the first walk frame comes round to the dead one"
        );
        assert!(h.lies_dead(i));
        assert_eq!(h.juice.corpses.len(), corpses + 1, "it lies as a corpse");
        let (z, c) = (&h.zombies[i], h.juice.corpses.last().unwrap());
        let look = &z.kind.stats().look;
        assert_eq!(
            (c.pos, c.art, c.dead.map(|d| d.0)),
            (z.pos, look.hurt[Facing::Front.index()], look.dead),
            "where it stood, on its dead frame or else its front hurt one"
        );
        assert_eq!(
            (c.tipped(), c.sunk()),
            (1.0, 0.0),
            "all the way over and not sinking"
        );
        let dir = norm(z.dir);
        hold(&mut h, Buttons::RIGHT, 20);
        assert!(
            len(sub(
                norm(h.juice.corpses.last().unwrap().fall),
                [-dir[0], -dir[1]]
            )) > 0.1,
            "Left and Right turn the corpse"
        );
        assert_eq!(h.juice.corpses.len(), corpses + 1, "and keep just the one");
        let standing = |h: &Harvest| view3d::scene(h).cards.len();
        let lying = standing(&h);
        hold(&mut h, Buttons::UP, 1);
        assert!(
            !h.lies_dead(i) && h.juice.corpses.len() == corpses,
            "Up stands it back up on its first walk frame"
        );
        assert!(
            standing(&h) != lying,
            "and the picture shows it standing, not lying"
        );
        hold(&mut h, Buttons::NONE, 1);
        hold(&mut h, Buttons::DOWN, 1);
        press(&mut h, Buttons::B);
        assert!(
            !h.lies_dead(i) && h.juice.corpses.len() == corpses,
            "leaving gives the run back its own corpses and the zombie"
        );
    }

    #[test]
    fn up_steps_a_posed_zombie_past_its_walk_to_its_hurt_and_flash_frames_and_round() {
        let mut h = posing(13);
        let i = h.photo.as_ref().unwrap().picked.unwrap();
        let (look, frames) = (h.zombies[i].kind.stats().look.clone(), frame_count(&h, i));
        let mut shown = Vec::new();
        for _ in 0..frames {
            hold(&mut h, Buttons::UP, 1);
            hold(&mut h, Buttons::NONE, 1);
            shown.push(h.zombies[i].art(Facing::Front));
        }
        assert!(
            shown.contains(&look.hurt[Facing::Front.index()])
                && shown.contains(&look.flash[Facing::Front.index()]),
            "{shown:?}"
        );
        assert!(
            look.walk[Facing::Front.index()].contains(shown.last().unwrap()),
            "and round to its walk"
        );
        press(&mut h, Buttons::B);
        assert_eq!(
            (h.zombies[i].hurt, h.zombies[i].flash),
            (0.0, 0.0),
            "the run gets it back unhurt"
        );
    }

    /// Photo mode on the Props setting.
    fn propping(seed: u64) -> Harvest {
        let mut h = photo_mode(seed);
        for _ in 0..4 {
            press(&mut h, Buttons::L2);
        }
        assert_eq!(h.photo.as_ref().unwrap().setting, Setting::Props);
        h
    }

    fn dropped(h: &Harvest) -> Vec<Dropped> {
        h.photo.as_ref().unwrap().props.clone()
    }

    #[test]
    fn r2_drops_the_chosen_prop_where_the_camera_looks_and_it_stands_in_the_picture() {
        let mut h = propping(14);
        let (cards, map) = (top_scene(&h).cards.len(), h.map.props.len());
        assert!(help(&h).contains("[Props: Barrier (0 in)]"), "{}", help(&h));
        press(&mut h, Buttons::R2);
        let focus = h.focus();
        let barrier = super::sprite("BARRIER");
        assert_eq!(
            dropped(&h),
            vec![Dropped {
                kind: 0,
                art: barrier,
                stand: view3d::drop_stand(barrier),
                at: focus,
                angle: h.me().view_yaw + std::f32::consts::FRAC_PI_2
            }]
        );
        assert!(
            top_scene(&h).cards.len() > cards,
            "the barrier stands in the frozen view"
        );
        hold(&mut h, Buttons::RIGHT, 10);
        hold(&mut h, Buttons::NONE, 1);
        hold(&mut h, Buttons::RIGHT, 1);
        assert_eq!(
            h.photo.as_ref().unwrap().prop,
            2,
            "a held Right chooses once"
        );
        hold(&mut h, Buttons::LEFT, 1);
        assert_eq!(h.photo.as_ref().unwrap().prop, 1);
        press(&mut h, Buttons::R2);
        assert_eq!(
            dropped(&h).iter().map(|d| d.kind).collect::<Vec<_>>(),
            [0, 1]
        );
        let (yaw, angle) = (h.me().view_yaw, dropped(&h)[1].angle);
        hold(&mut h, Buttons::UP, 20);
        assert_eq!(
            h.me().view_yaw,
            yaw,
            "Up and Down turn the prop, not the camera"
        );
        assert!(
            dropped(&h)[1].angle != angle
                && dropped(&h)[0].angle == yaw + std::f32::consts::FRAC_PI_2,
            "only the last one turns"
        );
        assert!(help(&h).contains("Barrel (2 in)"), "{}", help(&h));
        assert_eq!(h.map.props.len(), map, "the run's map never gets them");
    }

    #[test]
    fn y_or_the_take_back_choice_removes_the_last_prop_and_leaving_removes_them_all() {
        let mut h = propping(15);
        let before: Vec<(f32, f32)> = h.map.props.iter().map(|p| (p.x, p.y)).collect();
        for _ in 0..3 {
            press(&mut h, Buttons::R2);
        }
        press(&mut h, Buttons::Y);
        assert_eq!(dropped(&h).len(), 2, "Y takes back the last");
        hold(&mut h, Buttons::LEFT, 1);
        let p = h.photo.as_ref().unwrap();
        assert_eq!(
            p.prop,
            p.choices.len(),
            "Left from the first comes round to taking back"
        );
        assert!(help(&h).contains("take back the last prop"));
        press(&mut h, Buttons::R2);
        assert_eq!(
            dropped(&h).len(),
            1,
            "and R2 on it does too, for a touch screen with no Y"
        );
        let cards = top_scene(&h).cards.len();
        press(&mut h, Buttons::B);
        assert!(
            view3d::scene(&h).cards.len() < cards,
            "leaving takes the props out of the view"
        );
        assert_eq!(
            h.map.props.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
            before
        );
        press(&mut h, Buttons::A);
        assert!(dropped(&h).is_empty(), "and photo mode opens without them");
    }

    #[test]
    fn every_prop_offered_is_a_sprite_the_game_has_and_stands_in_3d() {
        for (name, sprite) in PROPS {
            let a = super::sprite(sprite);
            assert!(a != art::WHITE, "{name}: no sprite {sprite}");
            let mut cards = Vec::new();
            view3d::dropped(
                &mut cards,
                glam::Vec3::new(2.0, 1.5, 7.0),
                a,
                view3d::drop_stand(a),
                [2.0 * TILE, 2.0 * TILE],
                0.3,
            );
            assert!(!cards.is_empty(), "{name} draws nothing");
            let middle =
                cards.iter().flat_map(|c| c.corners).sum::<glam::Vec3>() / (cards.len() * 4) as f32;
            assert!(
                (middle.x - 2.0).abs() < 1.0 && (middle.z - 2.0).abs() < 1.0,
                "{name} stands round where it was dropped: {middle}"
            );
        }
    }

    /// Photo mode on the Place setting.
    fn placing(seed: u64) -> Harvest {
        let mut h = propping(seed);
        press(&mut h, Buttons::L2);
        assert_eq!(h.photo.as_ref().unwrap().setting, Setting::Place);
        h
    }

    fn spot(h: &Harvest) -> Option<[f32; 2]> {
        h.photo.as_ref().unwrap().spot
    }

    #[test]
    fn on_place_the_pad_slides_the_cross_and_r2_drops_there() {
        let mut h = placing(17);
        let (focus, yaw, zoom) = (h.focus(), h.me().view_yaw, h.zoom);
        assert!(
            help(&h).contains("[Place: ahead]") && help(&h).contains("move the cross"),
            "{}",
            help(&h)
        );
        hold(&mut h, Buttons::UP, 20);
        let ahead = spot(&h).unwrap();
        assert!(
            len(sub(ahead, h.me().pos)) > len(sub(focus, h.me().pos)) + TILE,
            "Up slides it away from the camera: {ahead:?}"
        );
        assert_eq!(
            (h.me().view_yaw, h.zoom),
            (yaw, zoom),
            "and moves no camera"
        );
        hold(&mut h, Buttons::RIGHT, 20);
        let right = sub(spot(&h).unwrap(), ahead);
        assert!(
            (right[0] * yaw.cos() + right[1] * yaw.sin()).abs() < 1.0
                && right[1] * yaw.cos() - right[0] * yaw.sin() > TILE,
            "Right slides it to the camera's right: {right:?}"
        );
        let at = spot(&h).unwrap();
        press(&mut h, Buttons::R2);
        assert_eq!(dropped(&h)[0].at, at, "R2 drops the prop on the cross");
        assert!(help(&h).contains("tiles out]"), "{}", help(&h));
    }

    #[test]
    fn x_on_place_brings_the_cross_back_ahead_and_r2_on_take_back_says_so() {
        let mut h = placing(23);
        hold(&mut h, Buttons::RIGHT, 20);
        press(&mut h, Buttons::R2);
        assert!(spot(&h).is_some());
        press(&mut h, Buttons::X);
        let p = h.photo.as_ref().unwrap();
        assert_eq!(
            (p.spot, p.row, p.setting),
            (None, None, Setting::Place),
            "X puts the cross back ahead"
        );
        assert!(help(&h).contains("X: reset"), "{}", help(&h));
        h.photo.as_mut().unwrap().prop = h.photo.as_ref().unwrap().choices.len();
        assert!(
            help(&h).contains("R2 or Y: take back the last prop"),
            "{}",
            help(&h)
        );
        press(&mut h, Buttons::R2);
        assert!(dropped(&h).is_empty());
    }

    /// The guides' shapes over the picture.
    fn guides(h: &Harvest) -> usize {
        let mut f = Frame::default();
        h.photo_frame(&mut f, false);
        f.top.shapes.len() + f.bottom.shapes.len()
    }

    #[test]
    fn a_cross_behind_the_camera_still_shows_at_the_bottom_edge() {
        let mut h = placing(24);
        let ahead = guides(&h);
        let back = [
            h.me().pos[0] - h.me().view_yaw.cos() * 6.0 * TILE,
            h.me().pos[1] - h.me().view_yaw.sin() * 6.0 * TILE,
        ];
        assert!(
            view3d::to_screen(view3d::scene(&h).view_proj, back, 0.0).is_none(),
            "the spot is behind the camera"
        );
        h.photo.as_mut().unwrap().spot = Some(back);
        assert_eq!(guides(&h), ahead, "the cross still shows");
        let [x, y] = h.behind(back);
        assert!(
            (x - SCREEN_W / 2.0).abs() < 1.0 && y == SCREEN_H,
            "straight behind is the middle of the bottom edge: {x}, {y}"
        );
    }

    /// The middles of the guide crosses on the bottom screen's map.
    fn map_crosses(h: &Harvest, clean: bool) -> Vec<[f32; 2]> {
        let mut f = Frame::default();
        h.photo_frame(&mut f, clean);
        let bars = f.bottom.shapes.iter().filter_map(|s| {
            if let crate::Shape::Rect {
                x,
                y,
                w: 24.0,
                h: 4.0,
                color,
            } = *s
            {
                (color == GUIDE).then_some([x + 12.0, y + 2.0])
            } else {
                None
            }
        });
        bars.collect()
    }

    #[test]
    fn the_cross_shows_on_the_map_below_too_but_never_in_a_capture() {
        let mut h = placing(26);
        hold(&mut h, Buttons::UP | Buttons::RIGHT, 20);
        let (at, cam) = (spot(&h).unwrap(), h.camera());
        let want = [
            (at[0] - cam[0]) * map_scale(),
            (at[1] - cam[1]) * map_scale(),
        ];
        assert_eq!(
            map_crosses(&h, false),
            [want],
            "the map marks where the next prop drops"
        );
        assert!(map_crosses(&h, true).is_empty(), "a capture leaves it out");
        press(&mut h, Buttons::L2);
        assert!(
            map_crosses(&h, false).is_empty(),
            "and only Props and Place show it"
        );
    }

    #[test]
    fn props_dropped_one_after_another_stand_apart() {
        let mut h = propping(18);
        for _ in 0..4 {
            press(&mut h, Buttons::R2);
        }
        let at: Vec<[f32; 2]> = dropped(&h).iter().map(|d| d.at).collect();
        assert_eq!(at[0], h.focus(), "the first drops where the camera looks");
        for (i, a) in at.iter().enumerate() {
            assert!(
                at[..i].iter().all(|b| len(sub(*a, *b)) >= TILE),
                "each stands clear of those before it: {at:?}"
            );
        }
    }

    #[test]
    fn a_row_held_back_at_the_map_edge_grows_the_other_way_instead_of_stacking() {
        let mut h = placing(22);
        let width = h.map.width_px();
        h.me_mut().view_yaw = -std::f32::consts::FRAC_PI_2;
        h.me_mut().pos = [width - 4.0 * TILE, 12.0 * TILE];
        h.photo.as_mut().unwrap().spot = Some([width - TILE / 2.0, 10.0 * TILE]);
        for _ in 0..4 {
            press(&mut h, Buttons::R2);
        }
        let at: Vec<[f32; 2]> = dropped(&h).iter().map(|d| d.at).collect();
        for (i, a) in at.iter().enumerate() {
            assert!(
                at[..i].iter().all(|b| len(sub(*a, *b)) >= TILE),
                "each stands clear of those before it: {at:?}"
            );
        }
        assert!(
            at.windows(2).all(|w| w[1][0] < w[0][0]),
            "the row runs west from the edge: {at:?}"
        );
        hold(&mut h, Buttons::DOWN, 5);
        press(&mut h, Buttons::R2);
        let p = h.photo.as_ref().unwrap();
        assert_eq!(
            p.row.unwrap().ends,
            [dropped(&h)[4].at; 2],
            "sliding the cross starts a new row"
        );
    }

    #[test]
    fn a_row_held_back_at_both_ends_leaves_the_cross_where_it_is() {
        let mut p = Photo::new(0.0);
        let at = [5.0 * TILE, 5.0 * TILE];
        p.spot = Some(at);
        p.drop_at_mark(at, 0.0, |_| at);
        assert_eq!(p.spot, Some(at));
    }

    #[test]
    fn the_cross_stays_near_the_player_and_on_the_map() {
        let mut h = placing(19);
        let size = [h.map.width_px(), h.map.height_px()];
        for held in [Buttons::UP, Buttons::DOWN, Buttons::LEFT, Buttons::RIGHT] {
            hold(&mut h, held, 600);
            let [x, y] = spot(&h).unwrap();
            assert!(
                len(sub([x, y], h.me().pos)) <= PLACE_REACH + 0.01,
                "{held:?}: {x}, {y}"
            );
            assert!(
                (0.0..size[0]).contains(&x) && (0.0..size[1]).contains(&y),
                "{held:?}: {x}, {y}"
            );
        }
        assert_eq!(
            within([-500.0, -500.0], [10.0, 10.0], size),
            [TILE / 2.0; 2]
        );
    }

    #[test]
    fn a_touch_screen_slides_the_cross_with_the_stick_and_the_strip_still_turns() {
        let mut h = placing(20);
        let yaw = h.me().view_yaw;
        for _ in 0..20 {
            h.update(
                &Input {
                    stick: [0.0, -1.0],
                    look: 1.0,
                    ..Default::default()
                },
                DT,
                &mut Vec::new(),
            );
        }
        assert!(spot(&h).is_some(), "the stick slides the cross");
        assert!(
            h.me().view_yaw != yaw,
            "and the turn strip turns the camera"
        );
        press(&mut h, Buttons::R2);
        assert_eq!(dropped(&h).len(), 1, "Change drops it");
    }

    /// Whether each cell's middle blocks the player.
    fn blocked(h: &Harvest) -> Vec<bool> {
        (0..h.map.w * h.map.h)
            .map(|i| {
                h.map.hits(
                    ((i % h.map.w) as f32 + 0.5) * TILE,
                    ((i / h.map.w) as f32 + 0.5) * TILE,
                    [1.0; 2],
                )
            })
            .collect()
    }

    #[test]
    fn leaving_after_placing_props_leaves_the_run_as_it_was() {
        let mut h = placing(21);
        let (t, pos, hp, heading) = (
            h.t,
            h.me().pos,
            h.me().hp,
            h.photo.as_ref().unwrap().heading,
        );
        let (map, solid) = (
            h.map.props.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
            blocked(&h),
        );
        hold(&mut h, Buttons::UP | Buttons::RIGHT, 30);
        for _ in 0..3 {
            press(&mut h, Buttons::R2);
        }
        press(&mut h, Buttons::B);
        assert_eq!(
            (h.t, h.me().pos, h.me().hp, h.me().view_yaw, h.zoom, h.lift),
            (t, pos, hp, heading, 1.0, 0.0)
        );
        assert_eq!(
            h.map.props.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
            map,
            "the run's map never gets them"
        );
        assert_eq!(blocked(&h), solid, "nor anything blocked where they stood");
        press(&mut h, Buttons::A);
        assert_eq!(
            (spot(&h), dropped(&h).len()),
            (None, 0),
            "and photo mode opens with the cross ahead again"
        );
    }

    #[test]
    fn a_players_props_follow_the_games_and_drop_into_the_picture_if_they_stand_in_3d() {
        let _lock = art::test_lock();
        let read = |text: &str| super::super::props::prop_fields(text).unwrap();
        let (tank, blank) = (read("[rusty_tank]\nstand slab 4"), read("[blank_test]"));
        let stand = tank.stand;
        super::super::props::set_props(vec![
            (tank, vec![(art::WINDMILL_FAN.to_vec(), stand)]),
            (blank, vec![(vec![art::WHITE], None)]),
        ]);
        let mut h = propping(16);
        super::super::props::set_props(Vec::new());
        let choices = h.photo.as_ref().unwrap().choices.clone();
        assert_eq!(
            choices[..PROPS.len()]
                .iter()
                .map(|c| c.0.as_str())
                .collect::<Vec<_>>(),
            PROPS.map(|p| p.0),
            "the game's own come first"
        );
        assert_eq!(
            choices[PROPS.len()..],
            [("Rusty tank".to_string(), art::WINDMILL_FAN[0])],
            "then the players', leaving out one that can't stand"
        );
        hold(&mut h, Buttons::LEFT, 1);
        hold(&mut h, Buttons::NONE, 1);
        hold(&mut h, Buttons::LEFT, 1);
        assert!(
            help(&h).contains("[Props: Rusty tank (0 in)]"),
            "{}",
            help(&h)
        );
        let cards = top_scene(&h).cards.len();
        press(&mut h, Buttons::R2);
        assert_eq!(dropped(&h)[0].art, art::WINDMILL_FAN[0]);
        assert!(
            top_scene(&h).cards.len() > cards,
            "it stands in the frozen view"
        );
    }

    #[test]
    fn a_dropped_props_front_faces_the_camera_whichever_way_it_looks() {
        let upright: Vec<Art> = PROPS
            .iter()
            .map(|p| super::sprite(p.1))
            .filter(|&a| matches!(view3d::drop_stand(a), Stand::Prop { .. }))
            .take(4)
            .collect();
        assert!(!upright.is_empty());
        let at = [6.0 * TILE, 6.0 * TILE];
        let center = glam::Vec3::new(6.0, 0.0, 6.0);
        for a in upright {
            for k in 0..8 {
                let yaw = k as f32 * std::f32::consts::TAU / 8.0 - 3.0;
                let mut p = Photo::new(yaw);
                p.prop = PROPS.iter().position(|q| super::sprite(q.1) == a).unwrap();
                p.drop_prop(at, yaw);
                let d = p.props[0];
                let eye = center - glam::Vec3::new(yaw.cos(), 0.0, yaw.sin()) * 3.0 + glam::Vec3::Y;
                let mut cards = Vec::new();
                view3d::dropped(&mut cards, eye, d.art, d.stand, d.at, d.angle);
                let area = |c: &crate::scene3d::Card| {
                    (c.corners[1] - c.corners[0])
                        .cross(c.corners[3] - c.corners[0])
                        .length()
                };
                let front = cards
                    .iter()
                    .max_by(|x, y| area(x).total_cmp(&area(y)))
                    .unwrap();
                let toward = glam::Vec3::new(-yaw.cos(), 0.0, -yaw.sin());
                assert!(
                    front.normal.normalize().dot(toward) > 0.99,
                    "{a:?} at yaw {yaw}: its front faces {}",
                    front.normal
                );
            }
        }
    }

    #[test]
    fn l1_still_raises_the_camera_while_posing() {
        let mut h = posing(12);
        hold(&mut h, Buttons::L1 | Buttons::UP, 20);
        assert!(h.lift > 0.0);
    }

    #[test]
    fn a_clean_frame_has_the_scene_and_nothing_over_it() {
        let h = photo_mode(6);
        let mut f = Frame::default();
        h.photo_frame(&mut f, false);
        assert!(
            f.top.cards.is_some() && !f.top.shapes.is_empty(),
            "the guides show while setting up"
        );
        let mut f = Frame::default();
        h.photo_frame(&mut f, true);
        assert!(
            f.top.cards.is_some() && f.top.shapes.is_empty(),
            "a capture has no HUD and no guides"
        );
    }

    #[test]
    fn with_the_touch_keys_showing_the_guides_name_them_and_no_pad_buttons() {
        let mut h = photo_mode(10);
        h.set_touch_keys(true);
        for _ in Setting::ALL {
            let text = help(&h);
            for pad in ["L1", "L2", "R1", "R2", "B or Start", "X:", "Y:", "D-pad"] {
                assert!(!text.contains(pad), "{pad} in {text}");
            }
            assert!(
                text.contains("Setting: choose") && text.contains("Back: leave"),
                "{text}"
            );
            press(&mut h, Buttons::L2);
        }
        h.set_touch_keys(false);
        assert!(help(&h).contains("L2: choose") && help(&h).contains("B or Start: back"));
    }
    fn walking(seed: u64) -> Harvest {
        let mut h = photo_mode(seed);
        while h.photo.as_ref().unwrap().setting != Setting::Walk {
            press(&mut h, Buttons::L2);
        }
        h
    }

    fn walk(h: &Harvest) -> Option<[f32; 2]> {
        h.photo.as_ref().unwrap().walk
    }

    #[test]
    fn walking_starts_where_the_camera_stood_and_the_d_pad_walks_and_turns_it() {
        let mut h = walking(30);
        let (yaw, eye) = (h.me().view_yaw, view3d::scene(&h).eye);
        assert!(help(&h).contains("[Walk: with you]"), "{}", help(&h));
        hold(&mut h, Buttons::UP, 1);
        assert!(
            (view3d::scene(&h).eye - eye).length() < 0.1,
            "the first step leaves the view where it was"
        );
        hold(&mut h, Buttons::UP, 59);
        let moved = view3d::scene(&h).eye - eye;
        let speed = crate::tuning::tuning().photo_walk;
        assert!(
            (moved.length() - speed / TILE).abs() < 0.05,
            "a second walks photo_walk pixels: {moved}"
        );
        assert!(
            moved
                .normalize()
                .dot(glam::Vec3::new(yaw.cos(), 0.0, yaw.sin()))
                > 0.99,
            "straight ahead"
        );
        assert!(help(&h).contains("tiles off]"), "{}", help(&h));
        let at = walk(&h).unwrap();
        hold(&mut h, Buttons::RIGHT, 30);
        assert!(
            h.me().view_yaw != yaw && walk(&h) == Some(at),
            "Left and Right turn on the spot"
        );
        hold(&mut h, Buttons::L1 | Buttons::UP, 20);
        assert!(
            h.lift > 0.0 && walk(&h) == Some(at),
            "L1 still raises the camera"
        );
    }

    #[test]
    fn a_stick_or_the_touch_stick_steps_aside_and_the_turn_strip_turns() {
        let mut h = walking(31);
        let yaw = h.me().view_yaw;
        h.update(
            &Input {
                stick: [1.0, 0.0],
                ..Default::default()
            },
            DT,
            &mut Vec::new(),
        );
        let start = walk(&h).unwrap();
        for _ in 0..30 {
            h.update(
                &Input {
                    stick: [1.0, 0.0],
                    ..Default::default()
                },
                DT,
                &mut Vec::new(),
            );
        }
        let d = norm(sub(walk(&h).unwrap(), start));
        assert!(
            (d[0] * -yaw.sin() + d[1] * yaw.cos()) > 0.99,
            "the stick steps to the view's right: {d:?}"
        );
        assert_eq!(h.me().view_yaw, yaw, "without turning");
        h.update(
            &Input {
                look: 1.0,
                ..Default::default()
            },
            DT,
            &mut Vec::new(),
        );
        assert!(h.me().view_yaw != yaw, "the turn strip turns");
    }

    #[test]
    fn the_camera_walks_through_the_horde_and_props_but_stays_on_the_map() {
        let mut h = walking(32);
        let size = [h.map.width_px(), h.map.height_px()];
        for held in [Buttons::UP, Buttons::DOWN] {
            hold(&mut h, held, 1200);
            let [x, y] = walk(&h).unwrap();
            assert!(
                (0.0..size[0]).contains(&x) && (0.0..size[1]).contains(&y),
                "{held:?}: {x}, {y}"
            );
        }
        let far = len(sub(walk(&h).unwrap(), h.me().pos));
        assert!(far > 20.0 * TILE, "nothing stops it: {far}");
    }

    #[test]
    fn the_camera_walked_into_the_horde_frames_it_and_props_drop_ahead_of_it() {
        let mut h = walking(33);
        let target = h
            .zombies
            .iter()
            .map(|z| z.pos)
            .max_by(|a, b| len(sub(*a, h.me().pos)).total_cmp(&len(sub(*b, h.me().pos))))
            .unwrap();
        let p = h.photo.as_mut().unwrap();
        p.walk = Some(target);
        assert!(
            h.pickable()
                .iter()
                .all(|&i| len(sub(h.zombies[i].pos, h.anchor())) < PICK_REACH)
        );
        let yaw = h.me().view_yaw;
        let ahead = [
            target[0] + yaw.cos() * (BACK + FOCUS),
            target[1] + yaw.sin() * (BACK + FOCUS),
        ];
        assert!(
            len(sub(h.focus(), ahead)) < 0.01,
            "where the camera looks is ahead of where it stands"
        );
        let eye = view3d::scene(&h).eye;
        assert!(
            (glam::Vec2::new(eye.x, eye.z) - glam::Vec2::new(target[0], target[1]) / TILE).length()
                < 0.01,
            "the camera stands there"
        );
    }

    #[test]
    fn the_map_follows_the_walked_camera_and_marks_it() {
        let mut h = walking(34);
        hold(&mut h, Buttons::UP, 120);
        let w = walk(&h).unwrap();
        let mut f = Frame::default();
        h.photo_frame(&mut f, true);
        let cam = h.camera_around(w);
        let want = [
            (w[0] - cam[0]) * map_scale(),
            (w[1] - 6.0 - cam[1]) * map_scale(),
        ];
        let marked = f.bottom.shapes.iter().any(|s| matches!(*s, crate::Shape::Circle { x, y, color, .. } if color == GUIDE && (x - want[0]).abs() < 0.01 && (y - want[1]).abs() < 0.01));
        assert!(
            marked,
            "the map marks where the camera stands, even in a capture"
        );
    }

    #[test]
    fn x_brings_the_camera_back_and_leaving_leaves_the_run_and_player_as_they_were() {
        let mut h = walking(35);
        let (t, pos, hp, heading) = (
            h.t,
            h.me().pos,
            h.me().hp,
            h.photo.as_ref().unwrap().heading,
        );
        let zombies: Vec<[f32; 2]> = h.zombies.iter().map(|z| z.pos).collect();
        let sum = super::super::replay::checksum(&h);
        hold(&mut h, Buttons::UP | Buttons::LEFT, 90);
        press(&mut h, Buttons::X);
        assert_eq!(walk(&h), None, "X walks it back to the player");
        hold(&mut h, Buttons::DOWN, 90);
        assert!(walk(&h).is_some());
        press(&mut h, Buttons::B);
        assert_eq!(
            (h.t, h.me().pos, h.me().hp, h.me().view_yaw, h.zoom, h.lift),
            (t, pos, hp, heading, 1.0, 0.0)
        );
        assert_eq!(h.zombies.iter().map(|z| z.pos).collect::<Vec<_>>(), zombies);
        assert_eq!(
            super::super::replay::checksum(&h),
            sum,
            "nothing the replay checks moved"
        );
        press(&mut h, Buttons::A);
        assert_eq!(
            walk(&h),
            None,
            "photo mode opens with the camera back on the player"
        );
    }
}
