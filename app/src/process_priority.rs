//! Raises the game's process priority while its window has focus.
//!
//! A focused game competes with background work for CPU time, which shows as uneven frame
//! times. The priority follows window focus: it drops back to normal once the window loses focus,
//! so the game never starves other programs while it is in the background.

/// The scheduling classes the game moves between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PriorityClass {
    /// The operating system default.
    Normal,
    /// Above normal, below real time.
    High,
}

/// Setting this to `normal` keeps the process at normal priority.
const OVERRIDE_ENV: &str = "CINNABAR_PROCESS_PRIORITY";

/// Whether the environment turns the boost off.
fn boost_disabled() -> bool {
    static DISABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DISABLED.get_or_init(|| env_compat::var(OVERRIDE_ENV).is_ok_and(|value| value == "normal"))
}

/// The class a window with this focus state runs under.
pub(crate) const fn wanted(focused: bool) -> PriorityClass {
    if focused {
        PriorityClass::High
    } else {
        PriorityClass::Normal
    }
}

/// Moves the process to the class `focused` asks for, when it is not already there.
/// Platforms without a process priority class ignore it.
pub(crate) fn follow_focus(focused: bool) {
    #[cfg(windows)]
    {
        use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
        // `u8::MAX` until the first change, so the first focus event always applies.
        static APPLIED: AtomicU8 = AtomicU8::new(u8::MAX);
        let class = if boost_disabled() {
            PriorityClass::Normal
        } else {
            wanted(focused)
        };
        if APPLIED.swap(class as u8, Relaxed) != class as u8 && !set_process_class(class) {
            bevy::log::debug!(?class, "the process priority class was not changed");
        }
    }
    #[cfg(not(windows))]
    let _ = focused;
}

/// Sets the current process's priority class; whether the system accepted it.
#[cfg(windows)]
fn set_process_class(class: PriorityClass) -> bool {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, HIGH_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, SetPriorityClass,
    };
    let flag = match class {
        PriorityClass::Normal => NORMAL_PRIORITY_CLASS,
        PriorityClass::High => HIGH_PRIORITY_CLASS,
    };
    // SAFETY: `GetCurrentProcess` returns a pseudo handle that is always valid for this process.
    unsafe { SetPriorityClass(GetCurrentProcess(), flag) != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_raises_the_class_and_losing_it_restores_normal() {
        assert_eq!(wanted(true), PriorityClass::High);
        assert_eq!(wanted(false), PriorityClass::Normal);
    }
}
