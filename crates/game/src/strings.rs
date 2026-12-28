//! The game's words in every language: `strings.txt`'s lines by key, and the names and blurbs the other data files
//! translate beside their own. Like `comfort`, the language is the drawing thread's: nothing a run, a save, a replay
//! or a message to another player records depends on it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;

use crate::sets::PerSet;

const FILE: &str = "strings.txt";
/// The language every string has, which the rest fall back to.
const BASE: &str = "en";

/// A language's code as `strings.txt` and the save write it, such as `es` or `pt-br`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Language([u8; Self::MAX]);

impl Language {
    const MAX: usize = 8;

    pub fn new(code: &str) -> Option<Self> {
        let word = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
        if !(2..=Self::MAX).contains(&code.len()) || !code.bytes().all(word) {
            return None;
        }
        let mut out = [0; Self::MAX];
        out[..code.len()].copy_from_slice(code.as_bytes());
        Some(Self(out))
    }

    pub fn as_str(&self) -> &str {
        let len = self.0.iter().position(|&b| b == 0).unwrap_or(Self::MAX);
        std::str::from_utf8(&self.0[..len]).unwrap_or(BASE)
    }
}

/// `strings.txt` as read: its languages, then each one's lines by `section.key`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Strings {
    /// Each language's code and its own name for itself, English first.
    languages: Vec<(String, String)>,
    lines: Vec<HashMap<String, String>>,
}

impl Strings {
    fn language(&self, code: &str) -> Option<usize> {
        self.languages.iter().position(|(c, _)| c == code)
    }

    /// `key` in language `at`, else in English.
    fn get(&self, at: usize, key: &str) -> Option<&str> {
        [at, 0]
            .into_iter()
            .find_map(|l| self.lines.get(l)?.get(key))
            .map(String::as_str)
    }
}

/// Reads `text` laid over `under`, a line at a time; errors name the line.
pub(crate) fn parse(text: &str, under: Option<&Strings>) -> Result<Strings, String> {
    let mut out = under.cloned().unwrap_or_default();
    let mut section = "";
    let mut own: HashMap<(usize, String), usize> = HashMap::new();
    for (i, raw) in text.lines().enumerate() {
        let (n, line) = (i + 1, raw.split('#').next().unwrap_or("").trim());
        if line.is_empty() {
            continue;
        }
        if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if !word(s) {
                return Err(format!(
                    "{n}: [{s}] isn't a name of lowercase letters, digits and _"
                ));
            }
            section = s;
            continue;
        }
        let (key, value) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(k, v)| (k, v.trim()));
        if value.is_empty() {
            return Err(format!("{n}: {key} needs some words"));
        }
        if section.is_empty() {
            let language = value
                .split_once(char::is_whitespace)
                .filter(|(code, _)| key == "language" && Language::new(code).is_some());
            let Some((code, name)) = language else {
                return Err(format!(
                    "{n}: before the first [section] goes language CODE NAME, such as language es Español"
                ));
            };
            match out.language(code) {
                Some(at) => out.languages[at].1 = name.trim().to_string(),
                None => {
                    out.languages.push((code.into(), name.trim().into()));
                    out.lines.push(HashMap::new());
                }
            }
            if out.languages[0].0 != BASE {
                return Err(format!("{n}: the first language is {BASE}"));
            }
            continue;
        }
        let Some((key, code)) = key.split_once('.').filter(|(k, _)| word(k)) else {
            return Err(format!(
                "{n}: {key} isn't a key and a language, such as play.es"
            ));
        };
        let Some(at) = out.language(code) else {
            return Err(format!(
                "{n}: no language {code}; add a language {code} line at the top"
            ));
        };
        let key = format!("{section}.{key}");
        if own.insert((at, key.clone()), n).is_some() {
            return Err(format!("{n}: {key}.{code} appears twice"));
        }
        out.lines[at].insert(key, value.to_string());
    }
    // A changed English line takes the translations of the old one with it, as a changed name does.
    for key in own.keys().filter(|(at, _)| *at == 0).map(|(_, key)| key) {
        if under.is_some_and(|u| u.lines[0].get(key) != out.lines[0].get(key)) {
            for at in (1..out.lines.len()).filter(|&at| !own.contains_key(&(at, key.clone()))) {
                out.lines[at].remove(key);
            }
        }
    }
    for ((at, key), n) in own {
        let want = out.lines[0].get(&key).map(|t| blanks(t));
        let got = blanks(&out.lines[at][&key]);
        if want.as_ref().is_some_and(|want| *want != got) {
            return Err(format!(
                "{n}: {key} needs the same {{}} marks as in English: {}",
                want.unwrap_or_default().join(" ")
            ));
        }
    }
    Ok(out)
}

