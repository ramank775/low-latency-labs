//! 5.6's ring under loom: a 2-slot ring passing 1 to 3, once through
//! `try_push` and `try_pop` and once through `push_batch` and `drain`, the
//! consumer asserting they arrive as 1 to 3. With 3 items in 2 slots the ring
//! fills, empties and wraps, so both counter pairs and both cached copies are
//! used. loom checks every slot access against every conflicting one, so a slot
//! read before its write is visible, or written while still being read, fails.
//!
//!     RUSTFLAGS="--cfg loom" cargo test --release -p ch05-structures --test ring_loom -- --nocapture

#![cfg(loom)]

// Chapter 3's runner: LOOM_MAX_PREEMPTIONS, or 3 if unset, and the execution count printed.
#[path = "../../ch03-concurrency/tests/common/mod.rs"]
mod loom_common;

use ch05_structures::ring;
use loom::thread::{self, yield_now};
use loom_common::explore;

const K: u64 = 3;

fn one_at_a_time() {
    let (mut tx, mut rx) = ring::<u64, 2>();
    let producer = thread::spawn(move || {
        for mut v in 1..=K {
            while let Err(back) = tx.try_push(v) { v = back; yield_now(); } // full
        }
    });
    for want in 1..=K {
        let got = loop {
            if let Some(v) = rx.try_pop() { break v; }
            yield_now(); // empty
        };
        assert_eq!(got, want, "lost or duplicated: expected {want}, popped {got}");
    }
    producer.join().unwrap();
    assert!(rx.try_pop().is_none());
}

fn in_batches() {
    let (mut tx, mut rx) = ring::<u64, 2>();
    let producer = thread::spawn(move || {
        let (mut items, mut sent) = (1..=K, 0);
        while sent < K {
            let n = tx.push_batch(&mut items) as u64;
            if n == 0 { yield_now(); } // full
            sent += n;
        }
    });
    let mut want = 1;
    while want <= K {
        let n = rx.drain(|v| {
            assert_eq!(v, want, "lost or duplicated: expected {want}, drained {v}");
            want += 1;
        });
        if n == 0 { yield_now(); } // empty
    }
    producer.join().unwrap();
    assert_eq!(rx.drain(|_| unreachable!()), 0);
}

#[test]
fn ring_2_slots_3_items_one_at_a_time() {
    explore("Ring<u64, 2>, try_push/try_pop, K = 3", one_at_a_time);
}

#[test]
fn ring_2_slots_3_items_in_batches() {
    explore("Ring<u64, 2>, push_batch/drain, K = 3", in_batches);
}
