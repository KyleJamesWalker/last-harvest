//! Requests from a local agent to read and redraw the open sprite, or paint the open map, while its artist watches.
//! Each redraw is one undo step and nothing saves: the artist keeps or drops it.

use super::sounds::query;
use super::{
    Action, Answer, BEHIND, CANVAS, CARVE_EXTRAS, Editor, FOOTPRINT, Key, NORTH, ROOF, TOP, WEST,
    Went,
};
use crate::modpack;
use crate::sprite::{self, Frame};

/// A reply: status, content type and body, and the body's file name when it is a file to keep.
pub type Reply = (u16, &'static str, Vec<u8>, Option<String>);

fn text(status: u16, body: impl Into<String>) -> Reply {
    (
        status,
        "text/plain; charset=utf-8",
        body.into().into_bytes(),
        None,
    )
}

/// A picture of the open sprite: one of its frames, or a carving view.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Surface {
    Frame(usize),
    View(usize),
}

const VIEWS: [(&str, usize); 8] = [
    ("south", 0),
    ("east", 1),
    ("footprint", FOOTPRINT),
    ("top", TOP),
    ("roof", ROOF),
    ("north", NORTH),
    ("west", WEST),
    ("back", BEHIND),
];

/// What a press by the remote door does.
enum Press {
    Act(Action),
    Answer(Answer),
}

fn surface(name: &str) -> Option<Surface> {
    let name = name.strip_suffix(".png").unwrap_or(name);
    name.parse().ok().map(Surface::Frame).or_else(|| {
        VIEWS
            .iter()
            .find(|(n, _)| *n == name)
            .map(|&(_, v)| Surface::View(v))
    })
}

/// A key by the name the remote door gives it: a single character, or space, slash, enter, escape, backspace, left, right, up,
/// down, home, end, delete, undo, redo, save, copy, cut or paste.
fn key_named(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(Key::Char(c));
    }
    Some(match name {
        "space" => Key::Char(' '),
        "slash" => Key::Char('/'),
        "enter" => Key::Enter,
        "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "home" => Key::Home,
        "end" => Key::End,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        "undo" => Key::Undo,
        "redo" => Key::Redo,
        "save" => Key::Save,
        "copy" => Key::Copy,
        "cut" => Key::Cut,
        "paste" => Key::Paste,
        _ => return None,
    })
}

fn surface_name(s: Surface) -> String {
    match s {
        Surface::Frame(i) => i.to_string(),
        Surface::View(v) => VIEWS
            .iter()
            .find(|(_, x)| *x == v)
            .map_or("?", |(n, _)| n)
            .to_string(),
    }
}

/// A number the request's query gives `name`, as `?x=3` does.
fn path_query_num(path: &str, name: &str) -> Option<f32> {
    path.split_once('?')?
        .1
        .split('&')
        .find_map(|p| p.strip_prefix(name)?.strip_prefix('=')?.parse().ok())
}

/// Whether the request's query names `flag`, as `?shift` does.
fn path_query_has(path: &str, flag: &str) -> bool {
    path.split_once('?')
        .is_some_and(|(_, q)| q.split('&').any(|p| p == flag))
}

const NO_PACKS: &str = "this is the game's own sprite editor; packs, cards, props and maps go in and out of the mod editor";

impl Editor {
    fn surface(&self, s: Surface) -> Option<&Frame> {
        match s {
            Surface::Frame(i) => self.sprite.frames.get(i),
            Surface::View(v) if v < 2 => self.sprite.views.as_ref().map(|views| &views[v]),
            Surface::View(v) => self.picture(v),
        }
    }

    fn surface_mut(&mut self, s: Surface) -> Option<&mut Frame> {
        match s {
            Surface::Frame(i) => self.sprite.frames.get_mut(i),
            Surface::View(v) if v < 2 => self.sprite.views.as_mut().map(|views| &mut views[v]),
            Surface::View(v) => self.picture_mut(v),
        }
    }

    /// Every picture the open sprite has, frames first.
    fn surfaces_listed(&self) -> Vec<Surface> {
        let frames = (0..self.sprite.frames.len()).map(Surface::Frame);
        frames
            .chain(VIEWS.iter().map(|&(_, v)| Surface::View(v)))
            .filter(|&s| self.surface(s).is_some())
            .collect()
    }

    fn showing(&self) -> Surface {
        match self.view {
            Some(v) if self.surface(Surface::View(v)).is_some() => Surface::View(v),
            _ => Surface::Frame(self.frame),
        }
    }

