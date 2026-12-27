//! Packs the private art's sprites, or the placeholders art.txt gives for those it lacks, into one RGBA texture and
//! generates `art_gen.rs` with a constant per sprite.

use std::collections::HashMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

#[allow(dead_code)]
#[path = "src/paint.rs"]
mod paint;

#[allow(dead_code)]
#[path = "src/alpha.rs"]
mod alpha;
#[path = "src/back.rs"]
mod back;
#[path = "src/blocks.rs"]
mod blocks;
#[allow(dead_code)]
#[path = "src/detail.rs"]
mod detail;
#[path = "src/stand.rs"]
mod stand;
#[allow(dead_code)]
#[path = "src/style.rs"]
mod style;

use detail::Detail;

const ATLAS_W: u32 = 1024;
const PAD: u32 = 1;
/// Free rows kept below the packed sprites for enemy cards, which the game draws in at startup.
const CARD_ROWS: u32 = 1360;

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

/// The edge of every placeholder shape, and the mark that tells its frames apart.
const EDGE: &str = "0D0A10";
const MARK: &str = "FBF6E6";

/// Frame `k` of a placeholder: a plain shape in one color.
fn shape(kind: &str, color: &str, [w, h]: [u32; 2], k: u32) -> Option<Image> {
    let (fw, fh) = (w as f32, h as f32);
    let inside = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            return false;
        }
        // From -1 to 1 across and 0 to 1 down.
        let (u, v) = (((x as f32 + 0.5) / fw * 2.0 - 1.0), (y as f32 + 0.5) / fh);
        match kind {
            "tile" | "block" => true,
            "disc" => u * u + (v * 2.0 - 1.0) * (v * 2.0 - 1.0) <= 1.0,
            "post" => u.abs() < 0.4,
            "left" => (-0.85..-0.5).contains(&u),
            "right" => (0.5..0.85).contains(&u),
            "cross" => u.abs() < 0.3 || (v * 2.0 - 1.0).abs() < 0.3,
            "wedge" => u.abs() <= v,
            _ if v < 0.4 => u.abs() < 0.45,
            _ if v < 0.8 => u.abs() < if kind == "side" { 0.4 } else { 0.7 },
            _ => (0.1..0.5).contains(&u.abs()) && (k % 2 == u32::from(u > 0.0) || v < 0.9),
        }
    };
    let eye = |x: u32, y: u32| {
        let at = |u: f32| x == (fw * u) as u32 && y == h / 5;
        match kind {
            "front" => at(0.38) || at(0.6),
            "side" => at(0.62),
            _ => false,
        }
    };
    let mark = match kind {
        "tile" | "block" | "disc" | "post" | "cross" | "wedge" => {
            (w / 2 + k % 4 - 1, h / 2 + k / 4 % 4 - 1)
        }
        "left" | "right" | "front" | "side" | "back" => (u32::MAX, 0),
        _ => return None,
    };
    let [fill, edge, light] = [color, EDGE, MARK].map(paint::hex);
    let (fill, edge, light) = (fill?, edge?, light?);
    let mut img = Image::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (i, j) = (x as i32, y as i32);
            if !inside(i, j) {
                continue;
            }
            let rim = kind != "tile"
                && w.min(h) > 4
                && [(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)]
                    .iter()
                    .any(|&(a, b)| !inside(a, b));
            let c = if eye(x, y) || rim || (kind == "tile" && (x, y) == mark) {
                edge
            } else if (x, y) == mark {
                light
            } else {
                fill
            };
            let at = ((y * w + x) * 4) as usize;
            img.rgba[at..at + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    Some(img)
}

