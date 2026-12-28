//! A data file's text, such as `tuning.txt`, as the data page edits it: `[section]` headings over `key value`
//! lines, each line changed in place so its comment and the rest of the file stay as written.

/// One `key value` line of a section, with the comment after it and where it sits in the text.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: String,
    pub value: String,
    pub comment: String,
    line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub file: String,
    pub text: String,
}

/// Lines before the first heading list under this name.
pub const TOP: &str = "";

fn content(line: &str) -> (&str, &str) {
    match line.split_once('#') {
        Some((c, comment)) => (c.trim(), comment.trim()),
        None => (line.trim(), ""),
    }
}

fn heading(line: &str) -> Option<&str> {
    content(line)
        .0
        .strip_prefix('[')
        .and_then(|l| l.strip_suffix(']'))
}

impl Table {
    pub fn new(file: &str, text: &str) -> Self {
        Self {
            file: file.to_string(),
            text: text.to_string(),
        }
    }

    /// Every section by its heading, with `TOP` first when lines come before any heading.
    pub fn sections(&self) -> Vec<String> {
        let mut out = Vec::new();
        for line in self.text.lines() {
            match heading(line) {
                Some(h) => out.push(h.to_string()),
                None if out.is_empty() && !content(line).0.is_empty() => out.push(TOP.to_string()),
                None => {}
            }
        }
        out
    }

    /// The lines of `section`: from its heading, or the top, to the next heading.
    fn span(&self, section: &str) -> Option<(usize, usize)> {
        let lines: Vec<&str> = self.text.lines().collect();
        let start = if section == TOP {
            0
        } else {
            lines.iter().position(|l| heading(l) == Some(section))? + 1
        };
        let end = (start..lines.len())
            .find(|&i| heading(lines[i]).is_some())
            .unwrap_or(lines.len());
        Some((start, end))
    }

    /// `section` as written, its heading included, from the heading to the next.
    pub fn section_text(&self, section: &str) -> Option<String> {
        let (start, end) = self.span(section)?;
        let lines: Vec<&str> = self.text.lines().collect();
        Some(
            lines[start.saturating_sub(1)..end]
                .iter()
                .map(|l| format!("{l}\n"))
                .collect(),
        )
    }

    pub fn entries(&self, section: &str) -> Vec<Entry> {
        let Some((start, end)) = self.span(section) else {
            return Vec::new();
        };
        let lines: Vec<&str> = self.text.lines().collect();
        (start..end)
            .filter_map(|i| {
                let (c, comment) = content(lines[i]);
                let (key, value) = c
                    .split_once(char::is_whitespace)
                    .map_or((c, ""), |(k, v)| (k, v.trim()));
                (!key.is_empty()).then(|| Entry {
                    key: key.into(),
                    value: value.into(),
                    comment: comment.into(),
                    line: i,
                })
            })
            .collect()
    }

    fn rewrite(&mut self, f: impl FnOnce(&mut Vec<String>)) {
        let ends = self.text.ends_with('\n');
        let mut lines: Vec<String> = self.text.lines().map(str::to_string).collect();
        f(&mut lines);
        self.text = lines.join("\n");
        if ends {
            self.text.push('\n');
        }
    }

    /// Sets the value of the section's `at`th line, keeping its comment where it was.
    pub fn set(&mut self, section: &str, at: usize, value: &str) -> bool {
        let Some(e) = self.entries(section).into_iter().nth(at) else {
            return false;
        };
        self.rewrite(|lines| {
            let old = &lines[e.line];
            let indent = &old[..old.len() - old.trim_start().len()];
            let key = &e.key;
            let body = if value.is_empty() {
                key.to_string()
            } else {
                format!("{key} {value}")
            };
            let line = match old.find('#') {
                // The comment keeps its column when the new value leaves room for it.
                Some(at) if body.len() + indent.len() < at => {
                    format!("{indent}{body:<w$}{}", &old[at..], w = at - indent.len())
                }
                Some(at) => format!("{indent}{body} {}", &old[at..]),
                None => format!("{indent}{body}"),
            };
            lines[e.line] = line;
        });
        true
    }

    /// Adds a line at the end of `section`, after its last line.
    pub fn add(&mut self, section: &str, key: &str, value: &str) -> bool {
        let Some((start, _)) = self.span(section) else {
            return false;
        };
        let at = self.entries(section).last().map_or(start, |e| e.line + 1);
        self.rewrite(|lines| {
            lines.insert(
                at,
                if value.is_empty() {
                    key.to_string()
                } else {
                    format!("{key} {value}")
                },
            )
        });
        true
    }

