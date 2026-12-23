//! Hands the host's content layer to a client that lacks it, in chunks the client asks for a window at a time.

use std::collections::VecDeque;
use std::sync::Arc;

use sha2::{Digest, Sha256};

use crate::PeerKey;

/// The most bytes a layer can be.
pub const CONTENT_MAX: u32 = 16 << 20;
/// A chunk and its header fit the 16 KB message every WebRTC data channel carries.
pub(crate) const CHUNK: u32 = 15 << 10;
/// Chunks a client has asked for and not yet got.
const WINDOW: u32 = 16;
/// Bytes a second the host sends over every client together: gently while a night is on.
const RATE: f32 = 8e6;
const RATE_RUNNING: f32 = 512e3;
const MOST_CLIENTS: usize = 8;

/// The content a host plays with and shares.
#[derive(Clone, PartialEq, Eq)]
pub struct Layer {
    pub bytes: Arc<[u8]>,
    /// Its SHA-256.
    pub hash: [u8; 32],
}

impl std::fmt::Debug for Layer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Layer({} bytes)", self.bytes.len())
    }
}

/// What a host tells a client that lacks its content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub hash: [u8; 32],
    pub size: u32,
    /// The fingerprint of the host's data with the content.
    pub pak: u64,
}

struct Sending {
    peer: PeerKey,
    wants: VecDeque<u32>,
    /// Bytes this client may still ask for, so it can't have the host send for ever.
    left: u64,
}

/// The host's side: every client fetching the layer.
#[derive(Default)]
pub(crate) struct Sender {
    sending: Vec<Sending>,
    budget: f32,
}

impl Sender {
    /// Makes room for `peer` to fetch `size` bytes; false when too many already are.
    pub fn add(&mut self, peer: PeerKey, size: usize) -> bool {
        if self.sending.iter().any(|s| s.peer == peer) {
            return true;
        }
        if self.sending.len() >= MOST_CLIENTS {
            return false;
        }
        self.sending.push(Sending {
            peer,
            wants: VecDeque::new(),
            left: size as u64 * 2,
        });
        true
    }

    pub fn remove(&mut self, peer: PeerKey) {
        self.sending.retain(|s| s.peer != peer);
    }

    pub fn peers(&self) -> impl Iterator<Item = PeerKey> {
        self.sending.iter().map(|s| s.peer)
    }

    pub fn want(&mut self, peer: PeerKey, offset: u32, size: usize) {
        if let Some(s) = self.sending.iter_mut().find(|s| s.peer == peer)
            && offset.is_multiple_of(CHUNK)
            && (offset as usize) < size
            && s.wants.len() < 2 * WINDOW as usize
        {
            s.wants.push_back(offset);
        }
    }

    /// The chunks to send after `dt` seconds, as peer, offset and length, taking turns.
    pub fn due(&mut self, dt: f32, running: bool, size: usize) -> Vec<(PeerKey, u32, usize)> {
        let rate = if running { RATE_RUNNING } else { RATE };
        self.budget = (self.budget + rate * dt).min(rate * 0.25);
        let mut out = Vec::new();
        while self.budget > 0.0 {
            let before = out.len();
            for s in &mut self.sending {
                let Some(offset) = s.wants.pop_front() else {
                    continue;
                };
                let len = (size - offset as usize).min(CHUNK as usize);
                if s.left < len as u64 {
                    s.wants.clear();
                    continue;
                }
                s.left -= len as u64;
                self.budget -= len as f32;
                out.push((s.peer, offset, len));
            }
            if out.len() == before {
                break;
            }
        }
        out
    }
}

/// The client's side: the layer as it arrives.
pub(crate) struct Fetch {
    pub offer: Offer,
    got: Vec<u8>,
    asked: u32,
}

impl Fetch {
    pub fn new(offer: Offer) -> Self {
        Fetch {
            offer,
            got: Vec::new(),
            asked: 0,
        }
    }

    pub fn got(&self) -> u32 {
        self.got.len() as u32
    }

    /// The offsets to ask for next, to keep the window full.
    pub fn wants(&mut self) -> Vec<u32> {
        let mut out = Vec::new();
        while self.asked < self.offer.size && self.asked < self.got() + WINDOW * CHUNK {
            out.push(self.asked);
            self.asked += CHUNK;
        }
        out
    }

    /// Takes a chunk; false when it isn't the one due.
    pub fn take(&mut self, offset: u32, bytes: &[u8]) -> bool {
        let due = (self.offer.size - self.got()).min(CHUNK) as usize;
        if offset != self.got() || offset >= self.asked || bytes.len() != due || due == 0 {
            return false;
        }
        self.got.extend_from_slice(bytes);
        true
    }

    /// The whole layer once it's in, or None if it isn't what was offered.
    pub fn finish(&mut self) -> Option<Vec<u8>> {
        let hash: [u8; 32] = Sha256::digest(&self.got).into();
        (hash == self.offer.hash).then(|| std::mem::take(&mut self.got))
    }

    pub fn is_whole(&self) -> bool {
        self.got() == self.offer.size
    }
}
