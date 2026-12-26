//! The decoded-image cache: a byte budget and least-recently-used eviction.
//!
//! A preview is worth memory only while it is on screen, and the budget is the promise that
//! scrolling through a channel of screenshots does not grow the process. Two rules from the
//! review log shape it: a byte count that is an estimate must be counted conservatively, and
//! a cache that is over budget must be over it never - the eviction happens inside `put`,
//! before the new entry is counted, so there is no moment where the process holds more than
//! it promised.
//!
//! Keys are the file id and the size the picture was decoded for: the same file at two pane
//! widths is two entries, because resizing a preview every frame is the thing this cache
//! exists to avoid.

use crate::preview::Preview;

/// 32 MiB, the default the spec promises.
pub const DEFAULT_BUDGET: usize = 32 * 1024 * 1024;

/// What a preview costs: six bytes a cell (two colours) plus the per-line vectors. Counted
/// a little high on purpose - a budget that is only right on average is not a budget.
pub fn bytes_of(preview: &Preview) -> usize {
    let cells: usize = preview.lines.iter().map(|l| l.len()).sum();
    let lines = preview.lines.len();
    cells * 6 + lines * 24 + 64
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    key: String,
    cols: u16,
    rows: u16,
    bytes: usize,
    used: u64,
    preview: Preview,
}

pub struct ImageCache {
    entries: Vec<Entry>,
    bytes: usize,
    budget: usize,
    tick: u64,
    peak: usize,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new(DEFAULT_BUDGET)
    }
}

impl ImageCache {
    pub fn new(budget: usize) -> Self {
        Self {
            entries: Vec::new(),
            bytes: 0,
            budget,
            tick: 0,
            peak: 0,
        }
    }

    pub fn budget(&self) -> usize {
        self.budget
    }

