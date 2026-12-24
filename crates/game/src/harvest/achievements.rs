//! The achievements `achievements.txt` lists, and which of them a player's records have earned.

use std::sync::OnceLock;

use super::powerups::{Progress, Unlock};
use crate::strings::{Words, language_line};

#[derive(Clone, Debug, PartialEq)]
pub struct Achievement {
    pub id: String,
    pub name: Words,
    pub when: Unlock,
}

impl Achievement {
    /// What it takes, in words.
    pub fn about(&self) -> String {
        self.when.text()
    }
}

pub const TEXT: &str = include_str!("../../achievements.txt");

/// Reads `achievements.txt`; errors name the line.
pub fn parse(text: &str) -> Result<Vec<Achievement>, String> {
    let mut out: Vec<Achievement> = Vec::new();
    let mut whens: Vec<Option<Unlock>> = Vec::new();
    let finish = |out: &[Achievement], whens: &[Option<Unlock>]| match (out.last(), whens.last()) {
        (Some(a), Some(None)) => Err(format!("[{}] has no when line", a.id)),
        (Some(a), _) if a.name.base().is_empty() => Err(format!("[{}] has no name", a.id)),
        _ => Ok(()),
    };
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(id) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            finish(&out, &whens).map_err(|e| format!("{n}: {e}"))?;
            if id.is_empty()
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            {
                return Err(format!(
                    "{n}: [{id}]: an id is lowercase letters, digits and _"
                ));
            }
            if out.iter().any(|a| a.id == id) {
                return Err(format!("{n}: [{id}] appears twice"));
            }
            out.push(Achievement {
                id: id.into(),
                name: Words::default(),
                when: Unlock::Start,
            });
            whens.push(None);
            continue;
        }
        let (Some(a), Some(when)) = (out.last_mut(), whens.last_mut()) else {
            return Err(format!("{n}: a line before the first [id]"));
        };
        let (key, rest) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(k, r)| (k, r.trim()));
        let (word, code) = language_line(key);
        match key {
            _ if word == "name" && !rest.is_empty() => a.name.set(code, rest.into()),
            "when" => {
                let w = Unlock::parse(key, rest).map_err(|e| format!("{n}: {e}"))?;
                if w == Unlock::Start {
                    return Err(format!("{n}: [{}] would unlock from the start", a.id));
                }
                a.when = w;
                *when = Some(w);
            }
            _ => return Err(format!("{n}: {key:?} isn't name or when, with a value")),
        }
    }
    finish(&out, &whens).map_err(|e| format!("end: {e}"))?;
    Ok(out)
}

/// Checks the game's own `achievements.txt`: at least one, each named in every language.
#[cfg(test)]
pub(super) fn check_whole(text: &str) -> Result<(), String> {
    let all = parse(text)?;
    if all.is_empty() {
        return Err("no achievements".into());
    }
    match all
        .iter()
        .find_map(|a| Some((&a.id, *a.name.missing().first()?)))
    {
        Some((id, code)) => Err(format!("[{id}] has no name.{code}")),
        None => Ok(()),
    }
}

/// The game's own achievements.
pub fn all() -> &'static [Achievement] {
    static ALL: OnceLock<Vec<Achievement>> = OnceLock::new();
    ALL.get_or_init(|| parse(TEXT).unwrap_or_default())
}

/// The ids of every achievement `p` has earned. Unlocking everything for a try-out earns none.
pub fn reached(p: &Progress) -> impl Iterator<Item = &'static str> {
    let p = Progress {
        everything: false,
        ..*p
    };
    all()
        .iter()
        .filter(move |a| a.when.met(&p))
        .map(|a| a.id.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_achievement_names_its_line() {
        let fails = |text: &str| parse(text).unwrap_err();
        assert_eq!(fails("name X"), "1: a line before the first [id]");
        assert_eq!(fails("[a]\nname A"), "end: [a] has no when line");
        assert_eq!(fails("[a]\nwhen nights 1\n[b]"), "3: [a] has no name");
        assert_eq!(
            fails("[A]"),
            "1: [A]: an id is lowercase letters, digits and _"
        );
        assert_eq!(
            fails("[a]\nname A\nwhen nights 1\n[a]"),
            "4: [a] appears twice"
        );
        assert_eq!(
            fails("[a]\nname A\nwhen start"),
            "3: [a] would unlock from the start"
        );
        assert!(fails("[a]\nname A\nwhen kills lots").starts_with("3: \"lots\""));
        assert!(fails("[a]\nname A\nicon X").starts_with("3: \"icon\""));
    }

    #[test]
    fn a_name_is_shown_in_the_language_drawn_else_in_english() {
        let two = "[a]\nname Dawn\nname.es Alba\nwhen dawns 1\n[b]\nname Dusk\nwhen dawns 2";
        let a = parse(two).unwrap();
        crate::strings::speak(crate::Language::new("es"));
        assert_eq!((a[0].name.show(), a[1].name.show()), ("Alba", "Dusk"));
        crate::strings::speak(crate::Language::new("en"));
        assert_eq!(a[0].name.show(), "Dawn");
        assert_eq!(check_whole(two), Err("[b] has no name.es".into()));
        assert_eq!(
            parse("[a]\nname.es Alba\nwhen dawns 1").unwrap_err(),
            "end: [a] has no name"
        );
        assert!(parse("[a]\nname Dawn\nname.es").is_err());
    }

    #[test]
    fn only_records_that_meet_a_condition_reach_it() {
        let a = parse("[k]\nname K\nwhen kills 10\n[l]\nname L # level\nwhen level 3").unwrap();
        assert_eq!(
            (a[1].name.base(), a[0].about()),
            ("L", Unlock::Kills(10).text())
        );
        assert_eq!(reached(&Progress::default()).count(), 0);
        let all_on = Progress {
            everything: true,
            ..Progress::default()
        };
        assert_eq!(reached(&all_on).count(), 0, "a try-out earns nothing");
        let first = all().first().expect("the game has achievements");
        assert_eq!(first.when, Unlock::Nights(1));
        let one_night = Progress {
            nights: 1,
            ..Progress::default()
        };
        assert!(reached(&one_night).any(|id| id == first.id));
    }
}
