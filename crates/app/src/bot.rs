//! Scripted co-op teammates that play online over the real path: each bot is a whole headless game that joins a
//! room through the relay like any player, or hosts one, and plays its seat with `Teammate`'s rules.

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use last_harvest::online::Online;
use last_harvest::{VERSION, pak};
use last_harvest_game::online::NetSim;
use last_harvest_game::teammate::{Rule, SeatReport, Teammate};
use last_harvest_game::{Buttons, Difficulty, Game, Input};

const USAGE: &str = "\
usage: last-harvest-bot --join CODE [options]
       last-harvest-bot --host [CODE] [options]

Plays an online night headless as a scripted co-op teammate: it keeps near the others, fights what is on them,
leaves a health drop to a teammate who needs it more, takes its level-up cards and heads home with the others at
dawn. Each bot is a real client: it joins through the relay, or the host's own relay on this network, like a player.

  --join CODE         join room CODE
  --host [CODE]       host room CODE (a random one if left out), a bot playing the host's seat; the night starts
                      once --wait clients have joined and every one is ready
  --relay R           the relay, as Online > Relay takes it (wss://lh-relay.vps.pocketsquirrel.com); for a room
                      hosted on this network, the host's address and port, such as 192.168.1.5:12525
  --lan               with --host, host on this machine's own relay, as Host on this network does
  --bots N            with --join, N bots, each its own process on its own seed; with --host, also start N bots
                      that join it (0)
  --wait N            with --host, clients to wait for (--bots, or 1)
  --seed S            the bot's seed; bot i of --bots plays S+i (1)
  --card ID           the player card to join with
  --difficulty D      with --host, a difficulty by id (the saved one)
  --net SPEC          a joining bot plays over a simulated bad link at its end: loss=0.1,lat=80,jitter=20 (ms),
                      any left out
  --drop-at S         a joining bot drops its connection S seconds into the night, with no word to the room
  --rejoin-after S    with --drop-at, it joins the room again S seconds later; 0 stays gone (5)
  --secs S            leave S seconds into the night (stay to the end)
  --json FILE         write the night's report as JSON; bot i of --bots writes FILE-i
  --name NAME         what this bot's lines start with (host, or bot; bot i of --bots is boti)
";

const DT: f32 = 1.0 / 60.0;
/// Seconds the host's bot keeps the end screen up, so every client reads the night's numbers before the room shuts.
const END_LINGER: f32 = 5.0;
const REPORT_EVERY: f32 = 30.0;
const LOBBY_WAIT: f32 = 120.0;

#[derive(Clone, Debug)]
enum Mode {
    Host(Option<String>),
    Join(String),
}

#[derive(Clone, Debug)]
struct Opts {
    mode: Mode,
    relay: Option<String>,
    lan: bool,
    bots: usize,
    wait: Option<usize>,
    seed: u64,
    card: Option<String>,
    /// `--difficulty` as given, read once the data is loaded.
    difficulty: Option<String>,
    level: Option<Difficulty>,
    net: Option<NetSim>,
    drop_at: Option<f32>,
    rejoin_after: f32,
    secs: Option<f32>,
    json: Option<String>,
    name: Option<String>,
    /// Every option as given, for the bots this one starts.
    args: Vec<String>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        None | Some("--help" | "-h") => return print!("{USAGE}"),
        Some("--version") => return println!("{VERSION}"),
        _ => parse(&args).and_then(run),
    };
    if let Err(e) = result {
        eprintln!("last-harvest-bot: {e}");
        std::process::exit(2);
    }
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        mode: Mode::Host(None),
        relay: None,
        lan: false,
        bots: 0,
        wait: None,
        seed: 1,
        card: None,
        difficulty: None,
        level: None,
        net: None,
        drop_at: None,
        rejoin_after: 5.0,
        secs: None,
        json: None,
        name: None,
        args: args.to_vec(),
    };
    let mut mode = None;
    let mut it = args.iter().peekable();
    while let Some(arg) = it.next() {
        if arg == "--host" {
            mode = Some(Mode::Host(it.next_if(|v| !v.starts_with("--")).cloned()));
            continue;
        }
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        fn num<T: std::str::FromStr>(arg: &str, v: String) -> Result<T, String> {
            v.parse().map_err(|_| format!("{arg}: {v} is not a number"))
        }
        match arg.as_str() {
            "--join" => mode = Some(Mode::Join(value()?)),
            "--relay" => o.relay = Some(value()?),
            "--lan" => o.lan = true,
            "--bots" => o.bots = num(arg, value()?)?,
            "--wait" => o.wait = Some(num(arg, value()?)?),
            "--seed" => o.seed = num(arg, value()?)?,
            "--card" => o.card = Some(value()?),
            "--difficulty" => o.difficulty = Some(value()?),
            "--net" => o.net = Some(NetSim::parse(&value()?).map_err(|e| format!("--net: {e}"))?),
            "--drop-at" => o.drop_at = Some(num(arg, value()?)?),
            "--rejoin-after" => o.rejoin_after = num(arg, value()?)?,
            "--secs" => o.secs = Some(num(arg, value()?)?),
            "--json" => o.json = Some(value()?),
            "--name" => o.name = Some(value()?),
            s => return Err(format!("unknown option {s}\n\n{USAGE}")),
        }
    }
    o.mode = mode.ok_or_else(|| format!("give --join CODE or --host\n\n{USAGE}"))?;
    if o.lan && matches!(o.mode, Mode::Join(_)) {
        return Err(
            "--lan hosts on this machine's relay; to join one, give --relay ADDRESS:12525".into(),
        );
    }
    Ok(o)
}