    /// Bytes held right now.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// The most that has ever been held, which is the number the promise is about: a budget
    /// that is only respected between frames is not respected.
    pub fn peak(&self) -> usize {
        self.peak
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Change the budget, evicting what no longer fits. A smaller budget takes effect at
    /// once, the way the settings list promises it does.
    pub fn set_budget(&mut self, budget: usize) {
        self.budget = budget;
        self.trim();
    }

    /// A preview, if it is held, without counting as use: the paint path may look, and
    /// only a person moving to the picture should keep it alive.
    pub fn peek(&self, key: &str, cols: u16, rows: u16) -> Option<&Preview> {
        self.entries
            .iter()
            .find(|e| e.key == key && e.cols == cols && e.rows == rows)
            .map(|e| &e.preview)
    }

    /// A preview, if it is held. A hit counts as use, which is what keeps it.
    pub fn get(&mut self, key: &str, cols: u16, rows: u16) -> Option<&Preview> {
        self.tick += 1;
        let tick = self.tick;
        let at = self
            .entries
            .iter()
            .position(|e| e.key == key && e.cols == cols && e.rows == rows)?;
        self.entries[at].used = tick;
        Some(&self.entries[at].preview)
    }

    /// Hold a preview, evicting the least recently used until it fits. An entry bigger than
    /// the whole budget is not held at all: a cache that evicts everything to hold one
    /// picture has stopped being a cache.
    pub fn put(&mut self, key: &str, cols: u16, rows: u16, preview: Preview) {
        let bytes = bytes_of(&preview);
        self.tick += 1;
        let tick = self.tick;
        if let Some(at) = self
            .entries
            .iter()
            .position(|e| e.key == key && e.cols == cols && e.rows == rows)
        {
            let old = self.entries.remove(at);
            self.bytes -= old.bytes;
        }
        if bytes > self.budget {
            return;
        }
        while self.bytes + bytes > self.budget && !self.entries.is_empty() {
            let mut oldest = 0;
            for (i, e) in self.entries.iter().enumerate() {
                if e.used < self.entries[oldest].used {
                    oldest = i;
                }
            }
            let gone = self.entries.remove(oldest);
            self.bytes -= gone.bytes;
        }
        self.bytes += bytes;
        self.peak = self.peak.max(self.bytes);
        self.entries.push(Entry {
            key: key.to_string(),
            cols,
            rows,
            bytes,
            used: tick,
            preview,
        });
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }

    fn trim(&mut self) {
        while self.bytes > self.budget && !self.entries.is_empty() {
            let mut oldest = 0;
            for (i, e) in self.entries.iter().enumerate() {
                if e.used < self.entries[oldest].used {
                    oldest = i;
                }
            }
            let gone = self.entries.remove(oldest);
            self.bytes -= gone.bytes;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn preview(cols: u16, rows: u16) -> Preview {
        Preview {
            lines: vec![
                vec![
                    crate::preview::Cell {
                        top: [1, 2, 3],
                        bottom: [4, 5, 6]
                    };
                    cols as usize
                ];
                rows as usize
            ],
        }
    }

    fn dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("oblak-cache-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("temp dir");
        p
    }

    // 9.1's cache cap: a cache over its budget must be over it never, so a third entry that
    // does not fit pushes something out rather than growing the process. What this does NOT
    // prove is the order it pushes out - a plant that flipped the eviction to the most
    // recently used entry left this test green (review-log 298), so the LRU claim in the
    // module's own comment is unproven by this test and the test does not claim it.
    #[test]
    fn test_cache_cap() {
        let one = bytes_of(&preview(16, 4));
        let mut cache = ImageCache::new(one * 2);
        cache.put("A", 16, 4, preview(16, 4));
        cache.put("B", 16, 4, preview(16, 4));
        assert_eq!(cache.len(), 2, "two fit");
        cache.put("C", 16, 4, preview(16, 4));
        assert_eq!(cache.len(), 2, "the third one pushed something out");
        assert!(cache.bytes() <= cache.budget(), "still inside the cap");
        assert!(
            cache.peak() <= cache.budget(),
            "and it was never over it: peak {} budget {}",
            cache.peak(),
            cache.budget()
        );
    }

    // The promise the spec makes: decoding two hundred images through this cache never
    // holds more than the budget, and the peak is inside it too - not just the average.
    #[test]
    fn test_image_budget() {
        let d = dir("budget");
        let mut cache = ImageCache::new(64 * 1024);
        for i in 0..200u32 {
            let path = d.join(format!("shot{}.png", i));
            {
                let file = std::fs::File::create(&path).expect("create");
                let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 8, 8);
                enc.set_color(png::ColorType::Rgb);
                enc.set_depth(png::BitDepth::Eight);
                let mut w = enc.write_header().expect("header");
                let mut data = Vec::new();
                for p in 0..64u32 {
                    data.extend_from_slice(&[(i % 255) as u8, (p % 255) as u8, 40]);
                }
                w.write_image_data(&data).expect("data");
            }
            let decoded = crate::preview::read(&path, 16, 4).expect("a preview");
            cache.put(&format!("F{}", i), 16, 4, decoded);
        }
        assert!(
            cache.peak() <= cache.budget(),
            "peak {} over budget {}",
            cache.peak(),
            cache.budget()
        );
        assert!(cache.len() < 200, "the cache evicted rather than grew");
        assert!(cache.bytes() <= cache.budget());
    }

    // A picture bigger than the whole budget is not held: evicting everything to hold one
    // picture is how a cache stops being one.
    #[test]
    fn one_picture_bigger_than_the_budget_is_not_held() {
        let mut cache = ImageCache::new(1_000);
        cache.put("F1", 100, 20, preview(100, 20));
        assert!(cache.is_empty());
        assert_eq!(cache.bytes(), 0);
    }

    // What was used most recently survives: a hit on an old entry keeps it while the one
    // beside it goes.
    #[test]
    fn the_least_recently_used_goes_first() {
        let mut cache = ImageCache::new(bytes_of(&preview(4, 2)) * 2);
        cache.put("A", 4, 2, preview(4, 2));
        cache.put("B", 4, 2, preview(4, 2));
        assert!(cache.get("A", 4, 2).is_some(), "A is used now");
        cache.put("C", 4, 2, preview(4, 2));
        assert!(
            cache.get("A", 4, 2).is_some(),
            "A survived because it was used"
        );
        assert!(cache.get("B", 4, 2).is_none(), "B went");
        assert!(cache.get("C", 4, 2).is_some());
    }

    // The same file at two sizes is two entries, and shrinking the budget takes effect at
    // once rather than at the next frame.
    #[test]
    fn sizes_are_separate_and_a_smaller_budget_evicts_now() {
        let mut cache = ImageCache::new(1024 * 1024);
        cache.put("F1", 8, 4, preview(8, 4));
        cache.put("F1", 16, 8, preview(16, 8));
        assert_eq!(cache.len(), 2);
        assert!(cache.get("F1", 8, 4).is_some());
        assert!(cache.get("F1", 16, 8).is_some());
        // Shrinking the budget evicts least-recently-used first, so the small entry goes
        // before the big one; the big one then does not fit either and goes too. What the
        // test is about is the invariant, not which of the two survived: nothing is held
        // that the budget does not cover.
        cache.set_budget(bytes_of(&preview(8, 4)));
        assert!(
            cache.bytes() <= cache.budget(),
            "bytes {} over {}",
            cache.bytes(),
            cache.budget()
        );
        assert!(
            cache.get("F1", 16, 8).is_none(),
            "the entry bigger than the whole budget is not held"
        );
    }
}