fn word(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// The `{0}` and `{A}` marks in `text`, sorted, each once.
fn blanks(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text
        .split('{')
        .skip(1)
        .filter_map(|s| Some(format!("{{{}}}", s.split_once('}')?.0)))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

pub(crate) fn built_in_text() -> &'static str {
    include_str!("../strings.txt")
}

fn built_in() -> &'static Strings {
    static OWN: OnceLock<Strings> = OnceLock::new();
    OWN.get_or_init(|| parse(built_in_text(), None).unwrap_or_else(|e| panic!("{FILE}:{e}")))
}

/// Checks a `strings.txt` as the game will read it, over the game's own.
pub(crate) fn check(text: &str) -> Result<(), String> {
    parse(text, Some(built_in())).map(|_| ())
}

/// Checks the game's own `strings.txt`, with nothing under it: every key in every language.
pub(crate) fn check_whole(text: &str) -> Result<(), String> {
    let all = parse(text, None)?;
    let mut missing: Vec<String> = all
        .lines
        .iter()
        .flat_map(HashMap::keys)
        .flat_map(|key| {
            all.languages
                .iter()
                .zip(&all.lines)
                .filter(|(_, lines)| !lines.contains_key(key))
                .map(move |((code, _), _)| format!("{key}.{code}"))
        })
        .collect();
    missing.sort_unstable();
    missing.dedup();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(" missing {}", missing.join(", ")))
    }
}

/// One line of a `strings.txt` that reads.
#[derive(Clone, Copy, PartialEq)]
enum Line<'a> {
    /// A comment or a blank line.
    Other,
    Language(&'a str),
    Heading(&'a str),
    /// The words for a key of the section above it, in a language.
    Words {
        key: &'a str,
        code: &'a str,
        words: &'a str,
    },
}

fn line_of(raw: &str) -> Line<'_> {
    let line = raw.split('#').next().unwrap_or("").trim();
    if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
        return Line::Heading(s);
    }
    let Some((name, words)) = line.split_once(char::is_whitespace) else {
        return Line::Other;
    };
    match name.split_once('.') {
        Some((key, code)) => Line::Words {
            key,
            code,
            words: words.trim(),
        },
        None => Line::Language(words.split_whitespace().next().unwrap_or("")),
    }
}

/// Each line of `text` with the section it stands in.
fn lines_of(text: &str) -> impl Iterator<Item = (&str, Line<'_>, &str)> {
    let mut section = "";
    text.lines().map(move |raw| {
        let line = line_of(raw);
        if let Line::Heading(s) = line {
            section = s;
        }
        (section, line, raw)
    })
}

