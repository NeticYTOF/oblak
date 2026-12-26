//! The store at the size a real workspace reaches: two hundred channels, ten thousand messages
//! through it, then the reads the paint path makes. Bounds are generous on purpose - they catch a
//! change of shape (a scan per insert that turned into per-row work, a read that clones) and not a
//! slow machine.

use oblak_store::{ChannelWindow, Message, Store, DEFAULT_CAP, MAX_HELD_CHANNELS};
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

    // Two hundred channels written, and the store keeps eight: memory is the point, and the
    // eight it keeps are the eight most recently written.
    assert_eq!(store.held_channels(), MAX_HELD_CHANNELS);
    let mut rows = 0usize;
    for c in 200 - MAX_HELD_CHANNELS..200 {
        let id = format!("C{}", c);
        let w = store
            .channel(&id)
            .unwrap_or_else(|| panic!("{} was written most recently and is held", id));
        assert_eq!(w.len(), 50, "fifty messages in {}", id);
        rows += w.len();
    }
    assert_eq!(rows, MAX_HELD_CHANNELS * 50);
    assert!(
        store.channel("C0").is_none(),
        "the first channel written was dropped for the ninth"
    );

    // The paint path: a full window read a thousand times. This is the read that happens every
    // frame, so a clone or a sort hiding in it shows up here.
    let start = Instant::now();
    let mut read = 0usize;
    for _ in 0..1000 {
        if let Some(w) = store.channel("C199") {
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

// The store keeps eight channels, oldest forgotten first. Nine channels written means the first
// is gone and the ninth is held, and the bookkeeping that orders them stays as small as the
// windows it orders.
#[test]
fn the_ninth_channel_evicts_the_oldest() {
    let mut store = Store::new(DEFAULT_CAP);
    for c in 0..MAX_HELD_CHANNELS {
        let id = format!("C{}", c);
        store.channel_mut(&id).insert(message(&id, 0));
    }
    assert_eq!(store.held_channels(), MAX_HELD_CHANNELS);
    store.channel_mut("C8").insert(message("C8", 0));
    assert_eq!(
        store.held_channels(),
        MAX_HELD_CHANNELS,
        "nine in, eight held"
    );
    assert!(
        store.channel("C0").is_none(),
        "the oldest channel was dropped"
    );
    assert!(store.channel("C8").is_some(), "and the newest is held");
    assert!(store.channel("C1").is_some(), "the ones between stayed");
    // Writing an old channel again makes it the newest, so it is not the next one dropped.
    store.channel_mut("C1").insert(message("C1", 1));
    store.channel_mut("C9").insert(message("C9", 0));
    assert!(
        store.channel("C1").is_some(),
        "a channel written again is the most recent, not the oldest"
    );
    assert!(store.channel("C2").is_none(), "so C2 is the one that went");
    store.forget("C9");
    assert_eq!(
        store.held_channels(),
        MAX_HELD_CHANNELS - 1,
        "forget releases one"
    );
}
