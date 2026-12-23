//! Packs the sprites listed in art.txt, cut from the tileset's reference sheet, into one RGBA texture
//! and generates `art_gen.rs` with a constant per sprite.

use std::collections::HashMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

#[allow(dead_code)]
#[path = "src/paint.rs"]
mod paint;

#[allow(dead_code)]
#[path = "src/alpha.rs"]
mod alpha;
#[allow(dead_code)]
#[path = "src/style.rs"]
mod style;

/// The reference sheet lays 16 px cells out with 1 px gaps across and 3 px gaps down.
const ORIGIN: [u32; 2] = [17, 19];
const PITCH: [u32; 2] = [17, 19];
const CELL: u32 = 16;
const ATLAS_W: u32 = 512;
const PAD: u32 = 1;
/// Free rows kept below the packed sprites for enemy cards, which the game draws in at startup.
const CARD_ROWS: u32 = 768;

#[derive(Clone)]
struct Image {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

impl Image {
    fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            rgba: vec![0; (w * h * 4) as usize],
        }
    }

    fn blit(&mut self, src: &Image, [sx, sy]: [u32; 2], [w, h]: [u32; 2], [dx, dy]: [u32; 2]) {
        for row in 0..h {
            let s = (((sy + row) * src.w + sx) * 4) as usize;
            let d = (((dy + row) * self.w + dx) * 4) as usize;
            self.rgba[d..d + (w * 4) as usize].copy_from_slice(&src.rgba[s..s + (w * 4) as usize]);
        }
    }
}

impl Image {
    /// Like `blit`, but clear source pixels leave the destination as it was.
    fn blit_over(&mut self, src: &Image, [sx, sy]: [u32; 2], [w, h]: [u32; 2], [dx, dy]: [u32; 2]) {
        for row in 0..h {
            for col in 0..w {
                let s = (((sy + row) * src.w + sx + col) * 4) as usize;
                if src.rgba[s + 3] != 0 {
                    let d = (((dy + row) * self.w + dx + col) * 4) as usize;
                    self.rgba[d..d + 4].copy_from_slice(&src.rgba[s..s + 4]);
                }
            }
        }
    }
}

/// Makes clear every pixel of a `key` color reachable from the border through other such pixels,
/// so a sprite drawn on a baked-in ground loses the ground but keeps the same colors inside its outline.
fn clear_from_edges(img: &mut Image, key: &[[u8; 3]]) {
    if key.is_empty() {
        return;
    }
    let (w, h) = (img.w as i32, img.h as i32);
    let idx = |x: i32, y: i32| ((y * w + x) * 4) as usize;
    let keyed = |img: &Image, x: i32, y: i32| {
        let i = idx(x, y);
        img.rgba[i + 3] != 0 && key.contains(&[img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]])
    };
    let mut stack: Vec<(i32, i32)> = (0..w)
        .flat_map(|x| [(x, 0), (x, h - 1)])
        .chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]))
        .collect();
    while let Some((x, y)) = stack.pop() {
        if x < 0 || y < 0 || x >= w || y >= h || !keyed(img, x, y) {
            continue;
        }
        let i = idx(x, y);
        img.rgba[i + 3] = 0;
        stack.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
    }
}

fn decode(path: &Path) -> Result<Image, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or("the image is too big to decode")?
    ];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    if info.bit_depth != png::BitDepth::Eight
        || !matches!(info.color_type, png::ColorType::Rgba | png::ColorType::Rgb)
    {
        return Err(format!(
            "expected 8-bit RGBA or RGB, got {:?} {:?}",
            info.color_type, info.bit_depth
        ));
    }
    buf.truncate(info.buffer_size());
    if info.color_type == png::ColorType::Rgb {
        buf = buf
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect();
    }
    // A few stray, nearly clear pixels would otherwise show as faint squares.
    for px in buf.as_chunks_mut::<4>().0 {
        px[3] = if px[3] >= 128 { 255 } else { 0 };
    }
    Ok(Image {
        w: info.width,
        h: info.height,
        rgba: buf,
    })
}

