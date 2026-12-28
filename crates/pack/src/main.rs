//! Builds `game_data.pak`, the data the game loads, and makes and reads enemy cards.
//!
//!   cargo run -p last-harvest-pack [-- <out.pak>]                     the pack, `target/game_data.pak` by default
//!   cargo run -p last-harvest-pack -- card <sheet.png> <enemy.txt> <name.enemy.png> [detail]
//!   cargo run -p last-harvest-pack -- player <sheet.png> <player.txt> <name.player.png> [detail]
//!   cargo run -p last-harvest-pack -- prop <sheet.png> <prop.txt> <name.prop.png> [detail]
//!     detail: 0.5 (also without one), 1, 2 or 4: one, two, four or eight of the sheet's pixels make one game pixel
//!     across and down; a card's is at most 2
//!   cargo run -p last-harvest-pack -- show <a card, prop, map or pak>
//!   cargo run -p last-harvest-pack -- mod <folder> <name.pak>       a mod: the folder's files at their paths in it
//!   cargo run -p last-harvest-pack -- lay <base.pak> <folder> <out.pak>
//!     the base with the folder laid over it as the game lays a mod; refuses a file the game wouldn't read

use std::path::{Path, PathBuf};

use last_harvest_game::art;
use last_harvest_game::detail::Detail;
use last_harvest_pack::{
    ATLAS, EFFECTS, ENEMIES, FARM, FARMS, FONT, GROUND, MANIFEST, POWERUPS, PROPS_TABLE, Pak,
    SOUNDS, STRINGS, TUNING, card, manifest, mod_manifest, write,
};

/// Files by path or name, with their bytes.
type Files = Vec<(String, Vec<u8>)>;

/// The files in `dir` ending in one of `exts`, by name, or none when it doesn't exist.
fn listed(dir: &Path, exts: &[&str]) -> std::io::Result<Files> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        if exts.iter().any(|ext| name.ends_with(ext)) {
            files.push((name, std::fs::read(&path)?));
        }
    }
    Ok(files)
}

/// Every file in the base pack, by its path inside the pack, sorted so the same inputs give the same bytes.
fn files(root: &Path) -> Result<Files, Box<dyn std::error::Error>> {
    let mut files = vec![
        (MANIFEST.to_string(), manifest().into_bytes()),
        (ATLAS.to_string(), art::pixels().to_vec()),
        (
            FONT.to_string(),
            std::fs::read(root.join("assets").join(FONT))?,
        ),
        (
            POWERUPS.to_string(),
            std::fs::read(root.join("crates/game").join(POWERUPS))?,
        ),
        (
            ENEMIES.to_string(),
            std::fs::read(root.join("crates/game").join(ENEMIES))?,
        ),
        (
            PROPS_TABLE.to_string(),
            std::fs::read(root.join("crates/game").join(PROPS_TABLE))?,
        ),
        (
            TUNING.to_string(),
            std::fs::read(root.join("crates/game").join(TUNING))?,
        ),
        (
            EFFECTS.to_string(),
            std::fs::read(root.join("crates/game").join(EFFECTS))?,
        ),
        (
            GROUND.to_string(),
            std::fs::read(root.join("crates/game").join(GROUND))?,
        ),
        (
            FARM.to_string(),
            std::fs::read(root.join("crates/game").join(FARM))?,
        ),
        (
            STRINGS.to_string(),
            std::fs::read(root.join("crates/game").join(STRINGS))?,
        ),
    ];
    for (name, bytes) in listed(&root.join("assets/private/sounds"), &[".ogg", ".wav"])? {
        files.push((format!("{SOUNDS}{name}"), bytes));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn decode_sheet(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let file = std::fs::File::open(path).map_err(|e| fail(&e))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|e| fail(&e))?;
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| fail(&"the image is too big to decode"))?
    ];
    let info = reader.next_frame(&mut buf).map_err(|e| fail(&e))?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        other => return Err(fail(&format!("unexpected color type {other:?}"))),
    };
    Ok((info.width, info.height, rgba))
}

/// A card's or prop's frame size and detail, in words.
fn frames(made: &last_harvest_game::data::Card) -> String {
    let ([w, h], d) = (made.frame, made.detail);
    let size = [w, h].map(|v| f32::from(v as u16) / f32::from(d.texels));
    format!(
        "{w}x{h} frames at detail {}, {} by {} in the game",
        d.name(),
        size[0],
        size[1]
    )
}

