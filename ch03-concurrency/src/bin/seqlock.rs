//! Section 3.8's seqlock, priced: one writer at a fixed rate, three readers
//! polling it flat out, and each reader's retries counted.
//!
//!     seqlock [--writes N] [--rate N] [--cores W,R1,R2,R3]

use ch03_concurrency::seqlock::SeqLock;
use ch03_concurrency::topo::{current_cpu, list, machine, pin_or_say};
use ch03_concurrency::{calibrate, commas, now, parse_cores, parse_num, predict, Padded};
use std::process::exit;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::{Acquire, Release}};
use std::thread;
use std::time::Instant;

const HELP: &str = "\
seqlock: section 3.8's seqlock, one writer at a fixed rate and three readers polling it.

usage: seqlock [--writes N] [--rate N] [--cores W,R1,R2,R3]

  --writes N          writes of [k, k, k, k], k from 1 to N; default 1_000_000
  --rate N            writes a second, paced on the clock; default 1_000_000
  --cores W,R1,R2,R3  the writer, then the three readers; default 2,3,4,5. Physical
                      cores that share an L3 (lscpu -e), not hyperthread siblings.

Each reader polls flat out, checks that every read is four equal values and never
older than the last, and counts its retried reads: reads that found the counter odd,
or changed under them, and went round again. Prints each reader's reads, reads per
write, and retried reads as a share of its reads and per write.";

fn usage(msg: &str) -> ! {
    eprintln!("seqlock: {msg}\n\n{HELP}");
    exit(2)
}

fn main() {
    let (mut writes, mut rate, mut cores) = (1_000_000u64, 1_000_000u64, vec![2, 3, 4, 5]);
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let mut val = || args.next().unwrap_or_else(|| usage(&format!("{flag} needs a value")));
        match flag.as_str() {
            "--writes" => writes = parse_num(&val(), "--writes").unwrap_or_else(|e| usage(&e)),
            "--rate" => rate = parse_num(&val(), "--rate").unwrap_or_else(|e| usage(&e)),
            "--cores" => cores = parse_cores(&val(), 4, "--cores").unwrap_or_else(|e| usage(&e)),
            "-h" | "--help" => { println!("{HELP}"); exit(0) }
            other => usage(&format!("unknown flag {other}")),
        }
    }
    if writes == 0 || rate == 0 { usage("--writes and --rate must be at least 1"); }
    predict(&[
        "A reader retries only when its poll pulls the line back in the middle of a write: one",
        "write in several per reader. At a million writes a second a reader polling flat out reads",
        "several hundred times between writes, so a few hundredths of a per cent of its reads retry",
        "(0.03-0.05% on an i7-10510U, about one write in seven). No torn reads.",
    ]);
    println!("{}", machine());
    println!("placement: writer on core {}, readers on cores {}", cores[0], list(&cores[1..]));
    let tpn = calibrate();
    println!("clock: {tpn:.3} ticks per ns\n");

    let lock = Padded(SeqLock::<4>::new([0; 4]));
    let (ready, done) = (Padded(AtomicU64::new(0)), Padded(AtomicBool::new(false)));
    let gap = (tpn * 1e9 / rate as f64) as u64; // ticks between writes
    let ((wall, w_pin), readers) = thread::scope(|s| {
        let readers: Vec<_> = cores[1..].iter().map(|&core| {
            let (lock, ready, done) = (&lock, &ready, &done);
            s.spawn(move || {
                let pinned = pin_or_say(Some(core), &format!("reader on core {core}"));
                ready.fetch_add(1, Release);
                let (mut reads, mut retried, mut last) = (0u64, 0u64, 0u64);
                while !done.load(Acquire) {
                    let (v, again) = lock.read_counting();
                    assert!(v.iter().all(|&x| x == v[0]), "torn read: {v:?}");
                    assert!(v[0] >= last, "went backwards: {} after {last}", v[0]);
                    last = v[0];
                    reads += 1;
                    retried += (again > 0) as u64;
                }
                (core, pinned, current_cpu(), reads, retried)
            })
        }).collect();
        let writer = s.spawn(|| {
            let pinned = pin_or_say(Some(cores[0]), "writer");
            while ready.load(Acquire) < 3 { std::hint::spin_loop() }
            let t = Instant::now();
            let mut next = now();
            for k in 1..=writes {
                next += gap;
                while now() < next {} // paced on the clock, not on the readers
                lock.write(&[k; 4]);
            }
            let wall = t.elapsed();
            done.store(true, Release);
            (wall, pinned)
        });
        (writer.join().expect("writer thread"),
         readers.into_iter().map(|h| h.join().expect("reader thread")).collect::<Vec<_>>())
    });

    assert_eq!(lock.read(), [writes; 4]);
    println!("seqlock: {} writes at {} a second asked, {} achieved (wall {:.3} s), writer {}",
             commas(writes), commas(rate), commas((writes as f64 / wall.as_secs_f64()) as u64),
             wall.as_secs_f64(), if w_pin { format!("pinned to core {}", cores[0]) } else { "unpinned".into() });
    for (core, pinned, cpu, reads, retried) in readers {
        let on = cpu.map_or("?".to_string(), |c| c.to_string());
        println!("  reader {}: {} reads, {:.0} a write; retried {}, {:.3}% of its reads, {:.2} a write; torn 0",
                 if pinned { format!("on core {core} (ran on CPU {on})") } else { format!("unpinned (last on CPU {on})") },
                 commas(reads), reads as f64 / writes as f64, commas(retried),
                 retried as f64 * 100.0 / reads.max(1) as f64, retried as f64 / writes as f64);
    }
}
