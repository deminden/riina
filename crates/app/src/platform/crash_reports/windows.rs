//! Write a small dump when native code fails, for example in the playback
//! engine or a display driver. Dumps stay in the profile and are never sent.
use std::{
    fs::{self, File},
    io,
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    ptr,
    sync::{
        OnceLock,
        atomic::{AtomicPtr, AtomicU32, Ordering},
    },
};
use windows::{
    Win32::{
        Foundation::HANDLE,
        System::{
            Diagnostics::Debug::{
                EXCEPTION_POINTERS, MINIDUMP_EXCEPTION_INFORMATION, MiniDumpNormal,
                MiniDumpWithThreadInfo, MiniDumpWithUnloadedModules, MiniDumpWriteDump,
                SetUnhandledExceptionFilter,
            },
            Threading::{
                CreateEventW, GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, INFINITE,
                SetEvent, WaitForSingleObject,
            },
        },
    },
    core::BOOL,
};

const DIRECTORY: &str = "crashes";
const KEPT_DUMPS: usize = 5;
const WRITE_TIME_MS: u32 = 10_000;
/// Let Windows Error Reporting handle the failure as usual.
const CONTINUE_SEARCH: i32 = 0;

static REPORTER: OnceLock<Reporter> = OnceLock::new();

/// What the failing thread hands to the waiting one. A crash can come from an
/// exhausted stack or a damaged heap, so the failing thread allocates nothing.
struct Reporter {
    requested: Event,
    written: Event,
    failure: AtomicPtr<EXCEPTION_POINTERS>,
    thread: AtomicU32,
}

struct Event(HANDLE);

// SAFETY: event handles can be signalled and waited on from any thread.
unsafe impl Send for Event {}
// SAFETY: Windows synchronizes concurrent operations on the same event.
unsafe impl Sync for Event {}

impl Event {
    fn new() -> io::Result<Self> {
        // SAFETY: the defaults create an unnamed, automatically reset, unsignalled event.
        unsafe { CreateEventW(None, false, false, None) }
            .map(Self)
            .map_err(io::Error::from)
    }

    fn signal(&self) {
        // SAFETY: the reporter keeps the event for the process lifetime. The process
        // is already failing, so a refused signal only skips the dump.
        let _ = unsafe { SetEvent(self.0) };
    }

    fn wait(&self, milliseconds: u32) {
        // SAFETY: the reporter keeps the event for the process lifetime.
        unsafe { WaitForSingleObject(self.0, milliseconds) };
    }
}

/// Record native failures from now on. The player runs without this if it fails.
pub(crate) fn install(profile: &Path) {
    if let Err(error) = start(profile.join(DIRECTORY)) {
        crate::diagnostics::warn!("Native crash reports are unavailable: {error}");
    }
}

fn start(directory: PathBuf) -> io::Result<()> {
    let reporter = Reporter {
        requested: Event::new()?,
        written: Event::new()?,
        failure: AtomicPtr::new(ptr::null_mut()),
        thread: AtomicU32::new(0),
    };
    if REPORTER.set(reporter).is_err() {
        return Ok(());
    }
    let name = format!(
        "riina-{}-{}-{}.dmp",
        env!("CARGO_PKG_VERSION"),
        chrono::Utc::now().format("%Y%m%dT%H%M%SZ"),
        std::process::id(),
    );
    // This thread sleeps for the process lifetime, so it is not an application
    // task that shutdown should wait for or report.
    std::thread::Builder::new()
        .name("crash-reports".into())
        .spawn(move || {
            remove_old_dumps(&directory);
            write_when_requested(&directory, &name);
        })?;
    // SAFETY: the filter is a static function that reads only process-lifetime state.
    unsafe { SetUnhandledExceptionFilter(Some(record_failure)) };
    Ok(())
}

unsafe extern "system" fn record_failure(failure: *const EXCEPTION_POINTERS) -> i32 {
    if let Some(reporter) = REPORTER.get() {
        // SAFETY: the call only reads the failing thread's identifier.
        let thread = unsafe { GetCurrentThreadId() };
        reporter.thread.store(thread, Ordering::Relaxed);
        reporter
            .failure
            .store(failure.cast_mut(), Ordering::Release);
        reporter.requested.signal();
        reporter.written.wait(WRITE_TIME_MS);
    }
    CONTINUE_SEARCH
}

