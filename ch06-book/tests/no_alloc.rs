// tests/no_alloc.rs, a binary of its own: the counters see every thread
//! 6.5's allocation check: Chapter 2's counting allocator installed (ch05's
//! `counting` module), a generated replay applied, and the counters read. They
//! stay flat for `ArrayBook` and for a `VecBook` reserved up front, and move for
//! `TreeBook`, whose new and emptied levels split and merge its nodes.

use ch05_structures::counting::{Counting, ALLOCS, FREES};
use ch06_book::{gen, ArrayBook, Book, TreeBook, Update, VecBook, LEVELS};
use std::sync::atomic::Ordering::Relaxed;

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Allocations and frees while `book` applies `updates`.
fn counted(book: &mut impl Book, updates: &[Update]) -> (u64, u64) {
    let (a0, f0) = (ALLOCS.load(Relaxed), FREES.load(Relaxed));
    let mut changed = 0u64;
    for u in updates { changed += book.apply(u) as u64; }
    std::hint::black_box(changed);
    (ALLOCS.load(Relaxed) - a0, FREES.load(Relaxed) - f0)
}

/// One test per binary: nothing else may allocate beside it.
#[test]
fn the_array_and_a_reserved_vec_allocate_nothing_and_the_tree_does() {
    assert!(ch05_structures::counting::installed());
    let (updates, _) = gen::generate(&gen::Params { records: 200_000, ..Default::default() });
    let base = gen::first_mid(&updates).expect("a two-sided opening") - (LEVELS / 2) as i64;
    let (warm, run) = updates.split_at(20_000);

    let mut array = ArrayBook::new(base);            // startup allocates here
    let mut vec = VecBook::with_capacity(4_096);
    let mut tree = TreeBook::default();
    for u in warm { array.apply(u); vec.apply(u); tree.apply(u); }

    assert_eq!(counted(&mut array, run), (0, 0), "ArrayBook allocated in apply");
    assert_eq!(counted(&mut vec, run), (0, 0), "VecBook allocated: a side outgrew its 4,096 reserved");
    let (allocs, frees) = counted(&mut tree, run);
    assert!(allocs > 0 && frees > 0, "TreeBook split and merged no node: {allocs} allocations, {frees} frees");
    assert_eq!(array.top(), tree.top(), "the books disagree at the end");
    assert_eq!(vec.top(), tree.top(), "the books disagree at the end");
}
