//! What Windows says of its memory, its job's limit, this process and a
//! volume's free space, and the mappings big blocks live in.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, FILETIME, HANDLE};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::JobObjects::{
    JOB_OBJECT_LIMIT, JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    QueryInformationJobObject,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
};
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows_sys::Win32::System::SystemInformation::{
    GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::{Pressure, Usage, parse};

/// The size of `T` as the calls that fill one ask for it.
fn size_of<T>() -> u32 {
    u32::try_from(std::mem::size_of::<T>()).unwrap_or(u32::MAX)
}

/// The machine's physical memory and how much of it is free, in bytes.
fn physical() -> Option<(u64, u64)> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>(),
        ..Default::default()
    };
    // SAFETY: the call writes one `MEMORYSTATUSEX` of the size it names
    // into the pointer, which points at one.
    let done = unsafe { GlobalMemoryStatusEx(&raw mut status) };
    (done != 0).then_some((status.ullTotalPhys, status.ullAvailPhys))
}

/// The memory limit of the job the process runs in, as a container sets
/// it, in bytes; `None` outside a job or in one without a limit.
fn job_limit() -> Option<u64> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // SAFETY: a null job names the one the process is in; the call writes
    // at most the size given into the pointer, which points at one such
    // structure, and takes a null for the length it wrote.
    let done = unsafe {
        QueryInformationJobObject(
            std::ptr::null_mut(),
            JobObjectExtendedLimitInformation,
            (&raw mut limits).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>(),
            std::ptr::null_mut(),
        )
    };
    if done == 0 {
        return None;
    }
    let set = |flag: JOB_OBJECT_LIMIT, bytes: usize| {
        (limits.BasicLimitInformation.LimitFlags & flag != 0)
            .then(|| u64::try_from(bytes).unwrap_or(u64::MAX))
    };
    let job = set(JOB_OBJECT_LIMIT_JOB_MEMORY, limits.JobMemoryLimit);
    let process = set(JOB_OBJECT_LIMIT_PROCESS_MEMORY, limits.ProcessMemoryLimit);
    job.into_iter().chain(process).min()
}

/// The machine's physical memory, or its job's limit when that is lower.
pub(crate) fn memory() -> Option<u64> {
    let (total, _) = physical()?;
    Some(job_limit().map_or(total, |limit| limit.min(total)))
}

/// The physical memory free now.
pub(crate) fn available() -> Option<u64> {
    physical().map(|(_, free)| free)
}

/// The pressure of the physical memory left.
pub(crate) fn pressure() -> Pressure {
    physical().map_or(Pressure::Normal, |(total, free)| {
        parse::available_pressure(free, total)
    })
}

/// The memory counters of `process`; `None` if it may not be asked.
fn counters(process: HANDLE) -> Option<PROCESS_MEMORY_COUNTERS> {
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>();
    // SAFETY: the call writes at most `size` bytes into the pointer, which
    // points at one structure of that size.
    let done = unsafe { GetProcessMemoryInfo(process, &raw mut counters, size) };
    (done != 0).then_some(counters)
}

/// This process: a constant that needs no closing.
fn this() -> HANDLE {
    // SAFETY: the call takes nothing and returns a constant.
    unsafe { GetCurrentProcess() }
}

