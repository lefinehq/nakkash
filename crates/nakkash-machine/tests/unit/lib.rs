use super::parse::{self, Psi};
use super::*;

#[test]
fn meminfo_figures_are_kib_turned_to_bytes() {
    let text = "MemTotal:       65011712 kB\nMemFree:  1024 kB\nMemAvailable:   38797312 kB\n";
    assert_eq!(
        parse::meminfo_bytes(text, "MemTotal"),
        Some(65_011_712 * 1024)
    );
    assert_eq!(
        parse::meminfo_bytes(text, "MemAvailable"),
        Some(38_797_312 * 1024)
    );
    assert_eq!(parse::meminfo_bytes(text, "Mem"), None);
}

#[test]
fn io_and_vmstat_lines_are_read_by_key() {
    let io = "rchar: 10\nwchar: 20\nread_bytes: 4096\nwrite_bytes: 0\ncancelled_write_bytes: 0\n";
    assert_eq!(parse::keyed(io, "write_bytes"), Some(0));
    assert_eq!(parse::keyed(io, "read_bytes"), Some(4096));
    let vmstat = "pswpin 12\npswpout 34\n";
    assert_eq!(parse::keyed(vmstat, "pswpout"), Some(34));
    assert_eq!(parse::keyed(vmstat, "pswp"), None);
}

#[test]
fn a_cgroup_without_a_limit_says_max() {
    assert_eq!(parse::limit("max\n"), None);
    assert_eq!(parse::limit("9307357184\n"), Some(9_307_357_184));
    assert_eq!(parse::cgroup_path("0::/box/job-12\n"), Some("/box/job-12"));
    assert_eq!(parse::cgroup_path("1:memory:/x\n"), None);
}

/// What a new process could have: the system's figure, and inside a
/// cgroup with a limit the room left under it, whichever is less.
#[test]
fn available_memory_is_the_least_of_the_system_and_the_cgroup() {
    let meminfo = "MemTotal: 1000 kB\nMemAvailable: 400 kB\n";
    let kib = |n: u64| Some(n * 1024);
    assert_eq!(parse::available(meminfo, None, None), kib(400));
    assert_eq!(
        parse::available(meminfo, Some("102400\n"), Some("307200\n")),
        kib(200)
    );
    assert_eq!(
        parse::available(meminfo, Some("0\n"), Some("1024000\n")),
        kib(400)
    );
    // Over its limit, a cgroup has no room left.
    assert_eq!(
        parse::available(meminfo, Some("409600\n"), Some("307200\n")),
        Some(0)
    );
    // No limit, or a cgroup file that does not read: the system's figure.
    assert_eq!(
        parse::available(meminfo, Some("102400\n"), Some("max\n")),
        kib(400)
    );
    assert_eq!(
        parse::available(meminfo, Some("lots"), Some("307200\n")),
        kib(400)
    );
    assert_eq!(parse::available(meminfo, None, Some("307200\n")), kib(400));
    assert_eq!(parse::available("MemTotal: 1000 kB\n", None, None), None);
}

#[test]
fn stall_information_reads_as_pressure() {
    let calm = "some avg10=0.00 avg60=0.00 avg300=0.00 total=3013461757\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=2716339398\n";
    let psi = Psi::parse(calm).expect("parsed");
    assert_eq!(psi.pressure(), Pressure::Normal);
    let some = Psi::parse(
        "some avg10=12.5 avg60=1 avg300=0 total=1\nfull avg10=1.0 avg60=0 avg300=0 total=1\n",
    );
    assert_eq!(some.map(Psi::pressure), Some(Pressure::Warning));
    let full = Psi::parse(
        "some avg10=40 avg60=1 avg300=0 total=1\nfull avg10=7.5 avg60=0 avg300=0 total=1\n",
    );
    assert_eq!(full.map(Psi::pressure), Some(Pressure::Critical));
    assert_eq!(Psi::parse("nothing"), None);
}

#[test]
fn shares_of_memory_read_as_pressure() {
    assert_eq!(parse::used_pressure(50, 100), Pressure::Normal);
    assert_eq!(parse::used_pressure(86, 100), Pressure::Warning);
    assert_eq!(parse::used_pressure(96, 100), Pressure::Critical);
    assert_eq!(parse::available_pressure(50, 100), Pressure::Normal);
    assert_eq!(parse::available_pressure(8, 100), Pressure::Warning);
    assert_eq!(parse::available_pressure(4, 100), Pressure::Critical);
    assert_eq!(parse::kernel_level(1), Pressure::Normal);
    assert_eq!(parse::kernel_level(2), Pressure::Warning);
    assert_eq!(parse::kernel_level(4), Pressure::Critical);
}

const GIB: u64 = 1 << 30;