fn difficulty(key: &str) -> Result<Difficulty, String> {
    Difficulty::from_key(key).ok_or_else(|| {
        let all: Vec<&str> = Difficulty::all().map(Difficulty::key).collect();
        format!(
            "--difficulty: no difficulty {key}; there are {}",
            all.join(", ")
        )
    })
}

fn run(mut o: Opts) -> Result<(), String> {
    pak::load()?;
    o.level = o.difficulty.as_deref().map(difficulty).transpose()?;
    let looks = last_harvest_game::player_looks();
    if let Some(card) = &o.card
        && !looks.iter().any(|l| &l.id == card)
    {
        let ids: Vec<&str> = looks.iter().map(|l| l.id.as_str()).collect();
        return Err(format!(
            "--card: no card {card}; there are {}",
            ids.join(", ")
        ));
    }
    let new = last_harvest_game::Progress::default();
    if let Some(l) = looks.iter().find(|l| Some(&l.id) == o.card.as_ref())
        && !l.unlock.met(&new)
        && std::env::var_os("LAST_HARVEST_UNLOCK_ALL").is_none()
    {
        return Err(format!(
            "--card: {} is locked in a new save; LAST_HARVEST_UNLOCK_ALL=1 opens it",
            l.id
        ));
    }
    let night = match o.mode.clone() {
        Mode::Join(code) if o.bots > 1 => {
            let mut kids = (0..o.bots)
                .map(|i| spawn(&o, &code, o.relay.as_deref(), i))
                .collect::<Result<Vec<_>, _>>()?;
            return wait_all(&mut kids);
        }
        Mode::Join(code) => play(&o, Seat::Join(code))?,
        Mode::Host(code) => play(&o, Seat::Host(code))?,
    };
    finish(&o, &night)
}

/// Starts bot `i` of `--bots` joining room `code`, as its own process.
fn spawn(o: &Opts, code: &str, relay: Option<&str>, i: usize) -> Result<Child, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut args = vec!["--join".to_string(), code.to_string()];
    let mut given = o.args.iter().peekable();
    while let Some(a) = given.next() {
        match a.as_str() {
            "--join" | "--bots" | "--seed" | "--wait" | "--difficulty" | "--relay" | "--json"
            | "--name" => {
                given.next();
            }
            "--host" => {
                given.next_if(|v| !v.starts_with("--"));
            }
            "--lan" => {}
            _ => args.push(a.clone()),
        }
    }
    args.extend(["--seed".into(), (o.seed + i as u64 + 1).to_string()]);
    args.extend(["--name".into(), format!("bot{}", i + 1)]);
    if let Some(r) = relay {
        args.extend(["--relay".into(), r.into()]);
    }
    if let Some(json) = &o.json {
        args.extend(["--json".into(), numbered(json, i + 1)]);
    }
    Command::new(exe)
        .args(&args)
        .spawn()
        .map_err(|e| format!("can't start bot {}: {e}", i + 1))
}

