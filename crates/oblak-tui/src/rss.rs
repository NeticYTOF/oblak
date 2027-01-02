//! This process's resident set, for the diagnostics screen.
//!
//! ui-spec 10.16 asks for "current RSS of both processes". The sidecar reports its own (review-log
//! 482); this is the client's, and no other process can read it for us. Windows answers through
//! psapi's `GetProcessMemoryInfo`, declared here rather than pulled in as a dependency: it is one
//! call on one struct, and a crate for it would be a crate to keep up to date.
//!
//! Off Windows there is no answer and the row is left out, which is the same rule the sidecar
//! follows: a screen that says `rss 0 KB` is making a claim it cannot keep.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    /// PROCESS_MEMORY_COUNTERS, in the layout Windows defines for it. `usize` is the size the
    /// pointer-sized fields have on the target, which is what keeps this right on 32-bit builds.
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
    }

    pub fn kb() -> Option<u64> {
        let mut pmc = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
        };
        // SAFETY: the handle is this process, the struct is sized in `cb` and lives on this stack
        // frame for the length of the call, and nothing else touches it while the call runs.
        let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) };
        if ok == 0 {
            return None;
        }
        Some((pmc.working_set_size / 1024) as u64)
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn kb() -> Option<u64> {
        None
    }
}

/// This process's resident set in kilobytes, or `None` when the OS does not answer.
pub fn kb() -> Option<u64> {
    imp::kb()
}

#[cfg(test)]
mod tests {
    // A number nobody can predict, so the test says what has to be true of any real answer.
    #[test]
    fn the_process_knows_its_own_working_set() {
        #[cfg(windows)]
        {
            let kb = super::kb().expect("the OS answers on the platform this runs on");
            assert!(
                kb > 1024,
                "a running process holds a megabyte at least: {kb} KB"
            );
            assert!(kb < 8 * 1024 * 1024, "{kb} KB is not this process");
        }
        #[cfg(not(windows))]
        assert!(super::kb().is_none(), "no answer off Windows");
    }
}