    /// Adds a copy of `section`'s lines at the end of the file under the heading `[id]`.
    pub fn copy(&mut self, section: &str, id: &str) -> bool {
        let Some(text) = self.section_text(section) else {
            return false;
        };
        let body: Vec<&str> = text.lines().skip(usize::from(section != TOP)).collect();
        let end = body
            .iter()
            .rposition(|l| !l.trim().is_empty())
            .map_or(0, |i| i + 1);
        let mut out = self.text.trim_end().to_string();
        out += &format!("\n\n[{id}]\n");
        body[..end].iter().for_each(|l| out += &format!("{l}\n"));
        self.text = out;
        true
    }

    /// Puts `section`'s heading and lines as `from` has them in place of this table's, or at the end without one.
    pub fn put_section(&mut self, from: &Table, section: &str) -> bool {
        let Some(text) = from.section_text(section) else {
            return false;
        };
        if let Some((start, end)) = self.span(section).filter(|_| section != TOP) {
            self.rewrite(|lines| _ = lines.drain(start - 1..end));
        }
        let mut out = self.text.trim_end().to_string();
        if !out.is_empty() {
            out += "\n\n";
        }
        out += text.trim_end();
        out.push('\n');
        self.text = out;
        true
    }

    /// Puts `section` as `from` has it where this table has its own, or at the end without one.
    fn lay_section(&mut self, from: &Table, section: &str) {
        let Some((start, end)) = self.span(section) else {
            self.put_section(from, section);
            return;
        };
        let text = from.section_text(section).unwrap_or_default();
        self.rewrite(|lines| {
            let mut new: Vec<String> = text.trim_end().lines().map(str::to_string).collect();
            if end < lines.len() {
                new.push(String::new());
            }
            lines.splice(start - 1..end, new);
        });
    }

    /// Every section with its lines, without the blank ones after them.
    fn parts(&self) -> Vec<(String, String)> {
        let text = |s: &String| self.section_text(s).unwrap_or_default();
        self.sections()
            .into_iter()
            .map(|s| (s.clone(), text(&s).trim_end().to_string()))
            .collect()
    }

    pub fn remove(&mut self, section: &str, at: usize) -> bool {
        let Some(e) = self.entries(section).into_iter().nth(at) else {
            return false;
        };
        self.rewrite(|lines| {
            lines.remove(e.line);
        });
        true
    }
}

/// The sections of a pack's `first` with `more`'s laid over them, as a game lays one pack over another.
pub fn join_added(file: &str, first: &str, more: &str) -> String {
    if first.trim().is_empty() {
        return more.to_string();
    }
    let (mut out, more) = (Table::new(file, first), Table::new(file, more));
    for (section, text) in more.parts() {
        if !out.parts().contains(&(section.clone(), text)) {
            out.lay_section(&more, &section);
        }
    }
    out.text
}

/// The sections that lay `whole` over the game's own `file`: those a pack `brought`, as written, but for the ones
/// changed since, and any new ones. None when only a whole file says what `whole` does.
pub fn added(file: &str, brought: &str, whole: &str) -> Option<String> {
    let own = last_harvest_game::built_in_table(file)?;
    let lay = |sections: &str| {
        let laid = last_harvest_game::table_with(file, own, sections).ok()?;
        Some(Table::new(file, &laid).parts())
    };
    let (laid, whole) = (lay(brought)?, Table::new(file, whole));
    let mut out = Table::new(file, brought);
    let ours = out.sections();
    for (section, text) in whole.parts() {
        match laid.iter().find(|(s, _)| *s == section) {
            Some((_, was)) if *was == text => {}
            Some(_) if !ours.contains(&section) => return None,
            _ => out.lay_section(&whole, &section),
        }
    }
    (lay(&out.text)? == whole.parts()).then_some(out.text)
}

/// A number one step up or down: by 1 for whole numbers, else by its last decimal place; Shift steps ten times as far.
#[cfg(test)]
mod put_tests {
    use super::*;

    #[test]
    fn a_section_put_replaces_its_namesake_or_goes_at_the_end() {
        let from = Table::new("ground.txt", "[c]\nname Corn\n\n[k]\nname Cane\n");
        let mut to = Table::new("farms/kd.ground.txt", "");
        assert!(to.put_section(&from, "k") && to.text == "[k]\nname Cane\n");
        assert!(
            to.put_section(&from, "c")
                && to.put_section(&Table::new("x", "[k]\nname Sugar\n"), "k")
        );
        assert_eq!(to.text, "[c]\nname Corn\n\n[k]\nname Sugar\n");
        assert!(!to.put_section(&from, "q"));
    }

