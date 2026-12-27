//! What a store needs to publish a pack of the player's own, and what it answers.

use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Audience {
    Everyone,
    Friends,
    #[default]
    OnlyMe,
}

/// A pack to publish, or to bring its item up to date.
pub struct Draft {
    /// None, here and below, leaves what the item has, which its maker may have changed on the store's page.
    pub title: Option<String>,
    pub about: Option<String>,
    pub audience: Option<Audience>,
    /// Whether it is unfit for some players, whom the store then keeps it from.
    pub mature: Option<bool>,
    pub tags: Vec<String>,
    /// The folder to send, whole. Nothing changes in it until the answer comes.
    pub folder: PathBuf,
    pub picture: Option<PathBuf>,
    /// The same for the same files.
    pub print: String,
    pub ledger: Box<dyn Ledger>,
}

/// The player's own record of which item a pack is, on disk before each call returns, so that no pack is ever made
/// into two items. The store may call it on a thread of its own.
pub trait Ledger: Send {
    /// The item this pack is, if it was published or begun.
    fn number(&self) -> Option<u64>;
    /// When the store was last asked for an item for it, if none is known to have come of that.
    fn begun(&self) -> Option<SystemTime>;
    /// The items the player's other packs are.
    fn taken(&self) -> Vec<u64>;
    /// An item is about to be asked for.
    fn begin(&mut self) -> Result<(), String>;
    /// The store surely made none.
    fn cancel(&mut self) -> Result<(), String>;
    fn keep(&mut self, number: u64) -> Result<(), String>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Published {
    pub number: u64,
    /// Nobody else sees it until the player accepts the store's agreement.
    pub unsigned: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unpublished {
    /// A sentence or two for the player.
    pub why: String,
    /// Its item is no longer there, so trying again should make a new one.
    pub gone: bool,
}
