//! The store at the size a real workspace reaches: two hundred channels, ten thousand messages
//! through it, then the reads the paint path makes. Bounds are generous on purpose - they catch a
//! change of shape (a scan per insert that turned into per-row work, a read that clones) and not a
//! slow machine.

use oblak_store::{ChannelWindow, Message, Store, DEFAULT_CAP};
use std::time::{Duration, Instant};

fn message(channel: &str, i: u64) -> Message {
    Message::text(
        channel,
        &format!("{}.000100", 1_700_000_000 + i),
        "U1",
        "a message",
    )
}

#[test]
fn ten_thousand_messages_across_two_hundred_channels() {
    let mut store = Store::new(DEFAULT_CAP);
    let start = Instant::now();
    for c in 0..200 {
        let id = format!("C{}", c);
        for i in 0..50 {
            store.channel_mut(&id).insert(message(&id, i));
        }
    }
    let writes = start.elapsed();

    assert_eq!(store.held_channels(), 200);
    let mut rows = 0usize;
    for c in 0..200 {
        let id = format!("C{}", c);
        let w = store
            .channel(&id)
            .expect("every channel that was written is held");
        assert_eq!(w.len(), 50, "fifty messages in {}", id);
        rows += w.len();
    }
    assert_eq!(rows, 10_000);

    // The paint path: a full window read a thousand times. This is the read that happens every
    // frame, so a clone or a sort hiding in it shows up here.
    let start = Instant::now();
    let mut read = 0usize;
    for _ in 0..1000 {
        if let Some(w) = store.channel("C7") {
            read += w.iter().count();
        }
    }
    let reads = start.elapsed();
    assert_eq!(read, 1000 * 50);

    println!(
        "10k writes across 200 channels: {:?}; 1000 full-window reads: {:?}; rows held: {}",
        writes, reads, rows
    );
    assert!(
        writes < Duration::from_secs(5),
        "ten thousand inserts took {:?}",
        writes
    );
    assert!(
        reads < Duration::from_secs(2),
        "a thousand window reads took {:?}",
        reads
    );
}

#[test]
fn a_full_window_takes_live_messages_without_growing() {
    let mut w = ChannelWindow::new(DEFAULT_CAP);
    for i in 0..DEFAULT_CAP as u64 {
        w.insert(message("C1", i));
    }
    assert_eq!(w.len(), DEFAULT_CAP);
    let start = Instant::now();
    for i in DEFAULT_CAP as u64..(DEFAULT_CAP as u64 + 10_000) {
        w.insert(message("C1", i));
        if w.len() > DEFAULT_CAP {
            panic!("the window grew past its cap at {}", i);
        }
    }
    let appends = start.elapsed();
    assert_eq!(w.len(), DEFAULT_CAP);
    assert_eq!(
        w.newest_ts(),
        Some(format!("{}.000100", 1_700_000_000 + DEFAULT_CAP as u64 + 9_999).as_str()),
        "the newest row is the last one in"
    );
    println!("10k appends into a full window: {:?}", appends);
    assert!(
        appends < Duration::from_secs(3),
        "ten thousand appends took {:?}",
        appends
    );
}

// What the store holds is bounded per channel and not across channels: visiting two hundred
// channels keeps two hundred windows. That is a number the spec does not name, so this test
// records it rather than blessing it - if a channel cap lands, this is the test that will say so.
#[test]
fn the_store_holds_every_channel_it_has_seen() {
    let mut store = Store::new(DEFAULT_CAP);
    for c in 0..200 {
        let id = format!("C{}", c);
        for i in 0..50 {
            store.channel_mut(&id).insert(message(&id, i));
        }
    }
    assert_eq!(
        store.held_channels(),
        200,
        "one window per channel seen, and no cap on how many"
    );
    store.forget("C7");
    assert_eq!(store.held_channels(), 199, "forget releases one");
}