/// The whole `strings.txt` a pack's `text` makes over the game's own, to edit; it reads as `text` does.
pub fn whole(text: &str) -> Result<String, String> {
    check(text)?;
    let words = |text| -> HashMap<String, &str> {
        lines_of(text)
            .filter_map(|(section, line, raw)| match line {
                Line::Words { key, code, .. } => Some((format!("{section}.{key}.{code}"), raw)),
                Line::Language(code) => Some((code.to_string(), raw)),
                _ => None,
            })
            .collect()
    };
    let (theirs, own) = (words(text), words(built_in_text()));
    let read = parse(text, Some(built_in()))?;
    let new_english = |key: &str| read.lines[0].get(key) != built_in().lines[0].get(key);
    let mut out: Vec<String> = Vec::new();
    for (section, line, raw) in lines_of(built_in_text()) {
        let id = match line {
            Line::Words { key, code, .. } => format!("{section}.{key}.{code}"),
            Line::Language(code) => code.to_string(),
            _ => String::new(),
        };
        match (theirs.get(&id), line) {
            (Some(raw), _) => out.push(raw.trim().to_string()),
            (None, Line::Words { key, code, .. })
                if code != BASE && new_english(&format!("{section}.{key}")) => {}
            _ => out.push(raw.to_string()),
        }
    }
    let more = |section: &str| -> Vec<String> {
        let new = lines_of(text).filter(|&(s, line, _)| {
            s == section
                && match line {
                    Line::Words { key, code, .. } => {
                        !own.contains_key(&format!("{s}.{key}.{code}"))
                    }
                    Line::Language(code) => !own.contains_key(code),
                    _ => false,
                }
        });
        new.map(|(.., raw)| raw.trim().to_string()).collect()
    };
    let mut sections = vec![""];
    for (_, line, _) in lines_of(text) {
        if let Line::Heading(s) = line
            && !sections.contains(&s)
        {
            sections.push(s);
        }
    }
    for section in sections {
        let more = more(section);
        if more.is_empty() {
            continue;
        }
        let start = match section {
            "" => Some(0),
            _ => out
                .iter()
                .position(|l| line_of(l) == Line::Heading(section)),
        };
        let Some(start) = start else {
            out.extend([String::new(), format!("[{section}]")]);
            out.extend(more);
            continue;
        };
        let end = (start + 1..out.len())
            .find(|&i| matches!(line_of(&out[i]), Line::Heading(_)))
            .unwrap_or(out.len());
        let last = (start..end).rfind(|&i| line_of(&out[i]) != Line::Other);
        let at = last.map_or(end, |i| i + 1);
        out.splice(at..at, more);
    }
    let out = out.join("\n") + "\n";
    same(&out, text)
        .then_some(out)
        .ok_or_else(|| "its lines won't lie over the game's".into())
}

/// `text` without the lines that say what the game already does: its languages and the lines it changes. It reads the
/// same, and stays as written when every line changes something.
pub fn changed(text: &str) -> String {
    let own = built_in();
    let Ok(read) = parse(text, Some(own)) else {
        return text.to_string();
    };
    let keeps = |section: &str, line: Line| match line {
        Line::Words { key, code, words } => {
            let key = format!("{section}.{key}");
            let was = own.language(code).and_then(|at| own.lines[at].get(&key));
            was.map(String::as_str) != Some(words)
                || read.lines[0].get(&key) != own.lines[0].get(&key)
        }
        _ => true,
    };
    if lines_of(text).all(|(section, line, _)| keeps(section, line)) {
        return text.to_string();
    }
    let games: std::collections::HashSet<&str> = built_in_text().lines().map(str::trim).collect();
    let mut out = String::new();
    let mut heading = None;
    for (section, line, raw) in lines_of(text) {
        let own_words = !raw.trim().is_empty() && !games.contains(raw.trim());
        match line {
            Line::Heading(_) => heading = Some(raw.trim()),
            Line::Other if !own_words => {}
            _ if !keeps(section, line) => {}
            _ => {
                if let Some(h) = heading.take() {
                    out += &format!("\n{h}\n");
                }
                out += raw.trim();
                out.push('\n');
            }
        }
    }
    let out = out.trim_start().to_string();
    if same(&out, text) {
        out
    } else {
        text.to_string()
    }
}

/// Whether two `strings.txt`s read the same over the game's own.
pub fn same(a: &str, b: &str) -> bool {
    let read = |t| parse(t, Some(built_in()));
    matches!((read(a), read(b)), (Ok(a), Ok(b)) if a == b)
}

