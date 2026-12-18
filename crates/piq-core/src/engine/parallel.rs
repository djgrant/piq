use std::sync::atomic::{AtomicUsize, Ordering};

/// Maps items on several threads, returning results in input order.
///
/// Threads claim `batch` items at a time. `state` makes a value for each
/// thread to reuse, such as a read buffer. Short inputs run on the calling
/// thread, where starting others would cost more than it saves.
pub fn parallel_map<T: Sync, S, R: Send>(
    items: &[T],
    threads: usize,
    batch: usize,
    state: impl Fn() -> S + Sync,
    map: impl Fn(&mut S, &T) -> R + Sync,
) -> Vec<R> {
    let threads = threads.min(items.len().div_ceil(batch));
    if threads <= 1 {
        let mut state = state();
        return items.iter().map(|item| map(&mut state, item)).collect();
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let mut state = state();
        let mut done = vec![];
        loop {
            let start = next.fetch_add(batch, Ordering::Relaxed);
            if start >= items.len() {
                return done;
            }
            let end = (start + batch).min(items.len());
            let results: Vec<R> = items[start..end]
                .iter()
                .map(|i| map(&mut state, i))
                .collect();
            done.push((start, results));
        }
    };
    let mut batches = std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
        let mut batches = work();
        for thread in others {
            batches.extend(thread.join().expect("a worker thread panicked"));
        }
        batches
    });
    batches.sort_unstable_by_key(|(start, _)| *start);
    batches
        .into_iter()
        .flat_map(|(_, results)| results)
        .collect()
}
