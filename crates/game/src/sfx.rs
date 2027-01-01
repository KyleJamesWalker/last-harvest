/// Every name a recorded sound file stands in for a synth cue by, past the enemies' `kill-` sounds and weapons'
/// sound groups.
pub const CUES: &[&str] = &[
    "start",
    "miss",
    "gameover",
    "turn",
    "shot",
    "blast",
    "slash",
    "thud",
    "crit",
    "boom",
    "throw",
    "pickup",
    "heal",
    "hurt",
    "heartbeat",
    "levelup",
    "pick",
    "pick-rare",
    "rise",
    "groan",
    "caw",
    "bell",
    "horde",
    "dawn",
    "zap",
    "bark",
    "spit",
    "splat",
    "menu-move",
    "menu-open",
    "menu-back",
    "title-moan",
    "reel-start",
    "reel-tick",
    "reel-stop",
    "reel-rare",
];

/// The sample rates a sound file may have, and the longest a sound effect may play.
pub const SOUND_RATES: std::ops::RangeInclusive<f32> = 1000.0..=384_000.0;
pub const MAX_SOUND_SECONDS: f32 = 30.0;
/// Each cue plays up to this fraction sharp or flat, so repeats don't drone.
pub const SOUND_JITTER: f32 = 0.05;
/// The level everything plays at, at full volume.
pub const SOUND_MIX: f32 = 0.25;
/// The ambience beds that play under everything, by file name, and how loud each sits.
pub const BEDS: [(&str, f32); 3] = [
    ("ambience", 0.15),
    ("ambience-2", 0.075),
    ("ambience-3", 0.4),
];

/// The night's music by file name: one song in layers of the same length, each coming in as the danger grows.
pub const NIGHT_MUSIC: [&str; 3] = ["music", "music-near", "music-swarm"];
/// The music for the run home at dawn.
pub const DAWN_MUSIC: &str = "music-dawn";

/// The map a pack's music file `name` is for, and which of the `NIGHT_MUSIC` layers it is: `music.<map>`,
/// `music.<map>-near` or `music.<map>-swarm`.
pub fn map_music(name: &str) -> Option<(&str, usize)> {
    let [first, ..] = NIGHT_MUSIC;
    let rest = name.strip_prefix(first)?.strip_prefix('.')?;
    NIGHT_MUSIC.iter().enumerate().find_map(|(i, layer)| {
        let map = rest.strip_suffix(layer.strip_prefix(first)?)?;
        crate::valid_map_id(map).then_some((map, i))
    })
}

/// Whether the sound `name` streams and loops, as long as it likes, in place of playing as an effect.
pub fn sound_loops(name: &str) -> bool {
    map_music(name).is_some()
        || NIGHT_MUSIC.contains(&name)
        || name == DAWN_MUSIC
        || BEDS.iter().any(|(bed, _)| *bed == name)
}

/// Sound cues the game asks the backend to play; the backend owns the synth.
/// `pan` runs from -100 (left) to 100 (right) and `gain` from 0 to 255, for sounds placed in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    /// Button tester blip; the value picks the pitch.
    Tick(u8),
    /// A menu's focus or a setting moving, a page or choice opening, and one closing.
    MenuMove,
    MenuOpen,
    MenuBack,
    /// The level-up cards' reels: the crank that sets them off, a picture going by, one stopping, and one stopping on
    /// a rare or found card.
    ReelStart,
    ReelTick,
    ReelStop,
    ReelRare,
    /// One of the dead walking behind the title.
    Moan {
        pan: i8,
        gain: u8,
    },
    /// Stereo test tones, one per speaker.
    Left,
    Right,
    Start,
    Miss,
    GameOver,
    /// The dead player climbing back out of the ground as a zombie.
    Turn,
    Shot,
    Blast,
    Slash,
    /// A bullet or blade landing; true for a critical hit.
    Thud(bool),
    /// A zombie going down; the value is its kind, by its place in `enemies.txt`.
    Kill(u8),
    Boom {
        pan: i8,
        gain: u8,
    },
    Throw,
    /// Money picked up; each one in a quick run climbs a step.
    Pickup(u8),
    Heal,
    Hurt,
    Heartbeat,
    LevelUp,
    /// An upgrade chosen; true for a rare one.
    Pick(bool),
    Rise {
        pan: i8,
        gain: u8,
    },
    Groan {
        pan: i8,
        gain: u8,
    },
    Caw {
        pan: i8,
        gain: u8,
    },
    /// A ranged zombie spitting, and its spit landing.
    Spit {
        pan: i8,
        gain: u8,
    },
    Splat {
        pan: i8,
        gain: u8,
    },
    /// The bug zapper's bolt.
    Zap,
    /// The farm dog getting stuck in.
    Bark,
    /// The minute bell.
    Bell,
    Horde,
    Dawn,
    /// A weapon's own sound group, by its place among `powerups.txt`'s `sound` names; one with no clips plays
    /// `or`'s voice, by its place in `Sfx::WEAPON`, or nothing past its end.
    Group {
        group: u8,
        or: u8,
    },
}

impl Sfx {
    /// The weapon sounds that have a voice of their own when no clip plays.
    pub const WEAPON: [Sfx; 6] = [
        Sfx::Shot,
        Sfx::Blast,
        Sfx::Slash,
        Sfx::Zap,
        Sfx::Bark,
        Sfx::Throw,
    ];

    /// The group `group` of a weapon whose behaviour's own sound is `own`.
    pub fn group(group: u8, own: Sfx) -> Sfx {
        Sfx::Group {
            group,
            or: Sfx::WEAPON.iter().position(|s| *s == own).unwrap_or(0) as u8,
        }
    }

    /// The group `group` with no voice to play when it has no clips.
    pub fn quiet_group(group: u8) -> Sfx {
        Sfx::Group { group, or: u8::MAX }
    }

    /// What plays when a group has no clips: its weapon's own voice, if any. Any other cue is itself.
    pub fn voice(self) -> Option<Sfx> {
        match self {
            Sfx::Group { or, .. } => Sfx::WEAPON.get(or as usize).copied(),
            s => Some(s),
        }
    }
}