fn strings() -> &'static Strings {
    static ALL: PerSet<Strings> = PerSet::new();
    let all = if crate::data::has_own_strings() {
        ALL.own()
    } else {
        ALL.cell()
    };
    all.get_or_init(|| match crate::data::strings() {
        Some(text) => parse(&text, Some(built_in())).unwrap_or_else(|e| {
            crate::data::note(format!("{FILE}:{e}"));
            built_in().clone()
        }),
        None => built_in().clone(),
    })
}

thread_local! {
    /// The language drawn, by its place in `strings().languages`.
    static NOW: Cell<usize> = const { Cell::new(0) };
    /// The device's language, for a save that hasn't chosen one.
    static DEVICE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The device's language as the platform names it: `es`, `es-MX` or `es_MX.UTF-8`.
pub fn set_device_language(locale: &str) {
    let code = locale
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .replace('_', "-")
        .to_ascii_lowercase();
    DEVICE.set(code);
}

/// The language a save that chose `chosen` plays in, by its place: its own, else the device's, else English.
fn place(chosen: Option<Language>) -> usize {
    let all = strings();
    chosen
        .and_then(|l| all.language(l.as_str()))
        .or_else(|| {
            DEVICE.with_borrow(|d| {
                all.language(d)
                    .or_else(|| all.language(d.split('-').next().unwrap_or("")))
            })
        })
        .unwrap_or(0)
}

/// Draws in the language `chosen` asks for from here on.
pub(crate) fn speak(chosen: Option<Language>) {
    NOW.set(place(chosen));
}

/// The language `by` along from the one `chosen` plays in, wrapping.
pub(crate) fn step(chosen: Option<Language>, by: i32) -> Option<Language> {
    let all = &strings().languages;
    let at = (place(chosen) as i32 + by).rem_euclid(all.len() as i32);
    Language::new(&all[at as usize].0)
}

/// Every language the game has, by code and its own name for itself, English first.
pub fn languages() -> &'static [(String, String)] {
    &strings().languages
}

/// The place of the language being drawn and how many there are, to keep a copy of something for each.
pub(crate) fn place_of_language() -> (usize, usize) {
    (NOW.get(), strings().languages.len())
}

/// What the language being drawn calls itself.
pub(crate) fn language_name() -> &'static str {
    &strings().languages[NOW.get()].1
}

/// Labels are laid out for English; another language's may shrink to fit.
pub(crate) fn may_shrink() -> bool {
    NOW.get() != 0
}

