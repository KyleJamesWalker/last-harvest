//! A recipe: the take a sound starts from and the edits made to it, in order, as text a person can read.
//!
//! ```text
//! take moan-003
//! trim 0.04 0.61
//! pitch -3
//! normalize -1
//! fade_out 0.08
//! ```

use crate::dsp::{self, Pass};
use crate::{Pcm, analyze, denoise, stretch};

/// The longest a sound may grow to while its recipe runs, in seconds.
const MAX_SECS: f32 = 1200.0;

/// One number an edit takes, with the range and step its buttons keep to.
#[derive(Debug)]
pub struct Param {
    pub name: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub default: f32,
    /// Steps multiply, by `step` octaves, for a frequency.
    pub log: bool,
}

/// A kind of edit.
#[derive(Debug)]
pub struct Kind {
    pub key: &'static str,
    pub label: &'static str,
    pub about: &'static str,
    /// It names another take first, before its numbers.
    pub takes: bool,
    pub params: &'static [Param],
}

const fn p(
    name: &'static str,
    unit: &'static str,
    min: f32,
    max: f32,
    step: f32,
    default: f32,
) -> Param {
    Param {
        name,
        unit,
        min,
        max,
        step,
        default,
        log: false,
    }
}

const fn hz(name: &'static str, min: f32, max: f32, default: f32) -> Param {
    Param {
        name,
        unit: "Hz",
        min,
        max,
        step: 1.0 / 6.0,
        default,
        log: true,
    }
}

const fn k(
    key: &'static str,
    label: &'static str,
    about: &'static str,
    params: &'static [Param],
) -> Kind {
    Kind {
        key,
        label,
        about,
        takes: false,
        params,
    }
}

/// Every edit, in the order the editor offers them.
pub const KINDS: &[Kind] = &[
    k(
        "trim",
        "Trim",
        "keep only from start to end",
        &[
            p("start", "s", 0.0, 600.0, 0.01, 0.0),
            p("end", "s", 0.0, 600.0, 0.01, 1.0),
        ],
    ),
    k(
        "fade_in",
        "Fade in",
        "rise from silence",
        &[p("length", "s", 0.0, 10.0, 0.005, 0.01)],
    ),
    k(
        "fade_out",
        "Fade out",
        "fall to silence",
        &[p("length", "s", 0.0, 10.0, 0.01, 0.05)],
    ),
    k(
        "gain",
        "Gain",
        "louder or quieter",
        &[p("gain", "dB", -48.0, 24.0, 1.0, 0.0)],
    ),
    k(
        "normalize",
        "Normalize",
        "loudest peak to a level",
        &[p("peak", "dB", -30.0, 0.0, 0.5, -1.0)],
    ),
    k(
        "loudness",
        "Loudness",
        "average level to a target",
        &[p("rms", "dB", -40.0, -6.0, 1.0, -14.0)],
    ),
    k("dc", "DC offset", "center the waveform", &[]),
    k(
        "highpass",
        "Low cut",
        "cut rumble below",
        &[hz("cutoff", 20.0, 8000.0, 100.0)],
    ),
    k(
        "lowpass",
        "High cut",
        "cut hiss above",
        &[hz("cutoff", 200.0, 20_000.0, 8000.0)],
    ),
    k(
        "denoise",
        "Denoise",
        "remove steady hiss and hum",
        &[p("amount", "", 0.0, 1.0, 0.1, 1.0)],
    ),
    k(
        "gate",
        "Gate",
        "silence what stays quiet",
        &[p("threshold", "dB", -80.0, -10.0, 2.0, -45.0)],
    ),
    k(
        "pitch",
        "Pitch",
        "higher or lower, same length",
        &[p("shift", "st", -24.0, 24.0, 1.0, 0.0)],
    ),
    k(
        "speed",
        "Speed",
        "faster and higher, or slower and lower",
        &[p("shift", "st", -24.0, 24.0, 1.0, 0.0)],
    ),
    k(
        "stretch",
        "Stretch",
        "longer or shorter, same pitch",
        &[p("length", "x", 0.25, 4.0, 0.05, 1.0)],
    ),
    k("reverse", "Reverse", "play backwards", &[]),
    k(
        "distort",
        "Distort",
        "drive into fuzz",
        &[p("drive", "", 0.0, 1.0, 0.05, 0.3)],
    ),
    k(
        "crush",
        "Crush",
        "fewer bits and a held sample",
        &[
            p("bits", "", 2.0, 16.0, 1.0, 8.0),
            p("hold", "", 1.0, 32.0, 1.0, 1.0),
        ],
    ),
    k(
        "echo",
        "Echo",
        "repeats that die away",
        &[
            p("delay", "s", 0.02, 1.0, 0.01, 0.15),
            p("feedback", "", 0.0, 0.9, 0.05, 0.35),
            p("mix", "", 0.0, 1.0, 0.05, 0.4),
        ],
    ),
    k(
        "reverb",
        "Reverb",
        "a room around it",
        &[
            p("size", "", 0.0, 1.0, 0.05, 0.4),
            p("mix", "", 0.0, 1.0, 0.05, 0.3),
        ],
    ),
    Kind {
        key: "layer",
        label: "Layer",
        about: "mix another take in",
        takes: true,
        params: &[
            p("at", "s", -10.0, 10.0, 0.01, 0.0),
            p("gain", "dB", -48.0, 12.0, 1.0, -6.0),
        ],
    },
    k("mono", "Mono", "both channels into one", &[]),
];