    #[test]
    fn added_sections_stay_added_until_the_games_own_change() {
        let own = last_harvest_game::built_in_table("effects.txt").unwrap();
        let lay = |t: &str| last_harvest_game::table_with("effects.txt", own, t).unwrap();
        let brought = "# mine\n[test_a]\nlength 9 # long\n\n\n[test_b]\nlength 4\n";
        let whole = lay(brought);
        let added = |whole: &str| added("effects.txt", brought, whole);
        assert_eq!(added(&whole).as_deref(), Some(brought), "as it came");

        let mut t = Table::new("effects.txt", &whole);
        assert!(t.set("test_a", 0, "7") && t.copy("test_b", "test_c"));
        let out = added(&t.text).unwrap();
        assert_eq!(
            out,
            "# mine\n[test_a]\nlength 7 # long\n\n[test_b]\nlength 4\n\n[test_c]\nlength 4\n"
        );
        assert_eq!(Table::new("", &lay(&out)).parts(), t.parts());

        let gone = whole.replace("[test_b]\nlength 4\n", "");
        assert_eq!(added(&gone), None, "a section is gone");
        let first = &t.sections()[1];
        let mut t = Table::new("effects.txt", &whole);
        assert!(t.add(first, "length", "3"));
        assert_eq!(added(&t.text), None, "one of the game's changed");
    }

    #[test]
    fn a_second_packs_sections_join_the_firsts() {
        let join = |a, b| join_added("ground.txt", a, b);
        assert_eq!(join("", "# b\n[k]\nart A\n"), "# b\n[k]\nart A\n");
        let two = "# a\n[j]\nart J\n\n[k]\nart A\n";
        assert_eq!(join(two, two), two, "the same pack again");
        assert_eq!(
            join(two, "[j]\nart B\n[l]\nart L\n"),
            "# a\n[j]\nart B\n\n[k]\nart A\n\n[l]\nart L\n"
        );
    }
}

pub fn step(value: &str, by: i32, shift: bool) -> Option<String> {
    let v: f64 = value.parse().ok()?;
    let places = value.split_once('.').map_or(0, |(_, d)| d.len());
    let unit = 10f64.powi(-(places as i32)) * if shift { 10.0 } else { 1.0 };
    let next = (v + unit * by as f64).max(0.0);
    Some(format!("{next:.places$}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# numbers\nslots 6\n\n[player]\nhp 100          # health\nspeed 48\n\n[easy]\ndamage 0.55\n";

    #[test]
    fn sections_and_lines_read_with_their_comments() {
        let t = Table::new("tuning.txt", TEXT);
        assert_eq!(t.sections(), ["", "player", "easy"]);
        let player = t.entries("player");
        assert_eq!(
            (
                player[0].key.as_str(),
                player[0].value.as_str(),
                player[0].comment.as_str()
            ),
            ("hp", "100", "health")
        );
        assert_eq!(t.entries(TOP)[0].key, "slots");
    }

    #[test]
    fn a_change_touches_only_its_line() {
        let mut t = Table::new("tuning.txt", TEXT);
        assert!(t.set("player", 0, "150"));
        assert!(t.text.contains("hp 150          # health\n"), "{}", t.text);
        assert!(t.set("player", 0, "150000000000000000"));
        assert!(t.text.contains("hp 150000000000000000 # health\n"));
        assert!(t.add("easy", "heal", "30") && t.text.ends_with("damage 0.55\nheal 30\n"));
        assert!(t.remove("player", 1) && !t.text.contains("speed"));
        assert!(t.text.starts_with("# numbers\nslots 6\n\n[player]\n"));
        assert!(!t.set("player", 5, "2"));
    }

    #[test]
    fn numbers_step_by_their_last_place() {
        assert_eq!(step("100", 1, false).as_deref(), Some("101"));
        assert_eq!(step("0.55", -1, false).as_deref(), Some("0.54"));
        assert_eq!(step("0.7", 1, true).as_deref(), Some("1.7"));
        assert_eq!(step("0", -1, false).as_deref(), Some("0"));
        assert_eq!(step("shotgun", 1, false), None);
    }
}
