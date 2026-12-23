//! The data set in use: the game's own, installed once and never changed, or one a host shares for a session, laid
//! over it and dropped after. Each store of data, or of something worked out from it, keeps one value for each.

use std::ops::Deref;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

/// The game's own set.
const OWN: u32 = 0;

static CURRENT: AtomicU32 = AtomicU32::new(OWN);
static LAST: AtomicU32 = AtomicU32::new(OWN);

/// The number of the set in use: 0 for the game's own, and a new one for each set a host shares.
pub fn current() -> u32 {
    CURRENT.load(Ordering::Acquire)
}

pub fn is_own() -> bool {
    current() == OWN
}

/// Turns to a new, empty set.
pub(crate) fn begin() {
    let next = LAST.fetch_add(1, Ordering::AcqRel) + 1;
    CURRENT.store(next, Ordering::Release);
}

pub(crate) fn back_to_own() {
    CURRENT.store(OWN, Ordering::Release);
}

/// A value for each set that lives as long as the process, so what it holds can be lent out as `'static`. Keep these
/// small: a shared set's stay allocated after it, out of reach.
pub(crate) struct PerSet<T: 'static> {
    own: OnceLock<T>,
    shared: RwLock<Option<(u32, &'static OnceLock<T>)>>,
}

impl<T> PerSet<T> {
    pub const fn new() -> Self {
        PerSet {
            own: OnceLock::new(),
            shared: RwLock::new(None),
        }
    }

    /// The game's own value, whatever set is in use.
    pub fn own(&'static self) -> &'static OnceLock<T> {
        &self.own
    }

    /// The value for the set in use.
    pub fn cell(&'static self) -> &'static OnceLock<T> {
        let now = current();
        if now == OWN {
            return &self.own;
        }
        let of = |kept: &Option<(u32, &'static OnceLock<T>)>| {
            kept.filter(|(set, _)| *set == now).map(|(_, cell)| cell)
        };
        if let Some(cell) = of(&self.shared.read().unwrap_or_else(|e| e.into_inner())) {
            return cell;
        }
        let mut kept = self.shared.write().unwrap_or_else(|e| e.into_inner());
        if let Some(cell) = of(&kept) {
            return cell;
        }
        let cell: &'static OnceLock<T> = Box::leak(Box::default());
        *kept = Some((now, cell));
        cell
    }

    pub fn get(&'static self) -> Option<&'static T> {
        self.cell().get()
    }

    pub fn get_or_init(&'static self, make: impl FnOnce() -> T) -> &'static T {
        self.cell().get_or_init(make)
    }

    /// Sets the value for the set in use; the first one stays.
    pub fn set(&'static self, value: T) {
        self.cell().set(value).ok();
    }
}

impl<T: Default> PerSet<T> {
    pub fn get_or_default(&'static self) -> &'static T {
        self.get_or_init(T::default)
    }
}

/// Something cached for one set at a time, freed as soon as another is in use or `clear` is called.
pub(crate) struct ForSet<T>(RwLock<Option<(u32, Arc<T>)>>);

impl<T> ForSet<T> {
    pub const fn new() -> Self {
        ForSet(RwLock::new(None))
    }

    pub fn get(&self) -> Option<Arc<T>> {
        let kept = self.0.read().unwrap_or_else(|e| e.into_inner());
        kept.as_ref()
            .filter(|(set, _)| *set == current())
            .map(|(_, v)| v.clone())
    }

    pub fn set(&self, value: T) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = Some((current(), Arc::new(value)));
    }

    pub fn get_or_init(&self, make: impl FnOnce() -> T) -> Arc<T> {
        if let Some(v) = self.get() {
            return v;
        }
        let mut kept = self.0.write().unwrap_or_else(|e| e.into_inner());
        match &*kept {
            Some((set, v)) if *set == current() => v.clone(),
            _ => {
                let v = Arc::new(make());
                *kept = Some((current(), v.clone()));
                v
            }
        }
    }

    pub fn clear(&self) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// A list the game's own set lends for good, or one held only while it's in use.
pub enum Held<T: 'static> {
    Own(&'static [T]),
    Shared(Arc<[T]>),
}

impl<T> Deref for Held<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        match self {
            Held::Own(v) => v,
            Held::Shared(v) => v,
        }
    }
}

impl<T> From<Vec<T>> for Held<T> {
    fn from(v: Vec<T>) -> Self {
        Held::Shared(v.into())
    }
}