/// The kind of edit with this key.
pub fn kind(key: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.key == key)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Op {
    pub key: &'static str,
    /// The other take, for a layer.
    pub take: Option<String>,
    pub args: Vec<f32>,
}

fn number(v: f32) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

impl Op {
    /// A new edit of `key` at its defaults.
    pub fn new(key: &str) -> Option<Self> {
        let kind = kind(key)?;
        Some(Self {
            key: kind.key,
            take: kind.takes.then(String::new),
            args: kind.params.iter().map(|p| p.default).collect(),
        })
    }

    pub fn kind(&self) -> &'static Kind {
        kind(self.key).expect("an op's key is one of KINDS")
    }

    /// Moves number `i` `by` steps, a tenth of a step when `fine`, kept in its range.
    pub fn step(&mut self, i: usize, by: i32, fine: bool) {
        let Some(param) = self.kind().params.get(i) else {
            return;
        };
        let Some(v) = self.args.get_mut(i) else {
            return;
        };
        let step = if fine { param.step / 10.0 } else { param.step };
        *v = if param.log {
            *v * 2f32.powf(step * by as f32)
        } else {
            let n = (*v / step).round() + by as f32;
            n * step
        };
        *v = v.clamp(param.min, param.max);
        if param.log {
            *v = v.round();
        }
    }

    /// Sets number `i`, kept in its range.
    pub fn set(&mut self, i: usize, value: f32) {
        if let (Some(param), Some(v)) = (self.kind().params.get(i), self.args.get_mut(i)) {
            *v = value.clamp(param.min, param.max);
        }
    }

    /// The edit as its line of the recipe.
    pub fn line(&self) -> String {
        let mut words = vec![self.key.to_string()];
        words.extend(self.take.clone());
        words.extend(self.args.iter().map(|v| number(*v)));
        words.join(" ")
    }

    /// A short label for the editor: the edit and its numbers with their units.
    pub fn summary(&self) -> String {
        let kind = self.kind();
        let mut s = kind.label.to_string();
        if let Some(t) = &self.take {
            s += &format!(" {t}");
        }
        for (p, v) in kind.params.iter().zip(&self.args) {
            s += &format!(" {}{}", number(*v), p.unit);
        }
        s
    }

    fn parse(line: &str) -> Result<Self, String> {
        let mut words = line.split_whitespace();
        let key = words.next().unwrap_or("");
        let mut op = Self::new(key).ok_or_else(|| format!("no edit called {key}"))?;
        if op.take.is_some() {
            let take = words.next().ok_or("a layer names the take it mixes in")?;
            if !crate::valid_id(take) {
                return Err(format!("{take} isn't a take's name"));
            }
            op.take = Some(take.into());
        }
        let n = op.args.len();
        for (i, w) in words.enumerate() {
            if i >= n {
                return Err(format!(
                    "{key} takes {n} number{}",
                    if n == 1 { "" } else { "s" }
                ));
            }
            let v: f32 = w.parse().map_err(|_| format!("{w} isn't a number"))?;
            if !v.is_finite() {
                return Err(format!("{w} isn't a number"));
            }
            op.set(i, v);
        }
        Ok(op)
    }

    /// How many times as long the edit makes a sound, but for a tail it adds.
    fn grows(&self) -> f32 {
        let a = self.args.first().copied().unwrap_or(0.0);
        match self.key {
            "stretch" => a,
            "speed" => 2f32.powf(-a / 12.0),
            _ => 1.0,
        }
    }

    /// Applies the edit to `pcm`; a layer reads its take through `take`.
    fn apply(&self, pcm: &mut Pcm, take: &dyn Fn(&str) -> Option<Pcm>) -> Result<(), String> {
        let a = |i: usize| self.args.get(i).copied().unwrap_or(0.0);
        let rate = pcm.rate;
        let each = |pcm: &mut Pcm, f: &dyn Fn(&[f32]) -> Vec<f32>| {
            for c in pcm.chans.iter_mut() {
                *c = f(c);
            }
        };
        match self.key {
            "trim" => {
                let (start, end) = (pcm.frame_at(a(0)), pcm.frame_at(a(1)));
                let end = if end <= start { pcm.len() } else { end };
                *pcm = pcm.slice(start, end);
            }
            "fade_in" | "fade_out" => {
                let n = (a(0) * rate as f32) as usize;
                pcm.chans
                    .iter_mut()
                    .for_each(|c| dsp::fade(c, n, self.key == "fade_out"));
            }
            "gain" => pcm.chans.iter_mut().for_each(|c| dsp::gain(c, a(0))),
            "normalize" => {
                let peak = analyze::peak_db(pcm);
                if peak > -120.0 {
                    pcm.chans.iter_mut().for_each(|c| dsp::gain(c, a(0) - peak));
                }
            }
            "loudness" => {
                let rms = analyze::rms_db(pcm);
                if rms > -120.0 {
                    pcm.chans.iter_mut().for_each(|c| dsp::gain(c, a(0) - rms));
                }
            }
            "dc" => pcm.chans.iter_mut().for_each(|c| dsp::dc(c)),
            "highpass" => pcm
                .chans
                .iter_mut()
                .for_each(|c| dsp::filter(c, rate, a(0), Pass::High)),
            "lowpass" => pcm
                .chans
                .iter_mut()
                .for_each(|c| dsp::filter(c, rate, a(0), Pass::Low)),
            "denoise" => each(pcm, &|c| denoise::denoise(c, rate, a(0))),
            "gate" => pcm.chans.iter_mut().for_each(|c| dsp::gate(c, rate, a(0))),
            "pitch" => each(pcm, &|c| stretch::pitch(c, rate, a(0))),
            "speed" => each(pcm, &|c| dsp::resample(c, 2f64.powf(a(0) as f64 / 12.0))),
            "stretch" => each(pcm, &|c| stretch::stretch(c, rate, a(0))),
            "reverse" => pcm.chans.iter_mut().for_each(|c| c.reverse()),
            "distort" => pcm.chans.iter_mut().for_each(|c| dsp::distort(c, a(0))),
            "crush" => pcm
                .chans
                .iter_mut()
                .for_each(|c| dsp::crush(c, a(0), a(1) as usize)),
            "echo" => each(pcm, &|c| dsp::echo(c, rate, a(0), a(1), a(2))),
            "reverb" => each(pcm, &|c| dsp::reverb(c, rate, a(0), a(1))),
            "layer" => {
                let name = self.take.as_deref().unwrap_or("");
                let other = take(name).ok_or_else(|| format!("there's no take {name} to layer"))?;
                let other = other.resampled(rate).mixed();
                let at = (a(0) * rate as f32).round() as i64;
                let g = dsp::from_db(a(1));
                for c in pcm.chans.iter_mut() {
                    dsp::mix_in(c, &other, at, g);
                }
                let n = pcm.chans.iter().map(Vec::len).max().unwrap_or(0);
                pcm.chans.iter_mut().for_each(|c| c.resize(n, 0.0));
            }
            "mono" => pcm.chans = vec![pcm.mixed()],
            _ => {}
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Recipe {
    pub take: String,
    pub ops: Vec<Op>,
}

impl Recipe {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut r = Recipe::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let fail = |e: String| format!("line {}: {e}", n + 1);
            if let Some(take) = line.strip_prefix("take ") {
                let take = take.trim();
                if !crate::valid_id(take) {
                    return Err(fail(format!("{take} isn't a take's name")));
                }
                r.take = take.into();
            } else {
                r.ops.push(Op::parse(line).map_err(fail)?);
            }
        }
        if r.take.is_empty() {
            return Err("a recipe starts from a take: add a take line".into());
        }
        Ok(r)
    }

    pub fn to_text(&self) -> String {
        let mut s = format!("take {}\n", self.take);
        for op in &self.ops {
            s += &op.line();
            s.push('\n');
        }
        s
    }

    /// The sound the recipe makes, reading takes through `take`.
    pub fn render(&self, take: &dyn Fn(&str) -> Option<Pcm>) -> Result<Pcm, String> {
        let mut pcm = take(&self.take).ok_or_else(|| format!("there's no take {}", self.take))?;
        for op in &self.ops {
            if pcm.secs() * op.grows() > MAX_SECS {
                return Err(format!("{} makes it too long", op.summary()));
            }
            op.apply(&mut pcm, take)?;
            if pcm.is_empty() {
                return Err(format!("nothing is left after {}", op.summary()));
            }
        }
        for c in pcm.chans.iter_mut() {
            c.iter_mut().for_each(|s| *s = s.clamp(-1.0, 1.0));
        }
        Ok(pcm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f32, secs: f32, level: f32) -> Pcm {
        let n = (rate as f32 * secs) as usize;
        Pcm::mono(
            rate,
            (0..n)
                .map(|i| level * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin())
                .collect(),
        )
    }

    fn takes(name: &str) -> Option<Pcm> {
        match name {
            "moan-001" => Some(tone(44_100, 220.0, 1.0, 0.3)),
            "growl" => Some(tone(48_000, 110.0, 0.5, 0.3)),
            _ => None,
        }
    }

    #[test]
    fn a_recipe_reads_back_as_written() {
        let text = "take moan-001\ntrim 0.1 0.6\npitch -3\nlayer growl 0.05 -6\nhighpass 120\nnormalize -1\nfade_out 0.08\n";
        let r = Recipe::parse(text).unwrap();
        assert_eq!(r.ops.len(), 6);
        assert_eq!(r.to_text(), text);
        assert_eq!(Recipe::parse(&r.to_text()).unwrap(), r);
    }

    #[test]
    fn a_bad_line_says_where_it_is() {
        let e = Recipe::parse("take a\nwobble 3").unwrap_err();
        assert!(e.starts_with("line 2"), "{e}");
        assert!(Recipe::parse("trim 0 1").is_err());
        assert!(Recipe::parse("take a\ngain 1 2").is_err());
        assert!(Recipe::parse("take ../x").is_err());
        assert!(Recipe::parse("take a\ngain nan").is_err());
    }

    #[test]
    fn numbers_keep_to_their_range() {
        let r = Recipe::parse("take a\ngain 99\nhighpass 2").unwrap();
        assert_eq!(r.ops[0].args, vec![24.0]);
        assert_eq!(r.ops[1].args, vec![20.0]);
        let mut op = Op::new("pitch").unwrap();
        op.step(0, -30, false);
        assert_eq!(op.args[0], -24.0);
        let mut f = Op::new("lowpass").unwrap();
        f.step(0, 6, false);
        assert_eq!(f.args[0], 16_000.0);
        let mut t = Op::new("trim").unwrap();
        t.step(1, 3, true);
        assert!((t.args[1] - 1.003).abs() < 1e-5);
    }

    #[test]
    fn rendering_runs_each_edit_in_order() {
        let r =
            Recipe::parse("take moan-001\ntrim 0.25 0.75\nnormalize -6\nfade_out 0.1\n").unwrap();
        let out = r.render(&takes).unwrap();
        assert!((out.secs() - 0.5).abs() < 0.001);
        assert!((analyze::peak_db(&out) + 6.0).abs() < 0.1);
        assert_eq!(*out.chans[0].last().unwrap(), 0.0);
        let loud = Recipe::parse("take moan-001\nloudness -20")
            .unwrap()
            .render(&takes)
            .unwrap();
        assert!((analyze::rms_db(&loud) + 20.0).abs() < 0.1);
    }

    #[test]
    fn a_layer_mixes_another_take_in_at_its_offset_and_rate() {
        let r = Recipe::parse("take moan-001\ntrim 0 0.2\nlayer growl 0.1 0").unwrap();
        let out = r.render(&takes).unwrap();
        assert_eq!(out.rate, 44_100);
        assert!((out.secs() - 0.6).abs() < 0.002, "{}", out.secs());
        let missing = Recipe::parse("take moan-001\nlayer nope 0 0").unwrap();
        assert!(missing.render(&takes).unwrap_err().contains("nope"));
    }

    #[test]
    fn speed_and_pitch_change_what_they_say() {
        let fast = Recipe::parse("take moan-001\nspeed 12")
            .unwrap()
            .render(&takes)
            .unwrap();
        assert!((fast.secs() - 0.5).abs() < 0.01);
        assert!((analyze::dominant_hz(&fast) - 440.0).abs() < 4.0);
        let high = Recipe::parse("take moan-001\npitch 12")
            .unwrap()
            .render(&takes)
            .unwrap();
        assert!((high.secs() - 1.0).abs() < 0.01);
        assert!((analyze::dominant_hz(&high) - 440.0).abs() < 6.0);
    }

    #[test]
    fn every_kind_renders_at_its_defaults() {
        for kind in KINDS {
            let mut op = Op::new(kind.key).unwrap();
            if op.take.is_some() {
                op.take = Some("growl".into());
            }
            let r = Recipe {
                take: "moan-001".into(),
                ops: vec![op],
            };
            let out = r
                .render(&takes)
                .unwrap_or_else(|e| panic!("{}: {e}", kind.key));
            assert!(
                !out.is_empty() && out.chans.iter().flatten().all(|s| s.is_finite()),
                "{}",
                kind.key
            );
        }
    }

    #[test]
    fn stacked_stretches_stop_before_they_fill_memory() {
        let r = Recipe::parse(&format!("take moan-001\n{}", "stretch 4\n".repeat(20))).unwrap();
        assert!(r.render(&takes).unwrap_err().contains("too long"));
        let r = Recipe::parse(&format!("take moan-001\n{}", "speed -24\n".repeat(20))).unwrap();
        assert!(r.render(&takes).unwrap_err().contains("too long"));
    }

    #[test]
    fn trimming_away_everything_says_so() {
        let r = Recipe::parse("take moan-001\ntrim 5 6").unwrap();
        assert!(r.render(&takes).unwrap_err().contains("nothing is left"));
    }
}
