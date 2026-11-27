//! What `crate::keeps` asks of a heap when it gives a texture a new host
//! copy: how many slots show the texture by a placed view, and later which
//! slots hold its old host copy or its new one ([`Census`]), with the
//! title's on the old one made again from their view if asked.

use windows::core::Interface;

use super::HostHeap;

/// What [`HostHeap::census`] found, over heaps: the slots holding the old
/// host texture, of the title (below a heap's count) and dynamic, the same
/// for the new one, the title's made again, and the first two title slots
/// on the old one, described (diagnostics).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Census {
    pub(crate) title_on_old: usize,
    pub(crate) dynamic_on_old: usize,
    pub(crate) title_on_new: usize,
    pub(crate) dynamic_on_new: usize,
    pub(crate) title_remade: usize,
    pub(crate) first_on_old: Vec<String>,
}

impl Census {
    /// A slot holding the old host texture or the new one, of the title or
    /// dynamic.
    pub(crate) fn count(&mut self, old: bool, title: bool) {
        let n = match (old, title) {
            (true, true) => &mut self.title_on_old,
            (true, false) => &mut self.dynamic_on_old,
            (false, true) => &mut self.title_on_new,
            (false, false) => &mut self.dynamic_on_new,
        };
        *n += 1;
    }
}

impl HostHeap {
    /// How many slots hold a placed view of the texture whose memory starts
    /// at `start`: the ones made again from a new host copy.
    pub(crate) fn placed_count(&self, start: u64) -> usize {
        self.placed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .slots_at(start)
            .len()
    }

    /// Counts into `c` the slots holding the host texture at `old` or at
    /// `new` (of title texture `texture`); with `remake`, the title's
    /// holding the old one are made again from their view of the texture.
    pub(crate) fn census(
        &self,
        texture: usize,
        old: usize,
        new: usize,
        remake: bool,
        c: &mut Census,
    ) {
        if self.sampler {
            return;
        }
        let mut on_old = Vec::new();
        for (i, slot) in self.kept.iter().enumerate() {
            let held = slot
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .map_or(0, |r| r.as_raw() as usize);
            if held == 0 || (held != old && held != new) {
                continue;
            }
            let title = (i as u32) < self.count;
            c.count(held == old, title);
            if held == old && title {
                on_old.push(i as u32);
            }
        }
        self.describe(&on_old, c);
        if remake {
            c.title_remade += on_old
                .iter()
                .filter(|&&s| self.remake(s, texture, old))
                .count();
        }
    }

    /// The first title slots on the old host texture, as `describe_slot`
    /// and the queue of textures picked by index have them.
    fn describe(&self, slots: &[u32], c: &mut Census) {
        #[cfg(feature = "diagnostics")]
        for &s in slots
            .iter()
            .take(2usize.saturating_sub(c.first_on_old.len()))
        {
            let what = self.describe_slot(s).unwrap_or_default();
            let queue = self.texture_slot_state(s, crate::frame::current());
            c.first_on_old.push(format!("{s}: {what} | {queue}"));
        }
        let _ = (slots, c);
    }

    /// Makes title slot `slot` again from its view if it still holds the
    /// host texture at `old` and views `texture`, as `texture_views_remade`
    /// does a placed one.
    fn remake(&self, slot: u32, texture: usize, old: usize) -> bool {
        let _made = self.made.lock(slot);
        let holds =
            |k: &std::sync::Mutex<Option<windows::Win32::Graphics::Direct3D12::ID3D12Resource>>| {
                k.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .is_some_and(|r| r.as_raw() as usize == old)
            };
        let still = self.kept.get(slot as usize).is_some_and(holds);
        let key = self.made.get(slot).filter(|&k| k != 0 && still);
        let view = key.and_then(|k| super::view_at(k as u32, (k >> 32) as u32));
        let Some(view) = view.filter(|v| v.resources().contains(&texture)) else {
            return false;
        };
        let Some(kept) = super::make(&view, self.at(slot)) else {
            return false;
        };
        self.put(slot);
        self.keep(slot, kept);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Census;

    /// Slots are counted by host texture, and by title or dynamic.
    #[test]
    fn slots_are_counted_by_texture_and_by_whose() {
        let mut c = Census::default();
        for (old, title) in [
            (true, true),
            (true, true),
            (true, false),
            (false, true),
            (false, false),
        ] {
            c.count(old, title);
        }
        let want = Census {
            title_on_old: 2,
            dynamic_on_old: 1,
            title_on_new: 1,
            dynamic_on_new: 1,
            ..Default::default()
        };
        assert_eq!(c, want);
    }
}