fn write_when_requested(directory: &Path, name: &str) {
    let Some(reporter) = REPORTER.get() else {
        return;
    };
    reporter.requested.wait(INFINITE);
    match write_dump(reporter, directory, name) {
        Ok(()) => crate::diagnostics::error!("Riina stopped in native code. Saved {name}"),
        Err(error) => {
            crate::diagnostics::error!("Riina stopped in native code. No dump was saved: {error}");
        }
    }
    reporter.written.signal();
}

fn write_dump(reporter: &Reporter, directory: &Path, name: &str) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    let file = File::create(directory.join(name))?;
    let failure = MINIDUMP_EXCEPTION_INFORMATION {
        ThreadId: reporter.thread.load(Ordering::Relaxed),
        ExceptionPointers: reporter.failure.load(Ordering::Acquire),
        ClientPointers: BOOL(0),
    };
    // SAFETY: the failing thread waits in the filter, so its exception record stays
    // live. The file and the initialized description outlive this synchronous call.
    unsafe {
        MiniDumpWriteDump(
            GetCurrentProcess(),
            GetCurrentProcessId(),
            HANDLE(file.as_raw_handle()),
            MiniDumpNormal | MiniDumpWithThreadInfo | MiniDumpWithUnloadedModules,
            Some(&raw const failure),
            None,
            None,
        )
    }
    .map_err(io::Error::from)
}

fn remove_old_dumps(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut dumps = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "dmp"))
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .collect::<Vec<_>>();
    dumps.sort_unstable();
    let excess = dumps.len().saturating_sub(KEPT_DUMPS);
    for (_, path) in dumps.drain(..excess) {
        if let Err(error) = fs::remove_file(path) {
            crate::diagnostics::warn!("Could not remove an old crash dump: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riina_test_support::TempDir;
    use std::process::Command;
    use windows::Win32::System::Diagnostics::Debug::{
        RaiseException, SEM_NOGPFAULTERRORBOX, SetErrorMode,
    };

    #[test]
    fn a_native_failure_leaves_a_dump_in_the_profile() -> Result<(), Box<dyn std::error::Error>> {
        const PROFILE: &str = "RIINA_TEST_CRASH_PROFILE";
        if let Some(profile) = std::env::var_os(PROFILE) {
            install(Path::new(&profile));
            // SAFETY: this disposable process fails on purpose, without an error dialog.
            unsafe {
                SetErrorMode(SEM_NOGPFAULTERRORBOX);
                RaiseException(0xE052_494E, 1, None);
            }
            return Ok(());
        }
        let profile = TempDir::new("crash-report")?;
        let status = Command::new(std::env::current_exe()?)
            .args(["--exact", "--nocapture"])
            .arg(concat!(
                "platform::crash_reports::native::tests::",
                "a_native_failure_leaves_a_dump_in_the_profile"
            ))
            .env(PROFILE, profile.path())
            .status()?;
        assert!(!status.success());
        let dumps = fs::read_dir(profile.path().join(DIRECTORY))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<Vec<_>>>()?;
        assert_eq!(dumps.len(), 1);
        assert!(fs::read(&dumps[0])?.starts_with(b"MDMP"));
        Ok(())
    }

    #[test]
    fn only_the_newest_dumps_are_kept() -> io::Result<()> {
        let directory = TempDir::new("crash-retention")?;
        for index in 0..KEPT_DUMPS + 2 {
            let file = File::create(directory.path().join(format!("{index}.dmp")))?;
            let written = std::time::SystemTime::UNIX_EPOCH
                + std::time::Duration::from_secs(1_000 + index as u64);
            file.set_modified(written)?;
        }
        fs::write(directory.path().join("notes.txt"), "kept")?;
        remove_old_dumps(directory.path());
        assert!(!directory.path().join("1.dmp").exists());
        assert!(directory.path().join("2.dmp").exists());
        assert!(directory.path().join("notes.txt").exists());
        assert_eq!(fs::read_dir(directory.path())?.count(), KEPT_DUMPS + 1);
        Ok(())
    }
}