/// `night.json` as `night-2.json` for bot 2.
fn numbered(path: &str, n: usize) -> String {
    match path.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.contains('/') => {
            format!("{stem}-{n}.{ext}")
        }
        _ => format!("{path}-{n}"),
    }
}

fn wait_all(kids: &mut [Child]) -> Result<(), String> {
    let failed = kids
        .iter_mut()
        .map(|k| k.wait().is_ok_and(|s| s.success()))
        .filter(|ok| !ok)
        .count();
    if failed > 0 {
        return Err(format!("{failed} of {} bots failed", kids.len()));
    }
    Ok(())
}

enum Seat {
    Host(Option<String>),
    Join(String),
}

/// What one bot saw over its night, its joins added together.
#[derive(Debug, Default)]
struct Night {
    name: String,
    seats: Vec<usize>,
    host: bool,
    secs: f32,
    won: Option<bool>,
    kills: u32,
    hearts: u32,
    led: f32,
    bites: u32,
    falls: u32,
    grenades: u32,
    cards: u32,
    rules: [f32; Rule::ALL.len()],
    /// Each join's prediction drift: mean, p99 and worst, in pixels.
    drift: Vec<(f32, f32, f32)>,
    bytes: (u64, u64),
    joins: u32,
    ended: String,
}

impl Night {
    fn add(&mut self, r: &SeatReport, t: &Teammate, bytes: (u64, u64)) {
        self.seats.push(r.seat);
        self.host = r.host;
        self.secs = self.secs.max(r.secs);
        self.won = r.won;
        self.kills += r.kills;
        self.hearts += r.hearts;
        self.led += r.led;
        self.bites += r.bites;
        self.falls += t.tally.falls;
        self.grenades += t.tally.grenades;
        self.cards += t.tally.cards;
        for (a, b) in self.rules.iter_mut().zip(t.tally.secs) {
            *a += b;
        }
        if !r.host {
            let d = r.prediction;
            self.drift.push((d.mean, d.p99, d.worst));
        }
        self.bytes.0 += bytes.0;
        self.bytes.1 += bytes.1;
    }
}

/// Plays one bot's night: its first join, and one more when `--drop-at` drops it and it comes back.
fn play(o: &Opts, seat: Seat) -> Result<Night, String> {
    let host = matches!(seat, Seat::Host(_));
    let name = o
        .name
        .clone()
        .unwrap_or_else(|| if host { "host" } else { "bot" }.to_string());
    let mut night = Night {
        name: name.clone(),
        ..Night::default()
    };
    let mut seat = seat;
    let mut kids = Vec::new();
    loop {
        let mut session = Session::new(o, &seat, night.joins);
        let first = night.joins == 0;
        night.joins += 1;
        let end = session.play(o, &name, &mut kids, first, host && first)?;
        if let Some(r) = &session.last {
            night.add(r, &session.bot, session.bytes);
        }
        match end {
            End::Dropped if o.rejoin_after > 0.0 && first => {
                println!(
                    "{name}: dropped the connection; joining again in {} s",
                    o.rejoin_after
                );
                std::thread::sleep(Duration::from_secs_f32(o.rejoin_after));
                let Some(code) = session.code.clone() else {
                    break;
                };
                seat = Seat::Join(code);
            }
            End::Dropped => {
                night.ended = "dropped the connection".into();
                break;
            }
            End::Over(why) => {
                night.ended = why;
                break;
            }
        }
    }
    if !kids.is_empty() {
        wait_all(&mut kids)?;
    }
    Ok(night)
}

enum End {
    Dropped,
    Over(String),
}

/// One join: a game, its connection and the teammate playing it.
struct Session {
    game: Game,
    online: Online,
    bot: Teammate,
    code: Option<String>,
    last: Option<SeatReport>,
    bytes: (u64, u64),
}

