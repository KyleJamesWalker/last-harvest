//! A take: one recording kept as it came from the microphone or a file, with the words that find it again.

use crate::{Pcm, Region, dsp};

/// What a take says about itself, kept beside its sound as text.
///
/// ```text
/// tags zombie groan low
/// credit Kyle
/// license own recording
/// note the long one from the garage
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeMeta {
    pub tags: Vec<String>,
    pub credit: String,
    pub license: String,
    pub note: String,
}

impl TakeMeta {
    pub fn parse(text: &str) -> Self {
        let mut m = Self::default();
        for line in text.lines() {
            let (key, value) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
            let value = value.trim().to_string();
            match key {
                "tags" => m.tags = Self::words(&value),
                "credit" => m.credit = value,
                "license" => m.license = value,
                "note" => m.note = value,
                _ => {}
            }
        }
        m
    }

    /// Tags as typed: lowercase words, each once.
    pub fn words(text: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for w in text.split(|c: char| c.is_whitespace() || c == ',') {
            let w: String = w
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
                .collect::<String>()
                .to_lowercase();
            if !w.is_empty() && !out.contains(&w) {
                out.push(w);
            }
        }
        out
    }

    pub fn to_text(&self) -> String {
        let one = |s: &str| s.replace(['\n', '\r'], " ");
        let mut s = String::new();
        for (key, value) in [
            ("tags", self.tags.join(" ")),
            ("credit", one(&self.credit)),
            ("license", one(&self.license)),
            ("note", one(&self.note)),
        ] {
            if !value.is_empty() {
                s += &format!("{key} {value}\n");
            }
        }
        s
    }

    /// Whether every word of `query` is in a tag, the credit or the note, or names the take `id`.
    pub fn matches(&self, id: &str, query: &str) -> bool {
        let hay =
            format!("{id} {} {} {}", self.tags.join(" "), self.credit, self.note).to_lowercase();
        query
            .split_whitespace()
            .all(|w| hay.contains(&w.to_lowercase()))
    }
}

/// A name for a take or a sound file: 1 to 40 lowercase letters, digits, - and _, starting with a letter or digit.
pub fn valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// The first `<base>-001`, `<base>-002` and so on that isn't taken.
pub fn next_id(base: &str, taken: &[String]) -> String {
    let base: String = base
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_start_matches(['-', '_'])
        .chars()
        .take(34)
        .collect();
    let base = if base.is_empty() {
        "take".to_string()
    } else {
        base
    };
    (1..)
        .map(|n| format!("{base}-{n:03}"))
        .find(|id| !taken.contains(id))
        .expect("some number is free")
}

/// The regions of `pcm` as takes of their own, each with a few milliseconds' fade so its ends don't click.
pub fn slice_takes(pcm: &Pcm, regions: &[Region]) -> Vec<Pcm> {
    let edge = (pcm.rate as usize / 200).max(1);
    regions
        .iter()
        .map(|&(a, b)| {
            let mut t = pcm.slice(a, b);
            for c in t.chans.iter_mut() {
                dsp::fade(c, edge, false);
                dsp::fade(c, edge, true);
            }
            t
        })
        .filter(|t| !t.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_takes_words_read_back_and_find_it() {
        let m = TakeMeta {
            tags: TakeMeta::words("Zombie, groan  low groan"),
            credit: "Kyle".into(),
            license: "own recording".into(),
            note: "garage\nlate".into(),
        };
        assert_eq!(m.tags, vec!["zombie", "groan", "low"]);
        let back = TakeMeta::parse(&m.to_text());
        assert_eq!(back.note, "garage late");
        assert_eq!(back.tags, m.tags);
        assert!(back.matches("moan-001", "zombie low"));
        assert!(back.matches("moan-001", "moan"));
        assert!(!back.matches("moan-001", "crow"));
    }

    #[test]
    fn names_and_numbering() {
        assert!(valid_id("moan-001") && valid_id("kill_kid-2"));
        assert!(
            !valid_id("")
                && !valid_id("-x")
                && !valid_id("A")
                && !valid_id("../x")
                && !valid_id(&"a".repeat(41))
        );
        assert_eq!(
            next_id("Zombie Moan", &["zombie-moan-001".into()]),
            "zombie-moan-002"
        );
        assert_eq!(next_id("", &[]), "take-001");
        assert_eq!(next_id("(Garage) moan", &[]), "garage--moan-001");
    }

    #[test]
    fn slices_fade_at_their_edges() {
        let pcm = Pcm::mono(1000, vec![1.0; 1000]);
        let t = slice_takes(&pcm, &[(100, 300), (500, 900)]);
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].len(), t[1].len()), (200, 400));
        assert_eq!(t[0].chans[0][0], 0.0);
        assert_eq!(t[0].chans[0][100], 1.0);
    }
}
