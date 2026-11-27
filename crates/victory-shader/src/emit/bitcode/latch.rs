//! One back edge per loop, the shape DXC's loops have (LLVM's loop-simplify
//! gives each loop one latch). dxil-spirv, vkd3d-proton's DXIL to SPIR-V
//! compiler, takes a header's back edges to be one, and a block's too
//! (`cfg_structurizer.cpp`: "only support one back edge"): with a second
//! one its dominator walk never ends, and the thread making the pipeline
//! dies of a stack overflow. The lowering keeps the console's branches, so
//! a loop the console continues from several places has a back edge from
//! each, and a block that ends an inner loop and continues the outer one
//! branches back to both headers.
//!
//! [`Module::single_latch`] gives such a header a block of its own that only
//! branches to it, and sends the header's back edges there; each join of
//! the header takes one value from it, picked by a join in the latch when
//! the edges brought different ones. No instruction moves, so every path
//! computes what it did, in the same order. `VICTORY_SINGLE_LATCH=0` leaves
//! modules as the lowering made them.

use super::{Module, Op, Term, successors};

/// Whether loops get one back edge each (`VICTORY_SINGLE_LATCH` not `0`).
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_SINGLE_LATCH").map_or(true, |v| v.trim() != "0"))
}

impl Module {
    /// Gives every loop header one back edge, and every block at most one
    /// successor it reaches by a back edge. The last change to the graph:
    /// [`Module::write`]'s fold of empty latches then leaves apart the ones
    /// it would join again. Returns how many latches it made; `None`, with
    /// the module untouched, when the graph is not reducible (an edge back
    /// to a block that does not dominate it: no loop has a header then).
    pub(crate) fn single_latch(&mut self) -> Option<usize> {
        if self.blocks.is_empty() {
            return Some(0);
        }
        let back = self.back_edges()?;
        self.latched = true;
        let headers = latch_headers(&back);
        for (h, from) in &headers {
            self.add_latch(*h, from);
        }
        Some(headers.len())
    }

    /// The edges into a block that dominates their source, by source in
    /// reverse postorder, once per pair of blocks. Every edge that goes back
    /// in that order must be one, or the graph is not reducible: `None`.
    fn back_edges(&self) -> Option<Vec<(usize, usize)>> {
        let tree = self.dominator_tree();
        let mut pos = vec![usize::MAX; self.blocks.len()];
        for (n, &b) in tree.order.iter().enumerate() {
            pos[b] = n;
        }
        let dominates = |h: usize, mut b: usize| loop {
            if b == h {
                return true;
            }
            if tree.idom[b] == b {
                return false;
            }
            b = tree.idom[b];
        };
        let mut back = Vec::new();
        for &u in &tree.order {
            for &h in successors(self.blocks[u].term).iter() {
                // Both sides of a branch to one header are one edge to it.
                if pos[h] > pos[u] || back.last() == Some(&(u, h)) {
                    continue;
                }
                if !dominates(h, u) {
                    return None;
                }
                back.push((u, h));
            }
        }
        Some(back)
    }

    /// A new block that branches to `h`, where the back edges from `from`
    /// go instead; `h`'s joins take their values from it.
    fn add_latch(&mut self, h: usize, from: &[usize]) {
        let l = self.new_block();
        self.terminate(l, Term::Br(h));
        let to = |b: usize| if b == h { l } else { b };
        for &u in from {
            self.blocks[u].term = match self.blocks[u].term {
                Some(Term::Br(t)) => Some(Term::Br(to(t))),
                Some(Term::CondBr(c, t, f)) => Some(Term::CondBr(c, to(t), to(f))),
                other => other,
            };
        }
        for n in 0..self.blocks[h].phis.len() {
            let p = self.blocks[h].phis[n];
            self.join_through(p, l, from);
        }
    }

    /// The values phi `p` takes from the blocks in `from` become one value
    /// from latch `l`: theirs when they are all one value, else a phi in `l`
    /// with the same values from the same blocks (one per edge, as before).
    fn join_through(&mut self, p: u32, l: usize, from: &[usize]) {
        let Op::Phi(incoming) = &self.insts[p as usize].op else {
            return;
        };
        let (back, mut kept): (Vec<_>, Vec<_>) = incoming
            .iter()
            .copied()
            .partition(|&(_, b)| from.contains(&b));
        let Some(&(first, _)) = back.first() else {
            return;
        };
        let value = if back.iter().all(|&(v, _)| v == first) {
            first
        } else {
            let ty = self.insts[p as usize].ty;
            let q = self.phi(l, ty);
            self.set_phi(q, back);
            q
        };
        kept.push((value, l));
        self.insts[p as usize].op = Op::Phi(kept);
    }

    /// Of the empty latches `fold` would fold into their one predecessor
    /// (`order`: reverse postorder, `pos`: each block's place in it), leaves
    /// unfolded those whose predecessor would then branch back to two
    /// headers. A header has one back edge after [`Module::single_latch`],
    /// so a fold cannot give it a second; a block can get two, from two
    /// latches or a latch and an edge of its own.
    pub(super) fn keep_back_edges_apart(
        &self,
        fold: &mut [Option<(usize, usize)>],
        order: &[usize],
        pos: &[u64],
    ) {
        for &p in order {
            let succs = successors(self.blocks[p].term);
            let written = |b: usize| fold[b].map_or(b, |(_, h)| h);
            let mut back = succs
                .iter()
                .map(|&b| written(b))
                .filter(|&t| pos[t] <= pos[p]);
            let Some(first) = back.next() else {
                continue;
            };
            if back.any(|t| t != first) {
                for &b in succs.iter() {
                    fold[b] = None;
                }
            }
        }
    }
}

/// The headers that need a latch, with the blocks that branch back to
/// them: a header two blocks branch back to, or one a block branches back
/// to along with another header. In the order of `back`.
fn latch_headers(back: &[(usize, usize)]) -> Vec<(usize, Vec<usize>)> {
    let mut headers: Vec<(usize, Vec<usize>)> = Vec::new();
    for &(u, h) in back {
        match headers.iter_mut().find(|(x, _)| *x == h) {
            Some((_, from)) => from.push(u),
            None => headers.push((h, vec![u])),
        }
    }
    let targets = |u: usize| back.iter().filter(|&&(x, _)| x == u).count();
    headers.retain(|(_, from)| from.len() > 1 || from.iter().any(|&u| targets(u) > 1));
    headers
}
