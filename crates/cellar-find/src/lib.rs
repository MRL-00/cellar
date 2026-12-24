//! Case-insensitive search over the cells a grid has loaded.
//!
//! [`CellIndex`] joins every cell's case-folded text into one buffer, so a
//! keystroke costs one linear scan with no per-cell work. The scan is written
//! in Blood (`blood/find.blood`).

/// Closes each cell. Never valid in UTF-8, so no needle can match across it.
const CELL_END: u8 = 0xFF;

/// Bytes counted to learn which ones are rare in this result. Database text is
/// heavy in digits and repeated words, so a fixed English table guesses badly.
const FREQUENCY_SAMPLE: usize = 256 * 1024;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("the loaded rows hold more than 4 GB of text")]
pub struct IndexFull;

#[derive(Default)]
pub struct CellIndex {
    text: Vec<u8>,
    ends: Vec<u32>,
    /// How often each byte occurs near the start of `text`.
    frequency: Vec<u32>,
}

impl CellIndex {
    pub fn push(&mut self, cell: &str) -> Result<(), IndexFull> {
        let start = self.text.len();
        fold(cell, &mut self.text);
        self.text.push(CELL_END);
        if start < FREQUENCY_SAMPLE {
            self.frequency.resize(256, 0);
            for byte in &self.text[start..] {
                self.frequency[usize::from(*byte)] += 1;
            }
        }
        match u32::try_from(self.text.len()) {
            Ok(end) => {
                self.ends.push(end);
                Ok(())
            }
            Err(_) => {
                self.text.truncate(start);
                Err(IndexFull)
            }
        }
    }

    pub fn cells(&self) -> usize {
        self.ends.len()
    }

    pub fn text_bytes(&self) -> usize {
        self.text.len()
    }

    /// Indices of the cells containing `query`, in the order they were pushed.
    pub fn find(&self, query: &str) -> Vec<u32> {
        let mut needle = Vec::with_capacity(query.len());
        fold(query, &mut needle);
        if needle.is_empty() {
            return Vec::new();
        }
        #[cfg(blood_kernel)]
        if let Some(cells) = kernel::find(&self.text, &self.ends, &needle, self.rarest(&needle)) {
            return cells;
        }
        find_with_memchr(&self.text, &self.ends, &needle)
    }

    /// Offsets of the needle's two rarest bytes in this text.
    #[cfg(blood_kernel)]
    fn rarest(&self, needle: &[u8]) -> (usize, usize) {
        let count = |offset: &usize| self.frequency.get(usize::from(needle[*offset]));
        let first = (0..needle.len()).min_by_key(count).unwrap_or(0);
        let second = (0..needle.len())
            .filter(|offset| needle[*offset] != needle[first])
            .min_by_key(count)
            .unwrap_or(needle.len() - 1);
        (first, second)
    }

    /// [`Self::find`] without the Blood kernel: the fallback, the test oracle,
    /// and the benchmark's rival.
    pub fn find_with_memchr(&self, query: &str) -> Vec<u32> {
        let mut needle = Vec::with_capacity(query.len());
        fold(query, &mut needle);
        find_with_memchr(&self.text, &self.ends, &needle)
    }
}

/// Which search [`CellIndex::find`] runs in this build.
pub const fn engine() -> &'static str {
    if cfg!(blood_kernel) {
        "blood"
    } else {
        "memchr"
    }
}

fn fold(text: &str, out: &mut Vec<u8>) {
    if text.is_ascii() {
        let start = out.len();
        out.extend_from_slice(text.as_bytes());
        out[start..].make_ascii_lowercase();
        return;
    }
    let mut utf8 = [0; 4];
    for character in text.chars().flat_map(char::to_lowercase) {
        out.extend_from_slice(character.encode_utf8(&mut utf8).as_bytes());
    }
}

