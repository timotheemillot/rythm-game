//! Horloge commune à toutes les mesures : frappes, son et images.

/// Nanosecondes. Sous Windows, c'est `QueryPerformanceCounter`, la même horloge que celle
/// dont WASAPI date les positions de la carte son.
#[cfg(windows)]
pub fn now_ns() -> i64 {
    use std::sync::OnceLock;
    use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    static FREQ: OnceLock<i64> = OnceLock::new();
    let freq = *FREQ.get_or_init(|| {
        let mut f = 0;
        unsafe { QueryPerformanceFrequency(&mut f) };
        f.max(1)
    });
    let mut t = 0;
    unsafe { QueryPerformanceCounter(&mut t) };
    (t as i128 * 1_000_000_000 / freq as i128) as i64
}

#[cfg(not(windows))]
pub fn now_ns() -> i64 {
    use std::{sync::OnceLock, time::Instant};
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as i64
}

/// Réserve du temps processeur au jeu face aux autres programmes.
pub fn raise_process_priority() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::*;
        SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
    }
}