/// The frames of one placeholder, as art.txt describes them, and their detail.
fn placeholder(dir: &Path, palette: &str, frame: &str, line: usize) -> Vec<(Image, Detail)> {
    let words: Vec<&str> = frame.split_whitespace().collect();
    let num = |s: &str| {
        s.parse::<u32>()
            .unwrap_or_else(|_| panic!("art.txt:{line}: bad number {s:?}"))
    };
    let count = |word: Option<&&str>| {
        let n = word.map_or(1, |n| {
            num(n
                .strip_prefix('x')
                .unwrap_or_else(|| panic!("art.txt:{line}: bad frame count {n:?}")))
        });
        assert!(n > 0, "art.txt:{line}: at least x1 frames, not x0");
        n
    };
    match words[..] {
        ["png", file, ..] if words.len() <= 3 => {
            let frames = count(words.get(2));
            let path = dir.join(file);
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
                    (out, Detail::HALF)
                })
                .collect()
        }
        [kind @ ("solid" | "blank"), w, h] => {
            let mut img = Image::new(num(w), num(h));
            if kind == "solid" {
                img.rgba.fill(255);
            }
            vec![(img, Detail::HALF)]
        }
        [kind, color, w, h, ..] if words.len() <= 5 => {
            assert!(
                palette.lines().any(|l| l == color),
                "art.txt:{line}: palette.txt has no {color:?}"
            );
            let detail = Detail::PLAIN;
            let size = [num(w), num(h)].map(|v| v * u32::from(detail.texels));
            (0..count(words.get(4)))
                .map(|k| {
                    let img = shape(kind, color, size, k)
                        .unwrap_or_else(|| panic!("art.txt:{line}: no shape called {kind:?}"));
                    (img, detail)
                })
                .collect()
        }
        _ => panic!("art.txt:{line}: bad placeholder {frame:?}"),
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
/// A turned sprite's east view is its folder's, else `side`. The folder's views are at `detail`.
fn stand_for(
    how: &str,
    dir: &Path,
    intern: &mut impl FnMut(Image, Detail) -> usize,
    line: usize,
    side: Option<&(Image, Detail)>,
    (coat, detail): (&dyn Fn(Image) -> Image, Detail),
) -> String {
    if let Some(depth) = stand::turned(how) {
        let east = decode(&dir.join("east.png"))
            .ok()
            .map(|east| (east, detail))
            .or_else(|| side.cloned());
        return match east {
            Some((east, detail)) => format!(
                "Stand::Turned {{ east: Art({}), depth: {depth:?} }}",
                intern(coat(east), detail)
            ),
            None => {
                println!(
                    "cargo:warning={} is turned but has no east.png to stand up; it stands as a prop",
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
                        format!("Some(Art({}))", intern(coat(s), detail))
                    })
            };
            let [footprint, roof, north, west] =
                ["footprint.png", "roof.png", "north.png", "west.png"].map(&mut optional);
            let (south, east) = (intern(coat(south), detail), intern(coat(east), detail));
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

/// Whether maps lay a sprite as a prop: a fence piece, or one `props.txt` lists.
fn is_prop(name: &str, props: &str) -> bool {
    name.starts_with("RAIL_")
        || name.starts_with("PICKET_")
        || props
            .lines()
            .any(|l| l.trim().strip_prefix('[') == Some(&format!("{name}]")))
}

/// What a prop's frame blocks with no walk-through rows, a line of its size in tiles and each tile's box, as
/// `Map::prop_as` lays it.
fn blocked(how: &str, img: &Image, detail: Detail, dir: &Path) -> String {
    fn outlined<T>(img: &Image, d: Detail, f: impl FnOnce(&blocks::Outline) -> T) -> T {
        let n = u32::from(d.block());
        let solid = |x: usize, y: usize| {
            let (x, y) = (x as u32 * n, y as u32 * n);
            (y..(y + n).min(img.h)).any(|y| {
                (x..(x + n).min(img.w)).any(|x| img.rgba[((y * img.w + x) * 4 + 3) as usize] > 0)
            })
        };
        f(&blocks::Outline {
            solid: &solid,
            size: [img.w.div_ceil(n) as usize, img.h.div_ceil(n) as usize],
            grid: d.grid,
        })
    }
    let [w, h] = [img.w, img.h].map(|v| v as f32 / f32::from(detail.texels));
    let (tw, th) = (blocks::tiles(w), blocks::tiles(h));
    let [x0, y0, x1, y1] = outlined(img, detail, |o| o.bounds());
    let carved = how == "carve"
        && ["south.png", "east.png"]
            .iter()
            .all(|f| decode(&dir.join(f)).is_ok());
    let above = ["carve", "slab", "turned"].contains(&how.split(' ').next().unwrap());
    let footprint = carved
        .then(|| decode(&dir.join("footprint.png")).ok())
        .flatten();
    let mut area = [x0, y0.min(y1 - 1.0), x1, y1];
    if !above {
        let size = || {
            how.split(' ')
                .nth(1)
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(0.0)
        };
        let grid = f32::from(detail.grid);
        let depth = match how.split(' ').next().unwrap() {
            "prop" => size(),
            "fold" => {
                let least = 1.0 / grid;
                (size().clamp(least, (h - least).max(least)) * grid).floor() / grid
            }
            "" if tw * th >= 4 => (y1 - area[1]).max(8.0),
            _ if tw * th >= 4 => (th as f32 * blocks::TILE).max(8.0),
            _ => 3.0,
        };
        area = [x0, (h - depth.max(1.0)).max(y0), x1, h];
    }
    let from = |v: f32| (v / blocks::TILE) as usize;
    let mut line = format!("{tw}x{th}");
    for y in from(area[1])..blocks::tiles(area[3]) {
        for x in from(area[0])..blocks::tiles(area[2]) {
            let at = [x, y].map(|v| v as f32 * blocks::TILE);
            let b = if above {
                outlined(footprint.as_ref().unwrap_or(img), detail, |o| o.fill(at))
            } else {
                Some(blocks::clip(area, x, y, detail.grid)).filter(|b| b[2] > b[0] && b[3] > b[1])
            };
            if let Some(b) = b {
                write!(line, " {x},{y}:{b:?}").unwrap();
            }
        }
    }
    line
}

/// What the generated code lists for each sprite.
#[derive(Default)]
struct Listed {
    /// Each sprite's name and its frames, as indices into the deduplicated image list.
    entries: Vec<(String, Vec<usize>)>,
    /// How a sprite stands in each coat, when the catalog or the editor says.
    stands: Vec<(String, Vec<String>)>,
    /// The sprites with more than one coat, and how many.
    coats: Vec<(String, usize)>,
    /// A figure's top strip from the editor, in each coat.
    tops: Vec<(String, Vec<usize>)>,
    /// Each frame with its copy for the 3D view, where the editor clears colors in 3D.
    solids: Vec<(usize, usize)>,
    /// Each frame with what it shows from behind, where its folder has a `back<n>.png` for it.
    backs: Vec<(usize, usize)>,
    /// Each frame with where it wears a ready grenade, from its folder's `grenade.txt`, as one frame's spec.
    worn: Vec<(usize, String)>,
    /// Each see-through frame with its alpha as a byte, from its folder's `alpha.txt`.
    alpha: Vec<(usize, u8)>,
    /// Each frame's style in the 3D view, from its folder's `depth.txt` and `outline.txt`.
    style: Vec<(usize, style::Style)>,
}

/// Lists a sprite's frames, each once per coat of its paint, with how each coat stands, its top strip and its
/// copies for the 3D view. Its folder is named for it. `side` stands in for a turned sprite's missing east view.
fn list(
    out: &mut Listed,
    drawn: &[(Image, Detail)],
    how: &str,
    dir: &Path,
    line: usize,
    side: Option<&(Image, Detail)>,
    intern: &mut impl FnMut(Image, Detail) -> usize,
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
    if coats > 1 {
        out.coats.push((name.to_string(), coats));
    }
    let detail = detail_of(dir);
    if !how.is_empty() {
        out.stands.push((
            name.to_string(),
            (0..coats)
                .map(|k| stand_for(how, dir, intern, line, side, (&coat(k), detail)))
                .collect(),
        ));
    }
    if let Ok(top) = decode(&dir.join("top.png")) {
        out.tops.push((
            name.to_string(),
            (0..coats)
                .map(|k| intern(coat(k)(top.clone()), detail))
                .collect(),
        ));
    }
    let ids: Vec<usize> = (0..coats)
        .flat_map(|k| drawn.iter().map(move |f| (k, f)))
        .map(|(k, (f, d))| intern(coat(k)(f.clone()), *d))
        .collect();
    let clear = clear_colors(dir);
    let backs = backs(dir, drawn);
    if !clear.is_empty() || backs.iter().any(Option::is_some) {
        for (i, &id) in ids.iter().enumerate() {
            let (mut copy, detail) = drawn[i % drawn.len()].clone();
            for px in copy
                .rgba
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .filter(|p| p[3] > 0 && clear.contains(&[p[0], p[1], p[2]]))
            {
                px.fill(0);
            }
            if let Some(back) = &backs[i % drawn.len()] {
                let seen = Image {
                    rgba: back::seen(&copy.rgba, &back.rgba, copy.w as usize),
                    ..copy
                };
                let seen = intern(coat(i / drawn.len())(seen), detail);
                out.backs.push((id, seen));
            }
            if !clear.is_empty() {
                let solid = intern(coat(i / drawn.len())(copy), detail);
                out.solids.push((id, solid));
            }
        }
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
    out.entries.push((name.to_string(), ids));
}

/// A sprite folder's detail, `Detail::PLAIN` when it doesn't say.
fn detail_of(dir: &Path) -> Detail {
    std::fs::read_to_string(dir.join(detail::FILE)).map_or(Detail::PLAIN, |text| {
        Detail::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
    })
}

/// The frames saved for a sprite as `0.png`, `1.png` and so on, with its detail, or none.
fn saved(dir: &Path) -> Vec<(Image, Detail)> {
    let mut frames = Vec::new();
    loop {
        let path = dir.join(format!("{}.png", frames.len()));
        if !path.exists() {
            return frames;
        }
        let img = decode(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        frames.push((img, detail_of(dir)));
    }
}

/// Each drawn frame's `back<n>.png`, if its folder has one.
fn backs(dir: &Path, drawn: &[(Image, Detail)]) -> Vec<Option<Image>> {
    let back = |(i, (frame, _)): (usize, &(Image, Detail))| {
        let path = dir.join(format!("back{i}.png"));
        if !path.exists() {
            return None;
        }
        let img = decode(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(
            (img.w, img.h) == (frame.w, frame.h),
            "{}: a back is the size of its frame",
            path.display()
        );
        Some(img)
    };
    drawn.iter().enumerate().map(back).collect()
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
    let palette_file = manifest.join("palette.txt");
    println!("cargo:rerun-if-changed={}", catalog.display());
    println!("cargo:rerun-if-changed={}", palette_file.display());
    let sprites = manifest.join("../../assets/private/sprites");
    println!(
        "cargo:rerun-if-changed={}",
        manifest.join("../../assets/private").display()
    );
    if !sprites.is_dir() {
        println!(
            "cargo:warning=no private art in assets/private: every sprite is a plain placeholder"
        );
    }
    let palette = std::fs::read_to_string(&palette_file).unwrap();

    let mut listed = Listed::default();
    let mut images: Vec<Image> = Vec::new();
    let mut details: Vec<Detail> = Vec::new();
    let mut seen: HashMap<(Vec<u8>, Detail), usize> = HashMap::new();
    let mut intern = |img: Image, detail: Detail| {
        let mut key = img.rgba.clone();
        key.extend(img.w.to_le_bytes());
        *seen.entry((key, detail)).or_insert_with(|| {
            images.push(img);
            details.push(detail);
            images.len() - 1
        })
    };
    let props_file = manifest.join("props.txt");
    println!("cargo:rerun-if-changed={}", props_file.display());
    let props = std::fs::read_to_string(&props_file).unwrap();
    let mut stands_in_way: Vec<String> = Vec::new();
    let text = std::fs::read_to_string(&catalog).unwrap();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap().trim();
        let Some((name, rest)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let (rest, how) = rest.split_once('@').unwrap_or((rest, ""));
        let how = std::fs::read_to_string(sprites.join(name).join("stand.txt"))
            .unwrap_or_else(|_| how.to_string());
        let drawn = saved(&sprites.join(name));
        let mut side = None;
        let frames: Vec<(Image, Detail)> = if drawn.is_empty() {
            let of = |spec: &str| placeholder(&manifest, &palette, spec.trim(), i + 1);
            let frames: Vec<(Image, Detail)> = rest.split(';').flat_map(of).collect();
            if stand::turned(how.trim()).is_some() {
                let words: Vec<&str> = rest.split_whitespace().collect();
                side = match words[..] {
                    [_, color, w, h, ..] => of(&format!("block {color} {w} {h}")).pop(),
                    _ => frames.first().cloned(),
                };
            }
            frames
        } else {
            drawn
        };
        if is_prop(name, &props) {
            let dir = sprites.join(name);
            for _ in 0..paint_of(&dir).copies() {
                stands_in_way.extend(
                    frames
                        .iter()
                        .map(|(img, d)| format!("{name} {}\n", blocked(how.trim(), img, *d, &dir))),
                );
            }
        }
        list(
            &mut listed,
            &frames,
            how.trim(),
            &sprites.join(name),
            i + 1,
            side.as_ref(),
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
                None,
                &mut intern,
            );
        }
    }

    // Shelf packing, tallest first, beside the editor's scratch space until the shelves are below it.
    let scratch = listed.entries.iter().find(|(name, _)| name == "SCRATCH");
    let scratch = scratch.map(|(_, ids)| ids[0]);
    let mut order: Vec<usize> = (0..images.len()).filter(|i| Some(*i) != scratch).collect();
    order.sort_by_key(|&i| std::cmp::Reverse((images[i].h, images[i].w)));
    let mut rects = vec![[0u32; 4]; images.len()];
    let (mut beside, mut below) = (ATLAS_W, 0);
    if let Some(i) = scratch {
        let img = &images[i];
        beside = ATLAS_W - PAD - img.w;
        below = PAD + img.h + PAD;
        rects[i] = [beside, PAD, img.w, img.h];
    }
    let (mut x, mut y, mut shelf) = (PAD, PAD, 0);
    for &i in &order {
        let img = &images[i];
        let right = |y: u32| if y < below { beside } else { ATLAS_W };
        assert!(img.w + 2 * PAD <= ATLAS_W, "sprite wider than the atlas");
        if x + img.w + PAD > right(y) {
            (x, y, shelf) = (PAD, y + shelf + PAD, 0);
        }
        if x + img.w + PAD > right(y) {
            y = below;
        }
        rects[i] = [x, y, img.w, img.h];
        x += img.w + PAD;
        shelf = shelf.max(img.h);
    }
    let packed = below.max(y + shelf + PAD);
    let atlas_h = (packed + CARD_ROWS).next_power_of_two();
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
    stands_in_way.sort();
    let hash = fnv1a(stands_in_way.concat().bytes());
    writeln!(src, "/// Fingerprint of the tiles and boxes the game's own props block.\npub(crate) const BLOCKS_HASH: u64 = {hash:#018x};").unwrap();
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
    writeln!(
        src,
        "pub(crate) static COATS: &[(&str, usize)] = &{:?};",
        listed.coats
    )
    .unwrap();
    for (table, pairs) in [("SOLIDS", &listed.solids), ("BACKS", &listed.backs)] {
        let mut of = vec!["None".to_string(); images.len()];
        for &(id, art) in pairs {
            of[id] = format!("Some(Art({art}))");
        }
        writeln!(
            src,
            "pub(crate) static {table}: [Option<Art>; {}] = [{}];",
            of.len(),
            of.join(", ")
        )
        .unwrap();
    }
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
    let details: Vec<String> = details
        .iter()
        .map(|d| format!("Detail {{ texels: {}, grid: {} }}", d.texels, d.grid))
        .collect();
    writeln!(
        src,
        "pub(crate) static DETAIL: [Detail; {}] = [{}];",
        details.len(),
        details.join(", ")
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
    writeln!(src, "/// Every catalog entry with its frames, for the art gallery.\npub static ALL: &[(&str, &[Art])] = &[{}];", names.join(", ")).unwrap();
    std::fs::write(out.join("art_gen.rs"), src).unwrap();
}
