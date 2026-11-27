//! [`Module::single_latch`] and the writer's fold of empty latches, checked
//! on the blocks as written.

use super::{Bin, Module, Op, Term, Ty, V, pred, successors};

mod nested;

/// A module with `main`, and its i32 type.
fn module() -> (Module, Ty) {
    let mut m = Module::default();
    let i32t = m.int(32);
    let void = m.void();
    let main_ty = m.func_ty(void, vec![]);
    m.function("main", main_ty, None, true);
    (m, i32t)
}

/// The back edges of the blocks as written (to a block written no later),
/// once per pair of blocks.
fn written_back_edges(m: &Module) -> Vec<(usize, usize)> {
    let (layout, fold) = m.layout(&m.live());
    let mut pos = vec![usize::MAX; m.blocks.len()];
    for (n, &b) in layout.iter().enumerate() {
        pos[b] = n;
    }
    let mut back = Vec::new();
    for &b in &layout {
        for &s in successors(m.blocks[b].term).iter() {
            let t = fold[s].map_or(s, |(_, h)| h);
            if pos[t] <= pos[b] && !back.contains(&(b, t)) {
                back.push((b, t));
            }
        }
    }
    back
}

/// Headers with two back edges and blocks with two, as written.
fn violations(m: &Module) -> usize {
    let back = written_back_edges(m);
    let two = |key: &dyn Fn(&(usize, usize)) -> usize| {
        let mut keys: Vec<usize> = back.iter().map(key).collect();
        let n = keys.len();
        keys.sort_unstable();
        keys.dedup();
        n - keys.len()
    };
    two(&|e| e.1) + two(&|e| e.0)
}

fn incoming(m: &Module, phi: V) -> Vec<(V, usize)> {
    let V::Inst(i) = phi else { panic!("not a phi") };
    match &m.insts[i as usize].op {
        Op::Phi(inc) => inc.clone(),
        op => panic!("{op:?}"),
    }
}

#[test]
fn three_latches_with_joins_become_one() {
    let (mut m, i32t) = module();
    let (entry, h, exit) = (m.new_block(), m.new_block(), m.new_block());
    let latches = [m.new_block(), m.new_block(), m.new_block()];
    let (zero, seven) = (m.i32(0), m.i32(7));
    m.terminate(entry, Term::Br(h));
    let (a, k) = (m.phi(h, i32t), m.phi(h, i32t));
    let c = m.cmp(h, pred::EQ, a, seven);
    m.terminate(h, Term::CondBr(c, latches[0], exit));
    let mut back = vec![(zero, entry)];
    for (n, &b) in latches.iter().enumerate() {
        let step = m.i32(n as u32 + 1);
        let v = m.bin(b, Bin::Add, a, step);
        let next = latches.get(n + 1).copied().unwrap_or(exit);
        m.terminate(b, Term::CondBr(c, h, next));
        back.push((v, b));
    }
    m.set_phi(a, back.clone());
    let same = latches.map(|b| (seven, b));
    m.set_phi(k, [(zero, entry)].into_iter().chain(same).collect());
    m.terminate(exit, Term::Ret);
    assert_eq!(violations(&m), 2, "two more back edges than one");
    assert_eq!(m.single_latch(), Some(1));
    let l = m.blocks.len() - 1;
    assert!(matches!(m.blocks[l].term, Some(Term::Br(t)) if t == h));
    for &b in &latches {
        assert!(matches!(m.blocks[b].term, Some(Term::CondBr(_, t, _)) if t == l));
    }
    assert_eq!(m.blocks[l].phis.len(), 1, "one join in the latch");
    let joined = m.blocks[l].phis[0];
    assert_eq!(incoming(&m, V::Inst(joined)), back[1..]);
    assert_eq!(incoming(&m, a), vec![(zero, entry), (V::Inst(joined), l)]);
    // One value from every latch: no join.
    assert_eq!(incoming(&m, k), vec![(zero, entry), (seven, l)]);
    assert_eq!(violations(&m), 0);
    assert_eq!(written_back_edges(&m), vec![(l, h)]);
}

#[test]
fn both_sides_to_one_header_keep_their_edges() {
    let (mut m, i32t) = module();
    let [entry, h, x, y, exit] = std::array::from_fn(|_| m.new_block());
    let (zero, one) = (m.i32(0), m.i32(1));
    m.terminate(entry, Term::Br(h));
    let p = m.phi(h, i32t);
    let c = m.cmp(h, pred::SLT, p, one);
    m.terminate(h, Term::CondBr(c, x, y));
    let vx = m.bin(x, Bin::Add, p, one);
    m.terminate(x, Term::CondBr(c, h, h));
    let vy = m.bin(y, Bin::Sub, p, one);
    m.terminate(y, Term::CondBr(c, h, exit));
    m.set_phi(p, vec![(zero, entry), (vx, x), (vx, x), (vy, y)]);
    m.terminate(exit, Term::Ret);
    assert_eq!(m.single_latch(), Some(1));
    let l = m.blocks.len() - 1;
    assert!(matches!(m.blocks[x].term, Some(Term::CondBr(_, a, b)) if a == l && b == l));
    assert_eq!(m.blocks[l].phis.len(), 1, "a join in the latch");
    let q = m.blocks[l].phis[0];
    assert_eq!(incoming(&m, V::Inst(q)), vec![(vx, x), (vx, x), (vy, y)]);
    assert_eq!(violations(&m), 0);
}

/// A loop with one latch, and one whose only back edge is both sides of a
/// branch: nothing to do, the same bytes.
#[test]
fn single_back_edges_are_left_alone() {
    let (mut m, i32t) = module();
    let [entry, h, body, latch, h2, exit] = std::array::from_fn(|_| m.new_block());
    let (zero, one) = (m.i32(0), m.i32(1));
    m.terminate(entry, Term::Br(h));
    let p = m.phi(h, i32t);
    m.terminate(h, Term::Br(body));
    let v = m.bin(body, Bin::Add, p, one);
    let c = m.cmp(body, pred::SLT, v, one);
    m.terminate(body, Term::CondBr(c, latch, h2));
    m.terminate(latch, Term::Br(h));
    m.set_phi(p, vec![(zero, entry), (v, latch)]);
    let q = m.phi(h2, i32t);
    let w = m.bin(h2, Bin::Add, q, one);
    let d = m.cmp(h2, pred::SLT, w, one);
    m.terminate(h2, Term::CondBr(d, h2, h2));
    m.set_phi(q, vec![(v, body), (w, h2), (w, h2)]);
    m.terminate(exit, Term::Ret);
    let before = m.write();
    let blocks = m.blocks.len();
    assert_eq!(m.single_latch(), Some(0));
    assert_eq!(m.blocks.len(), blocks);
    assert_eq!(m.write(), before);
}

#[test]
fn irreducible_graph_is_left_alone() {
    let (mut m, _) = module();
    let [entry, a, b] = std::array::from_fn(|_| m.new_block());
    let t = m.bool(true);
    m.terminate(entry, Term::CondBr(t, a, b));
    m.terminate(a, Term::CondBr(t, b, a));
    m.terminate(b, Term::CondBr(t, a, b));
    let before = m.write();
    assert_eq!(m.single_latch(), None);
    assert!(!m.latched);
    assert_eq!(m.write(), before);
}
