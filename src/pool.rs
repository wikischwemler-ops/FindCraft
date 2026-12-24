//! Threads for the heavy work. They run below normal priority and leave processor cores free, so
//! the window, other programs and system-wide shortcuts stay quick during a search.
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::sync::OnceLock;

fn cores() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// Lowers (or restores) the priority of the current thread.
pub fn calm(on: bool) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL};
        SetThreadPriority(GetCurrentThread(), if on { THREAD_PRIORITY_BELOW_NORMAL } else { THREAD_PRIORITY_NORMAL });
    }
    #[cfg(not(windows))]
    let _ = on;
}

pub fn build(threads: usize) -> ThreadPool {
    let make = |n| ThreadPoolBuilder::new().num_threads(n).start_handler(|_| calm(true)).build();
    make(threads).or_else(|_| make(1)).expect("no threads")
}

/// For one search: reads and compares files. Each search has its own threads, so a new one does
/// not wait until a stopped one is through with its last big file.
pub fn search() -> ThreadPool {
    build((cores() / 2).max(2))
}

/// Sorts hits. Apart from the search, or a sort would wait until the search is over.
pub fn sort() -> &'static ThreadPool {
    static POOL: OnceLock<ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| build((cores() / 4).max(1)))
}

/// For one scan: mostly waits for the disk.
pub fn scan() -> ThreadPool {
    build((cores() / 2).clamp(2, 16))
}