fn cut(sheet: &Image, dir: &Path, frame: &str, line: usize) -> Vec<Image> {
    let words: Vec<&str> = frame.split_whitespace().collect();
    let bad = || -> Vec<Image> { panic!("art.txt:{line}: bad frame {frame:?}") };
    let num = |s: &str| {
        s.parse::<u32>()
            .unwrap_or_else(|_| panic!("art.txt:{line}: bad number {s:?}"))
    };
    match words.first().copied() {
        Some("px") if words.len() == 5 => {
            let [x, y, w, h] = [1, 2, 3, 4].map(|i| num(words[i]));
            let mut img = Image::new(w, h);
            img.blit(sheet, [x, y], [w, h], [0, 0]);
            vec![img]
        }
        Some("png") if (2..=3).contains(&words.len()) => {
            let frames = match words.get(2) {
                Some(n) => num(n
                    .strip_prefix('x')
                    .unwrap_or_else(|| panic!("art.txt:{line}: bad frame count {n:?}"))),
                None => 1,
            };
            assert!(
                frames > 0,
                "art.txt:{line}: a png is at least x1 frames, not x0"
            );
            let path = dir.join(words[1]);
            println!("cargo:rerun-if-changed={}", path.display());
            let img = decode(&path).unwrap_or_else(|e| {
                println!(
                    "cargo:warning=art.txt:{line}: {}: {e}; drawn as a magenta square",
                    path.display()
                );
                let mut img = Image::new(8 * frames, 8);
                img.rgba
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .for_each(|p| p.copy_from_slice(&[255, 0, 255, 255]));
                img
            });
            assert!(
                img.w.is_multiple_of(frames),
                "art.txt:{line}: {} is {} pixels wide, which doesn't split into {frames} frames",
                path.display(),
                img.w
            );
            let w = img.w / frames;
            (0..frames)
                .map(|f| {
                    let mut out = Image::new(w, img.h);
                    out.blit(&img, [f * w, 0], [w, img.h], [0, 0]);
                    out
                })
                .collect()
        }
        Some(kind @ ("solid" | "blank")) if words.len() == 3 => {
            let mut img = Image::new(num(words[1]), num(words[2]));
            if kind == "solid" {
                img.rgba.fill(255);
            }
            vec![img]
        }
        Some("cell") => {
            let nums: Vec<u32> = words[1..]
                .iter()
                .take_while(|w| w.parse::<u32>().is_ok())
                .map(|w| num(w))
                .collect();
            let (c, r, w, h) = match nums[..] {
                [c, r] => (c, r, 1, 1),
                [c, r, w, h] => (c, r, w, h),
                _ => return bad(),
            };
            let mut frames = 1;
            let mut cleared = Vec::new();
            let mut under = Vec::new();
            let mut crop = None;
            let mut key: Vec<[u8; 3]> = Vec::new();
            let pair = |s: &str| s.split_once(',').map(|(a, b)| (num(a), num(b)));
            for word in &words[1 + nums.len()..] {
                if let Some(n) = word.strip_prefix('x') {
                    frames = num(n);
                } else if let Some(p) = word.strip_prefix('-').and_then(pair) {
                    cleared.push(p);
                } else if let Some(list) = word.strip_prefix("key=") {
                    for hex in list.split(',') {
                        let n = u32::from_str_radix(hex, 16)
                            .unwrap_or_else(|_| panic!("art.txt:{line}: bad color {hex:?}"));
                        key.push([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
                    }
                } else if let Some(p) = word.strip_prefix('/').and_then(pair) {
                    crop = Some(p);
                } else if let Some((cell, below)) = word
                    .split_once('<')
                    .and_then(|(a, b)| Some((pair(a)?, pair(b)?)))
                {
                    under.push((cell, below));
                } else {
                    return bad();
                }
            }
            assert!(
                frames > 0,
                "art.txt:{line}: a cell is at least x1 frames, not x0"
            );
            let at = |(cc, rr): (u32, u32)| (ORIGIN[0] + cc * PITCH[0], ORIGIN[1] + rr * PITCH[1]);
            (0..frames)
                .map(|f| {
                    let mut img = Image::new(w * CELL, h * CELL);
                    for j in 0..h {
                        for i in 0..w {
                            let cell = (c + f * w + i, r + j);
                            if let Some(&(_, below)) = under.iter().find(|(c, _)| *c == cell) {
                                let (sx, sy) = at(below);
                                img.blit_over(sheet, [sx, sy], [CELL, CELL], [i * CELL, j * CELL]);
                            }
                            if !cleared.contains(&cell) {
                                let (sx, sy) = at(cell);
                                img.blit_over(sheet, [sx, sy], [CELL, CELL], [i * CELL, j * CELL]);
                            }
                        }
                    }
                    clear_from_edges(&mut img, &key);
                    match crop {
                        Some((cw, ch)) => {
                            let mut out = Image::new(cw, ch);
                            out.blit(&img, [0, 0], [cw, ch], [0, 0]);
                            out
                        }
                        None => img,
                    }
                })
                .collect()
        }
        _ => bad(),
    }
}

/// Rust for a stand written as `prop 12`, `slab 10`, `figure` or `ground`.
fn stand_code(how: &str, line: usize) -> String {
    let words: Vec<&str> = how.split_whitespace().collect();
    let size = || {
        words
            .get(1)
            .and_then(|w| w.parse::<f32>().ok())
            .unwrap_or_else(|| panic!("art.txt:{line}: {how:?} needs a size in pixels"))
    };
    match words.first().copied() {
        Some("prop") => format!("Stand::Prop {{ depth: {:?} }}", size()),
        Some("fold") => format!("Stand::Fold {{ rows: {:?} }}", size()),
        Some("slab") => {
            let lift = match words.get(2..4) {
                Some(["float", n]) => n.parse::<f32>().unwrap_or_else(|_| {
                    panic!("art.txt:{line}: {how:?} floats a number of pixels")
                }),
                None if words.len() == 2 => 0.0,
                _ => panic!("art.txt:{line}: a slab is slab N or slab N float N"),
            };
            format!("Stand::Slab {{ height: {:?}, lift: {lift:?} }}", size())
        }
        Some("figure") => {
            let lift = match words.get(1..3) {
                Some(["float", n]) => n.parse::<f32>().unwrap_or_else(|_| {
                    panic!("art.txt:{line}: {how:?} floats a number of pixels")
                }),
                None if words.len() == 1 => 0.0,
                _ => panic!("art.txt:{line}: a figure is figure or figure float N"),
            };
            format!("Stand::Figure {{ lift: {lift:?} }}")
        }
        Some("ground") => "Stand::Ground".into(),
        _ => panic!(
            "art.txt:{line}: unknown stand {how:?}; use prop N, fold N, slab N, figure or ground"
        ),
    }
}

/// Rust for a stand, packing a carved sprite's south and east views, and its footprint, roof and north and west views if
/// it has them, from its folder.
/// Without them, as in a clone that lacks the saved sprites, a carved sprite falls back to a slab.
/// A turned sprite's east view is its folder's, else the cut its catalog line names, as in `turned 2 cell 21 10`,
/// where the optional 2 is its depth.
fn stand_for(
    how: &str,
    dir: &Path,
    intern: &mut impl FnMut(Image) -> usize,
    line: usize,
    cut_view: &dyn Fn(&str) -> Vec<Image>,
    coat: &dyn Fn(Image) -> Image,
) -> String {
    if let Some(rest) = how.strip_prefix("turned") {
        let rest = rest.trim();
        let (depth, rest) = match rest
            .split_once(char::is_whitespace)
            .map_or((rest, ""), |(a, b)| (a, b.trim()))
        {
            (n, cut) if n.parse::<f32>().is_ok() => {
                (format!("Some({:?})", n.parse::<f32>().unwrap()), cut)
            }
            _ => ("None".to_string(), rest),
        };
        let east = decode(&dir.join("east.png"))
            .ok()
            .or_else(|| {
                (!rest.is_empty())
                    .then(|| cut_view(rest).into_iter().next())
                    .flatten()
            })
            .map(coat);
        return match east {
            Some(east) => format!(
                "Stand::Turned {{ east: Art({}), depth: {depth} }}",
                intern(east)
            ),
            None => {
                println!(
                    "cargo:warning={} is turned but has no east.png or cut to stand up; it stands as a prop",
                    dir.display()
                );
                "Stand::Prop { depth: 3.0 }".into()
            }
        };
    }
    if how != "carve" {
        return stand_code(how, line);
    }
    match (
        decode(&dir.join("south.png")),
        decode(&dir.join("east.png")),
    ) {
        (Ok(south), Ok(east)) => {
            let mut optional = |file: &str| {
                decode(&dir.join(file))
                    .ok()
                    .map_or("None".to_string(), |s| {
                        format!("Some(Art({}))", intern(coat(s)))
                    })
            };
            let [footprint, roof, north, west] =
                ["footprint.png", "roof.png", "north.png", "west.png"].map(&mut optional);
            let (south, east) = (intern(coat(south)), intern(coat(east)));
            format!(
                "Stand::Carve {{ footprint: {footprint}, roof: {roof}, south: Art({south}), east: Art({east}), north: {north}, west: {west} }}"
            )
        }
        _ => {
            println!(
                "cargo:warning={} is carved but has no south.png and east.png; it stands as a slab",
                dir.display()
            );
            "Stand::Slab { height: 10.0, lift: 0.0 }".into()
        }
    }
}

/// A sprite name the generated code can use as a constant.
fn is_name(n: &str) -> bool {
    n.starts_with(|c: char| c.is_ascii_uppercase())
        && n.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// The colors a sprite's folder's `clear.txt` lists, one hex color a line, which its copies for the 3D view lack.
fn clear_colors(dir: &Path) -> Vec<[u8; 3]> {
    let path = dir.join("clear.txt");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    text.lines()
        .map(|l| l.trim().trim_start_matches('#'))
        .filter(|l| !l.is_empty())
        .map(|l| {
            paint::hex(l)
                .unwrap_or_else(|| panic!("{}: {l} isn't a color like #5A6E3C", path.display()))
        })
        .collect()
}

/// A saved sprite's paint, from its folder's `paints.txt`.
fn paint_of(dir: &Path) -> paint::Paint {
    let path = dir.join(paint::FILE);
    println!("cargo:rerun-if-changed={}", path.display());
    std::fs::read_to_string(&path).map_or_else(
        |_| paint::Paint::default(),
        |t| paint::parse(&t).unwrap_or_else(|e| panic!("{}:{e}", path.display())),
    )
}

/// What the generated code lists for each sprite.
#[derive(Default)]
struct Listed {
    /// Each sprite's name and its frames, as indices into the deduplicated image list.
    entries: Vec<(String, Vec<usize>)>,
    /// How a sprite stands in each coat, when the catalog or the editor says.
    stands: Vec<(String, Vec<String>)>,
    /// A figure's top strip from the editor, in each coat.
    tops: Vec<(String, Vec<usize>)>,
    /// Each frame with its copy for the 3D view, where the editor clears colors in 3D.
    solids: Vec<(usize, usize)>,
    /// Each frame with where it wears a ready grenade, from its folder's `grenade.txt`, as one frame's spec.
    worn: Vec<(usize, String)>,
    /// Each frame drawn finer than one texture pixel a game pixel, with how many make one: its folder's `detail.txt`.
    detail: Vec<(usize, u8)>,
    /// Each see-through frame with its alpha as a byte, from its folder's `alpha.txt`.
    alpha: Vec<(usize, u8)>,
    /// Each frame's style in the 3D view, from its folder's `depth.txt` and `outline.txt`.
    style: Vec<(usize, style::Style)>,
    /// Each frame with the picture its painted depth takes its colors from.
    depth: Vec<(usize, usize)>,
}

/// Lists a sprite's frames, each once per coat of its paint, with how each coat stands, its top strip and its
/// copies for the 3D view. Its folder is named for it.
fn list(
    out: &mut Listed,
    drawn: &[Image],
    how: &str,
    dir: &Path,
    line: usize,
    cut_view: &dyn Fn(&str) -> Vec<Image>,
    intern: &mut impl FnMut(Image) -> usize,
) {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap();
    let paint = paint_of(dir);
    let coat = |k: usize| {
        let paint = &paint;
        move |mut img: Image| {
            paint.repaint(k, &mut img.rgba);
            img
        }
    };
    let coats = paint.copies();
    let detail = std::fs::read_to_string(dir.join("detail.txt"))
        .ok()
        .map(|text| {
            text.trim()
                .parse::<u8>()
                .ok()
                .filter(|d| [1, 2, 4].contains(d))
                .unwrap_or_else(|| panic!("{}: detail is 1, 2 or 4", dir.display()))
        });
    // A carved or turned sprite's views and its copies for the 3D view are drawn at its frames' detail.
    let mut at_detail = Vec::new();
    if !how.is_empty() {
        let mut view = |img: Image| {
            let id = intern(img);
            at_detail.push(id);
            id
        };
        out.stands.push((
            name.to_string(),
            (0..coats)
                .map(|k| stand_for(how, dir, &mut view, line, cut_view, &coat(k)))
                .collect(),
        ));
    }
    if let Ok(top) = decode(&dir.join("top.png")) {
        out.tops.push((
            name.to_string(),
            (0..coats).map(|k| intern(coat(k)(top.clone()))).collect(),
        ));
    }
    let ids: Vec<usize> = (0..coats)
        .flat_map(|k| drawn.iter().map(move |f| (k, f)))
        .map(|(k, f)| intern(coat(k)(f.clone())))
        .collect();
    let clear = clear_colors(dir);
    if !clear.is_empty() {
        for (i, &id) in ids.iter().enumerate() {
            let mut copy = drawn[i % drawn.len()].clone();
            for px in copy
                .rgba
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .filter(|p| p[3] > 0 && clear.contains(&[p[0], p[1], p[2]]))
            {
                px.fill(0);
            }
            let solid = intern(coat(i / drawn.len())(copy));
            out.solids.push((id, solid));
            at_detail.push(solid);
        }
    }
    if let Some(d) = detail {
        out.detail
            .extend(ids.iter().chain(&at_detail).map(|&id| (id, d)));
    }
    if let Ok(text) = std::fs::read_to_string(dir.join("grenade.txt")) {
        let specs: Vec<&str> = text.trim().split(';').map(str::trim).collect();
        for (i, &id) in ids.iter().enumerate() {
            out.worn.push((
                id,
                specs[(i % drawn.len()).min(specs.len() - 1)].to_string(),
            ));
        }
    }
    if let Ok(text) = std::fs::read_to_string(dir.join("alpha.txt")) {
        let spec = alpha::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        for (i, &id) in ids.iter().enumerate() {
            out.alpha
                .push((id, alpha::to_byte(alpha::of_frame(&spec, i % drawn.len()))));
        }
    }
    let mut style = style::Style::default();
    for key in ["depth", "outline"] {
        if let Ok(text) = std::fs::read_to_string(dir.join(format!("{key}.txt"))) {
            style
                .read(key, &text)
                .unwrap()
                .unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        }
    }
    if style != style::Style::default() {
        out.style.extend(ids.iter().map(|&id| (id, style)));
    }
    let of = |i: usize| decode(&dir.join(format!("{i}_depth.png"))).ok();
    let first = of(0);
    if first.is_some() || (1..drawn.len()).any(|i| of(i).is_some()) {
        for (i, &id) in ids.iter().enumerate() {
            let frame = &drawn[i % drawn.len()];
            let Some(img) = of(i % drawn.len()).or_else(|| first.clone()) else {
                continue;
            };
            assert!(
                (img.w, img.h) == (frame.w, frame.h),
                "{}: a depth picture is as big as its frame",
                dir.display()
            );
            let picture = intern(coat(i / drawn.len())(img));
            out.depth.push((id, picture));
        }
    }
    out.entries.push((name.to_string(), ids));
}

/// The frames saved for a sprite as `0.png`, `1.png` and so on, or none.
fn saved(dir: &Path) -> Vec<Image> {
    let mut frames = Vec::new();
    loop {
        let path = dir.join(format!("{}.png", frames.len()));
        if !path.exists() {
            return frames;
        }
        frames.push(decode(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())));
    }
}

fn fnv1a(bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
    })
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let catalog = manifest.join("art.txt");
    let reference = manifest
        .join("../../assets/private/zombie-apocalypse/Zombie Apocalypse Tileset Reference.png");
    println!("cargo:rerun-if-changed={}", catalog.display());
    println!("cargo:rerun-if-changed={}", reference.display());
    let sprites = manifest.join("../../assets/private/sprites");
    println!(
        "cargo:rerun-if-changed={}",
        manifest.join("../../assets/private").display()
    );
    let sheet = decode(&reference).unwrap_or_else(|e| {
        panic!("{}: {e}\nGet the Zombie Apocalypse Tileset from itch.io and run scripts/assets.sh <zip>.", reference.display())
    });

    let mut listed = Listed::default();
    let mut images: Vec<Image> = Vec::new();
    let mut seen: HashMap<Vec<u8>, usize> = HashMap::new();
    let mut intern = |img: Image| {
        let mut key = img.rgba.clone();
        key.extend(img.w.to_le_bytes());
        *seen.entry(key).or_insert_with(|| {
            images.push(img);
            images.len() - 1
        })
    };
    let text = std::fs::read_to_string(&catalog).unwrap();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap().trim();
        let Some((name, rest)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let (rest, how) = rest.split_once('@').unwrap_or((rest, ""));
        let how = std::fs::read_to_string(sprites.join(name).join("stand.txt"))
            .unwrap_or_else(|_| how.to_string());
        // A sprite saved from the editor takes the place of its cut from the sheet.
        let drawn = saved(&sprites.join(name));
        let frames: Vec<Image> = if drawn.is_empty() {
            rest.split(';')
                .flat_map(|frame| cut(&sheet, &manifest, frame.trim(), i + 1))
                .collect()
        } else {
            drawn
        };
        list(
            &mut listed,
            &frames,
            how.trim(),
            &sprites.join(name),
            i + 1,
            &|spec| cut(&sheet, &manifest, spec, i + 1),
            &mut intern,
        );
    }
    // Sprites drawn from scratch in the editor, with no line in the catalog.
    let mut extra: Vec<String> = std::fs::read_dir(&sprites)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_name(n) && !listed.entries.iter().any(|(e, _)| e == n))
        .collect();
    extra.sort();
    for name in extra {
        let frames = saved(&sprites.join(&name));
        let how =
            std::fs::read_to_string(sprites.join(&name).join("stand.txt")).unwrap_or_default();
        if !frames.is_empty() {
            list(
                &mut listed,
                &frames,
                how.trim(),
                &sprites.join(&name),
                0,
                &|spec| cut(&sheet, &manifest, spec, 0),
                &mut intern,
            );
        }
    }

    // Shelf packing, tallest first.
    let mut order: Vec<usize> = (0..images.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse((images[i].h, images[i].w)));
    let mut rects = vec![[0u32; 4]; images.len()];
    let (mut x, mut y, mut shelf) = (PAD, PAD, 0);
    for &i in &order {
        let img = &images[i];
        assert!(img.w + 2 * PAD <= ATLAS_W, "sprite wider than the atlas");
        if x + img.w + PAD > ATLAS_W {
            (x, y, shelf) = (PAD, y + shelf + PAD, 0);
        }
        rects[i] = [x, y, img.w, img.h];
        x += img.w + PAD;
        shelf = shelf.max(img.h);
    }
    let atlas_h = (y + shelf + PAD + CARD_ROWS).next_power_of_two();
    let mut atlas = Image::new(ATLAS_W, atlas_h);
    for (img, r) in images.iter().zip(&rects) {
        atlas.blit(img, [0, 0], [img.w, img.h], [r[0], r[1]]);
    }
    std::fs::write(out.join("art.rgba"), &atlas.rgba).unwrap();

    let mut src = String::new();
    writeln!(
        src,
        "pub const ATLAS_W: u32 = {ATLAS_W};\npub const ATLAS_H: u32 = {atlas_h};"
    )
    .unwrap();
    let hash = fnv1a(
        rects
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .chain(atlas.rgba.iter().copied()),
    );
    writeln!(src, "/// Fingerprint of the packed texture and its rects; a data pack's atlas must carry the same one.\npub const ART_HASH: u64 = {hash:#018x};").unwrap();
    writeln!(
        src,
        "pub(crate) const RECTS: [[u16; 4]; {}] = [",
        rects.len()
    )
    .unwrap();
    for r in &rects {
        writeln!(src, "    [{}, {}, {}, {}],", r[0], r[1], r[2], r[3]).unwrap();
    }
    writeln!(src, "];").unwrap();
    let mut names = Vec::new();
    for (name, ids) in &listed.entries {
        let arts: Vec<String> = ids.iter().map(|id| format!("Art({id})")).collect();
        if ids.len() == 1 {
            writeln!(src, "pub const {name}: Art = {};", arts[0]).unwrap();
            names.push(format!("(\"{name}\", &[{name}])"));
        } else {
            writeln!(
                src,
                "pub static {name}: [Art; {}] = [{}];",
                ids.len(),
                arts.join(", ")
            )
            .unwrap();
            names.push(format!("(\"{name}\", &{name})"));
        }
    }
    // Each coat of a sprite is a run of its frames, so frame i of n is in coat i * coats / n.
    let per_coat = |of: &[(String, Vec<String>)], out: &mut [String]| {
        for (name, coats) in of {
            if let Some((_, ids)) = listed.entries.iter().find(|(n, _)| n == name) {
                for (i, &id) in ids.iter().enumerate() {
                    out[id] = coats[i * coats.len() / ids.len()].clone();
                }
            }
        }
    };
    let mut by_image = vec!["None".to_string(); images.len()];
    let stands: Vec<(String, Vec<String>)> = listed
        .stands
        .iter()
        .map(|(n, c)| (n.clone(), c.iter().map(|c| format!("Some({c})")).collect()))
        .collect();
    per_coat(&stands, &mut by_image);
    writeln!(
        src,
        "pub(crate) static STANDS: [Option<Stand>; {}] = [{}];",
        by_image.len(),
        by_image.join(", ")
    )
    .unwrap();
    let mut top_of = vec!["None".to_string(); images.len()];
    let tops: Vec<(String, Vec<String>)> = listed
        .tops
        .iter()
        .map(|(n, t)| {
            (
                n.clone(),
                t.iter().map(|t| format!("Some(Art({t}))")).collect(),
            )
        })
        .collect();
    per_coat(&tops, &mut top_of);
    writeln!(
        src,
        "pub(crate) static TOPS: [Option<Art>; {}] = [{}];",
        top_of.len(),
        top_of.join(", ")
    )
    .unwrap();
    let mut solid_of = vec!["None".to_string(); images.len()];
    for &(id, solid) in &listed.solids {
        solid_of[id] = format!("Some(Art({solid}))");
    }
    writeln!(
        src,
        "pub(crate) static SOLIDS: [Option<Art>; {}] = [{}];",
        solid_of.len(),
        solid_of.join(", ")
    )
    .unwrap();
    let mut worn_of = vec!["None".to_string(); images.len()];
    for (id, spec) in &listed.worn {
        worn_of[*id] = format!("Some({spec:?})");
    }
    writeln!(
        src,
        "pub(crate) static WORN: [Option<&str>; {}] = [{}];",
        worn_of.len(),
        worn_of.join(", ")
    )
    .unwrap();
    let mut detail_of = vec![1u8; images.len()];
    for &(id, d) in &listed.detail {
        detail_of[id] = d;
    }
    writeln!(
        src,
        "pub(crate) static DETAIL: [u8; {}] = {detail_of:?};",
        detail_of.len()
    )
    .unwrap();
    let mut alpha_of = vec![255u8; images.len()];
    for &(id, a) in &listed.alpha {
        alpha_of[id] = a;
    }
    writeln!(
        src,
        "pub(crate) static ALPHA: [u8; {}] = {alpha_of:?};",
        alpha_of.len()
    )
    .unwrap();
    let mut style_of = vec!["Style { depth: None, outline: None }".to_string(); images.len()];
    for &(id, s) in &listed.style {
        let depth = s
            .depth
            .map_or("None".into(), |d| format!("Some(crate::Depth::{d:?})"));
        let outline = s
            .outline
            .map_or("None".into(), |o| format!("Some(crate::Outline::{o:?})"));
        style_of[id] = format!("Style {{ depth: {depth}, outline: {outline} }}");
    }
    writeln!(
        src,
        "pub(crate) static STYLES: [Style; {}] = [{}];",
        style_of.len(),
        style_of.join(", ")
    )
    .unwrap();
    let mut depth_of = vec!["None".to_string(); images.len()];
    for &(id, picture) in &listed.depth {
        depth_of[id] = format!("Some(Art({picture}))");
    }
    writeln!(
        src,
        "pub(crate) static DEPTHS: [Option<Art>; {}] = [{}];",
        depth_of.len(),
        depth_of.join(", ")
    )
    .unwrap();
    writeln!(src, "/// Every catalog entry with its frames, for the art gallery.\npub static ALL: &[(&str, &[Art])] = &[{}];", names.join(", ")).unwrap();
    std::fs::write(out.join("art_gen.rs"), src).unwrap();
}