/// The table of the default budget: a quarter of memory at most, and at
/// least 4 GiB or 2 GiB for each thread, whichever is more, below it.
#[rstest::rstest]
// The render machine (62 GiB) on all 14 cores: the quarter, 15.5 GiB.
#[case::the_render_machine_on_14_threads(Some(62 * GIB), 14, 31 * GIB / 2)]
// The same machine's 2-core jobs keep 4 GiB.
#[case::the_render_machine_on_2_threads(Some(62 * GIB), 2, 4 * GIB)]
// The 36 GiB workstation on its 10 performance cores: 9 GiB.
#[case::the_workstation_on_10_threads(Some(36 * GIB), 10, 9 * GIB)]
#[case::the_workstation_on_1_thread(Some(36 * GIB), 1, 4 * GIB)]
// Three threads ask for 6 GiB, within the workstation's quarter.
#[case::the_workstation_on_3_threads(Some(36 * GIB), 3, 6 * GIB)]
// An 8 GiB machine: its quarter, however many threads.
#[case::an_8_gib_machine_on_1_thread(Some(8 * GIB), 1, 2 * GIB)]
#[case::an_8_gib_machine_on_8_threads(Some(8 * GIB), 8, 2 * GIB)]
#[case::half_a_gib(Some(512 * MIB), 4, 128 * MIB)]
// Memory not known: 1 GiB, however many threads.
#[case::memory_not_known(None, 1, DEFAULT_BUDGET_UNKNOWN)]
#[case::memory_not_known_on_14_threads(None, 14, DEFAULT_BUDGET_UNKNOWN)]
// No thread reads as one.
#[case::no_thread(Some(62 * GIB), 0, 4 * GIB)]
// More threads than any machine: never past the quarter, never wrapped.
#[case::threads_past_counting(Some(62 * GIB), usize::MAX, 31 * GIB / 2)]
fn the_default_budget_grows_with_the_threads_within_a_quarter_of_memory(
    #[case] memory: Option<u64>,
    #[case] threads: usize,
    #[case] budget: u64,
) {
    assert_eq!(budget_for(memory, threads), budget);
}

#[test]
fn the_default_budget_of_this_machine_is_its_table_s() {
    for threads in [1, 2, 10] {
        assert_eq!(default_budget(threads), budget_for(memory(), threads));
        assert!(default_budget(threads) > 0);
    }
}

proptest::proptest! {
    /// Runs of one or two threads keep the budget they had before it grew
    /// with the threads: a quarter of memory, at most 4 GiB.
    #[test]
    fn one_or_two_threads_keep_the_budget_they_had(
        memory in proptest::option::of(0u64..=1 << 50),
        threads in 1usize..=2,
    ) {
        let before = memory.map_or(DEFAULT_BUDGET_UNKNOWN, |m| (m / 4).min(4 * GIB));
        proptest::prop_assert_eq!(budget_for(memory, threads), before);
    }

    /// The budget never passes a quarter of memory, never falls below what
    /// one thread had, and never falls as threads are added.
    #[test]
    fn the_budget_is_bounded_and_grows_with_the_threads(
        memory in 0u64..=1 << 50,
        threads in 0usize..=4096,
    ) {
        let budget = budget_for(Some(memory), threads);
        proptest::prop_assert!(budget <= memory / 4);
        proptest::prop_assert!(budget >= budget_for(Some(memory), 1));
        proptest::prop_assert!(budget_for(Some(memory), threads + 1) >= budget);
    }
}

#[test]
fn swap_changes_read_as_a_line() {
    let before = Swap::Pages { ins: 10, outs: 5 };
    let after = Swap::Pages { ins: 12, outs: 5 };
    assert_eq!(after.since(before), "2 pages in, 0 out (machine-wide)");
    assert_eq!(
        Swap::Used(2 * MIB).since(Swap::Used(MIB)),
        "swap used +1.0 MiB (machine-wide, 2.0 MiB now)"
    );
    assert_eq!(Swap::Used(0).since(before), "unknown");
}

#[test]
fn swap_grown_counts_only_what_was_added() {
    let before = Swap::Pages { ins: 10, outs: 5 };
    // Pages read back in add no swap; pages written out do, by the page.
    assert_eq!(
        Swap::Pages { ins: 99, outs: 5 }.grown(before, 4096),
        Some(0)
    );
    assert_eq!(
        Swap::Pages { ins: 10, outs: 8 }.grown(before, 4096),
        Some(3 * 4096)
    );
    assert_eq!(
        Swap::Pages { ins: 10, outs: 8 }.grown(before, 16384),
        Some(3 * 16384)
    );
    // Swap used: the rise, and none when it fell.
    assert_eq!(
        Swap::Used(3 * MIB).grown(Swap::Used(MIB), 4096),
        Some(2 * MIB)
    );
    assert_eq!(Swap::Used(MIB).grown(Swap::Used(3 * MIB), 4096), Some(0));
    // Counts of two kinds say nothing.
    assert_eq!(Swap::Used(MIB).grown(before, 4096), None);
    assert_eq!(before.grown(Swap::Used(0), 4096), None);
}