fn make_prop(
    sheet: &Path,
    text: &Path,
    out: &Path,
    detail: Detail,
) -> Result<(), Box<dyn std::error::Error>> {
    let ext = last_harvest_pack::prop::EXTENSION;
    if !out.to_string_lossy().ends_with(ext) {
        return Err(format!(
            "{}: a prop's name ends in {ext}, so the game finds it",
            out.display()
        )
        .into());
    }
    let (w, h, rgba) = decode_sheet(sheet)?;
    let bytes =
        last_harvest_pack::prop::write_at(&std::fs::read_to_string(text)?, detail, w, h, &rgba)?;
    let name = out.display().to_string();
    let made = last_harvest_pack::prop::read(&name, &bytes)?;
    std::fs::write(out, bytes)?;
    println!("{name}: {}", frames(&made));
    Ok(())
}

fn make_card(
    kind: card::Kind,
    sheet: &Path,
    text: &Path,
    out: &Path,
    detail: Detail,
) -> Result<(), Box<dyn std::error::Error>> {
    if !out.to_string_lossy().ends_with(kind.extension()) {
        return Err(format!(
            "{}: a card's name ends in {}, so the game finds it",
            out.display(),
            kind.extension()
        )
        .into());
    }
    let (w, h, rgba) = decode_sheet(sheet)?;
    let text = std::fs::read_to_string(text)?;
    let nine = card::shape(kind, &text)?.nine;
    // A sheet both five and six frames tall reads as five; a dead row needs one six only divides.
    let rows = match h % 5 {
        _ if nine => 9,
        0 => 5,
        _ => 6,
    };
    let bytes = card::write_as(kind, &text, "", detail, w, h, rows, &rgba)?;
    let name = out.display().to_string();
    let made = card::read_as(kind, &name, &bytes)?;
    std::fs::write(out, bytes)?;
    println!("{name}: {}", frames(&made));
    Ok(())
}

/// Every file under `dir`, by its path from there with `/` between folders.
fn tree(dir: &Path, under: &str, out: &mut Files) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        if name.starts_with('.') {
            continue;
        }
        let at = format!("{under}{name}");
        if path.is_dir() {
            tree(&path, &format!("{at}/"), out)?;
        } else {
            out.push((at, std::fs::read(&path)?));
        }
    }
    Ok(())
}

