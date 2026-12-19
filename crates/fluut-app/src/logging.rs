// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window's log (owner decision 2026-11-28).
//!
//! `fluutcam` writes its log to stderr and to `logs/fluutcam.log` in the
//! user data folder (`%LOCALAPPDATA%\FluutCAM` on Windows; see
//! [`fluut_core::crash::data_dir_from`]). Release builds on Windows have no
//! console, so the file is the log people can find and attach to an issue.
//! Each line goes to the file with its own write, so a hard crash (in a
//! graphics driver, say) still leaves the lines before it. At start the
//! previous log becomes `fluutcam.1.log`: two files are kept.
//!
//! `RUST_LOG` sets the detail, as for env_logger (`RUST_LOG=debug`,
//! `RUST_LOG=warn,wgpu_core=info`). Without it, [`DEFAULT_FILTER`] keeps the
//! log quiet. The log stays on the computer and holds no file contents.
//! Logging never stops the program from starting: when the folder cannot be
//! made, the log goes to stderr only.

use log::{Level, Log, Metadata, Record};
use std::fmt::Arguments;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The filter without `RUST_LOG`: warnings and errors from everything, and
/// info from FluutCAM's own crates. A directive matches every target that
/// starts with its name, so `fluut` takes in `fluut_core`, `fluut_app` and
/// the `fluutcam` program itself.
pub const DEFAULT_FILTER: &str = "warn,fluut=info";

/// The log of this run.
pub const FILE_NAME: &str = "fluutcam.log";

/// The log of the run before.
pub const PREVIOUS_FILE_NAME: &str = "fluutcam.1.log";

/// The filter text to use: `RUST_LOG` when it says something, else
/// [`DEFAULT_FILTER`].
pub fn filter_spec(rust_log: Option<&str>) -> &str {
    match rust_log.map(str::trim) {
        Some(s) if !s.is_empty() => s,
        _ => DEFAULT_FILTER,
    }
}

/// Builds the filter from `RUST_LOG`. A text that cannot be read gives the
/// default filter and the reason, to log once the logger is up.
pub fn build_filter(rust_log: Option<&str>) -> (env_filter::Filter, Option<String>) {
    let spec = filter_spec(rust_log);
    let mut b = env_filter::Builder::new();
    match b.try_parse(spec) {
        Ok(b) => (b.build(), None),
        Err(e) => (
            env_filter::Builder::new().parse(DEFAULT_FILTER).build(),
            Some(format!(
                "RUST_LOG={spec:?} cannot be read ({e}); using {DEFAULT_FILTER:?}"
            )),
        ),
    }
}

/// `<data dir>/logs`.
pub fn log_dir_from(data_dir: Option<PathBuf>) -> Option<PathBuf> {
    data_dir.map(|d| d.join("logs"))
}

/// The log folder of this user, or `None` when the data folder is unknown.
pub fn log_dir() -> Option<PathBuf> {
    log_dir_from(fluut_core::crash::data_dir_from(
        std::env::consts::OS,
        |k| std::env::var_os(k),
    ))
}

/// The log file of this user's window, or `None` when the data folder is
/// unknown. The crash watcher reads its end after a crash.
pub fn log_file() -> Option<PathBuf> {
    log_dir().map(|d| d.join(FILE_NAME))
}

/// Makes `dir`, moves the last log to [`PREVIOUS_FILE_NAME`] (replacing the
/// one before it) and opens a new [`FILE_NAME`]. When the last log cannot be
/// moved (another FluutCAM still writes it, say), the new lines are added to
/// its end instead of overwriting it.
pub fn open_in(dir: &Path) -> io::Result<(File, PathBuf)> {
    fs::create_dir_all(dir)?;
    let path = dir.join(FILE_NAME);
    let moved = !path.exists() || fs::rename(&path, dir.join(PREVIOUS_FILE_NAME)).is_ok();
    let file = if moved {
        File::create(&path)?
    } else {
        OpenOptions::new().append(true).open(&path)?
    };
    Ok((file, path))
}

