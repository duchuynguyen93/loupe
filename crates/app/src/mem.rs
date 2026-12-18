//! Process memory probe for the `--debug-footprint` flag. macOS `phys_footprint` includes GPU
//! (IOSurface) memory that RSS can miss; elsewhere it is a no-op.

/// Footprint in MB, `None` where it is not available.
#[cfg(target_os = "macos")]
pub fn footprint_mb() -> Option<u64> {
    let mut info = std::mem::MaybeUninit::<libc::rusage_info_v2>::uninit();
    // SAFETY: `proc_pid_rusage` writes a `rusage_info_v2` through the pointer when it returns 0;
    // the pointer cast matches the C API (`rusage_info_t` is `void *`).
    let rc = unsafe {
        libc::proc_pid_rusage(
            std::process::id().cast_signed(),
            libc::RUSAGE_INFO_V2,
            info.as_mut_ptr().cast(),
        )
    };
    if rc != 0 {
        return None;
    }
    // SAFETY: rc == 0, so the struct is initialised.
    let info = unsafe { info.assume_init() };
    Some(info.ri_phys_footprint / 1_048_576)
}

#[cfg(not(target_os = "macos"))]
pub fn footprint_mb() -> Option<u64> {
    None
}

/// One line for the debug log.
pub fn footprint_line() -> String {
    footprint_mb().map_or_else(
        || "footprint n/a".to_owned(),
        |mb| format!("footprint {mb} MB"),
    )
}

/// Debug output goes to stderr (the flags that use it are developer-only).
#[allow(clippy::print_stderr, reason = "developer debug flags log to stderr")]
pub fn debug_log(msg: &str) {
    eprintln!("{msg}");
}