/// A mod folder's files, checked as the game will read them, over `base`'s tables.
fn mod_files(dir: &Path, base: &Pak) -> Result<Files, Box<dyn std::error::Error>> {
    let mut files = Files::new();
    tree(dir, "", &mut files)?;
    if !files.iter().any(|(p, _)| p == MANIFEST) {
        let id = dir.file_name().and_then(|n| n.to_str()).unwrap_or("mod");
        files.push((MANIFEST.to_string(), mod_manifest(id).into_bytes()));
    }
    let pak = Pak::from_files(files.clone());
    pak.check_mod()?;
    let farms = pak.farms().into_iter().collect::<Result<Vec<_>, _>>()?;
    let own = files.iter().map(|(p, b)| (p.as_str(), b.as_slice()));
    let under = base.paths().into_iter().filter(|p| pak.get(p).is_none());
    load_props(own.chain(under.filter_map(|p| Some((p, base.get(p)?)))))?;
    let mut laid = Pak::empty();
    for file in last_harvest_game::ADDABLE {
        if let Some(table) = base.get(file) {
            laid.overlay(Pak::from_files(vec![(file.into(), table.to_vec())]))?;
        }
    }
    laid.overlay(Pak::from_files(files.clone()))?;
    install_tables(|name| laid.get(name), farms)?;
    let ground = laid.get(GROUND).and_then(|b| std::str::from_utf8(b).ok());
    if let Some(name) = ground.and_then(|t| {
        last_harvest_game::unloaded_ground_props(t)
            .into_iter()
            .next()
    }) {
        return Err(format!("{GROUND}: no prop called {name} in the pack").into());
    }
    for (path, bytes) in &files {
        if let Some(kind) = card::Kind::of(path) {
            card::read_as(kind, path, bytes)?;
        }
        if path.ends_with(last_harvest_pack::prop::EXTENSION) {
            last_harvest_pack::prop::read(path, bytes)?;
        }
        if let Some(file) = map_file(path) {
            last_harvest_game::check_map_on_any_farm(
                file,
                String::from_utf8(bytes.clone()).map_err(|_| format!("{path}: not text"))?,
            )?;
        }
    }
    if let Some(e) = Pak::from_files(files.clone())
        .sprites()
        .into_iter()
        .find_map(Result::err)
    {
        return Err(e.into());
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

/// Writes a pack, or nothing when the game wouldn't open it.
fn write_checked(out: &Path, files: &Files) -> Result<(), Box<dyn std::error::Error>> {
    write(std::fs::File::create(out)?, files)?;
    Pak::open(out).inspect_err(|_| _ = std::fs::remove_file(out))?;
    Ok(())
}

/// Packs a folder as a mod: its files at their paths, with its own manifest.toml or one named after the folder.
fn make_mod(dir: &Path, out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let files = mod_files(dir, &Pak::empty())?;
    write_checked(out, &files)?;
    println!("{}: {} files", out.display(), files.len());
    Ok(())
}

/// Writes `base` with a mod folder laid over it as one pack, keeping the base's manifest.
fn lay(base: &Path, dir: &Path, out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut pak = Pak::open(base).map_err(|e| format!("{}: {e}", base.display()))?;
    let files = mod_files(dir, &pak)?;
    let count = files.len();
    let top = Pak::from_files(files);
    let unread = top.unread();
    if !unread.is_empty() {
        return Err(format!("the game reads nothing from {}", unread.join(", ")).into());
    }
    pak.overlay(top)?;
    let laid: Files = pak
        .paths()
        .into_iter()
        .map(|p| (p.to_string(), pak.get(p).unwrap_or_default().to_vec()))
        .collect();
    write_checked(out, &laid)?;
    println!(
        "{}: {} files, {count} laid over {}",
        out.display(),
        laid.len(),
        base.display()
    );
    Ok(())
}

/// Installs a pack's own ground.txt, props.txt and farms, where it brings them, so its maps are checked against them
/// as the game will check them.
fn install_tables<'a>(
    get: impl Fn(&str) -> Option<&'a [u8]>,
    farms: Vec<last_harvest_game::data::FarmFile>,
) -> Result<(), String> {
    let table = |name: &str| get(name).and_then(|b| String::from_utf8(b.to_vec()).ok());
    for file in [GROUND, PROPS_TABLE] {
        if let Some(t) = table(file) {
            last_harvest_game::check_table(file, &t)?;
        }
    }
    last_harvest_game::data::install(last_harvest_game::data::Data {
        ground: table(GROUND),
        props_table: table(PROPS_TABLE),
        farms,
        ..Default::default()
    })
    .and_then(|notes| {
        notes
            .into_iter()
            .find(|n| n.starts_with(FARMS))
            .map_or(Ok(()), Err)
    })
}

/// Reads the props among `files` and loads them so maps that place them can be checked.
fn load_props<'a>(files: impl Iterator<Item = (&'a str, &'a [u8])>) -> Result<(), String> {
    let props = files
        .filter(|(p, _)| p.ends_with(last_harvest_pack::prop::EXTENSION))
        .map(|(p, b)| last_harvest_pack::prop::read(p, b))
        .collect::<Result<Vec<_>, _>>()?;
    match last_harvest_game::load_props_for_checks(&props)
        .into_iter()
        .next()
    {
        Some(problem) => Err(problem),
        None => Ok(()),
    }
}