/// `2026-11-28T09:05:03.250Z`: UTC, from milliseconds since 1970.
pub fn utc_time(unix_ms: u64) -> String {
    let secs = unix_ms / 1000;
    let days = secs / 86_400;
    let rem = secs % 86_400;
    // Days to a civil date (H. Hinnant, "chrono-Compatible Low-Level Date
    // Algorithms"), for dates from 1970 on.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        unix_ms % 1000
    )
}

/// One log line, ending in a newline.
pub fn format_line(unix_ms: u64, level: Level, target: &str, args: &Arguments<'_>) -> String {
    format!("{} {level:<5} {target}: {args}\n", utc_time(unix_ms))
}

/// The startup line about the graphics adapter the window uses.
pub fn adapter_line(info: &wgpu::AdapterInfo) -> String {
    let mut s = format!(
        "graphics adapter: {} ({:?}, {:?} backend",
        info.name, info.device_type, info.backend
    );
    match (info.driver.is_empty(), info.driver_info.is_empty()) {
        (true, true) => {}
        (false, true) => s.push_str(&format!(", driver {}", info.driver)),
        (true, false) => s.push_str(&format!(", driver {}", info.driver_info)),
        (false, false) => s.push_str(&format!(", driver {} {}", info.driver, info.driver_info)),
    }
    s.push(')');
    s
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

struct Logger {
    filter: env_filter::Filter,
    file: Option<Mutex<File>>,
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        self.filter.enabled(metadata)
    }

    fn log(&self, record: &Record<'_>) {
        if !self.filter.matches(record) {
            return;
        }
        let line = format_line(unix_ms(), record.level(), record.target(), record.args());
        // A failing write is dropped: logging must not stop the program.
        let _ = io::stderr().write_all(line.as_bytes());
        if let Some(file) = &self.file {
            let mut f = file.lock().unwrap_or_else(|e| e.into_inner());
            let _ = f.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {
        if let Some(file) = &self.file {
            let _ = file.lock().unwrap_or_else(|e| e.into_inner()).flush();
        }
    }
}

/// Starts the log (see the module text) and returns the log file, if any.
/// Call it first in `main`; a second call does nothing.
pub fn init() -> Option<PathBuf> {
    let rust_log = std::env::var("RUST_LOG").ok();
    let (filter, bad_filter) = build_filter(rust_log.as_deref());
    let max = filter.filter();
    let (file, path, file_error) = match log_dir().map(|d| open_in(&d)) {
        Some(Ok((f, p))) => (Some(Mutex::new(f)), Some(p), None),
        Some(Err(e)) => (None, None, Some(format!("no log file: {e}"))),
        None => (
            None,
            None,
            Some("no log file: the data folder is unknown".to_owned()),
        ),
    };
    if log::set_boxed_logger(Box::new(Logger { filter, file })).is_err() {
        return None;
    }
    log::set_max_level(max);
    for warning in bad_filter.iter().chain(&file_error) {
        log::warn!("{warning}");
    }
    log_panics();
    path
}

/// Adds the panic message to the log; the hook before it still runs.
fn log_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(non-text panic payload)".to_owned());
        match info.location() {
            Some(l) => log::error!("panic at {}:{}: {message}", l.file(), l.line()),
            None => log::error!("panic: {message}"),
        }
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::LevelFilter;

    /// The most detailed level [`DEFAULT_FILTER`] lets through for `target`.
    fn default_level_for(target: &str) -> LevelFilter {
        let (filter, _) = build_filter(None);
        [
            LevelFilter::Trace,
            LevelFilter::Debug,
            LevelFilter::Info,
            LevelFilter::Warn,
            LevelFilter::Error,
        ]
        .into_iter()
        .find(|l| {
            l.to_level().is_some_and(|level| {
                filter.enabled(&Metadata::builder().level(level).target(target).build())
            })
        })
        .unwrap_or(LevelFilter::Off)
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fluut-log-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn rust_log_wins_when_it_says_something() {
        assert_eq!(filter_spec(Some("debug")), "debug");
        assert_eq!(filter_spec(Some("  ")), DEFAULT_FILTER);
        assert_eq!(filter_spec(None), DEFAULT_FILTER);
    }

    #[test]
    fn default_filter_is_quiet_except_for_fluutcam() {
        assert_eq!(DEFAULT_FILTER, "warn,fluut=info");
        assert_eq!(default_level_for("fluut_core::session"), LevelFilter::Info);
        assert_eq!(default_level_for("fluut_app"), LevelFilter::Info);
        assert_eq!(default_level_for("fluutcam"), LevelFilter::Info);
        assert_eq!(default_level_for("wgpu_core::device"), LevelFilter::Warn);
        assert_eq!(default_level_for("eframe"), LevelFilter::Warn);
    }

    #[test]
    fn a_bad_rust_log_falls_back_to_the_default() {
        let (f, why) = build_filter(Some("fluut=loud"));
        assert!(why.is_some_and(|w| w.contains("fluut=loud")));
        assert_eq!(f.filter(), LevelFilter::Info);
        let (f, why) = build_filter(Some("debug"));
        assert!(why.is_none());
        assert_eq!(f.filter(), LevelFilter::Debug);
    }

    #[test]
    fn logs_live_in_the_data_folder() {
        assert_eq!(
            log_dir_from(Some("/L/FluutCAM".into())),
            Some(PathBuf::from("/L/FluutCAM/logs"))
        );
        assert_eq!(log_dir_from(None), None);
    }

    #[test]
    fn start_keeps_the_previous_log_and_drops_the_one_before() {
        let dir = temp("rotate");
        for run in ["first", "second", "third"] {
            let (mut f, p) = open_in(&dir).unwrap();
            assert_eq!(p, dir.join(FILE_NAME));
            f.write_all(run.as_bytes()).unwrap();
        }
        assert_eq!(fs::read_to_string(dir.join(FILE_NAME)).unwrap(), "third");
        assert_eq!(
            fs::read_to_string(dir.join(PREVIOUS_FILE_NAME)).unwrap(),
            "second"
        );
        let mut names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, [PREVIOUS_FILE_NAME, FILE_NAME]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_that_cannot_be_made_is_an_error_not_a_panic() {
        let dir = temp("blocked");
        fs::create_dir_all(dir.parent().unwrap()).unwrap();
        fs::write(&dir, "a file, not a folder").unwrap();
        assert!(open_in(&dir.join("logs")).is_err());
        fs::remove_file(&dir).unwrap();
    }

    #[test]
    fn times_are_utc() {
        assert_eq!(utc_time(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(utc_time(951_868_799_999), "2000-02-29T23:59:59.999Z");
        assert_eq!(utc_time(1_795_856_703_250), "2026-11-28T09:05:03.250Z");
        assert_eq!(utc_time(4_107_542_400_000), "2100-03-01T00:00:00.000Z");
    }

    #[test]
    fn a_line_names_time_level_and_target() {
        let line = format_line(
            0,
            Level::Info,
            "fluutcam",
            &format_args!("FluutCAM {}", "1.0"),
        );
        assert_eq!(
            line,
            "1970-01-01T00:00:00.000Z INFO  fluutcam: FluutCAM 1.0\n"
        );
    }

    #[test]
    fn the_adapter_line_names_name_type_backend_and_driver() {
        let mut info = wgpu::AdapterInfo::new(wgpu::DeviceType::IntegratedGpu, wgpu::Backend::Dx12);
        info.name = "Intel(R) Iris(R) Plus Graphics".to_owned();
        info.driver = "Intel".to_owned();
        info.driver_info = "31.0.101.2130".to_owned();
        assert_eq!(
            adapter_line(&info),
            "graphics adapter: Intel(R) Iris(R) Plus Graphics (IntegratedGpu, Dx12 backend, driver Intel 31.0.101.2130)"
        );
        let bare = wgpu::AdapterInfo {
            driver: String::new(),
            driver_info: String::new(),
            ..info
        };
        assert!(adapter_line(&bare).ends_with("Dx12 backend)"));
    }
}
