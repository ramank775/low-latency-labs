// tests/ring_prefault.rs: ring() touches its slots at startup, so the first lap takes no page faults.
#![cfg(not(loom))]
use ch05_structures::{ring, Side, Update};

fn minor_faults() -> i64 {
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: getrusage writes into the struct we pass it.
    unsafe { libc::getrusage(libc::RUSAGE_THREAD, &mut u) };
    u.ru_minflt
}

#[test]
fn first_lap_takes_no_page_faults() {
    let (mut tx, mut rx) = ring::<Update, 4096>(); // 128 KB of slots: 32 pages
    let u = Update { seq: 0, price: 6_812_345, qty: 5, instrument: 42, side: Side::Bid };
    let before = minor_faults();
    for s in 0..4096 { assert!(tx.try_push(Update { seq: s, ..u }).is_ok()); } // one lap
    let faults = minor_faults() - before;
    rx.drain(|_| {});
    assert!(faults < 4, "{faults} page faults on the first lap; startup should have taken them");
}
