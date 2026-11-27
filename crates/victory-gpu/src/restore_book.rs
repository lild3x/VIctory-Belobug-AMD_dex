//! What the restore ([`super`]) knows of a texture the card copies into:
//! when the copies into each of its subresources reached the queue, and,
//! once it is armed, when their snapshots into its keep did. All of it is
//! told at submission, under the submission lock, so the numbers given out
//! here follow the order the queue gets the lists in.

use std::collections::{BTreeMap, HashMap};

/// When each subresource was last written, by a number in submission
/// order (0: never), and when the whole texture was.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Marks {
    whole: u64,
    each: BTreeMap<u32, u64>,
}

impl Marks {
    /// Subresource `sub` (`None`: every one) written at `at`.
    pub(crate) fn mark(&mut self, sub: Option<u32>, at: u64) {
        match sub {
            None => self.whole = at,
            Some(sub) => {
                self.each.insert(sub, at);
            }
        }
    }

    fn at(&self, sub: u32) -> u64 {
        self.whole.max(self.each.get(&sub).copied().unwrap_or(0))
    }

    pub(crate) fn any(&self) -> bool {
        self.whole != 0 || !self.each.is_empty()
    }

    /// Whether every write of `writes` has a mark here at it or after it.
    /// (A write of the whole texture asks for a mark of the whole.)
    pub(crate) fn covers(&self, writes: &Marks) -> bool {
        self.whole >= writes.whole && writes.each.iter().all(|(&sub, &at)| self.at(sub) >= at)
    }

    /// Whether the whole texture was marked, and the subresources that were.
    pub(crate) fn parts(&self) -> (bool, Vec<u32>) {
        (self.whole != 0, self.each.keys().copied().collect())
    }
}

/// A texture's copies, and its keep.
struct Entry<K> {
    /// The host copy the copies wrote (by address).
    host: usize,
    copied: Marks,
    /// An upload of the texture waited in another list when a copy into it
    /// was recorded.
    armed: bool,
    /// The keep (its id and handle), and what of it holds what the copies
    /// wrote.
    keep: Option<(usize, K)>,
    kept: Marks,
}

impl<K> Entry<K> {
    fn new(host: usize) -> Entry<K> {
        Entry {
            host,
            copied: Marks::default(),
            armed: false,
            keep: None,
            kept: Marks::default(),
        }
    }
}

/// What an upload from title memory finds when it reaches the queue.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict<K> {
    /// No copy into its host copy is on the queue: they come after it.
    InTime,
    /// Copies are on the queue, into another host copy of the texture.
    OtherCopy,
    /// Copies are on the queue: it writes over them. `back`: the keep and
    /// what of it to copy back, if the queue has any of it; `covered`: that
    /// is the last of everything the copies wrote.
    Late { back: Option<(K, Marks)>, covered: bool },
}

/// The textures copied into, by address.
pub(crate) struct Book<K> {
    by_texture: HashMap<usize, Entry<K>>,
    /// The last number given out.
    told: u64,
}

impl<K> Default for Book<K> {
    fn default() -> Book<K> {
        Book {
            by_texture: HashMap::new(),
            told: 0,
        }
    }
}

impl<K: Clone> Book<K> {
    /// `None` if `texture` is not armed for host copy `host`; else its keep
    /// (`None` if it has none).
    pub(crate) fn armed(&self, texture: usize, host: usize) -> Option<Option<K>> {
        let e = self.by_texture.get(&texture).filter(|e| e.armed && e.host == host)?;
        Some(e.keep.as_ref().map(|(_, k)| k.clone()))
    }

    /// Arms `texture` for host copy `host` with `keep` (its id and handle),
    /// unless it is armed already: whether it was armed here, and the keep
    /// it has.
    pub(crate) fn arm(&mut self, texture: usize, host: usize, keep: Option<(usize, K)>) -> (bool, Option<K>) {
        let e = self.entry(texture, host);
        let fresh = !e.armed;
        if fresh {
            e.armed = true;
            e.keep = keep;
            e.kept = Marks::default();
        }
        (fresh, e.keep.as_ref().map(|(_, k)| k.clone()))
    }

    fn entry(&mut self, texture: usize, host: usize) -> &mut Entry<K> {
        let e = self.by_texture.entry(texture).or_insert_with(|| Entry::new(host));
        if e.host != host {
            *e = Entry::new(host);
        }
        e
    }

    /// A copy into subresource `sub` (`None`: all) of host copy `host` of
    /// `texture` reached the queue, and with it, in the same list, its
    /// snapshot into the keep `snapped` names (its id, and the subresource,
    /// `None`: all).
    pub(crate) fn copy_ran(&mut self, texture: usize, host: usize, sub: Option<u32>, snapped: Option<(usize, Option<u32>)>) {
        self.told += 1;
        let at = self.told;
        let e = self.entry(texture, host);
        e.copied.mark(sub, at);
        if let Some((id, part)) = snapped
            && e.keep.as_ref().is_some_and(|(keep, _)| *keep == id)
        {
            e.kept.mark(part, at);
        }
    }

    /// An upload from title memory into host copy `host` of `texture`
    /// reached the queue.
    pub(crate) fn upload_ran(&self, texture: usize, host: usize) -> Verdict<K> {
        let Some(e) = self.by_texture.get(&texture).filter(|e| e.copied.any()) else {
            return Verdict::InTime;
        };
        if e.host != host {
            return Verdict::OtherCopy;
        }
        let back = e.keep.as_ref().filter(|_| e.kept.any()).map(|(_, k)| (k.clone(), e.kept.clone()));
        let covered = back.is_some() && e.kept.covers(&e.copied);
        Verdict::Late { back, covered }
    }

    /// No upload of `texture` waits any more: unarmed, its keep let go (the
    /// lists that name it hold it). Whether it was armed.
    pub(crate) fn disarm(&mut self, texture: usize) -> bool {
        let Some(e) = self.by_texture.get_mut(&texture) else {
            return false;
        };
        let was = e.armed;
        e.armed = false;
        e.keep = None;
        e.kept = Marks::default();
        was
    }

    /// The title released `texture`.
    pub(crate) fn forget(&mut self, texture: usize) {
        self.by_texture.remove(&texture);
    }
}