#[test]
fn a_page_is_a_power_of_two_of_at_least_4_kib() {
    let page = page_size();
    assert!(page >= 4096 && page.is_power_of_two(), "{page}");
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
#[test]
fn the_machine_says_what_it_holds_and_what_was_used() {
    let memory = memory().expect("the system says how much memory it has");
    assert!(memory >= 256 * MIB, "{memory}");
    assert!(default_threads() >= 1);
    // Only that it reads; any level is possible on a busy machine.
    let _ = pressure();
    // Linux and Windows say what a new process could have; macOS keeps no
    // figure.
    let free = available();
    assert_eq!(free.is_some(), !cfg!(target_os = "macos"), "{free:?}");
    assert!(free.is_none_or(|free| free <= memory), "{free:?}");
    // Touch some memory so the peak is above nothing.
    let held = vec![1u8; 8 << 20];
    let usage = usage();
    assert!(usage.peak_resident >= held.len() as u64, "{usage:?}");
    // Windows counts what goes to storage with what goes to a pipe, and
    // memory promised with what it has written out.
    assert_eq!(usage.written.is_some(), !cfg!(windows), "{usage:?}");
    assert_eq!(swap().is_some(), !cfg!(windows));
    let resident = resident().expect("the system says what is resident");
    assert!(
        resident >= held.len() as u64 && resident <= usage.peak_resident.max(resident),
        "{resident}"
    );
}

#[cfg(unix)]
#[test]
fn a_child_is_read_by_its_id_and_counted_once_waited_for() {
    let before = children_usage();
    let mut child = std::process::Command::new("sh")
        .args([
            "-c",
            "i=0; while [ $i -lt 20000 ]; do i=$((i+1)); done; sleep 1",
        ])
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let resident = resident_of(child.id()).expect("the system says what a child holds");
    assert!(resident > 0);
    assert!(child.wait().unwrap().success());
    // Gone, the child holds nothing the system reports.
    assert_eq!(resident_of(child.id()), None);
    let after = children_usage();
    assert!(
        after.user + after.system > before.user + before.system,
        "{after:?}"
    );
}

/// This process, asked for by its id as a child is, holds memory; an id no
/// process has holds none.
#[cfg(windows)]
#[test]
fn a_process_is_read_by_its_id() {
    let resident = resident_of(std::process::id()).expect("the system says what we hold");
    assert!(resident > 0);
    // Ids are multiples of four.
    assert_eq!(resident_of(u32::MAX), None);
}

#[test]
fn an_environment_cap_limits_the_default_threads() {
    // A job runner caps its child's threads in the environment: the
    // default keeps under it, and a cap that does not read changes nothing.
    assert_eq!(capped(12, Some("2")), 2);
    assert_eq!(capped(12, Some(" 5 ")), 5);
    assert_eq!(capped(4, Some("16")), 4);
    assert_eq!(capped(12, Some("0")), 12);
    assert_eq!(capped(12, Some("many")), 12);
    assert_eq!(capped(12, None), 12);
    assert_eq!(capped(0, None), 1);
}

/// The free space of an existing folder's file system is known on every
/// system the project runs on, and none for a path that does not exist or
/// cannot be named to the system.
#[test]
fn free_space_is_known_for_an_existing_folder_only() {
    let here = std::env::temp_dir();
    let free = free_space(&here);
    #[cfg(any(unix, windows))]
    assert!(free.is_some_and(|bytes| bytes > 0), "{free:?}");
    let _ = free;
    assert_eq!(free_space(&here.join("nakkash-no-such-folder/below")), None);
    assert_eq!(free_space(std::path::Path::new("a\0b")), None);
}

/// A system is named by the versions of its parts, in order; a part the
/// system left blank leaves the whole unknown, never named by the rest.
#[rstest::rstest]
#[case::macos([("macOS", "26.3"), ("build", "25D125")], Some("macOS 26.3, build 25D125"))]
#[case::linux(
    [("glibc", "2.39"), ("Linux", "6.8.0-49-generic")],
    Some("glibc 2.39, Linux 6.8.0-49-generic")
)]
#[case::trimmed([("macOS", " 26.3\n"), ("build", "25D125 ")], Some("macOS 26.3, build 25D125"))]
#[case::blank_version([("macOS", ""), ("build", "25D125")], None)]
#[case::blank_build([("macOS", "26.3"), ("build", "  ")], None)]
#[case::blank_kernel([("glibc", "2.39"), ("Linux", "")], None)]
fn a_system_is_named_by_its_parts_or_unknown(
    #[case] parts: [(&str, &str); 2],
    #[case] named: Option<&str>,
) {
    assert_eq!(parse::system_name(parts).as_deref(), named);
}

