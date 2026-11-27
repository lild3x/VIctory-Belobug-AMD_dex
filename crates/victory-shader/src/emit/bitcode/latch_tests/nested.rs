//! Loops nested in each other: a block that continues both, and one
//! continued from two places each.

use super::super::{Bin, Module, Term, pred};
use super::{module, violations, written_back_edges};

/// Outer header `ho`, inner `hi`; `x` ends the inner loop by continuing the
/// outer one, through `via` (an empty block to `hi`) when there is one.
fn two_headers(via: bool) -> (Module, usize) {
    let (mut m, i32t) = module();
    let [entry, ho, hi, x, exit] = std::array::from_fn(|_| m.new_block());
    let (zero, one) = (m.i32(0), m.i32(1));
    m.terminate(entry, Term::Br(ho));
    let o = m.phi(ho, i32t);
    let c = m.cmp(ho, pred::SLT, o, one);
    m.terminate(ho, Term::CondBr(c, hi, exit));
    let i = m.phi(hi, i32t);
    m.terminate(hi, Term::Br(x));
    let (iv, ov) = (m.bin(x, Bin::Add, i, one), m.bin(x, Bin::Add, o, one));
    let d = m.cmp(x, pred::SLT, iv, ov);
    let inner = if via { m.new_block() } else { hi };
    if via {
        m.terminate(inner, Term::Br(hi));
    }
    m.terminate(x, Term::CondBr(d, inner, ho));
    m.set_phi(o, vec![(zero, entry), (ov, x)]);
    m.set_phi(i, vec![(zero, ho), (iv, if via { inner } else { x })]);
    m.terminate(exit, Term::Ret);
    (m, x)
}

#[test]
fn block_back_to_two_headers_goes_through_two_latches() {
    let (mut m, x) = two_headers(false);
    assert_eq!(violations(&m), 1);
    assert_eq!(m.single_latch(), Some(2));
    let (l1, l2) = (m.blocks.len() - 2, m.blocks.len() - 1);
    assert!(matches!(m.blocks[x].term, Some(Term::CondBr(_, a, b)) if (a, b) == (l1, l2)));
    // Each latch is empty with one way in, which the writer would fold.
    assert_eq!(violations(&m), 0);
    assert_eq!(
        m.layout(&m.live()).0.len(),
        m.blocks.len(),
        "no latch folded"
    );
}

#[test]
fn empty_latch_is_not_folded_into_a_second_back_edge() {
    let (mut m, _) = two_headers(true);
    assert_eq!(violations(&m), 1, "the fold makes the second one");
    let blocks = m.blocks.len();
    assert_eq!(m.single_latch(), Some(0));
    assert_eq!(m.blocks.len(), blocks);
    assert_eq!(violations(&m), 0);
}

#[test]
fn nested_loops_with_two_continues_each() {
    let (mut m, i32t) = module();
    let [entry, ho, hi, a, b, d, e, exit] = std::array::from_fn(|_| m.new_block());
    let (zero, one) = (m.i32(0), m.i32(1));
    m.terminate(entry, Term::Br(ho));
    let (o, i) = (m.phi(ho, i32t), m.phi(hi, i32t));
    let c = m.cmp(ho, pred::SLT, o, one);
    m.terminate(ho, Term::CondBr(c, hi, exit));
    let ci = m.cmp(hi, pred::SLT, i, one);
    m.terminate(hi, Term::CondBr(ci, a, b));
    let (ia, ib) = (m.bin(a, Bin::Add, i, one), m.bin(b, Bin::Sub, i, one));
    m.terminate(a, Term::CondBr(ci, hi, d));
    m.terminate(b, Term::CondBr(ci, hi, d));
    let od = m.bin(d, Bin::Add, o, one);
    m.terminate(d, Term::CondBr(c, ho, e));
    let oe = m.bin(e, Bin::Sub, o, one);
    m.terminate(e, Term::Br(ho));
    m.set_phi(o, vec![(zero, entry), (od, d), (oe, e)]);
    m.set_phi(i, vec![(zero, ho), (ia, a), (ib, b)]);
    m.terminate(exit, Term::Ret);
    assert_eq!(violations(&m), 2);
    assert_eq!(m.single_latch(), Some(2));
    assert_eq!(violations(&m), 0);
    let back = written_back_edges(&m);
    assert_eq!(back.len(), 2, "{back:?}");
    for (l, h) in back {
        assert!(l > exit, "from a new latch");
        assert_eq!(m.blocks[l].phis.len(), 1, "values from two blocks to {h}");
    }
}
