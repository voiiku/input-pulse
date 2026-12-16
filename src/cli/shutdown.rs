use std::{io::Write, thread};

pub(crate) fn install_panic_handler() {
    std::panic::set_hook(Box::new(|info| {
        // A separate shutdown thread keeps blocked diagnostics from delaying termination.
        if thread::Builder::new()
            .name("panic-shutdown".into())
            .spawn(|| force_exit(1))
            .is_ok()
        {
            let _ = writeln!(std::io::stderr(), "fatal {info}");
        }
        force_exit(1);
    }));
}

pub(super) fn force_exit(code: i32) -> ! {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    // SAFETY: Immediate process termination intentionally skips cleanup.
    unsafe {
        libc::_exit(code);
    }

    #[cfg(target_os = "windows")]
    {
        use winapi::um::processthreadsapi::{GetCurrentProcess, TerminateProcess};

        // SAFETY: The pseudo-handle always refers to the current process.
        unsafe {
            TerminateProcess(GetCurrentProcess(), code as u32);
        }
        std::process::abort();
    }
}