impl Session {
    fn new(o: &Opts, seat: &Seat, join: u32) -> Self {
        let seed = o.seed.wrapping_add(join as u64 * 1000);
        let mut game = Game::new(seed);
        game.set_online(true);
        game.set_identity(VERSION, 0);
        game.unattended(o.card.as_deref(), o.level);
        if std::env::var_os("LAST_HARVEST_UNLOCK_ALL").is_some() {
            game.unlock_everything();
        }
        if let Some(relay) = &o.relay {
            game.set_relay(relay);
        }
        let mut online = Online::default();
        if let (Some(net), Seat::Join(_)) = (o.net, seat) {
            online.impair(net, seed);
        }
        if o.lan {
            game.set_lan(Some(last_harvest_relay::lan::HOST_PORT));
        }
        match seat {
            Seat::Host(code) if o.lan => game.host_lan(code.as_deref()),
            Seat::Host(code) => game.host_online(code.as_deref()),
            Seat::Join(code) => game.join_online(code),
        }
        Session {
            game,
            online,
            bot: Teammate::new(seed),
            code: None,
            last: None,
            bytes: (0, 0),
        }
    }

    fn play(
        &mut self,
        o: &Opts,
        name: &str,
        kids: &mut Vec<Child>,
        first: bool,
        host: bool,
    ) -> Result<End, String> {
        let wait = o.wait.unwrap_or(o.bots.max(1));
        let (mut ready, mut started, mut spawned) = (false, false, false);
        let (mut lobby, mut over, mut next_report) = (0.0f32, 0.0f32, REPORT_EVERY);
        let mut clock = Instant::now();
        loop {
            self.online.pump(&mut self.game, DT);
            if self.code.is_none()
                && let Some(code) = self.game.room_code()
            {
                let doing = if host { "hosting" } else { "joining" };
                println!("{name}: {doing} room {code}");
                self.code = Some(code);
            }
            let mut input = Input::default();
            if self.game.in_run() {
                started = true;
                input = self
                    .game
                    .teammate_input(&mut self.bot, DT)
                    .map_or_else(Input::default, |(i, _)| i);
                if let Some(t) = self.game.net_traffic() {
                    self.bytes = (t.down, t.up);
                }
                self.last = self.game.seat_report();
                let r = self.last.clone().unwrap_or_default();
                if r.secs >= next_report {
                    next_report += REPORT_EVERY;
                    println!("{name}: {}", progress(&r, &self.bot));
                }
                if let Some(won) = r.won {
                    over += DT;
                    if over > END_LINGER {
                        self.leave();
                        let why = if won {
                            "home at dawn"
                        } else {
                            "every player turned"
                        };
                        return Ok(End::Over(why.into()));
                    }
                } else if first && !host && o.drop_at.is_some_and(|d| r.secs >= d) {
                    self.online.drop_link();
                    return Ok(End::Dropped);
                } else if o.secs.is_some_and(|s| r.secs >= s) {
                    self.leave();
                    return Ok(End::Over(format!("left after {:.0} s", r.secs)));
                }
            } else if started {
                return Ok(End::Over(self.game.online_message().to_string()));
            } else if self.game.room_code().is_none() {
                return Err(format!("{name}: {}", self.game.online_message()));
            } else {
                lobby += DT;
                if lobby > LOBBY_WAIT {
                    return Err(format!(
                        "{name}: the night didn't start within {LOBBY_WAIT} s"
                    ));
                }
                if self.game.content_offered() {
                    println!("{name}: getting the host's content");
                    self.game.accept_content();
                }
                if self.game.lobby_ready() && !ready {
                    ready = true;
                    input = press(Buttons::A);
                } else if host && ready && !spawned && o.bots > 0 {
                    spawned = true;
                    let relay = if o.lan {
                        Some(format!("127.0.0.1:{}", last_harvest_relay::lan::HOST_PORT))
                    } else {
                        o.relay.clone()
                    };
                    let code = self.code.clone().unwrap_or_default();
                    for i in 0..o.bots {
                        kids.push(spawn(o, &code, relay.as_deref(), i)?);
                    }
                } else if host
                    && ready
                    && self.game.lobby_size() > wait
                    && self.game.lobby_all_ready()
                {
                    input = press(Buttons::START);
                }
            }
            self.game.update(&input, DT);
            self.online.send(&mut self.game);
            clock += Duration::from_secs_f32(DT);
            if let Some(rest) = clock.checked_duration_since(Instant::now()) {
                std::thread::sleep(rest);
            }
        }
    }

