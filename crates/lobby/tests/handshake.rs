//! The lobby's state machines, a host and its clients passing messages in memory.

use last_harvest_lobby::*;

const HOST: PeerKey = 1;

fn identity() -> Identity {
    Identity {
        game_version: "v0.2.0".into(),
        pak: fingerprint(b"game_data.pak"),
        base: fingerprint(b"game_data.pak"),
        mods: vec![ModPack {
            name: "owls".into(),
            fingerprint: 7,
        }],
    }
}

fn hello(cards: &[&str]) -> Hello {
    Hello {
        identity: identity(),
        cards: cards.iter().map(|c| c.to_string()).collect(),
        content: true,
    }
}

fn settings() -> Settings {
    Settings {
        seed: 42,
        map: "farm".into(),
        difficulty: 1,
        unlocked: vec!["scythe".into(), "crows".into()],
        options: vec![("night".into(), "1".into())],
    }
}

struct Room {
    host: Host,
    clients: Vec<(PeerKey, Client)>,
    host_events: Vec<HostEvent>,
    client_events: Vec<(PeerKey, ClientEvent)>,
}

impl Room {
    fn new(seats: u8, drop_in: bool) -> Room {
        let config = HostConfig {
            identity: identity(),
            cards: vec!["farmer".into()],
            seats,
            drop_in,
            layer: None,
        };
        Room::of(config)
    }

    fn of(config: HostConfig) -> Room {
        Room {
            host: Host::new(RoomCode::from_random(7), config, HOST),
            clients: Vec::new(),
            host_events: Vec::new(),
            client_events: Vec::new(),
        }
    }

    /// A client connects to the host and every other client, as in a full-mesh signaling room.
    fn join(&mut self, peer: PeerKey, hello: Hello) -> &Client {
        let mut client = Client::new(hello);
        client.connected(HOST);
        for (other, c) in &mut self.clients {
            client.connected(*other);
            c.connected(peer);
        }
        self.clients.push((peer, client));
        self.pump();
        self.client(peer)
    }

    fn client(&self, peer: PeerKey) -> &Client {
        &self.clients.iter().find(|(p, _)| *p == peer).unwrap().1
    }

    fn client_mut(&mut self, peer: PeerKey) -> &mut Client {
        &mut self.clients.iter_mut().find(|(p, _)| *p == peer).unwrap().1
    }

    fn pump(&mut self) {
        loop {
            let mut moved = false;
            self.host.tick(0.02);
            for (to, bytes) in self.host.take_outgoing() {
                moved = true;
                if let Some((_, client)) = self.clients.iter_mut().find(|(p, _)| *p == to) {
                    let events = client.receive(HOST, &bytes);
                    self.client_events
                        .extend(events.into_iter().map(|e| (to, e)));
                }
            }
            let mut packets = Vec::new();
            for (from, client) in &mut self.clients {
                packets.extend(
                    client
                        .take_outgoing()
                        .into_iter()
                        .map(|(to, bytes)| (*from, to, bytes)),
                );
            }
            for (from, to, bytes) in packets {
                moved = true;
                if to == HOST {
                    self.host_events.extend(self.host.receive(from, &bytes));
                } else if let Some((_, client)) = self.clients.iter_mut().find(|(p, _)| *p == to) {
                    assert!(
                        client.receive(from, &bytes).is_empty(),
                        "a client answered another client"
                    );
                }
            }
            if !moved {
                return;
            }
        }
    }

    /// The transport drops `peer` on every side.
    fn disconnect(&mut self, peer: PeerKey) {
        self.clients.retain(|(p, _)| *p != peer);
        self.host_events.extend(self.host.disconnected(peer));
        for (p, client) in &mut self.clients {
            let events = client.disconnected(peer);
            self.client_events
                .extend(events.into_iter().map(|e| (*p, e)));
        }
        self.pump();
    }

    fn ready_all(&mut self) {
        self.host.set_ready(true);
        for (_, client) in &mut self.clients {
            client.set_ready(true);
        }
        self.pump();
    }
}

