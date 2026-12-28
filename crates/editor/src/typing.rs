//! A line of text as it is typed: where its cursor is, counted in characters, and how it lies when it is too long for its
//! room.

use std::ops::Range;

use last_harvest_game::text_width;

fn width(c: char, size: f32) -> f32 {
    text_width(c.encode_utf8(&mut [0; 4]), size)
}

/// Where character `at` of `text` starts in its bytes, or its end past the last.
pub fn byte_at(text: &str, at: usize) -> usize {
    text.char_indices().nth(at).map_or(text.len(), |(i, _)| i)
}

/// The characters `r` of `text`.
pub fn part(text: &str, r: &Range<usize>) -> String {
    text.chars().skip(r.start).take(r.len()).collect()
}

/// `at` characters into `text`, as a browser counts them, in UTF-16 units.
pub fn to_utf16(text: &str, at: usize) -> usize {
    text.chars().take(at).map(char::len_utf16).sum()
}

/// The characters before `units` UTF-16 units of `text`.
pub fn from_utf16(text: &str, units: usize) -> usize {
    let mut seen = 0;
    let before = |c: &char| {
        seen += c.len_utf16();
        seen <= units
    };
    text.chars().take_while(before).count()
}

/// The lines `text` breaks into to fit `room`, as ranges of its characters: after a space where there is one, else after
/// a `_`, else anywhere. No characters are one empty line.
pub fn wrap(text: &str, room: f32, size: f32) -> Vec<Range<usize>> {
    let all: Vec<char> = text.chars().collect();
    let (mut out, mut start) = (Vec::new(), 0);
    while start < all.len() {
        let (mut end, mut wide) = (start, 0.0);
        while end < all.len() {
            wide += width(all[end], size);
            // A space may hang over the edge, where it doesn't show.
            if wide > room && all[end] != ' ' {
                break;
            }
            end += 1;
        }
        if end < all.len() {
            let after = |of: char| all[start..end].iter().rposition(|&c| c == of);
            let cut = after(' ').or_else(|| after('_')).map(|i| start + i + 1);
            end = cut.unwrap_or(end).max(start + 1);
        }
        out.push(start..end);
        start = end;
    }
    if out.is_empty() {
        out.push(0..0);
    }
    out
}

/// Which of `lines` the cursor at `at` is on, and how far along it.
pub fn place(text: &str, lines: &[Range<usize>], at: usize, size: f32) -> (usize, f32) {
    let line = lines.iter().rposition(|l| l.start <= at).unwrap_or(0);
    let start = lines.get(line).map_or(0, |l| l.start);
    (line, text_width(&part(text, &(start..at.max(start))), size))
}

/// The cursor nearest `x` along the line `n` of `lines`.
pub fn nearest(text: &str, lines: &[Range<usize>], n: usize, x: f32, size: f32) -> usize {
    let Some(l) = lines.get(n) else { return 0 };
    // Past a line that wraps, the cursor would show at the start of the next.
    let last = l.end - usize::from(n + 1 < lines.len() && !l.is_empty());
    let (mut at, mut edge) = (l.start, 0.0);
    for c in part(text, &(l.start..last)).chars() {
        let w = width(c, size);
        if edge + w / 2.0 > x {
            break;
        }
        edge += w;
        at += 1;
    }
    at
}

/// The part of `text` that fits `room` in one line round the cursor at `at`.
pub fn window(text: &str, at: usize, room: f32, size: f32) -> Range<usize> {
    let all: Vec<f32> = text.chars().map(|c| width(c, size)).collect();
    let at = at.min(all.len());
    let (mut start, mut end, mut wide) = (at, at, 0.0);
    // Some of what follows the cursor, then all that fits before it, then more after.
    for (ahead, most) in [(true, room / 4.0), (false, room), (true, room)] {
        loop {
            let next = if ahead {
                all.get(end)
            } else {
                start.checked_sub(1).map(|i| &all[i])
            };
            let Some(w) = next.filter(|w| wide + **w <= most) else {
                break;
            };
            wide += w;
            if ahead {
                end += 1;
            } else {
                start -= 1;
            }
        }
    }
    start..end
}

/// Up to `most` characters of `text` round the cursor at `at`, which shows as `_` at the end and `|` inside.
pub fn marked(text: &str, at: usize, most: usize) -> String {
    let n = text.chars().count();
    let at = at.min(n);
    let room = most.saturating_sub(1);
    let start = (at + (n - at).min(room / 4)).saturating_sub(room);
    let end = n.min(start + room);
    let mark = if at == n { "_" } else { "|" };
    format!(
        "{}{mark}{}",
        part(text, &(start..at)),
        part(text, &(at..end))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str =
        "Señal: a crow's über-long line, ¡twice over!, with A_NAME_THAT_RUNS_ON and on";

    #[test]
    fn a_wrapped_line_keeps_every_character_and_fits() {
        for room in [40.0, 160.0, 314.0] {
            let lines = wrap(LONG, room, 18.0);
            let all: String = lines.iter().map(|l| part(LONG, l)).collect();
            assert_eq!(all, LONG);
            for l in &lines {
                assert!(text_width(part(LONG, l).trim_end(), 18.0) <= room);
            }
        }
        for (text, n) in [("", 0), ("W", 1)] {
            let lines = wrap(text, 1.0, 18.0);
            assert_eq!((lines.len(), lines[0].clone()), (1, 0..n));
        }
        assert!(part(LONG, &wrap(LONG, 314.0, 18.0)[0]).ends_with(' '));
    }

    #[test]
    fn a_click_lands_where_the_cursor_shows() {
        let lines = wrap(LONG, 160.0, 18.0);
        for at in 0..=LONG.chars().count() {
            let (line, x) = place(LONG, &lines, at, 18.0);
            assert_eq!(nearest(LONG, &lines, line, x + 0.1, 18.0), at);
        }
        let past = nearest(LONG, &lines, 0, 900.0, 18.0);
        assert_eq!(place(LONG, &lines, past, 18.0).0, 0, "stays on its line");
    }

    #[test]
    fn a_window_holds_the_cursor_and_fits() {
        let n = LONG.chars().count();
        for at in 0..=n {
            let w = window(LONG, at, 200.0, 18.0);
            assert!((w.start..=w.end).contains(&at));
            assert!(text_width(&part(LONG, &w), 18.0) <= 200.0);
            let marked = marked(LONG, at, 20);
            assert_eq!(marked.chars().count(), 20, "{marked}");
        }
        assert_eq!(window("ñu", 1, 200.0, 18.0), 0..2);
        assert_eq!(marked("ñu", 2, 20), "ñu_");
        assert_eq!(marked("ñu", 1, 20), "ñ|u");
    }

    #[test]
    fn a_browsers_count_of_characters_goes_there_and_back() {
        let text = "a😀ñb";
        for at in 0..=4 {
            assert_eq!(from_utf16(text, to_utf16(text, at)), at);
        }
        assert_eq!(to_utf16(text, 2), 3);
        assert_eq!(from_utf16(text, 2), 1, "inside a pair");
        assert_eq!(byte_at(text, 3), 7);
    }
}
