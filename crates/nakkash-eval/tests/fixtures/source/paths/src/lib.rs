//! Module files, found as the compiler finds them.

mod plain;
mod folder;

#[path = "elsewhere/moved.rs"]
mod moved;

mod outer {
    #[path = "deep.rs"]
    mod deep;
    mod inner;
}

#[cfg(unix)]
#[path = "../shared/unix.rs"]
mod unix;

#[cfg_attr(windows, path = "sys/windows.rs")]
mod sys;