/// Lists a pack's files and whether the game would take it as a mod, reading each card in it.
fn show_pak(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let pak = Pak::open(path)?;
    if let Err(e) = load_props(
        pak.paths()
            .into_iter()
            .map(|p| (p, pak.get(p).unwrap_or_default())),
    ) {
        println!("A prop won't load, so maps that place it won't either: {e}\n");
    }
    let farms = pak
        .farms()
        .into_iter()
        .filter_map(|f| f.map_err(|e| println!("{e}\n")).ok())
        .collect();
    let mut laid = Pak::empty();
    let sections = pak
        .paths()
        .into_iter()
        .filter_map(|p| Some((p.to_string(), pak.get(p)?.to_vec())));
    if let Err(e) = laid.overlay(Pak::from_files(sections.collect())) {
        println!("{e}\n");
    }
    if let Err(e) = install_tables(|name| laid.get(name), farms) {
        println!(
            "Its ground, props table or a farm won't read, so its maps are checked against the game's: {e}\n"
        );
    }
    for file in pak.paths() {
        let size = pak.get(file).map_or(0, <[u8]>::len);
        let bytes = pak.get(file).unwrap_or_default();
        let note = match (card::Kind::of(file), map_file(file)) {
            (Some(kind), _) => card::read_as(kind, file, bytes).map_or_else(
                |e| format!("  not a card: {e}"),
                |c| format!("  {}x{} frames", c.frame[0], c.frame[1]),
            ),
            (_, Some(name)) => map_note(name, bytes),
            _ if file.ends_with(last_harvest_pack::prop::EXTENSION) => {
                last_harvest_pack::prop::read(file, bytes).map_or_else(
                    |e| format!("  not a prop: {e}"),
                    |p| format!("  prop: {}x{} frames", p.frame[0], p.frame[1]),
                )
            }
            _ => String::new(),
        };
        println!("{size:>9}  {file}{note}");
    }
    for e in pak.sprites().into_iter().filter_map(Result::err) {
        println!("\nThe game leaves out a sprite change: {e}");
    }
    match pak.check_mod() {
        Ok(()) => println!("\nThe game takes it as a mod."),
        Err(e) => println!("\nThe game leaves it out as a mod: {e}"),
    }
    Ok(())
}

/// A map's file name, for a path in a pack's `maps/` or a map file anywhere.
fn map_file(path: &str) -> Option<&str> {
    let name = path.strip_prefix(last_harvest_pack::MAPS).unwrap_or(path);
    let name = name.rsplit('/').next().unwrap_or(name);
    name.ends_with(last_harvest_game::MAP_EXTENSION)
        .then_some(name)
}

fn map_note(name: &str, bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes)
        .map_err(|_| "not text".to_string())
        .and_then(|t| last_harvest_game::check_map_on_any_farm(name, t.to_string()))
    {
        Ok(m) => format!("  map: {}", m.name),
        Err(e) => format!("  not a map: {e}"),
    }
}

fn show(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if path.extension().is_some_and(|e| e == "pak") {
        return show_pak(path);
    }
    let shown = path.to_string_lossy();
    if shown.ends_with(last_harvest_pack::prop::EXTENSION) {
        let p = last_harvest_pack::prop::read(&shown, &std::fs::read(path)?)?;
        println!("{}\n{}", frames(&p), p.text.trim_end());
        return Ok(());
    }
    if let Some(name) = map_file(&shown) {
        println!("{}", map_note(name, &std::fs::read(path)?).trim_start());
        return Ok(());
    }
    let kind = card::Kind::of(&path.to_string_lossy()).unwrap_or(card::Kind::Enemy);
    let card = card::read_as(kind, &path.display().to_string(), &std::fs::read(path)?)?;
    println!("{}\n{}", frames(&card), card.text.trim_end());
    match kind {
        card::Kind::Enemy => {
            let f = last_harvest_game::card_fields(&card.text)?;
            println!(
                "\nAbout: {}",
                if f.about.base().is_empty() {
                    "none"
                } else {
                    f.about.base()
                }
            );
            show_mix(&card.text)?
        }
        card::Kind::Player => {
            let f = last_harvest_game::player_fields(&card.text)?;
            println!(
                "\nAbout: {}",
                if f.about.base().is_empty() {
                    "none"
                } else {
                    f.about.base()
                }
            );
            println!("\nStarts with:");
            for (d, start) in last_harvest_game::Tier::ALL.into_iter().zip(&f.start) {
                let weapons = start
                    .clone()
                    .unwrap_or_else(|| last_harvest_game::default_start(d));
                let how = if start.is_some() {
                    ""
                } else {
                    " (the game's own)"
                };
                println!(
                    "  {:<7}{}{how}",
                    d.name(),
                    if weapons.is_empty() {
                        "nothing".to_string()
                    } else {
                        weapons.join(", ")
                    }
                );
            }
            println!(
                "\nWears a ready grenade:\n{}",
                if card.worn.is_empty() {
                    "  on the right hip".to_string()
                } else {
                    card.worn.lines().map(|l| format!("  {l}\n")).collect()
                }
                .trim_end()
            );
        }
    }
    Ok(())
}