/// A Linux system is named by its C library's version, its maths
/// library's content hash and its kernel's release; a blank hash leaves it
/// unknown, as a blank version does.
#[rstest::rstest]
#[case::named(
    "0123456789abcdef0123456789abcdef",
    Some("glibc 2.36, libm 0123456789abcdef0123456789abcdef, Linux 6.1.0-28-amd64")
)]
#[case::blank_hash("", None)]
fn a_linux_system_is_named_with_its_maths_library(#[case] libm: &str, #[case] named: Option<&str>) {
    let parts = [
        ("glibc", "2.36"),
        ("libm", libm),
        ("Linux", "6.1.0-28-amd64"),
    ];
    assert_eq!(parse::system_name(parts).as_deref(), named);
}

/// This machine names its system as its kind of system does, the same at
/// every call; with glibc, by the content of the maths library it loaded.
#[test]
fn this_machine_names_its_system() {
    let system = system();
    // Shown with `--nocapture`, to see what a machine names itself.
    eprintln!("system: {system:?}");
    #[cfg(target_os = "macos")]
    let prefix = Some("macOS ");
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let prefix = Some("glibc ");
    #[cfg(windows)]
    let prefix = Some("Windows build ");
    #[cfg(not(any(
        target_os = "macos",
        all(target_os = "linux", target_env = "gnu"),
        windows
    )))]
    let prefix: Option<&str> = None;
    match prefix {
        Some(prefix) => {
            let named = system.clone().expect("this system names itself");
            assert!(named.starts_with(prefix), "{named}");
            assert!(named.contains(", "), "{named}");
        }
        None => assert_eq!(system, None),
    }
    assert_eq!(super::system(), system);
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        let maths = loader::maths_library().expect("glibc's maths library is loaded");
        let libm = format!(", libm {:032x}, Linux ", maths.hash);
        assert!(
            system.as_deref().is_some_and(|s| s.contains(&libm)),
            "{system:?}"
        );
    }
}

/// Held while a test sets the process's thread limit, which every
/// fan-out in the process reads; tests that set none still run in
/// parallel.
static MACHINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Takes this test's turn at the process's thread limit.
pub(crate) fn machine_turn() -> std::sync::MutexGuard<'static, ()> {
    MACHINE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A thread limit is what [`threads`] gives, above the machine's own
/// threads too, until it is taken away and the machine's default holds again.
#[test]
fn a_thread_limit_is_what_every_part_works_on_until_taken_away() {
    let _turn = machine_turn();
    let before = thread_limit();
    set_thread_limit(NonZero::new(3));
    assert_eq!(thread_limit(), NonZero::new(3));
    assert_eq!(threads(), 3);
    // Above the machine too: `--threads` decides when given.
    set_thread_limit(NonZero::new(4096));
    assert_eq!(threads(), 4096);
    set_thread_limit(None);
    assert_eq!(thread_limit(), None);
    assert_eq!(threads(), default_threads());
    set_thread_limit(before);
}

/// A resolved path names the file, in a form that takes `/`.
#[test]
fn a_real_path_joins_with_slashes() {
    let dir = std::env::temp_dir().join(format!("nakkash-real-path-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::write(dir.join("in").join("a.txt"), "a").unwrap();
    let real = real_path(&dir.join("in").join("..")).unwrap();
    let named = format!("{}/in/a.txt", real.display());
    let read = std::fs::read(&named);
    let missing = real_path(&dir.join("none"));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(read.unwrap(), b"a", "{named}");
    assert!(missing.is_err());
}

/// A path the system reads another way without its mark keeps it.
#[cfg(windows)]
#[test]
fn a_marked_path_is_plain_only_where_it_names_the_same_file() {
    let plain = |path: &str| windows::plain(path.into()).display().to_string();
    assert_eq!(plain(r"\\?\C:\films\a.mov"), r"C:\films\a.mov");
    assert_eq!(plain(r"\\?\C:\"), r"C:\");
    assert_eq!(plain(r"\\?\UNC\nas\films\a.mov"), r"\\nas\films\a.mov");
    for kept in [r"\\?\C:\films\a.", r"\\?\C:\films\a ", r"C:\films"] {
        assert_eq!(plain(kept), kept);
    }
}

#[test]
fn a_library_without_an_extension_is_not_given_one() {
    let named = |path: &str| library_path(path.as_ref()).display().to_string();
    let stored = if cfg!(windows) {
        "codecs/2076cb."
    } else {
        "codecs/2076cb"
    };
    assert_eq!(named("codecs/2076cb"), stored);
    assert_eq!(named("codecs/openh264.dll"), "codecs/openh264.dll");
}