/// The words for `key`, a `section.key` of `strings.txt`.
pub(crate) fn tr(key: &'static str) -> &'static str {
    strings().get(NOW.get(), key).unwrap_or(key)
}

/// `tr(key)` with `args` in place of its `{0}`, `{1}` and so on. Other marks, such as a hint's `{A}`, stay.
pub(crate) fn trf(key: &'static str, args: &[&dyn Display]) -> String {
    fill(tr(key), args)
}

fn fill(text: &str, args: &[&dyn Display]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let arg = after
            .split_once('}')
            .and_then(|(i, tail)| Some((args.get(i.parse::<usize>().ok()?)?, tail)));
        match arg {
            Some((arg, tail)) => {
                write!(out, "{arg}").ok();
                rest = tail;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out + rest
}

/// `tr` of `one` for 1 and of `many`, with the number as its `{0}`, for the rest.
pub(crate) fn count(
    n: impl Display + PartialEq<u32>,
    one: &'static str,
    many: &'static str,
) -> String {
    trf(if n == 1 { one } else { many }, &[&n])
}

/// A name or sentence a data file or card gives, with its lines in other languages, such as `name.es`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    base: String,
    others: Vec<(String, String)>,
    /// The `strings.txt` key of words the game says itself rather than in a data file.
    key: Option<&'static str>,
}

impl From<&str> for Words {
    fn from(text: &str) -> Self {
        Self {
            base: text.into(),
            ..Self::default()
        }
    }
}

impl PartialEq<&str> for Words {
    fn eq(&self, other: &&str) -> bool {
        self.base == *other
    }
}

impl Words {
    /// The words for `key` of `strings.txt`.
    pub(crate) fn of(key: &'static str) -> Self {
        Self {
            key: Some(key),
            ..built_in().get(0, key).unwrap_or(key).into()
        }
    }

    /// The same words, saying `base` where they say nothing without a language.
    pub(crate) fn or_base(mut self, base: &str) -> Self {
        if self.base.is_empty() {
            self.base = base.into();
        }
        self
    }

    /// The line for language `code` alone, if there is one.
    pub fn line(&self, code: &str) -> Option<&str> {
        let own = self.others.iter().find(|(c, _)| c == code);
        own.map(|(_, t)| t.as_str())
    }

    /// The words as written without a language, the same on every device.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// The words to draw. A mod's copy of one of the game's own entries, with no line for the language, keeps the
    /// game's translation while its words are still the game's.
    pub fn show(&self) -> &str {
        if let Some(key) = self.key {
            return tr(key);
        }
        let at = NOW.get();
        if at == 0 {
            return &self.base;
        }
        let code = strings().languages[at].0.as_str();
        self.line(code)
            .or_else(|| own_words().get(&(code, self.base.as_str())).copied())
            .unwrap_or(&self.base)
    }

    /// Sets the words, or with a `code` from `language_line`, their translation.
    pub fn set(&mut self, code: Option<&str>, text: String) {
        match code {
            None => self.base = text,
            Some(code) => {
                self.others.retain(|(c, _)| c != code);
                self.others.push((code.into(), text));
            }
        }
    }

    /// The languages it has no line for, of the game's own.
    pub(crate) fn missing(&self) -> Vec<&'static str> {
        built_in().languages[1..]
            .iter()
            .map(|(c, _)| c.as_str())
            .filter(|code| self.line(code).is_none())
            .collect()
    }
}

/// `key` split into its word and its language: `name.es` is `name` in `es`, and `name` has none.
pub(crate) fn language_line(key: &str) -> (&str, Option<&str>) {
    match key.split_once('.') {
        Some((word, code)) if Language::new(code).is_some() => (word, Some(code)),
        _ => (key, None),
    }
}

/// The game's own translated names and sentences, by language and English.
fn own_words() -> &'static HashMap<(&'static str, &'static str), &'static str> {
    static OWN: OnceLock<HashMap<(&str, &str), &str>> = OnceLock::new();
    OWN.get_or_init(|| {
        let mut out = HashMap::new();
        for file in ["powerups.txt", "enemies.txt", "tuning.txt"] {
            let mut said: HashMap<&str, &str> = HashMap::new();
            for line in crate::harvest::built_in_table(file).unwrap_or("").lines() {
                let line = line.split('#').next().unwrap_or("").trim();
                if line.starts_with('[') {
                    said.clear();
                }
                let Some((key, text)) = line.split_once(char::is_whitespace) else {
                    continue;
                };
                match language_line(key) {
                    (word, Some(code)) => {
                        if let Some(base) = said.get(word) {
                            out.insert((code, *base), text.trim());
                        }
                    }
                    (word, None) => _ = said.insert(word, text.trim()),
                }
            }
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const TWO: &str = "language en English\nlanguage es Español\n[a]\n";

    #[test]
    fn every_key_is_in_every_language() {
        assert_eq!(check_whole(built_in_text()), Ok(()));
        for line in ["play.es Jugar\n", "play.en Play\n"] {
            let short = built_in_text().replacen(line, "", 1);
            let e = check_whole(&short).unwrap_err();
            let key = line.split(' ').next().unwrap();
            assert!(e.contains(&format!("menu.{key}")), "{e}");
        }
    }

    #[test]
    fn a_packs_lines_lie_in_the_whole_file_and_come_out_alone() {
        assert_eq!(
            changed(built_in_text()),
            "language en English\nlanguage es Español\n"
        );
        let own = "language en English\nlanguage es Español\n";
        for pack in [
            // English changes, and drops the Spanish it doesn't bring.
            "[menu]\nplay.en Farm on # shorter\n",
            "[menu]\nplay.en Farm on\nplay.es A la granja\n",
            "[menu]\nplay.es Jugar ya\n",
            // A new language, a new key and a section of its own.
            "# ours\nlanguage fr Français\n\n[menu]\nplay.fr Jouer\n\n[ours]\nhi.en Hi\nhi.fr Salut\n",
            "language es Castellano\n",
            // The Spanish stays because the pack says it again.
            "[menu]\nplay.en Farm on\nplay.es Jugar\n",
        ] {
            let all = whole(pack).unwrap();
            assert!(same(&all, pack), "{pack}");
            assert!(
                all.lines().count() + 3 > built_in_text().lines().count(),
                "{pack}"
            );
            assert_eq!(changed(pack), pack, "it stays as written");
            let out = changed(&all);
            assert!(
                same(&out, pack) && out.lines().count() < 14,
                "{pack}: {out}"
            );
            assert_eq!(whole(&out).unwrap(), all, "{pack}");
        }
        let edited = built_in_text().replacen("play.es Jugar\n", "play.es Jugar ya\n", 1);
        assert_eq!(
            changed(&edited),
            format!("{own}\n[menu]\nplay.es Jugar ya\n")
        );
        let edited = built_in_text().replacen("play.en Play\n", "play.en Farm on\n", 1);
        assert_eq!(
            changed(&edited),
            format!("{own}\n[menu]\nplay.en Farm on\nplay.es Jugar\n"),
            "without its Spanish line the game would drop it"
        );
        assert!(whole("[menu]\nplay.en {0}\nplay.es x\n").is_err());
        assert_eq!(changed("no words"), "no words");
    }

    #[test]
    fn a_line_that_wont_do_is_an_error_naming_it() {
        for (text, n) in [
            ("hello.en Hello", 1),
            ("language fr-FR Français", 1),
            ("[A]", 1),
            ("language en English\n[a]\nhi.fr Salut", 3),
            ("language en English\n[a]\nhi Hello", 3),
            ("language en English\n[a]\nhi.en", 3),
            ("language en English\n[a]\nhi.en Hi\nhi.en Hello", 4),
            ("language es Español", 1),
        ] {
            let e = parse(text, None).unwrap_err();
            assert!(e.starts_with(&format!("{n}: ")), "{text:?}: {e}");
        }
        let e = parse(&format!("{TWO}n.en {{0}} of {{1}}\nn.es {{0}}"), None).unwrap_err();
        assert!(e.starts_with("5: ") && e.ends_with("{0} {1}"), "{e}");
        assert!(
            parse(
                &format!("{TWO}n.en {{0}} of {{1}}\nn.es {{1}}: {{0}}"),
                None
            )
            .is_ok()
        );
    }

    #[test]
    fn a_packs_lines_lie_over_the_games_and_the_rest_fall_back_to_english() {
        let text = "language fr Français\n[menu]\nplay.fr Jouer\nplay.es Juega\nold.en Gone";
        let all = parse(text, Some(built_in())).unwrap();
        let (es, fr) = (all.language("es").unwrap(), all.language("fr").unwrap());
        assert_eq!(all.get(fr, "menu.play"), Some("Jouer"));
        assert_eq!(all.get(fr, "menu.quit"), Some("Quit"), "not in French yet");
        assert_eq!(all.get(es, "menu.play"), Some("Juega"));
        assert_eq!(all.get(es, "menu.quit"), Some("Salir"));
        assert_eq!(all.get(es, "menu.none"), None);
        assert_eq!(check(text), Ok(()));
    }

    #[test]
    fn a_packs_english_shows_in_a_language_it_says_nothing_in() {
        let read = |lines: &str| {
            let all = parse(&format!("[menu]\n{lines}"), Some(built_in())).unwrap();
            let es = all.language("es").unwrap();
            all.get(es, "menu.play").unwrap().to_string()
        };
        assert_eq!(read("play.en Go"), "Go");
        assert_eq!(read("play.en Play"), "Jugar", "the game's own English");
        assert_eq!(read("play.en Go\nplay.es Ya"), "Ya");
        assert_eq!(read("play.es Ya\nplay.en Go"), "Ya", "in either order");
        let marks = "[stats]\nof.en {0} {1} {2}";
        assert_eq!(
            check(marks),
            Ok(()),
            "the old Spanish, with other marks, is gone"
        );
    }

    #[test]
    fn marks_are_filled_and_the_pads_are_left_for_the_hint() {
        assert_eq!(fill("{1}, {A} {0} {", &[&1, &"b"]), "b, {A} 1 {");
        assert_eq!(fill("{2} {", &[&1]), "{2} {");
    }

    #[test]
    fn the_devices_language_plays_until_one_is_chosen() {
        let name = |device: &str, chosen: Option<&str>| {
            set_device_language(device);
            speak(chosen.and_then(Language::new));
            language_name()
        };
        for device in ["es", "es-MX", "es_AR.UTF-8", "ES"] {
            assert_eq!(name(device, None), "Español", "{device}");
        }
        for device in ["", "C", "POSIX", "de_DE.UTF-8", "en_US"] {
            assert_eq!(name(device, None), "English", "{device}");
        }
        assert_eq!(name("es", Some("en")), "English");
        assert_eq!(name("C", Some("es")), "Español");
        assert_eq!(
            name("es", Some("xx")),
            "Español",
            "a language no longer here"
        );
        assert_eq!(step(Language::new("es"), 1), Language::new("en"));
    }

    #[test]
    fn a_copied_entry_keeps_its_translation_while_its_words_are_the_games() {
        speak(Language::new("es"));
        assert_eq!(Words::from("Pistol").show(), "Pistola");
        assert_eq!(Words::from("Raygun").show(), "Raygun");
        let mut own = Words::from("Raygun");
        own.set(Some("es"), "Rayos".into());
        assert_eq!((own.show(), own.base()), ("Rayos", "Raygun"));
        speak(None);
        assert_eq!(own.show(), "Raygun");
    }

    #[test]
    fn the_pixel_font_has_every_letter() {
        let lines = built_in().lines.iter().flat_map(HashMap::values);
        for c in lines.flat_map(|l| l.chars()) {
            assert!(!c.is_alphabetic() || crate::font::glyph(c) != 0, "{c:?}");
        }
        assert!("¿¡".chars().all(|c| crate::font::glyph(c) != 0));
        assert_ne!(crate::font::mark('ñ'), crate::font::mark('á'));
    }

    fn sources(dir: &std::path::Path, out: &mut String) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                out.push_str(text.split("\nmod tests {").next().unwrap());
            }
        }
    }

    #[test]
    fn every_key_the_game_asks_for_exists_and_none_goes_unused() {
        let mut code = String::new();
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        sources(std::path::Path::new(src), &mut code);
        let sections: BTreeSet<&str> = built_in().lines[0]
            .keys()
            .filter_map(|k| Some(k.split_once('.')?.0))
            .collect();
        let asked: BTreeSet<&str> = code
            .split('"')
            .filter(|s| {
                s.split_once('.')
                    .is_some_and(|(a, b)| sections.contains(a) && word(b) && b != "txt")
            })
            .collect();
        let has: BTreeSet<&str> = built_in().lines[0].keys().map(String::as_str).collect();
        assert_eq!(asked.difference(&has).collect::<Vec<_>>(), [&""; 0]);
        assert_eq!(has.difference(&asked).collect::<Vec<_>>(), [&""; 0]);
    }
}
