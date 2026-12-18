use std::sync::OnceLock;

use super::*;

const MIB: u64 = 1 << 20;

/// A device to make buffers on, or `None` on a machine without a GPU,
/// where the tests are skipped.
fn device() -> Option<&'static wgpu::Device> {
    static DEVICE: OnceLock<Option<wgpu::Device>> = OnceLock::new();
    DEVICE
        .get_or_init(|| match crate::device::open() {
            Ok(opened) => Some(opened.device),
            Err(refusal) => {
                eprintln!("skipped: {refusal}");
                None
            }
        })
        .as_ref()
}

fn pool(budget: u64) -> Arc<Pool> {
    Arc::new(Pool::new(budget))
}

#[test]
fn a_new_buffer_past_the_budget_drops_the_idle_ones_idle_longest_first() {
    let Some(device) = device() else { return };
    let pool = pool(10 * MIB);
    let (a, b, c) = (
        Pooled::new(&pool, device, 4 * MIB, Kind::Storage),
        Pooled::new(&pool, device, 3 * MIB, Kind::Storage),
        Pooled::new(&pool, device, 2 * MIB, Kind::Storage),
    );
    drop((a, b, c));
    assert_eq!(pool.held().held, 9 * MIB);
    assert_eq!(pool.held().idle, 9 * MIB);
    assert!(!pool.pressed(), "nothing was dropped yet");
    // 5 MiB more passes the 10 MiB budget by 4: the 4 MiB buffer, idle
    // longest, goes; the 3 and 2 MiB ones stay.
    let d = Pooled::new(&pool, device, 5 * MIB, Kind::Storage);
    let held = pool.held();
    assert_eq!((held.held, held.idle), (10 * MIB, 5 * MIB));
    assert!(pool.pressed(), "the recorded work is submitted next");
    assert!(!pool.pressed(), "asked once");
    // The 3 MiB buffer is still there to reuse: nothing more is made.
    let e = Pooled::new(&pool, device, 3 * MIB, Kind::Storage);
    assert_eq!(pool.held().held, 10 * MIB);
    drop((d, e));
}

#[test]
fn buffers_in_use_are_never_dropped_and_the_peak_shows_past_the_budget() {
    let Some(device) = device() else { return };
    let pool = pool(4 * MIB);
    let a = Pooled::new(&pool, device, 3 * MIB, Kind::Storage);
    let b = Pooled::new(&pool, device, 3 * MIB, Kind::Storage);
    let held = pool.held();
    assert_eq!(
        (held.held, held.peak, held.budget),
        (6 * MIB, 6 * MIB, 4 * MIB)
    );
    // Given back past the budget, a buffer is dropped, not kept idle.
    drop(a);
    assert_eq!((pool.held().held, pool.held().idle), (3 * MIB, 0));
    assert!(pool.pressed());
    drop(b);
    assert_eq!((pool.held().held, pool.held().idle), (3 * MIB, 3 * MIB));
    assert_eq!(pool.held().peak, 6 * MIB);
}

#[test]
fn trimming_lets_the_idle_buffers_go_down_to_what_is_kept() {
    let Some(device) = device() else { return };
    let pool = pool(64 * MIB);
    let buffers: Vec<Pooled> = (1..=4)
        .map(|n| Pooled::new(&pool, device, n * MIB, Kind::Storage))
        .collect();
    drop(buffers);
    assert_eq!(pool.held().idle, 10 * MIB);
    // Idle longest first: 1, 2 and 3 MiB go, 4 stays.
    pool.trim(5 * MIB);
    assert_eq!((pool.held().held, pool.held().idle), (4 * MIB, 4 * MIB));
    pool.trim(0);
    assert_eq!(pool.held().held, 0);
}

#[test]
fn a_frame_counts_the_most_its_thread_held_at_once() {
    let Some(device) = device() else { return };
    let pool = pool(64 * MIB);
    // On a thread of its own, so no other test's buffers count.
    let peak = std::thread::scope(|s| {
        s.spawn(|| {
            let before = Pooled::new(&pool, device, 8 * MIB, Kind::Storage);
            frame_start();
            let a = Pooled::new(&pool, device, 2 * MIB, Kind::Storage);
            let b = Pooled::new(&pool, device, 3 * MIB, Kind::Readback);
            drop(a);
            let c = Pooled::new(&pool, device, MIB, Kind::Storage);
            drop((b, c, before));
            frame_peak()
        })
        .join()
        .unwrap()
    });
    assert_eq!(
        peak,
        5 * MIB,
        "the buffer taken before the frame is not its own"
    );
}

#[test]
fn a_buffer_in_use_when_the_device_reported_an_error_is_dropped_not_kept() {
    let Some(device) = device() else { return };
    let pool = pool(64 * MIB);
    let kept = Pooled::new(&pool, device, 2 * MIB, Kind::Storage);
    drop(kept);
    let in_use = Pooled::new(&pool, device, 3 * MIB, Kind::Storage);
    pool.faults().note_words("out of memory".to_owned());
    // The 3 MiB buffer may be one the device could not make: given back,
    // it goes.
    drop(in_use);
    let held = pool.held();
    assert_eq!((held.held, held.idle), (2 * MIB, 2 * MIB));
    // The next buffer taken lets the idle ones go first, once.
    let after = Pooled::new(&pool, device, MIB, Kind::Storage);
    assert_eq!((pool.held().held, pool.held().idle), (MIB, 0));
    drop(after);
    assert_eq!(pool.held().idle, MIB, "taken after the error: kept");
    assert_eq!(pool.faults().count(), 1);
    assert_eq!(pool.faults().first().as_deref(), Some("out of memory"));
}

#[test]
fn size_class_buckets_stay_monotonic_bounded_and_reuse_near_sizes() {
    let cap = 128 * MIB;
    let mut prev = 0u64;
    for bytes in [
        16u64,
        64,
        256,
        257,
        4096,
        4097,
        100_000,
        33_177_600,
        126 * MIB,
        cap,
    ] {
        let b = bucket(bytes, cap);
        assert!(b >= bytes && b <= cap, "bucket({bytes}) = {b}");
        assert!(b >= prev, "monotonic at {bytes}: {b} < {prev}");
        if bytes > 4096 {
            assert!(b * 8 <= bytes * 9, "overhead <= 12.5% for {bytes}: {b}");
        }
        prev = b;
    }
    let Some(device) = device() else { return };
    let pool = pool(64 * MIB);
    let a = Pooled::new(&pool, device, bucket(100_000, cap), Kind::Storage);
    let first_size = a.buffer().size();
    drop(a);
    let b = Pooled::new(&pool, device, bucket(102_000, cap), Kind::Storage);
    assert_eq!(b.buffer().size(), first_size);
    assert_eq!(pool.held().held, first_size);
}