    /// Why the canvas can't take a redraw now, if it can't.
    fn remote_busy(&self) -> Option<&'static str> {
        if self.none_open() || self.map.is_some() || self.data.is_some() {
            Some("no sprite is open on the canvas")
        } else if self.browse.is_some() {
            Some("the artist is browsing history")
        } else if self.drawing.is_some() || self.stroke.is_some() {
            Some("the artist is mid-stroke; try again")
        } else if self.selection.as_ref().is_some_and(|s| s.float.is_some()) {
            Some("a selection is floating; the artist places or drops it first")
        } else if self.stats
            || self.coats_page
            || self.picturing()
            || self.pending.is_some()
            || self.ask.is_some()
            || self.clearing
        {
            Some("a page or question is over the canvas")
        } else {
            None
        }
    }

    fn remote_state(&self) -> String {
        let list = self.surfaces_listed().into_iter().map(|s| {
            let f = self.surface(s).expect("listed");
            format!("{}={}x{}", surface_name(s), f.w, f.h)
        });
        format!(
            "name {}\nunsaved {}\ndetail {}\nshowing {}\nsurfaces {}\nbusy {}\nstatus {}\ntext {}\n",
            self.sprite.name,
            self.unsaved(),
            self.sprite.detail.name(),
            surface_name(self.showing()),
            list.collect::<Vec<_>>().join(" "),
            self.remote_busy().unwrap_or("no"),
            self.status.as_ref().map_or("", |(t, _)| t.as_str()),
            if self.wants_text() {
                self.text().unwrap_or("")
            } else {
                "-"
            },
        )
    }

    fn show(&mut self, s: Surface) {
        match s {
            Surface::Frame(i) => (self.view, self.frame) = (None, i),
            Surface::View(v) => self.view = Some(v),
        }
    }

    fn remote_put(&mut self, s: Surface, body: &[u8]) -> Reply {
        let new = match sprite::decode_png(body) {
            Ok(f) => f,
            Err(e) => return text(400, format!("not a PNG: {e}")),
        };
        let Some(old) = self.surface(s) else {
            return text(404, "the open sprite has no such picture");
        };
        if (old.w, old.h) != (new.w, new.h) {
            return text(
                400,
                format!(
                    "{} is {}x{}, not {}x{}",
                    surface_name(s),
                    old.w,
                    old.h,
                    new.w,
                    new.h
                ),
            );
        }
        let changed = old.px.iter().zip(&new.px).filter(|(a, b)| a != b).count();
        if changed > 0 {
            self.remember();
            *self.surface_mut(s).expect("checked") = new;
            self.draw_own = true;
            self.say(format!(
                "An agent redrew {} ({changed} px); Cmd+Z takes it back",
                surface_name(s)
            ));
        }
        self.show(s);
        text(200, format!("{changed} px changed"))
    }

    /// What the open question asks, and how to answer it.
    fn waiting(&self) -> Option<String> {
        let (what, answers) = self.question()?;
        let labels: Vec<String> = answers
            .iter()
            .filter_map(|(l, _)| l.split_once("  "))
            .map(|(l, key)| match key {
                "Esc" => format!("{l} (escape)"),
                key => format!("{l} ({})", key.to_ascii_lowercase()),
            })
            .collect();
        Some(format!(
            "a question waits for an answer first: {what} Press one of these, or send its key: {}",
            labels.join(", ")
        ))
    }

    /// What `/press` can press: every button on show, or only the open question's answers while one is up.
    fn pressable(&self) -> Vec<(String, String, bool, Press)> {
        if let Some((_, answers)) = self.question() {
            let answer = |(l, a): (String, Answer)| (l, format!("{a:?}"), false, Press::Answer(a));
            return answers.into_iter().map(answer).collect();
        }
        self.all_buttons()
            .into_iter()
            .map(|b| {
                (
                    b.label,
                    format!("{:?}", b.action),
                    b.on,
                    Press::Act(b.action),
                )
            })
            .collect()
    }

    /// Everything `/press` can press, one a line: its index, label, action and whether it's lit.
    fn remote_buttons(&self) -> String {
        self.pressable()
            .iter()
            .enumerate()
            .map(|(i, (label, action, on, _))| format!("{i}\t{label}\t{action}\t{}\n", *on as u8))
            .collect()
    }

    /// Presses the button named by its index, its action as `GET /buttons` writes it, or its label when only one has
    /// it; a question's answer goes by its label with or without its key.
    fn remote_press(&mut self, which: &str, shift: bool) -> Reply {
        let buttons = self.pressable();
        let which = which.trim();
        let found: Vec<_> = match which.parse::<usize>() {
            Ok(i) => buttons.get(i).into_iter().collect(),
            Err(_) => {
                let by_action: Vec<_> = buttons.iter().filter(|b| b.1 == which).collect();
                if by_action.is_empty() {
                    let named = |label: &str| {
                        label.eq_ignore_ascii_case(which)
                            || label
                                .split_once("  ")
                                .is_some_and(|(l, _)| l.eq_ignore_ascii_case(which))
                    };
                    buttons.iter().filter(|b| named(&b.0)).collect()
                } else {
                    by_action
                }
            }
        };
        match found.as_slice() {
            [(label, _, _, press)] => {
                match *press {
                    Press::Act(a) => self.act(a, shift),
                    Press::Answer(a) => self.answer(a),
                }
                text(200, format!("pressed {label}\n{}", self.remote_state()))
            }
            [] => match self.waiting() {
                Some(why) => text(409, why),
                None => text(404, "no such button on show; GET /buttons lists them"),
            },
            many => text(
                409,
                format!(
                    "{} buttons match; name one by index or action:\n{}",
                    many.len(),
                    many.iter()
                        .map(|b| b.1.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                ),
            ),
        }
    }

    /// The window point at the middle of canvas pixel (x, y) of the picture on show.
    fn canvas_point(&self, x: f32, y: f32) -> [f32; 2] {
        let (o, zoom) = self.grid();
        [o[0] + (x + 0.5) * zoom, o[1] + (y + 0.5) * zoom]
    }

    /// The window point at the middle of tile (x, y) of the open map, if the map has that tile.
    fn map_point(&self, x: f32, y: f32) -> Option<[f32; 2]> {
        let m = self.map.as_ref()?;
        let [w, h] = m.src.size;
        let (x, y) = (x.floor(), y.floor());
        if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 {
            return None;
        }
        let (x, y) = (x as usize, y as usize);
        let ([x0, y0], [x1, y1]) = (m.screen([x, y]), m.screen([x + 1, y + 1]));
        Some([(x0 + x1) / 2.0, (y0 + y1) / 2.0])
    }

    /// Clicks canvas pixel (x, y) with the tool in hand, or drags from it to (x1, y1), as the mouse would; on an open
    /// map, tile (x, y) with the map tool in hand.
    fn remote_pointer(&mut self, path: &str, drag: bool) -> Reply {
        let on_map = self.map.is_some();
        if on_map
            && (self.pending.is_some()
                || self.ask.is_some()
                || self.browse.is_some()
                || self.typing)
        {
            return text(409, "a page or question is over the map");
        }
        if self.picturing() {
            return text(
                409,
                "a page of pictures is over the canvas; press its buttons",
            );
        }
        if !on_map && (self.none_open() || self.data.is_some()) {
            return text(
                409,
                "clicks land on a sprite's canvas or a map; open one first",
            );
        }
        let unit = if on_map { "map tiles" } else { "canvas pixels" };
        let (Some(x), Some(y)) = (path_query_num(path, "x"), path_query_num(path, "y")) else {
            return text(400, format!("give x and y in {unit}"));
        };
        let end = match (drag, path_query_num(path, "x1"), path_query_num(path, "y1")) {
            (false, ..) => None,
            (true, Some(x1), Some(y1)) => Some((x1, y1)),
            (true, ..) => return text(400, "a drag gives x1 and y1 too"),
        };
        let point = |e: &Self, x: f32, y: f32| {
            if on_map {
                e.map_point(x, y)
            } else {
                Some(e.canvas_point(x, y))
            }
        };
        let ends = [(x, y)].into_iter().chain(end);
        if on_map {
            if ends.clone().any(|(x, y)| self.map_point(x, y).is_none()) {
                let [w, h] = self.map.as_ref().map_or([0, 0], |m| m.src.size);
                return text(
                    400,
                    format!("the map is {w}x{h} tiles; x and y count from 0"),
                );
            }
            if ends
                .clone()
                .any(|(x, y)| !self.map_point(x, y).is_some_and(|p| CANVAS.contains(p)))
            {
                self.act(Action::MapFit, false);
            }
        }
        let (right, shift) = (path_query_has(path, "right"), path_query_has(path, "shift"));
        let Some(at) = point(self, x, y) else {
            return text(400, format!("give x and y in {unit}"));
        };
        self.mouse_down(at, right, shift);
        if let Some((x1, y1)) = end {
            let steps = ((x1 - x).abs().max((y1 - y).abs()) as usize).max(1);
            for i in 1..=steps {
                let f = i as f32 / steps as f32;
                if let Some(p) = point(self, x + (x1 - x) * f, y + (y1 - y) * f) {
                    self.drag(p);
                }
            }
        }
        self.mouse_up();
        text(200, self.remote_state())
    }

    /// Why nothing can be taken in now, if it can't.
    fn import_busy(&self) -> Option<&'static str> {
        if self.drawing.is_some() || self.stroke.is_some() {
            Some("the artist is mid-stroke; try again")
        } else if self.selection.as_ref().is_some_and(|s| s.float.is_some()) {
            Some("a selection is floating; the artist places or drops it first")
        } else if self.browse.is_some() {
            Some("the artist is browsing history")
        } else if self.wants_mic() {
            Some("the recorder is recording; stop it first")
        } else if self.pending.is_some()
            || self.ask.is_some()
            || self.naming.is_some()
            || self.warning.is_some()
            || self.clearing
        {
            Some("a question or a name being typed waits for an answer first")
        } else {
            None
        }
    }

    /// Takes in the file in `body` under the name the query gives, as Import does.
    fn remote_import(&mut self, path: &str, body: &[u8]) -> Reply {
        let Some(name) = query(path, "name").filter(|n| {
            !n.is_empty() && !n.contains(['/', '\\']) && !n.chars().any(char::is_control)
        }) else {
            return text(
                400,
                "name the file: POST /import?name=<file name>, with its bytes as the body",
            );
        };
        if !self.modding && !self.is_sky() {
            return text(
                404,
                format!("{NO_PACKS}, or open a sky to give it a picture"),
            );
        }
        if let Some(why) = self.import_busy() {
            return text(409, why);
        }
        let went = if self.modding {
            modpack::import(self, &name, body)
        } else {
            self.import_sky(&name, body)
        };
        if went == Went::Waits {
            return text(
                202,
                format!(
                    "result waiting\nsaid {name} waits for {}'s unsaved changes: send the key s to save them, d to drop them, or escape to leave the file out\n",
                    self.sprite.name
                ),
            );
        }
        let (status, result, left_out) = match went {
            Went::Page => (202, "page", Vec::new()),
            Went::Part(left_out) => (200, "part", left_out),
            Went::Refused(left_out) => (422, "refused", left_out),
            Went::In | Went::Waits => (200, "in", Vec::new()),
        };
        let left_out: String = left_out
            .iter()
            .map(|(file, why)| format!("left out {file}: {why}\n"))
            .collect();
        let said = self.said().unwrap_or_default();
        text(status, format!("result {result}\nsaid {said}\n{left_out}"))
    }

    /// The bytes Export, or Export all, hands the player.
    fn remote_export(&mut self, all: bool) -> Reply {
        if !self.modding {
            return text(404, NO_PACKS);
        }
        self.status = None;
        let made = if all {
            modpack::export_all(self).map(|pack| {
                self.say(format!("Gave an agent {} as {}", pack.holds, pack.file));
                (pack.file, pack.bytes)
            })
        } else {
            modpack::export(self)
        };
        match made {
            Some((file, bytes)) => {
                let kind = if file.ends_with(".png") {
                    "image/png"
                } else {
                    "application/octet-stream"
                };
                (200, kind, bytes, Some(file))
            }
            None => text(
                if self.unsaved() { 409 } else { 404 },
                self.said().unwrap_or("nothing of it is saved to export"),
            ),
        }
    }

    /// Answers one request from the remote door: read the open sprite, redraw one of its pictures, show one, or
    /// open another sprite when nothing is unsaved.
    pub fn remote(&mut self, method: &str, path: &str, body: &[u8]) -> Reply {
        let path_full = path;
        let path = path.split(['?', '#']).next().unwrap_or("");
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        match (method, parts.as_slice()) {
            ("GET", ["state"]) => text(200, self.remote_state()),
            ("GET", ["surface", s]) => match surface(s).and_then(|s| self.surface(s)) {
                Some(f) => (200, "image/png", sprite::encode_png(f), None),
                None => text(404, "the open sprite has no such picture"),
            },
            ("PUT", ["surface", s]) => match (self.remote_busy(), surface(s)) {
                (Some(why), _) => text(409, why),
                (None, Some(s)) => self.remote_put(s, body),
                (None, None) => text(
                    404,
                    "a picture is a frame number, or south, east, footprint, top, roof, north or west",
                ),
            },
            ("POST", ["show", s]) => match (
                self.remote_busy(),
                surface(s).filter(|&s| self.surface(s).is_some()),
            ) {
                (Some(why), _) => text(409, why),
                (None, Some(s)) => {
                    self.show(s);
                    text(200, "showing")
                }
                (None, None) => text(404, "the open sprite has no such picture"),
            },
            ("POST", ["add", s]) => match (self.remote_busy(), surface(s)) {
                (Some(why), _) => text(409, why),
                (None, Some(Surface::View(v)))
                    if CARVE_EXTRAS.contains(&v) && self.sprite.views.is_some()
                        || v == BEHIND && self.has_backs() =>
                {
                    if self.surface(Surface::View(v)).is_none() {
                        self.act(Action::AddView(v), false);
                    }
                    text(200, self.remote_state())
                }
                (None, _) => text(
                    404,
                    "a carved sprite adds footprint, roof, north or west, and a prop a back",
                ),
            },
            ("GET", ["pictures"]) => match self.pictures_listed() {
                Some(list) => text(200, list),
                None => text(404, "no pictures wait to be props"),
            },
            ("GET", ["buttons"]) => text(200, self.remote_buttons()),
            ("POST", ["press"]) => match (
                self.drawing.is_some() || self.stroke.is_some(),
                std::str::from_utf8(body),
            ) {
                (true, _) => text(409, "the artist is mid-stroke; try again"),
                (false, Ok(which)) => self.remote_press(which, path_query_has(path_full, "shift")),
                (false, Err(_)) => text(400, "name a button as text"),
            },
            ("POST", ["key", name]) => match (
                self.drawing.is_some() || self.stroke.is_some(),
                key_named(name),
            ) {
                (true, _) => text(409, "the artist is mid-stroke; try again"),
                (false, Some(k)) => {
                    self.nudge = if path_query_has(path_full, "shift") {
                        8
                    } else {
                        1
                    };
                    self.key(k);
                    text(200, self.remote_state())
                }
                (false, None) => text(
                    404,
                    "a key is one character, or space, slash, enter, escape, backspace, delete, left, right, up, down, home, end, undo, redo, save, copy, cut or paste",
                ),
            },
            ("POST", ["click"]) => self.remote_pointer(path_full, false),
            ("POST", ["drag"]) => self.remote_pointer(path_full, true),
            ("POST", ["text"]) => match std::str::from_utf8(body) {
                Ok(t) if self.wants_text() => {
                    self.set_text(t);
                    text(200, self.remote_state())
                }
                Ok(_) => text(
                    409,
                    "nothing is waiting for text; press the button that asks for it first",
                ),
                Err(_) => text(400, "not text"),
            },
            ("POST", ["open", _] | ["sound", "open", _]) if self.question().is_some() => {
                text(409, self.waiting().unwrap_or_default())
            }
            ("POST", ["open", _]) if self.picturing() => {
                text(409, "a page of pictures is open; keep or cancel it first")
            }
            ("POST", ["open", name]) if sprite::valid_name(name) => {
                if let Some(why) = self
                    .remote_busy()
                    .filter(|_| !self.none_open() && self.map.is_none() && self.data.is_none())
                {
                    return text(409, why);
                }
                if self.unsaved() {
                    return text(
                        409,
                        "the open sprite has unsaved changes; the artist saves or drops them first",
                    );
                }
                self.switch_to(name.to_string());
                if self.sprite.name == *name {
                    text(200, self.remote_state())
                } else {
                    text(404, "no such sprite")
                }
            }
            ("POST", ["import"]) => self.remote_import(path_full, body),
            ("GET", ["export"]) => self.remote_export(false),
            ("GET", ["export", "all"]) => self.remote_export(true),
            (_, ["sound", rest @ ..]) => {
                let (status, kind, bytes) = self.sound_remote(method, rest, path_full, body);
                (status, kind, bytes, None)
            }
            _ => text(404, "no such call"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::editor;
    use super::*;

    fn png_of(f: &Frame) -> Vec<u8> {
        sprite::encode_png(f)
    }

    #[test]
    fn a_remote_redraw_is_one_undo_step_and_never_saves() {
        let mut e = editor();
        let before = e.sprite.frames[0].clone();
        let mut f = before.clone();
        f.px[0] = [0xE8, 0xD2, 0x7A, 255];
        let (status, _, body, _) = e.remote("PUT", "/surface/0.png", &png_of(&f));
        assert_eq!(
            (status, String::from_utf8(body).unwrap()),
            (200, "1 px changed".into())
        );
        assert_eq!(e.sprite.frames[0], f);
        assert!(e.unsaved());
        e.key(crate::editor::Key::Undo);
        assert_eq!(
            e.sprite.frames[0], before,
            "Cmd+Z takes the agent's redraw back"
        );
    }

    #[test]
    fn a_remote_redraw_keeps_the_pictures_size_and_waits_for_the_artist() {
        let mut e = editor();
        let f = e.sprite.frames[0].clone();
        let wrong = Frame {
            w: f.w + 1,
            h: f.h,
            px: vec![[0; 4]; (f.w + 1) * f.h],
        };
        assert_eq!(e.remote("PUT", "/surface/0", &png_of(&wrong)).0, 400);
        assert_eq!(
            e.remote("PUT", "/surface/south", &png_of(&f)).0,
            404,
            "BARREL isn't carved"
        );
        assert_eq!(e.remote("PUT", "/surface/0", b"nope").0, 400);
        e.selection = Some(super::super::Selection {
            x: 0,
            y: 0,
            w: f.w,
            h: f.h,
            float: Some(f.clone()),
        });
        assert_eq!(
            e.remote("PUT", "/surface/0", &png_of(&f)).0,
            409,
            "a floating selection is the artist's"
        );
    }

    #[test]
    fn the_state_lists_every_picture_and_reads_back_as_png() {
        let mut e = editor();
        let state = String::from_utf8(e.remote("GET", "/state", &[]).2).unwrap();
        let f = &e.sprite.frames[0];
        assert!(
            state.contains(&format!("surfaces 0={}x{}", f.w, f.h)) && state.contains("showing 0"),
            "{state}"
        );
        let (status, kind, png, _) = e.remote("GET", "/surface/0.png", &[]);
        assert_eq!((status, kind), (200, "image/png"));
        assert_eq!(&sprite::decode_png(&png).unwrap(), &e.sprite.frames[0]);
        assert_eq!(e.remote("GET", "/surface/9", &[]).0, 404);
        assert_eq!(e.remote("DELETE", "/state", &[]).0, 404);
    }

    #[test]
    fn a_carved_sprite_adds_its_optional_views_as_the_tiles_do() {
        let mut e = editor();
        assert_eq!(
            e.remote("POST", "/add/north", &[]).0,
            404,
            "BARREL isn't carved"
        );
        let f = e.sprite.frames[0].clone();
        e.sprite.views = Some(sprite::block_views(&f, 6));
        let state = String::from_utf8(e.remote("POST", "/add/north", &[]).2).unwrap();
        let south = e.sprite.views.as_ref().unwrap()[0].clone();
        assert_eq!(
            e.sprite.north.as_ref(),
            Some(&south.mirrored()),
            "it starts as the south view seen from behind"
        );
        assert!(
            state.contains("north=") && state.contains("showing north"),
            "{state}"
        );
        e.key(crate::editor::Key::Undo);
        assert_eq!(e.sprite.north, None, "one undo step");
        assert_eq!(e.remote("POST", "/add/3", &[]).0, 404);
    }

    #[test]
    fn every_button_on_show_can_be_listed_and_pressed() {
        let mut e = editor();
        let list = String::from_utf8(e.remote("GET", "/buttons", &[]).2).unwrap();
        assert!(list.lines().any(|l| l.contains("\tPlay\t")), "{list}");
        let playing = e.playing;
        assert_eq!(e.remote("POST", "/press", b"Play").0, 200);
        assert_ne!(e.playing, playing, "pressing Play by its label plays");
        let index = list
            .lines()
            .find(|l| l.contains("\tPlay\t"))
            .unwrap()
            .split('\t')
            .next()
            .unwrap()
            .to_string();
        assert_eq!(e.remote("POST", "/press", index.as_bytes()).0, 200);
        assert_eq!(e.playing, playing, "and by its index");
        assert_eq!(e.remote("POST", "/press", b"No Such Button").0, 404);
        assert_eq!(
            e.remote("POST", "/press", b"-").0,
            409,
            "a label more than one button has is named by action instead"
        );
    }

    #[test]
    fn a_question_keeps_the_page_under_it_from_presses_and_takes_its_own_answers() {
        for (answer, stays) in [("Stay", true), ("d", false), ("Decide(Discard)", false)] {
            let mut e = editor();
            let mut f = e.sprite.frames[0].clone();
            f.px[0] = [0, 0, 0, 255];
            e.remote("PUT", "/surface/0", &png_of(&f));
            e.switch_to("GRASS".into());
            let (tool, playing) = (e.tool, e.playing);
            for r in [
                e.remote("POST", "/press", b"Play"),
                e.remote("POST", "/press", b"9"),
                e.remote("POST", "/open/CORN", b""),
                e.remote("POST", "/sound/open/SOUNDS", b""),
            ] {
                assert!(
                    r.0 == 409
                        && said(&r).contains("BARREL has unsaved changes")
                        && said(&r).contains("Discard (d), Stay (escape)"),
                    "{}",
                    said(&r)
                );
            }
            assert!(e.pending.is_some() && (e.tool, e.playing) == (tool, playing));
            let list = said(&e.remote("GET", "/buttons", b""));
            assert_eq!(list.lines().count(), 3, "only its answers: {list}");
            let r = if answer.len() == 1 {
                e.remote("POST", &format!("/key/{answer}"), b"")
            } else {
                e.remote("POST", "/press", answer.as_bytes())
            };
            assert_eq!(r.0, 200, "{}", said(&r));
            assert!(e.pending.is_none());
            assert_eq!(e.sprite.name == "BARREL", stays, "{answer}");
            assert_eq!(e.remote("POST", "/press", b"Play").0, 200);
        }
    }

    #[test]
    fn every_kind_of_question_says_what_it_waits_for() {
        let mut e = editor();
        e.key(Key::Char('n'));
        let r = e.remote("POST", "/press", b"Play");
        assert!(r.0 == 409 && said(&r).contains("Name the new sprite"));
        assert_eq!(e.remote("POST", "/open/GRASS", b"").0, 409);
        e.remote("POST", "/text", b"PROP_POND");
        assert_eq!(e.remote("POST", "/press", b"Create").0, 200);
        assert_eq!(e.sprite.name, "PROP_POND");
        e.key(Key::Char('n'));
        assert_eq!(e.remote("POST", "/press", b"Create").0, 200);
        assert!(e.ask.is_some(), "a name it can't take keeps the box up");
        assert_eq!(e.remote("POST", "/press", b"Cancel").0, 200);
        assert!(e.ask.is_none());

        e.warning = Some(super::super::Warning {
            name: e.sprite.name.clone(),
            frame: 0,
            lines: vec!["a block is part filled".into()],
            view: None,
        });
        let r = e.remote("POST", "/press", b"Play");
        assert!(r.0 == 409 && said(&r).contains("a block is part filled"));
        assert_eq!(e.remote("POST", "/press", b"Leave it").0, 200);
        assert!(e.warning.is_none());

        e.new_pack();
        let r = e.remote("POST", "/press", b"Play");
        assert!(r.0 == 409 && said(&r).contains("Start a new pack?"));
        assert_eq!(e.remote("POST", "/press", b"Cancel").0, 200);
        assert!(!e.clearing);
    }

    #[test]
    fn keys_and_text_reach_the_editor_as_the_window_sends_them() {
        let mut e = editor();
        let before = e.sprite.frames[0].clone();
        let mut f = before.clone();
        f.px[0] = [0, 0, 0, 255];
        e.remote("PUT", "/surface/0", &png_of(&f));
        assert_eq!(e.remote("POST", "/key/undo", &[]).0, 200);
        assert_eq!(e.sprite.frames[0], before);
        assert_eq!(e.remote("POST", "/key/nope", &[]).0, 404);
        assert_eq!(
            e.remote("POST", "/text", b"GRASS").0,
            409,
            "nothing asked for text yet"
        );
        assert_eq!(e.remote("POST", "/key/slash", &[]).0, 200);
        let state = String::from_utf8(e.remote("POST", "/text", b"GRASS").2).unwrap();
        assert!(
            state.contains("text GRASS"),
            "/ starts the list filter, and text fills it: {state}"
        );
    }

    #[test]
    fn clicks_and_drags_land_on_canvas_pixels_with_the_tool_in_hand() {
        let mut e = editor();
        e.color = [0xE8, 0xD2, 0x7A, 255];
        e.tool = super::super::Tool::Pencil;
        assert_eq!(e.remote("POST", "/click?x=1&y=2", &[]).0, 200);
        let f = &e.sprite.frames[0];
        assert_eq!(
            f.px[2 * f.w + 1],
            [0xE8, 0xD2, 0x7A, 255],
            "the pencil drew where the click landed"
        );
        assert_eq!(e.remote("POST", "/drag?x=0&y=0&x1=3&y1=0", &[]).0, 200);
        let f = &e.sprite.frames[0];
        assert!(
            (0..4).all(|x| f.px[x] == [0xE8, 0xD2, 0x7A, 255]),
            "a drag paints the stroke"
        );
        assert_eq!(e.remote("POST", "/click?x=1", &[]).0, 400);
    }

    #[test]
    fn clicks_and_drags_paint_an_open_map_in_tiles_one_undo_step_each_and_never_save() {
        let mut e = editor();
        e.act(Action::Ask(super::super::Ask::New), false);
        "map door paint".chars().for_each(|c| e.key(Key::Char(c)));
        e.key(Key::Enter);
        e.act(Action::MapSize(-4, -4), true);
        let [w, h] = e.map.as_ref().expect("a map is open").src.size;
        let saved = e.store.read_map("door_paint");
        let list = String::from_utf8(e.remote("GET", "/buttons", &[]).2).unwrap();
        assert!(
            list.contains("\tMapTool(Paint)\t") && list.contains("\tGround(103)\t"),
            "the map's tools and ground are buttons: {list}"
        );
        assert_eq!(e.remote("POST", "/press", b"MapTool(Paint)").0, 200);
        assert_eq!(e.remote("POST", "/press", b"Ground(103)").0, 200);
        let ground = |e: &Editor| e.map.as_ref().unwrap().src.ground.clone();
        let before = ground(&e);
        assert_eq!(e.remote("POST", "/click?x=3&y=4", &[]).0, 200);
        let clicked = ground(&e);
        assert_eq!(
            clicked[4 * w + 3],
            b'g',
            "the click paints the tile it names"
        );
        assert_eq!(
            clicked.iter().zip(&before).filter(|(a, b)| a != b).count(),
            1
        );
        assert_eq!(e.remote("POST", "/drag?x=2&y=8&x1=9&y1=8", &[]).0, 200);
        assert!(
            (2..=9).all(|x| ground(&e)[8 * w + x] == b'g'),
            "a drag paints the tiles between"
        );
        e.key(Key::Undo);
        assert_eq!(ground(&e), clicked, "one undo takes the whole drag back");
        e.key(Key::Undo);
        assert_eq!(ground(&e), before);
        for _ in 0..6 {
            e.map_wheel([CANVAS.x + 8.0, CANVAS.y + 8.0], -1.0);
        }
        assert_eq!(e.remote("POST", "/click?x=1000&y=0", &[]).0, 400);
        assert_eq!(
            e.remote("POST", &format!("/click?x={}&y={}", w - 2, h - 2), &[])
                .0,
            200
        );
        assert_eq!(
            ground(&e)[(h - 2) * w + w - 2],
            b'g',
            "a tile zoomed out of view is brought back to paint"
        );
        assert!(e.map.as_ref().unwrap().dirty);
        assert_eq!(e.store.read_map("door_paint"), saved, "nothing saves");
    }

    #[test]
    fn opening_another_sprite_never_drops_the_artists_changes() {
        let mut e = editor();
        let mut f = e.sprite.frames[0].clone();
        f.px[0] = [0, 0, 0, 255];
        e.remote("PUT", "/surface/0", &png_of(&f));
        assert_eq!(e.remote("POST", "/open/GRASS", &[]).0, 409);
        assert_eq!(e.sprite.name, "BARREL");
        assert_eq!(e.remote("POST", "/open/../x", &[]).0, 404);
    }

    fn mod_editor(tag: &str) -> (Editor, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("lh-door-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(Box::new(crate::disk::open(&dir, Vec::new()).unwrap()), "");
        e.set_modding();
        (e, dir)
    }

    fn sign() -> Vec<u8> {
        last_harvest_pack::prop::write("[sign]\nframes 1\n", 16, 16, &[255; 16 * 16 * 4]).unwrap()
    }

    fn pack(more: &[(&str, &[u8])]) -> Vec<u8> {
        let tuning = last_harvest_game::built_in_table("tuning.txt").unwrap();
        let mut files = vec![
            (
                "tuning.txt".to_string(),
                format!("{tuning}\n# mine\n").into_bytes(),
            ),
            ("props/sign.prop.png".to_string(), sign()),
        ];
        files.extend(more.iter().map(|(p, b)| (p.to_string(), b.to_vec())));
        modpack::pack_of("pier.pak", files).unwrap()
    }

    fn files_in(bytes: &[u8]) -> std::collections::BTreeMap<String, Vec<u8>> {
        let mut pak = last_harvest_pack::Pak::read(std::io::Cursor::new(bytes)).unwrap();
        let paths: Vec<String> = pak.paths().into_iter().map(String::from).collect();
        let take = |p: String| (p.clone(), pak.take(&p).unwrap());
        paths.into_iter().map(take).collect()
    }

    fn said(r: &Reply) -> String {
        String::from_utf8(r.2.clone()).unwrap()
    }

    #[test]
    fn a_pack_goes_in_and_comes_back_as_import_and_export_do_it() {
        let (mut e, dir) = mod_editor("whole");
        assert_eq!(e.remote("GET", "/export/all", &[]).0, 404, "nothing kept");
        let all = pack(&[]);
        let r = e.remote("POST", "/import?name=night%20pier.pak", &all);
        assert!(
            r.0 == 200
                && said(&r).starts_with("result in\nsaid Imported ")
                && said(&r).contains("night pier.pak"),
            "{}",
            said(&r)
        );
        let (status, kind, bytes, file) = e.remote("GET", "/export/all", &[]);
        assert_eq!(
            (status, kind, file.as_deref()),
            (200, "application/octet-stream", Some("pier.pak"))
        );
        assert_eq!(files_in(&bytes), files_in(&all));
        let (status, kind, bytes, file) = e.remote("GET", "/export", &[]);
        assert_eq!(
            (status, kind, file.as_deref()),
            (200, "image/png", Some("sign.prop.png"))
        );
        assert_eq!(bytes, sign());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saving_a_mods_card_or_map_says_to_export_it() {
        let (mut e, dir) = mod_editor("saved");
        for name in ["ghoul", "map pier"] {
            assert_eq!(e.remote("POST", "/press", b"New").0, 200);
            e.remote("POST", "/text", name.as_bytes());
            e.remote("POST", "/key/enter", &[]);
            assert_eq!(e.remote("POST", "/press", b"Save").0, 200);
            let said = e.said().unwrap_or_default();
            assert!(
                said.starts_with("Saved") && said.ends_with("Export all to play it."),
                "{name}: {said}"
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn long_names_shrink_to_fit_beside_their_numbers() {
        let (mut e, dir) = mod_editor("long");
        let id = "a_rather_long_prop";
        let prop = format!("[{id}]\nframes 1\n");
        let prop = last_harvest_pack::prop::write(&prop, 16, 16, &[255; 16 * 16 * 4]).unwrap();
        let farm = last_harvest_game::built_in_table("farm.txt").unwrap();
        let line = format!("PROP_{} 30", id.to_uppercase());
        let farm = farm.replacen("[scatter]", &format!("[scatter]\n{line}"), 1);
        let more = [
            (format!("props/{id}.prop.png"), prop),
            ("farm.txt".into(), farm.into_bytes()),
        ];
        let more: Vec<_> = more.iter().map(|(p, b)| (p.as_str(), &b[..])).collect();
        assert_eq!(
            e.remote("POST", "/import?name=long.pak", &pack(&more)).0,
            200
        );
        let ends = |e: &Editor, start: &str| {
            let mut c = last_harvest_game::Canvas::default();
            e.draw(&mut c);
            let texts = c.shapes.into_iter().filter_map(|s| match s {
                last_harvest_game::Shape::Text { text, x, size, .. } if text.contains(start) => {
                    Some(x + last_harvest_game::text_width(&text, size))
                }
                _ => None,
            });
            texts.collect::<Vec<f32>>()
        };
        let list = super::super::LIST;
        let list = list.x + list.w;
        let props = ends(&e, "Buildings and props");
        assert!(!props.is_empty() && props.iter().all(|x| *x < list - 20.0));
        let open = format!("/open/PROP_{}", id.to_uppercase());
        assert_eq!(e.remote("POST", &open, &[]).0, 200);
        let named = ends(&e, "A_RATHER");
        assert!(named.iter().any(|x| *x <= list), "{named:?}");
        assert_eq!(e.remote("POST", "/open/DATA_FARM_SCATTER", &[]).0, 200);
        assert!(e.shows_props(), "a farm's page can name a prop");
        let key = ends(&e, "PROP_A_RATHER");
        assert!(
            key.iter().any(|x| *x > list && *x <= CANVAS.x + 150.0),
            "{key:?}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_the_editor_cant_take_says_what_was_left_out() {
        let (mut e, dir) = mod_editor("refused");
        let r = e.remote("POST", "/import?name=torn.pak", b"PK torn");
        assert!(
            r.0 == 422 && said(&r).starts_with("result refused\nsaid torn.pak: "),
            "{}",
            said(&r)
        );
        let r = e.remote("POST", "/import?name=x.enemy.png", b"nope");
        assert!(
            r.0 == 422 && said(&r).contains("\nleft out x.enemy.png: "),
            "{}",
            said(&r)
        );
        for name in ["", "?name=", "?name=..%2Fx.pak", "?name=C:%5Cx.pak"] {
            let r = e.remote("POST", &format!("/import{name}"), &pack(&[]));
            assert_eq!(r.0, 400, "{name}");
        }
        assert_eq!(
            e.remote("GET", "/export/all", &[]).0,
            404,
            "nothing came in"
        );
        let odd = pack(&[("README.md", b"hello")]);
        let r = e.remote("POST", "/import?name=odd.pak", &odd);
        assert!(
            r.0 == 200
                && said(&r).starts_with("result part\n")
                && said(&r).contains("\nleft out README.md: "),
            "{}",
            said(&r)
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_remote_import_waits_for_unsaved_work_and_an_export_asks_for_a_save() {
        let (mut e, dir) = mod_editor("held");
        e.key(Key::Char('n'));
        e.set_text("PROP_POST");
        e.key(Key::Enter);
        assert!(e.unsaved());
        let r = e.remote("GET", "/export", &[]);
        assert!(
            r.0 == 409 && said(&r).contains("Save the prop first"),
            "{}",
            said(&r)
        );
        let r = e.remote("POST", "/import?name=pier.pak", &pack(&[]));
        assert!(
            r.0 == 202 && said(&r).starts_with("result waiting\n"),
            "{}",
            said(&r)
        );
        assert_eq!(
            e.remote("POST", "/import?name=pier.pak", &pack(&[])).0,
            409,
            "one import waits at a time"
        );
        assert_eq!(e.remote("GET", "/export/all", &[]).0, 409);
        let state = said(&e.remote("POST", "/key/s", &[]));
        assert!(state.contains("status Imported "), "{state}");
        let files = files_in(&e.remote("GET", "/export/all", &[]).2);
        assert!(
            files.contains_key("props/post.prop.png") && files.contains_key("props/sign.prop.png")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_games_own_editor_gives_out_nothing_and_takes_no_pack() {
        let mut e = editor();
        for (method, path) in [
            ("POST", "/import?name=pier.pak"),
            ("GET", "/export"),
            ("GET", "/export/all"),
        ] {
            let r = e.remote(method, path, &pack(&[]));
            assert!(
                r.0 == 404 && said(&r).contains("the game's own sprite editor"),
                "{}",
                said(&r)
            );
        }
    }
}
