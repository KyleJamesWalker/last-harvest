//! A guest plays with a host's data only while it's in that host's room, however it gets out. In a process of its own,
//! as it installs data and says how to take a host's.

use std::sync::Arc;

use last_harvest_game::data::{self, Card, Data};
use last_harvest_game::netplay::{RELIABLE, Request};
use last_harvest_game::{Buttons, Game, Input, Save};
use last_harvest_lobby::{Host, HostConfig, HostEvent, Identity, Layer, RoomCode};

const HOST: u128 = 1;
const GUEST: u128 = 2;
const DT: f32 = 1.0 / 60.0;
const BYTES: &[u8] = b"the content of a test";
/// The SHA-256 of `BYTES`.
const HASH: [u8; 32] = [
    0x6f, 0xcc, 0xd4, 0x93, 0x87, 0x36, 0x6b, 0x39, 0x7f, 0x47, 0xe1, 0xce, 0xcd, 0x7c, 0x01, 0x01,
    0x29, 0xd8, 0xf9, 0xd8, 0x08, 0x64, 0x34, 0xa6, 0x17, 0x59, 0xe4, 0x8c, 0xd3, 0x66, 0x2b, 0xbe,
];

/// A player card, `unlock` line and all.
fn jo(unlock: &str) -> Card {
    Card {
        detail: last_harvest_game::detail::Detail::HALF,
        worn: String::new(),
        name: "jo.player.png".into(),
        text: format!("[jo]\nname Jo\n{unlock}"),
        frame: [16, 16],
        sheet: vec![255; 16 * 3 * 16 * 5 * 4],
    }
}

fn shared() -> Data {
    let card = Card {
        detail: last_harvest_game::detail::Detail::HALF,
        worn: String::new(),
        name: "test_a.enemy.png".into(),
        text: "[test_a]\nname Test A\nchance 1\n".into(),
        frame: [16, 16],
        sheet: vec![255; 16 * 3 * 16 * 5 * 4],
    };
    Data {
        cards: vec![card],
        players: vec![jo("")],
        ..Data::default()
    }
}

fn take(bytes: &[u8], print: u64) -> Result<(), &'static str> {
    assert_eq!(bytes, BYTES);
    data::share(shared(), Vec::new(), None).map_err(|_| "it won't load")?;
    assert_eq!(data::fingerprint(), Some(print));
    Ok(())
}

struct Room {
    host: Host,
    guest: Game,
    seated: bool,
}

impl Room {
    fn step(&mut self, pressed: Buttons) {
        let input = Input {
            held: pressed,
            pressed,
            ..Input::default()
        };
        self.guest.update(&input, DT);
        self.host.tick(DT);
        while let Some(r) = self.guest.net_request() {
            if let Request::Connect { .. } = r {
                self.guest.net_joined(GUEST);
                self.guest.net_peer(HOST, true);
            }
        }
        for p in self.guest.net_outgoing() {
            let events = self.host.receive(GUEST, &p.bytes);
            self.seated |= events.iter().any(|e| matches!(e, HostEvent::Joined { .. }));
        }
        for (peer, bytes) in self.host.take_outgoing() {
            assert_eq!(peer, GUEST);
            let channel = RELIABLE;
            self.guest.net_receive(channel, HOST, bytes);
        }
    }

    fn idle(&mut self, secs: f32) {
        for _ in 0..(secs / DT) as u32 {
            self.step(Buttons::default());
        }
    }

    /// A guest seated with the host's content.
    fn joined() -> Room {
        let mut guest = Game::new(1);
        guest.load(Save::parse("player=jo"));
        guest.set_online(true);
        let own = guest.identity_for_test();
        let layer = Layer {
            bytes: Arc::from(BYTES),
            hash: HASH,
        };
        let config = HostConfig {
            identity: Identity {
                pak: data::print_of(&shared()),
                ..own
            },
            cards: vec!["farmer".into()],
            seats: 4,
            drop_in: true,
            layer: Some(layer),
        };
        guest.join_online("ACDEF");
        let mut room = Room {
            host: Host::new(RoomCode::parse("ACDEF").unwrap(), config, HOST),
            guest,
            seated: false,
        };
        room.idle(1.0);
        assert!(room.guest.content_offered() && !room.seated);
        assert!(
            !data::is_shared(),
            "nothing is taken before the player agrees"
        );
        room.step(Buttons::A);
        room.idle(1.0);
        assert!(room.seated && data::is_shared());
        assert_eq!(
            room.host.members()[1].seats[0].card,
            "jo",
            "locked in the guest's own data, open in the host's"
        );
        room
    }
}

#[test]
fn a_guest_out_of_the_hosts_room_is_back_on_its_own_data() {
    data::install(Data {
        players: vec![jo("unlock dawns 2\n")],
        ..Data::default()
    })
    .unwrap();
    data::set_taker(take);
    let own = data::fingerprint();

    type Way = (&'static str, fn(&mut Room));
    let ways: [Way; 4] = [
        ("it leaves", |r| r.step(Buttons::B)),
        ("the host closes the room", |r| r.host.close()),
        ("the connection is lost", |r| {
            r.guest.net_peer(HOST, false);
            r.host.disconnected(GUEST);
        }),
        ("it hosts", |r| r.guest.host_online(None)),
    ];
    for (way, out) in ways {
        let mut room = Room::joined();
        out(&mut room);
        for _ in 0..(120.0 / DT) as u32 {
            if !data::is_shared() {
                break;
            }
            room.step(Buttons::default());
        }
        assert!(!data::is_shared(), "{way}");
        assert_eq!(data::fingerprint(), own, "{way}");
        assert_eq!(room.guest.identity_for_test().pak, own.unwrap(), "{way}");
    }
}