    /// Leaves the room, and keeps the connection up a moment so the word reaches it.
    fn leave(&mut self) {
        self.game.close_online();
        for _ in 0..40 {
            self.online.pump(&mut self.game, DT);
            self.game.update(&Input::default(), DT);
            self.online.send(&mut self.game);
            std::thread::sleep(Duration::from_secs_f32(DT));
        }
    }
}

fn press(b: Buttons) -> Input {
    Input {
        held: b,
        pressed: b,
        ..Input::default()
    }
}

fn clock(secs: f32) -> String {
    format!("{}:{:02}", secs as u32 / 60, secs as u32 % 60)
}

fn progress(r: &SeatReport, t: &Teammate) -> String {
    let drift = if r.host {
        String::new()
    } else {
        format!(
            ", drift {:.1} px mean, {:.1} worst",
            r.prediction.mean, r.prediction.worst
        )
    };
    format!(
        "{} seat {}: kills {}, falls {}, cards {}, grenades {}{drift}",
        clock(r.secs),
        r.seat + 1,
        r.kills,
        t.tally.falls,
        t.tally.cards,
        t.tally.grenades,
    )
}

fn finish(o: &Opts, n: &Night) -> Result<(), String> {
    let name = &n.name;
    let total: f32 = n.rules.iter().sum::<f32>().max(f32::EPSILON);
    let rules: Vec<String> = Rule::ALL
        .iter()
        .zip(n.rules)
        .filter(|(_, s)| *s > 0.0)
        .map(|(r, s)| format!("{} {:.0}%", r.name(), 100.0 * s / total))
        .collect();
    let seats: Vec<String> = n.seats.iter().map(|s| (s + 1).to_string()).collect();
    println!(
        "{name}: night over at {} ({}): seat {}, kills {}, falls {}, hearts {}, cards {}, grenades {}, led {:.0} s, bites {}",
        clock(n.secs),
        if n.ended.is_empty() {
            "ended"
        } else {
            &n.ended
        },
        seats.join(" then "),
        n.kills,
        n.falls,
        n.hearts,
        n.cards,
        n.grenades,
        n.led,
        n.bites
    );
    println!("{name}: rules: {}", rules.join(", "));
    for (mean, p99, worst) in &n.drift {
        println!(
            "{name}: own prediction against the host: {mean:.1} px mean, {p99:.1} p99, {worst:.1} worst"
        );
    }
    println!(
        "{name}: {} kB down, {} kB up",
        n.bytes.0 / 1000,
        n.bytes.1 / 1000
    );
    if let Some(path) = &o.json {
        std::fs::write(path, json(n)).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(())
}

fn json(n: &Night) -> String {
    let rules: Vec<String> = Rule::ALL
        .iter()
        .zip(n.rules)
        .map(|(r, s)| format!("\"{}\": {s:.1}", r.name()))
        .collect();
    let drift: Vec<String> = n
        .drift
        .iter()
        .map(|(m, p, w)| format!("{{\"mean\": {m:.2}, \"p99\": {p:.2}, \"worst\": {w:.2}}}"))
        .collect();
    let seats: Vec<String> = n.seats.iter().map(|s| s.to_string()).collect();
    let won = n.won.map_or("null".to_string(), |w| w.to_string());
    format!(
        "{{\"host\": {}, \"seats\": [{}], \"joins\": {}, \"secs\": {:.1}, \"won\": {won}, \"ended\": {:?}, \
         \"kills\": {}, \"falls\": {}, \"hearts\": {}, \"cards\": {}, \"grenades\": {}, \"led\": {:.1}, \
         \"bites\": {}, \"rule_secs\": {{{}}}, \"prediction\": [{}], \"bytes_down\": {}, \"bytes_up\": {}}}\n",
        n.host,
        seats.join(", "),
        n.joins,
        n.secs,
        n.ended,
        n.kills,
        n.falls,
        n.hearts,
        n.cards,
        n.grenades,
        n.led,
        n.bites,
        rules.join(", "),
        drift.join(", "),
        n.bytes.0,
        n.bytes.1
    )
}