fn refusal(room: &mut Room, peer: PeerKey, hello: Hello) -> Refusal {
    match room.join(peer, hello).state().clone() {
        ClientState::Refused(reason) => reason,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn clients_join_ready_up_and_start_the_same_run() {
    let mut room = Room::new(4, true);
    assert_eq!(
        room.join(10, hello(&["witch"])).state(),
        &ClientState::Lobby
    );
    assert_eq!(
        room.join(11, hello(&["farmer", "scarecrow"])).state(),
        &ClientState::Lobby
    );
    assert_eq!(room.client(10).seats(), [1]);
    assert_eq!(room.client(11).seats(), [2, 3]);
    assert_eq!(room.client(11).host(), Some(HOST));
    assert!(room.host_events.contains(&HostEvent::Joined {
        peer: 10,
        seats: vec![Seat {
            seat: 1,
            card: "witch".into()
        }]
    }));

    let roster = room.client(10).roster();
    assert_eq!(
        roster.iter().map(|m| m.peer).collect::<Vec<_>>(),
        [HOST, 10, 11]
    );
    assert!(roster[0].host && roster.iter().all(|m| !m.ready));

    assert_eq!(
        room.host.start(settings()),
        Err(StartError::NotReady(vec![HOST, 10, 11]))
    );
    room.client_mut(10).set_ready(true);
    room.pump();
    assert!(
        room.client(11).roster()[1].ready,
        "the lobby list shows the ready mark"
    );
    assert_eq!(
        room.host.start(settings()),
        Err(StartError::NotReady(vec![HOST, 11]))
    );
    room.ready_all();

    let start = room.host.start(settings()).unwrap();
    room.pump();
    assert_eq!(start.seed, 42);
    assert_eq!(start.unlocked, ["scythe", "crows"]);
    assert_eq!(
        start
            .players
            .iter()
            .map(|p| (p.seat, p.peer, p.card.as_str()))
            .collect::<Vec<_>>(),
        [
            (0, HOST, "farmer"),
            (1, 10, "witch"),
            (2, 11, "farmer"),
            (3, 11, "scarecrow")
        ]
    );
    for peer in [10, 11] {
        assert_eq!(room.client(peer).state(), &ClientState::Running);
        assert_eq!(room.client(peer).start(), Some(&start));
    }
    assert_eq!(room.host.start(settings()), Err(StartError::AlreadyRunning));
}

#[test]
fn a_card_change_reaches_the_lobby_list() {
    let mut room = Room::new(4, true);
    room.join(10, hello(&["witch"]));
    room.client_mut(10).set_cards(vec!["scarecrow".into()]);
    room.host.set_cards(&["witch".into()]);
    room.pump();
    let roster = room.client(10).roster();
    assert_eq!(roster[0].seats[0].card, "witch");
    assert_eq!(roster[1].seats[0].card, "scarecrow");
}

#[test]
fn mismatches_are_refused_with_a_reason() {
    let mut room = Room::new(4, true);
    let mut old = hello(&["witch"]);
    old.identity.game_version = "v0.1.9".into();
    let reason = refusal(&mut room, 10, old);
    assert_eq!(
        reason,
        Refusal::Version {
            host: "v0.2.0".into(),
            yours: "v0.1.9".into()
        }
    );
    assert_eq!(
        reason.to_string(),
        "The host runs version v0.2.0, this game v0.1.9: update both to the same release."
    );

    let mut pak = hello(&["witch"]);
    pak.identity.pak ^= 1;
    pak.identity.base ^= 1;
    assert_eq!(refusal(&mut room, 11, pak), Refusal::Pak);

    let mut mods = hello(&["witch"]);
    mods.identity.mods = vec![
        ModPack {
            name: "owls".into(),
            fingerprint: 8,
        },
        ModPack {
            name: "bats".into(),
            fingerprint: 1,
        },
    ];
    let reason = refusal(&mut room, 12, mods);
    assert_eq!(
        reason,
        Refusal::Mods {
            missing: vec![],
            extra: vec!["bats".into()],
            different: vec!["owls".into()]
        }
    );
    assert_eq!(
        reason.to_string(),
        "The host's mods differ: remove or turn off bats; get the host's copy of owls."
    );

    let mut no_mods = hello(&["witch"]);
    no_mods.identity.mods.clear();
    assert_eq!(
        refusal(&mut room, 13, no_mods),
        Refusal::Mods {
            missing: vec!["owls".into()],
            extra: vec![],
            different: vec![]
        }
    );

    assert!(matches!(
        refusal(&mut room, 14, hello(&[])),
        Refusal::BadHello(_)
    ));
    assert!(matches!(
        refusal(&mut room, 15, hello(&["a", "b", "c"])),
        Refusal::BadHello(_)
    ));
    assert_eq!(room.host.members().len(), 1, "nobody refused is seated");
}

#[test]
fn a_full_room_refuses_more_players_than_it_has_seats() {
    let mut room = Room::new(3, true);
    room.join(10, hello(&["witch"]));
    assert_eq!(
        refusal(&mut room, 11, hello(&["a", "b"])),
        Refusal::Full { free: 1, asked: 2 }
    );
    assert_eq!(room.join(12, hello(&["a"])).seats(), [2]);
}

#[test]
fn another_protocol_version_is_refused_readably() {
    let mut room = Room::new(4, true);
    let mut bytes = encode(&Message::Hello(hello(&["witch"])));
    bytes[2] = PROTOCOL + 1;
    assert_eq!(
        room.host.receive(10, &bytes),
        vec![HostEvent::Refused {
            peer: 10,
            reason: Refusal::Protocol {
                host: PROTOCOL,
                yours: PROTOCOL + 1
            }
        }]
    );

    let mut client = Client::new(hello(&["witch"]));
    let mut from_newer_host = encode(&Message::Welcome {
        room: "AC3JK".into(),
        seats: vec![1],
        running: false,
    });
    from_newer_host[2] = PROTOCOL + 1;
    let events = client.receive(HOST, &from_newer_host);
    assert_eq!(
        events,
        vec![ClientEvent::Refused(Refusal::Protocol {
            host: PROTOCOL + 1,
            yours: PROTOCOL
        })]
    );
    assert!(room.host.receive(10, b"not the lobby").is_empty());
}

#[test]
fn a_player_drops_in_mid_run_and_gets_a_seat() {
    let mut room = Room::new(4, true);
    room.join(10, hello(&["witch"]));
    room.ready_all();
    room.host.start(settings()).unwrap();
    room.pump();

    let late = room.join(11, hello(&["scarecrow", "farmer"]));
    assert_eq!(late.state(), &ClientState::Running);
    assert_eq!(late.seats(), [2, 3]);
    assert_eq!(late.start().unwrap().seed, 42);
    assert_eq!(late.start().unwrap().players.len(), 4);
    assert_eq!(room.host.running().unwrap().players.len(), 4);
    assert!(
        room.host_events
            .iter()
            .any(|e| matches!(e, HostEvent::DropIn { peer: 11, players } if players.len() == 2))
    );
    assert!(
        room.client_events
            .iter()
            .any(|(p, e)| *p == 10 && matches!(e, ClientEvent::Joined(m) if m.peer == 11))
    );
    assert_eq!(room.client(10).start().unwrap().players.len(), 4);
}

#[test]
fn a_room_without_drop_in_refuses_mid_run() {
    let mut room = Room::new(4, false);
    room.ready_all();
    room.host.start(settings()).unwrap();
    assert_eq!(refusal(&mut room, 10, hello(&["witch"])), Refusal::Running);
}

#[test]
fn a_client_that_leaves_frees_its_seats() {
    let mut room = Room::new(4, true);
    room.join(10, hello(&["witch"]));
    room.join(11, hello(&["a", "b"]));
    room.disconnect(10);
    assert!(room.host_events.contains(&HostEvent::Left {
        peer: 10,
        seats: vec![1]
    }));
    assert_eq!(room.client(11).roster().len(), 2);
    assert_eq!(room.join(12, hello(&["c"])).seats(), [1]);

    room.ready_all();
    room.host.start(settings()).unwrap();
    room.pump();
    let events = room.client_mut(11).leave();
    assert_eq!(events, vec![ClientEvent::Ended(EndReason::Left)]);
    room.pump();
    assert!(room.host_events.contains(&HostEvent::Left {
        peer: 11,
        seats: vec![2, 3]
    }));
    assert!(room.client_events.contains(&(
        12,
        ClientEvent::Left {
            peer: 11,
            seats: vec![2, 3]
        }
    )));
    assert_eq!(
        room.host
            .running()
            .unwrap()
            .players
            .iter()
            .map(|p| p.seat)
            .collect::<Vec<_>>(),
        [0, 1]
    );
}

#[test]
fn the_host_leaving_ends_the_room_for_every_client() {
    let mut room = Room::new(4, true);
    room.join(10, hello(&["witch"]));
    room.join(11, hello(&["farmer"]));
    room.host.close();
    room.pump();
    for peer in [10, 11] {
        assert_eq!(
            room.client(peer).state(),
            &ClientState::Ended(EndReason::HostLeft)
        );
    }
    assert!(room.host.is_closed());
    assert_eq!(room.host.start(settings()), Err(StartError::Closed));
}

#[test]
fn losing_the_host_ends_the_room() {
    let mut room = Room::new(4, true);
    room.join(10, hello(&["witch"]));
    room.ready_all();
    room.host.start(settings()).unwrap();
    room.pump();
    let events = room.client_mut(10).disconnected(HOST);
    assert_eq!(events, vec![ClientEvent::Ended(EndReason::HostLost)]);
    assert!(
        room.client_mut(10).disconnected(HOST).is_empty(),
        "it ends once"
    );
}

#[test]
fn a_second_host_in_the_room_is_noticed() {
    let mut room = Room::new(4, true);
    let welcome = encode(&Message::Welcome {
        room: "AC3JK".into(),
        seats: vec![0],
        running: false,
    });
    assert_eq!(
        room.host.receive(99, &welcome),
        vec![HostEvent::CodeTaken { peer: 99 }]
    );
}

const FULL: u64 = 0xF011;

fn layer(len: usize) -> Layer {
    use sha2::Digest;
    let bytes: Vec<u8> = (0..len).map(|i| (i * 7 + i / 251) as u8).collect();
    Layer {
        hash: sha2::Sha256::digest(&bytes).into(),
        bytes: bytes.into(),
    }
}

fn with_content(layer: Option<Layer>) -> HostConfig {
    HostConfig {
        identity: Identity {
            pak: FULL,
            ..identity()
        },
        cards: vec!["farmer".into()],
        seats: 4,
        drop_in: true,
        layer,
    }
}

fn whole() -> Identity {
    with_content(None).identity
}

#[test]
fn a_client_that_lacks_only_the_content_agrees_fetches_it_and_is_seated() {
    for (len, running) in [
        (1, false),
        (15 << 10, false),
        (700_001, false),
        (700_001, true),
    ] {
        let mut room = Room::of(with_content(Some(layer(len))));
        if running {
            room.host.set_ready(true);
            room.host.start(settings()).unwrap();
        }
        assert_eq!(
            *room.join(2, hello(&["witch"])).state(),
            ClientState::Offered
        );
        assert_eq!(room.host.members().len(), 1, "not seated yet");
        assert_eq!(room.host.fetching(), 1);
        let (offer, got) = room.client(2).content().unwrap();
        assert_eq!((offer.size as usize, offer.pak, got), (len, FULL, 0));
        room.pump();
        assert_eq!(room.client(2).content().unwrap().1, 0, "it hasn't agreed");

        room.client_mut(2).accept();
        for _ in 0..200 {
            room.pump();
        }
        let got = room.client_events.iter().find_map(|(_, e)| match e {
            ClientEvent::Content { bytes, pak } => Some((bytes.clone(), *pak)),
            _ => None,
        });
        assert_eq!(got, Some((layer(len).bytes.to_vec(), FULL)));
        assert_eq!(*room.client(2).state(), ClientState::Loading);

        room.client_mut(2).loaded(whole(), vec!["farmer".into()]);
        room.pump();
        let state = room.client(2).state().clone();
        let seat = |m: &Member| m.seats[0].card.clone();
        assert_eq!(
            room.host.members().iter().map(seat).next_back().as_deref(),
            Some("farmer"),
            "its cards are the ones it can play with the content"
        );
        if running {
            assert_eq!(state, ClientState::Running);
            assert!(matches!(
                room.host_events[..],
                [HostEvent::DropIn { peer: 2, .. }]
            ));
        } else {
            assert_eq!(state, ClientState::Lobby);
        }
        assert_eq!(room.host.members().len(), 2);
        assert_eq!(room.host.fetching(), 0);
    }
}

#[test]
fn content_goes_out_slowly_while_a_night_is_on() {
    let sent = |running: bool| {
        let mut host = Host::new(
            RoomCode::from_random(7),
            with_content(Some(layer(4_000_000))),
            HOST,
        );
        if running {
            host.set_ready(true);
            host.start(settings()).unwrap();
        }
        let mut client = Client::new(hello(&["witch"]));
        client.connected(HOST);
        let mut bytes = 0;
        for frame in 0..120 {
            for (_, b) in client.take_outgoing() {
                host.receive(2, &b);
            }
            host.tick(1.0 / 60.0);
            for (_, b) in host.take_outgoing() {
                bytes += b.len();
                client.receive(HOST, &b);
            }
            if frame == 2 {
                client.accept();
            }
        }
        bytes
    };
    assert!((900_000..1_200_000).contains(&sent(true)), "{}", sent(true));
    assert!(sent(false) > 3_900_000, "{}", sent(false));
}

#[test]
fn a_client_that_cant_match_even_with_the_content_is_told_why() {
    let refused = |config: HostConfig, change: &dyn Fn(&mut Hello)| {
        let mut hello = hello(&["witch"]);
        change(&mut hello);
        refusal(&mut Room::of(config), 2, hello)
    };
    let shares = || with_content(Some(layer(9)));
    assert_eq!(refused(shares(), &|h| h.content = false), Refusal::Content);
    assert_eq!(
        refused(shares(), &|h| (h.identity.pak, h.identity.base) = (5, 5)),
        Refusal::Pak,
        "another base game"
    );
    let plain = HostConfig {
        identity: identity(),
        ..with_content(None)
    };
    assert_eq!(
        refused(plain, &|h| h.identity.pak = FULL),
        Refusal::HostLacksContent
    );
    assert_eq!(refused(with_content(None), &|_| {}), Refusal::Pak);
    let full = HostConfig {
        seats: 1,
        ..shares()
    };
    assert_eq!(
        refused(full, &|_| {}),
        Refusal::Full { free: 0, asked: 1 },
        "before it fetches anything"
    );
    assert!(matches!(
        refused(shares(), &|h| h.identity.mods.clear()),
        Refusal::Mods { .. }
    ));
}

#[test]
fn content_that_isnt_what_was_offered_ends_the_join() {
    let good = layer(40_000);
    let chunk = |offset: u32, bytes: &[u8]| {
        encode(&Message::Chunk {
            offset,
            bytes: bytes.to_vec(),
        })
    };
    let offer = |size: u32, hash| encode(&Message::Offer(Offer { hash, size, pak: 1 }));
    let at = |n: usize| &good.bytes[n..(n + 15_360).min(40_000)];
    let mut bent = good.bytes[..15_360].to_vec();
    bent[9] ^= 1;
    let bad: [Vec<Vec<u8>>; 5] = [
        vec![chunk(0, &good.bytes[..100])],
        vec![chunk(15_360, at(15_360))],
        vec![chunk(0, &good.bytes[..16_000])],
        vec![chunk(0, at(0)), chunk(0, at(0))],
        vec![
            chunk(0, &bent),
            chunk(15_360, at(15_360)),
            chunk(30_720, at(30_720)),
        ],
    ];
    for messages in bad {
        let mut c = Client::new(hello(&["witch"]));
        c.connected(HOST);
        c.receive(HOST, &offer(40_000, good.hash));
        assert!(c.receive(HOST, &messages[0]).is_empty(), "not agreed yet");
        c.accept();
        let last = messages
            .iter()
            .flat_map(|m| c.receive(HOST, m))
            .last()
            .unwrap();
        assert_eq!(last, ClientEvent::Ended(EndReason::BadContent));
        assert_eq!(c.content(), None, "nothing of it is kept");
    }
    for size in [0, CONTENT_MAX + 1, u32::MAX] {
        let mut c = Client::new(hello(&["witch"]));
        assert_eq!(
            c.receive(HOST, &offer(size, good.hash)),
            [ClientEvent::Ended(EndReason::BadContent)]
        );
    }
}

#[test]
fn a_client_can_say_no_and_a_host_that_goes_ends_a_fetch() {
    let mut room = Room::of(with_content(Some(layer(900_000))));
    room.join(2, hello(&["witch"]));
    assert_eq!(
        room.client_mut(2).leave(),
        [ClientEvent::Ended(EndReason::Left)]
    );
    room.pump();
    assert_eq!(room.host.fetching(), 0);

    room.join(3, hello(&["witch"]));
    room.client_mut(3).accept();
    room.host.close();
    room.pump();
    let left = ClientState::Ended(EndReason::HostLeft);
    assert_eq!(*room.client(3).state(), left);

    let mut room = Room::of(with_content(Some(layer(900_000))));
    room.join(4, hello(&["witch"]));
    let lost = room.client_mut(4).disconnected(HOST);
    assert_eq!(lost, [ClientEvent::Ended(EndReason::HostLost)]);
}