fn find_with_memchr(text: &[u8], ends: &[u32], needle: &[u8]) -> Vec<u32> {
    let mut cells = Vec::new();
    if needle.is_empty() {
        return cells;
    }
    let (mut cell, mut skip) = (0, 0);
    for at in memchr::memmem::find_iter(text, needle) {
        // Later matches in a cell that is already listed.
        if at < skip {
            continue;
        }
        while ends[cell] as usize <= at {
            // Doubling steps bracket a far cell; a near one costs a compare.
            let mut step = 1;
            while ends.get(cell + step).is_some_and(|end| *end as usize <= at) {
                cell += step;
                step *= 2;
            }
            cell += 1;
        }
        cells.push(cell as u32);
        skip = ends[cell] as usize;
    }
    cells
}

#[cfg(blood_kernel)]
mod kernel {
    unsafe extern "C" {
        fn cellar_find_cells(
            text: *const u8,
            text_len: usize,
            ends: *const u32,
            ends_len: usize,
            needle: *const u8,
            needle_len: usize,
            rare: u64,
            rarer: u64,
            out: *mut u32,
            out_len: usize,
        ) -> u64;
        fn blood_last_trap_code() -> i32;
    }

    /// `None` when this CPU cannot run the kernel or the kernel trapped.
    pub fn find(
        text: &[u8],
        ends: &[u32],
        needle: &[u8],
        rarest: (usize, usize),
    ) -> Option<Vec<u32>> {
        // Blood targets x86-64-v3 by default.
        #[cfg(target_arch = "x86_64")]
        if !(std::arch::is_x86_feature_detected!("avx2")
            && std::arch::is_x86_feature_detected!("bmi2")
            && std::arch::is_x86_feature_detected!("fma"))
        {
            return None;
        }
        let mut cells = vec![0; ends.len()];
        // SAFETY: each pointer comes from a live slice passed with its length.
        // `cells` is the only writable one and overlaps nothing. Blood checks
        // bounds itself and returns 0 with a trap code when a check fails.
        let (found, trap) = unsafe {
            let found = cellar_find_cells(
                text.as_ptr(),
                text.len(),
                ends.as_ptr(),
                ends.len(),
                needle.as_ptr(),
                needle.len(),
                rarest.0 as u64,
                rarest.1 as u64,
                cells.as_mut_ptr(),
                cells.len(),
            );
            (found, blood_last_trap_code())
        };
        if trap != 0 {
            return None;
        }
        cells.truncate(found as usize);
        Some(cells)
    }
}

#[cfg(test)]
mod tests {
    use super::CellIndex;

    fn index(cells: &[&str]) -> CellIndex {
        let mut index = CellIndex::default();
        for cell in cells {
            index.push(cell).expect("test data fits");
        }
        index
    }

    #[test]
    fn matches_ignore_case_and_stay_inside_one_cell() {
        let index = index(&["Ākonga", "ab", "", "cAB", "NULL"]);
        assert_eq!(index.find("AB"), [1, 3]);
        assert_eq!(index.find("āKON"), [0]);
        assert_eq!(index.find("bc"), [] as [u32; 0]);
        assert_eq!(index.find(""), [] as [u32; 0]);
    }

    #[test]
    fn kernel_agrees_with_memchr_at_every_alignment() {
        // A small alphabet makes near misses, repeats, and dense matches common.
        let mut state = 7_u64;
        let mut next = |bound: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) % bound
        };
        for _ in 0..3_000 {
            let mut word = |longest: u64| {
                let length = next(longest + 1);
                (0..length)
                    .map(|_| ["a", "B", "é"][next(3) as usize])
                    .collect::<String>()
            };
            let cells = (0..60).map(|_| word(45)).collect::<Vec<_>>();
            let index = index(&cells.iter().map(String::as_str).collect::<Vec<_>>());
            let query = word(5);
            let expected = cells
                .iter()
                .enumerate()
                .filter(|(_, cell)| {
                    !query.is_empty() && cell.to_lowercase().contains(&query.to_lowercase())
                })
                .map(|(position, _)| position as u32)
                .collect::<Vec<_>>();
            assert_eq!(index.find(&query), expected, "query {query:?} in {cells:?}");
            assert_eq!(index.find_with_memchr(&query), expected);
        }
    }
}