/// Prints how a night's spawns split between the game's kinds and this card's, a few times through the night.
fn show_mix(text: &str) -> Result<(), Box<dyn std::error::Error>> {
    let minutes = [0.5, 2.5, 5.0, 9.5];
    let mix = last_harvest_game::spawn_mix(&[text], &minutes)?;
    println!(
        "\nSpawn mix{}:",
        if mix.replaced.is_empty() {
            String::new()
        } else {
            format!(", replacing the game's {}", mix.replaced.join(", "))
        }
    );
    print!("  {:<14}", "");
    minutes
        .iter()
        .for_each(|m| print!("{:>8}", format!("{m} min")));
    println!();
    for (k, (_, name)) in mix.kinds.iter().enumerate() {
        print!("  {:<14}", name.chars().take(14).collect::<String>());
        mix.shares
            .iter()
            .for_each(|s| print!("{:>7.0}%", s[k] * 100.0));
        let never = mix.shares.iter().all(|s| s[k] <= 0.0);
        println!("{}", if never { "   never spawns" } else { "" });
    }
    Ok(())
}

/// The usage lines from this file's own doc.
fn usage() -> String {
    include_str!("main.rs")
        .lines()
        .map_while(|l| l.strip_prefix("//!"))
        .map(|l| l.strip_prefix(' ').unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A command line that isn't one of the usage lines.
#[derive(Debug)]
struct Usage(String);

impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Usage {}

fn main() -> std::process::ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let words: Vec<&str> = args.iter().map(|a| a.to_str().unwrap_or("")).collect();
    if words.iter().any(|w| matches!(*w, "-h" | "--help")) {
        println!("{}", usage());
        return std::process::ExitCode::SUCCESS;
    }
    match run(&args, &words) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) if e.is::<Usage>() => {
            eprintln!("{e}\n\n{}", usage());
            std::process::ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run(args: &[PathBuf], words: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(flag) = words.iter().find(|w| w.starts_with('-')) {
        return Err(Usage(format!("{flag} isn't an option")).into());
    }
    match words {
        [kind @ ("card" | "player" | "prop"), _, _, _, rest @ ..] if rest.len() <= 1 => {
            let detail = match rest.first() {
                None => Detail::HALF,
                Some(d) => Detail::parse(d).map_err(Usage)?,
            };
            return match *kind {
                "prop" => make_prop(&args[1], &args[2], &args[3], detail),
                "card" => make_card(card::Kind::Enemy, &args[1], &args[2], &args[3], detail),
                _ => make_card(card::Kind::Player, &args[1], &args[2], &args[3], detail),
            };
        }
        ["show", _] => return show(&args[1]),
        ["mod", _, _] => return make_mod(&args[1], &args[2]),
        ["lay", _, _, _] => return lay(&args[1], &args[2], &args[3]),
        [
            word @ ("card" | "player" | "prop" | "show" | "mod" | "lay"),
            ..,
        ] => {
            let paths = match *word {
                "show" => "one path",
                "mod" => "a folder and a .pak",
                "lay" => "a base .pak, a folder and the .pak to write",
                _ => "a sheet, its text and the file to write",
            };
            return Err(Usage(format!("{word} takes {paths}")).into());
        }
        [] => {}
        [out] if out.ends_with(".pak") || out.contains(['/', std::path::MAIN_SEPARATOR]) => {}
        [word] => {
            return Err(Usage(format!(
                "{word} isn't a command; to write the pack somewhere else, name a .pak file"
            ))
            .into());
        }
        _ => return Err(Usage("too many paths".into()).into()),
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let out = args
        .first()
        .cloned()
        .unwrap_or_else(|| root.join("target/game_data.pak"));
    let files = files(root)?;
    if let Some(dir) = Path::new(&out)
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
    {
        std::fs::create_dir_all(dir)?;
    }
    write(std::fs::File::create(&out)?, &files)?;
    let size = std::fs::metadata(&out)?.len();
    println!(
        "{}: {} files, {:.1} MB",
        out.display(),
        files.len(),
        size as f64 / 1e6
    );
    Ok(())
}