/// The bytes of a count of them.
fn bytes(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// The memory this process holds resident, its working set.
pub(crate) fn resident() -> Option<u64> {
    counters(this()).map(|c| bytes(c.WorkingSetSize))
}

/// The working set of the process `pid`.
pub(crate) fn resident_of(pid: u32) -> Option<u64> {
    // SAFETY: the call takes values only; a process that is gone or not
    // ours to ask gives a null.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let held = counters(process).map(|c| bytes(c.WorkingSetSize));
    // SAFETY: the handle opened above, closed once.
    unsafe { CloseHandle(process) };
    held
}

/// A time counted in steps of 100 ns.
fn duration(time: FILETIME) -> Duration {
    let steps = u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    Duration::from_nanos(steps.saturating_mul(100))
}

/// What this process used. The system counts page faults of every kind
/// together, so those that read a page in are not known and stay 0, and what
/// is written to storage together with what goes to a pipe or a console.
pub(crate) fn usage() -> Usage {
    let zero = FILETIME::default();
    let (mut made, mut ended, mut system, mut user) = (zero, zero, zero, zero);
    // SAFETY: the call writes one time into each of the four pointers,
    // which point at one each.
    let timed = unsafe {
        GetProcessTimes(
            this(),
            &raw mut made,
            &raw mut ended,
            &raw mut system,
            &raw mut user,
        )
    };
    let (user, system) = match timed {
        0 => (Duration::ZERO, Duration::ZERO),
        _ => (duration(user), duration(system)),
    };
    Usage {
        user,
        system,
        peak_resident: counters(this()).map_or(0, |c| bytes(c.PeakWorkingSetSize)),
        major_faults: 0,
        written: None,
    }
}

/// `text` as the system takes it: UTF-16, ending in a zero.
fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// Reads the value `name` of the system's version, of the kind `kind`, into
/// `out`, and gives the bytes it took; `None` if it is not there, is of
/// another kind or is longer than `out`.
fn version_value<T>(name: &str, kind: REG_ROUTINE_FLAGS, out: &mut [T]) -> Option<usize> {
    let key = wide(OsStr::new(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"));
    let name = wide(OsStr::new(name));
    let mut size = u32::try_from(std::mem::size_of_val(out)).ok()?;
    // SAFETY: both names end in a zero; the call writes at most `size`
    // bytes into `out`, which holds as many, and takes a null for the kind
    // it read.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            kind,
            std::ptr::null_mut(),
            out.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    (status == ERROR_SUCCESS).then_some(usize::try_from(size).ok()?)
}

/// The system by its build and the update it has.
pub(crate) fn system() -> Option<String> {
    let mut build = [0_u16; 32];
    let size = version_value("CurrentBuild", RRF_RT_REG_SZ, &mut build)?;
    let build = String::from_utf16(build.get(..size / 2)?).ok()?;
    let mut update = [0_u32];
    version_value("UBR", RRF_RT_REG_DWORD, &mut update)?;
    parse::system_name([
        ("Windows build", build.trim_end_matches('\0')),
        ("update", &update[0].to_string()),
    ])
}

/// `real`, a path the system resolved, without the `\\?\` it puts before
/// one, when the path names the same file without it: the marked form takes
/// no `/`, and nothing else names a file so.
pub(crate) fn plain(real: PathBuf) -> PathBuf {
    let mut parts = real.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return real;
    };
    let mut plain = match prefix.kind() {
        Prefix::VerbatimDisk(drive) => OsString::from(format!("{}:", char::from(drive))),
        Prefix::VerbatimUNC(server, share) => {
            let mut root = OsString::from(r"\\");
            root.push(server);
            root.push(r"\");
            root.push(share);
            root
        }
        _ => return real,
    };
    plain.push(parts.as_path());
    // A name the system reads another way, as one that ends in a dot, is
    // only reached marked.
    match std::path::absolute(&plain) {
        Ok(read) if read.as_os_str() == plain => PathBuf::from(plain),
        _ => real,
    }
}

/// The size of a memory page, in bytes.
pub(crate) fn page_size() -> u64 {
    let mut info = SYSTEM_INFO::default();
    // SAFETY: the call writes one `SYSTEM_INFO` into the pointer, which
    // points at one.
    unsafe { GetSystemInfo(&raw mut info) };
    u64::from(info.dwPageSize)
}

/// The bytes free to this process, its user's quota counted, on the volume
/// holding the folder `path`, or the folder of the file `path`.
pub(crate) fn free_space(path: &Path) -> Option<u64> {
    // The call takes folders only.
    let real = std::fs::canonicalize(path).ok()?;
    let folder = if real.is_dir() {
        &*real
    } else {
        real.parent()?
    };
    let name = wide(folder.as_os_str());
    let mut free = 0;
    // SAFETY: `name` ends in a zero, `free` is ours to write, and the call
    // takes nulls for the counts not asked for.
    let done = unsafe {
        GetDiskFreeSpaceExW(
            name.as_ptr(),
            &raw mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (done != 0).then_some(free)
}

/// A fresh private mapping of `size` bytes, read and written, that reads as
/// zeros; null if the system has none.
pub(crate) fn map(size: usize) -> *mut u8 {
    // SAFETY: a mapping at an address the system picks touches no memory
    // the program holds.
    let at = unsafe {
        VirtualAlloc(
            std::ptr::null(),
            size,
            MEM_RESERVE | MEM_COMMIT,
            PAGE_READWRITE,
        )
    };
    at.cast()
}

/// Gives the mapping at `ptr` back to the system.
///
/// # Safety
/// `ptr` is a mapping [`map`] made, not used again.
pub(crate) unsafe fn unmap(ptr: *mut u8) {
    // SAFETY: the caller's mapping, which nothing reads again; the size is
    // 0, as releasing a whole mapping asks for. It cannot fail but for
    // arguments the process did not make.
    let _ = unsafe { VirtualFree(ptr.cast(), 0, MEM_RELEASE) };
}
