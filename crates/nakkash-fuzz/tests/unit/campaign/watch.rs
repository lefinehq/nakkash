//! Unit tests for `src/campaign/watch.rs`: a run stops on critical
//! pressure and on swap added past its limit, and on nothing else.

use super::*;

/// A watch that started at `start`, holding swap added to `limit_mib`.
fn watch(start: Option<Swap>, limit_mib: u64) -> Watch {
    Watch {
        start,
        page: 4096,
        limit: limit_mib * MIB,
    }
}

#[test]
fn swap_added_past_the_limit_stops_the_run() {
    let w = watch(Some(Swap::Used(100 * MIB)), 64);
    assert_eq!(w.judge(Some(Swap::Used(164 * MIB)), Pressure::Normal), None);
    assert_eq!(
        w.judge(Some(Swap::Used(166 * MIB)), Pressure::Normal),
        Some(Stop::Swap { grown_mib: 66.0 })
    );
    // Swap given back is no reason.
    assert_eq!(w.judge(Some(Swap::Used(0)), Pressure::Warning), None);
}

#[test]
fn pages_written_out_count_by_the_page() {
    let w = watch(Some(Swap::Pages { ins: 0, outs: 0 }), 1);
    let quarter = Swap::Pages {
        ins: 9_999,
        outs: 64,
    };
    assert_eq!(w.judge(Some(quarter), Pressure::Normal), None);
    let more = Swap::Pages { ins: 0, outs: 512 };
    assert_eq!(
        w.judge(Some(more), Pressure::Normal),
        Some(Stop::Swap { grown_mib: 2.0 })
    );
}

#[test]
fn critical_pressure_stops_the_run_even_without_swap_figures() {
    assert_eq!(
        watch(None, 64).judge(None, Pressure::Critical),
        Some(Stop::Pressure)
    );
    // Warning alone does not.
    assert_eq!(watch(None, 64).judge(None, Pressure::Warning), None);
}

#[test]
fn unknown_or_mismatched_swap_figures_stop_nothing() {
    let w = watch(Some(Swap::Used(0)), 0);
    assert_eq!(w.judge(None, Pressure::Normal), None);
    assert_eq!(
        w.judge(Some(Swap::Pages { ins: 0, outs: 9 }), Pressure::Normal),
        None
    );
}
