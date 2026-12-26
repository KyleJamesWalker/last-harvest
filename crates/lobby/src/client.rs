//! A client's side: it says hello to every peer in the room, and the first to welcome it is the host; nothing from
//! any other peer counts after that.

use crate::codec::{DecodeError, Message, decode, encode};
use crate::content::{CONTENT_MAX, Fetch, Offer};
use crate::{Hello, Identity, Member, PROTOCOL, PeerKey, Refusal, Start};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndReason {
    /// The host closed the room.
    HostLeft,
    /// The transport lost the host.
    HostLost,
    /// This client left.
    Left,
    /// The host's content didn't come as offered, or wouldn't load.
    BadContent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientState {
    Joining,
    /// The host has content this game lacks: `accept` it or `leave`.
    Offered,
    /// The content is on its way, or in and being loaded until `loaded`.
    Loading,
    Lobby,
    Running,
    Refused(Refusal),
    Ended(EndReason),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientEvent {
    Welcomed {
        seats: Vec<u8>,
    },
    Refused(Refusal),
    Offered(Offer),
    /// All of the host's content, as offered: load it, then call `loaded` or `not_loaded`.
    Content {
        bytes: Vec<u8>,
        pak: u64,
    },
    /// The lobby list or its ready marks changed.
    Roster,
    /// The run starts, or this client joined one in progress.
    Started(Start),
    /// Another device joined the run in progress: spawn its players.
    Joined(Member),
    /// A device left the run: its players leave with it.
    Left {
        peer: PeerKey,
        seats: Vec<u8>,
    },
    Ended(EndReason),
}

pub struct Client {
    hello: Hello,
    state: ClientState,
    host: Option<PeerKey>,
    seats: Vec<u8>,
    roster: Vec<Member>,
    start: Option<Start>,
    greeted: Vec<PeerKey>,
    fetch: Option<Fetch>,
    outgoing: Vec<(PeerKey, Vec<u8>)>,
}

impl Client {
    pub fn new(hello: Hello) -> Client {
        Client {
            hello,
            state: ClientState::Joining,
            host: None,
            seats: Vec::new(),
            roster: Vec::new(),
            start: None,
            greeted: Vec::new(),
            fetch: None,
            outgoing: Vec::new(),
        }
    }

    pub fn state(&self) -> &ClientState {
        &self.state
    }

    pub fn host(&self) -> Option<PeerKey> {
        self.host
    }

    /// This device's seats, one per local player.
    pub fn seats(&self) -> &[u8] {
        &self.seats
    }

    /// The lobby list, the host first.
    pub fn roster(&self) -> &[Member] {
        &self.roster
    }

    pub fn start(&self) -> Option<&Start> {
        self.start.as_ref()
    }

    /// Messages to send on the reliable channel, oldest first.
    pub fn take_outgoing(&mut self) -> Vec<(PeerKey, Vec<u8>)> {
        std::mem::take(&mut self.outgoing)
    }

    /// The transport opened a connection to `peer`, which may be the host.
    pub fn connected(&mut self, peer: PeerKey) {
        if self.state == ClientState::Joining && !self.greeted.contains(&peer) {
            self.greeted.push(peer);
            self.outgoing
                .push((peer, encode(&Message::Hello(self.hello.clone()))));
        }
    }

    /// The transport lost `peer`.
    pub fn disconnected(&mut self, peer: PeerKey) -> Vec<ClientEvent> {
        self.greeted.retain(|&p| p != peer);
        if self.host == Some(peer) && self.is_seated() {
            return self.end(EndReason::HostLost);
        }
        Vec::new()
    }

    /// The content the host offered, and how many bytes of it are in.
    pub fn content(&self) -> Option<(&Offer, u32)> {
        self.fetch.as_ref().map(|f| (&f.offer, f.got()))
    }

    /// Fetches the content the host offered.
    pub fn accept(&mut self) {
        if self.state == ClientState::Offered {
            self.state = ClientState::Loading;
            self.ask();
        }
    }

    fn ask(&mut self) {
        let wants = self.fetch.as_mut().map(Fetch::wants).unwrap_or_default();
        for offset in wants {
            self.send_host(&Message::Want(offset));
        }
    }

    /// The content is loaded, and this game is now `identity` and plays `cards`: says hello again.
    pub fn loaded(&mut self, identity: Identity, cards: Vec<String>) {
        if self.state == ClientState::Loading {
            self.state = ClientState::Joining;
            self.hello.identity = identity;
            self.hello.cards = cards;
            self.send_host(&Message::Hello(self.hello.clone()));
        }
    }

    pub fn not_loaded(&mut self) -> Vec<ClientEvent> {
        if self.state != ClientState::Loading {
            return Vec::new();
        }
        self.send_host(&Message::Leave);
        self.end(EndReason::BadContent)
    }

    fn chunk(&mut self, offset: u32, bytes: &[u8]) -> Vec<ClientEvent> {
        let Some(fetch) = &mut self.fetch else {
            return Vec::new();
        };
        if !fetch.take(offset, bytes) {
            return self.not_loaded();
        }
        if !fetch.is_whole() {
            self.ask();
            return Vec::new();
        }
        let pak = fetch.offer.pak;
        match fetch.finish() {
            Some(bytes) => vec![ClientEvent::Content { bytes, pak }],
            None => self.not_loaded(),
        }
    }

    pub fn set_ready(&mut self, ready: bool) {
        if self.state == ClientState::Lobby {
            self.send_host(&Message::Ready(ready));
        }
    }

    pub fn set_cards(&mut self, cards: Vec<String>) {
        if self.state == ClientState::Lobby {
            self.hello.cards = cards.clone();
            self.send_host(&Message::Cards(cards));
        }
    }

    pub fn leave(&mut self) -> Vec<ClientEvent> {
        if !self.is_seated() {
            return Vec::new();
        }
        self.send_host(&Message::Leave);
        self.end(EndReason::Left)
    }

    /// A reliable-channel packet from `peer`. Anything that is not a lobby message from the host is ignored.
    pub fn receive(&mut self, peer: PeerKey, bytes: &[u8]) -> Vec<ClientEvent> {
        if self.host.is_some_and(|host| host != peer) {
            return Vec::new();
        }
        let message = match decode(bytes) {
            Ok(message) => message,
            Err(DecodeError::Protocol(host)) if self.state == ClientState::Joining => {
                Message::Refuse(Refusal::Protocol {
                    host,
                    yours: PROTOCOL,
                })
            }
            Err(_) => return Vec::new(),
        };
        match (&self.state, message) {
            (ClientState::Joining, Message::Welcome { seats, running, .. }) => {
                self.host = Some(peer);
                self.seats = seats.clone();
                if !running {
                    self.state = ClientState::Lobby;
                }
                vec![ClientEvent::Welcomed { seats }]
            }
            (ClientState::Joining, Message::Offer(offer)) => {
                self.host = Some(peer);
                if self.fetch.is_some() || offer.size == 0 || offer.size > CONTENT_MAX {
                    self.send_host(&Message::Leave);
                    return self.end(EndReason::BadContent);
                }
                self.fetch = Some(Fetch::new(offer.clone()));
                self.state = ClientState::Offered;
                vec![ClientEvent::Offered(offer)]
            }
            (ClientState::Loading, Message::Chunk { offset, bytes }) => self.chunk(offset, &bytes),
            (ClientState::Joining, Message::Refuse(reason)) => {
                self.state = ClientState::Refused(reason.clone());
                vec![ClientEvent::Refused(reason)]
            }
            (ClientState::Lobby, Message::Roster(members)) => {
                self.roster = members;
                vec![ClientEvent::Roster]
            }
            (ClientState::Lobby | ClientState::Joining, Message::Start(start))
                if self.host.is_some() =>
            {
                self.state = ClientState::Running;
                self.start = Some(start.clone());
                vec![ClientEvent::Started(start)]
            }
            (ClientState::Running, Message::Joined(member)) => {
                if let Some(start) = &mut self.start {
                    start
                        .players
                        .extend(member.seats.iter().map(|s| crate::Player {
                            seat: s.seat,
                            peer: member.peer,
                            card: s.card.clone(),
                        }));
                    start.players.sort_by_key(|p| p.seat);
                }
                vec![ClientEvent::Joined(member)]
            }
            (ClientState::Running, Message::Left { peer, seats }) => {
                if let Some(start) = &mut self.start {
                    start.players.retain(|p| p.peer != peer);
                }
                vec![ClientEvent::Left { peer, seats }]
            }
            (
                ClientState::Offered
                | ClientState::Loading
                | ClientState::Lobby
                | ClientState::Running,
                Message::Closed,
            ) => self.end(EndReason::HostLeft),
            _ => Vec::new(),
        }
    }

    fn is_seated(&self) -> bool {
        self.host.is_some()
            && matches!(
                self.state,
                ClientState::Joining
                    | ClientState::Offered
                    | ClientState::Loading
                    | ClientState::Lobby
                    | ClientState::Running
            )
    }

    fn end(&mut self, reason: EndReason) -> Vec<ClientEvent> {
        self.fetch = None;
        self.state = ClientState::Ended(reason.clone());
        vec![ClientEvent::Ended(reason)]
    }

    fn send_host(&mut self, message: &Message) {
        if let Some(host) = self.host {
            self.outgoing.push((host, encode(message)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Identity, Player};

    #[test]
    fn the_first_peer_to_welcome_is_the_host_and_no_other_peer_is_heard_after() {
        let hello = Hello {
            identity: Identity {
                game_version: "v1".into(),
                pak: 1,
                base: 1,
                mods: vec![],
            },
            cards: vec![String::new()],
            content: false,
        };
        let mut c = Client::new(hello);
        c.connected(1);
        c.connected(2);
        let welcome = encode(&Message::Welcome {
            room: "ACDEF".into(),
            seats: vec![1],
            running: false,
        });
        assert!(matches!(
            c.receive(1, &welcome)[..],
            [ClientEvent::Welcomed { .. }]
        ));
        assert!(
            c.receive(2, &welcome).is_empty(),
            "a second welcome is ignored"
        );
        let start = Start {
            seed: 1,
            map: String::new(),
            difficulty: 0,
            players: vec![Player {
                seat: 1,
                peer: 9,
                card: String::new(),
            }],
            unlocked: vec![],
            options: vec![],
        };
        assert!(
            c.receive(2, &encode(&Message::Start(start.clone())))
                .is_empty(),
            "so is its start"
        );
        assert!(
            c.receive(2, &encode(&Message::Closed)).is_empty(),
            "and its close"
        );
        assert!(
            c.receive(2, &encode(&Message::Refuse(Refusal::Pak)))
                .is_empty(),
            "and its refusal"
        );
        assert_eq!(c.host(), Some(1));
        assert!(matches!(
            c.receive(1, &encode(&Message::Start(start)))[..],
            [ClientEvent::Started(_)]
        ));
    }
}
