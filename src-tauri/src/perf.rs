//! Timing lines and counters for Copy Diagnostics, so startup and refresh costs can be measured on
//! a real device and compared before and after a change (consolidated roadmap OBS-2).
//!
//! Only durations, counts and provider kinds are recorded: never an account id, label, email,
//! file name, or anything a provider sent.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static PROCESS_START: OnceLock<Instant> = OnceLock::new();
static FIRST_SNAPSHOT_LOGGED: AtomicBool = AtomicBool::new(false);

static FILE_WRITES: AtomicU64 = AtomicU64::new(0);
static FILE_WRITE_BYTES: AtomicU64 = AtomicU64::new(0);
static CREDENTIAL_OPS: AtomicU64 = AtomicU64::new(0);

/// Called first thing in `run()`; later calls keep the first instant.
pub fn mark_process_start() {
    let _ = PROCESS_START.set(Instant::now());
}

/// Time since [`mark_process_start`], or zero when it never ran (tests).
pub fn since_start() -> Duration {
    PROCESS_START.get().map_or(Duration::ZERO, Instant::elapsed)
}

/// Logs, once per process, how long after launch the page first asked for the dashboard: the
/// closest backend-side mark of "the window is up and loading data".
pub fn note_first_snapshot_request() {
    if !FIRST_SNAPSHOT_LOGGED.swap(true, Ordering::Relaxed) {
        crate::diagnostics::info(&format!(
            "Startup: first dashboard request {} after launch",
            format_duration(since_start())
        ));
    }
}

/// One private file written through `atomic_write_private`.
pub fn count_file_write(bytes: usize) {
    FILE_WRITES.fetch_add(1, Ordering::Relaxed);
    FILE_WRITE_BYTES.fetch_add(u64::try_from(bytes).unwrap_or(u64::MAX), Ordering::Relaxed);
}

/// One Keychain / Credential Manager entry opened for a read, write or delete.
pub fn count_credential_op() {
    CREDENTIAL_OPS.fetch_add(1, Ordering::Relaxed);
}

/// A snapshot of the process-wide counters; subtract two to get the work in between.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    pub file_writes: u64,
    pub file_write_bytes: u64,
    pub credential_ops: u64,
}

impl Counters {
    pub fn now() -> Self {
        Self {
            file_writes: FILE_WRITES.load(Ordering::Relaxed),
            file_write_bytes: FILE_WRITE_BYTES.load(Ordering::Relaxed),
            credential_ops: CREDENTIAL_OPS.load(Ordering::Relaxed),
        }
    }

    /// The work done since `earlier`. Other tasks running at the same time are included, so a
    /// figure is an upper bound for the measured span.
    pub fn since(self, earlier: Self) -> Self {
        Self {
            file_writes: self.file_writes.saturating_sub(earlier.file_writes),
            file_write_bytes: self
                .file_write_bytes
                .saturating_sub(earlier.file_write_bytes),
            credential_ops: self.credential_ops.saturating_sub(earlier.credential_ops),
        }
    }

    /// "3 file writes (12 KB), 9 sign-in store calls".
    pub fn describe(self) -> String {
        format!(
            "{} file writes ({}), {} sign-in store calls",
            self.file_writes,
            format_bytes(self.file_write_bytes),
            self.credential_ops
        )
    }
}

/// Named spans of a sequence, for one summary line.
pub struct Phases {
    started: Instant,
    last: Instant,
    parts: Vec<(&'static str, Duration)>,
}

impl Default for Phases {
    fn default() -> Self {
        Self::new()
    }
}

impl Phases {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            started: now,
            last: now,
            parts: Vec::new(),
        }
    }

    /// Ends the span named `name`, which began at the previous mark.
    pub fn mark(&mut self, name: &'static str) {
        let now = Instant::now();
        self.parts.push((name, now - self.last));
        self.last = now;
    }

    pub fn total(&self) -> Duration {
        self.last - self.started
    }

    /// "load 12 ms, sweep 3 ms".
    pub fn describe(&self) -> String {
        self.parts
            .iter()
            .map(|(name, spent)| format!("{name} {}", format_duration(*spent)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// "850 ms" below ten seconds, "12.3 s" above.
pub fn format_duration(duration: Duration) -> String {
    let ms = duration.as_millis();
    if ms < 10_000 {
        format!("{ms} ms")
    } else {
        format!("{:.1} s", duration.as_secs_f64())
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

/// Per-provider refresh times of one refresh wave, for its summary line.
#[derive(Debug, Default)]
pub struct WaveTimes {
    entries: Vec<(&'static str, Duration, bool)>,
}

impl WaveTimes {
    pub fn record(&mut self, provider: &'static str, spent: Duration, ok: bool) {
        self.entries.push((provider, spent, ok));
    }

    pub fn ok(&self) -> usize {
        self.entries.iter().filter(|(_, _, ok)| *ok).count()
    }

    pub fn failed(&self) -> usize {
        self.entries.len() - self.ok()
    }

    /// The slowest refresh of each provider, slowest first: "anthropic 1.9 s, openai 820 ms".
    pub fn slowest_by_provider(&self) -> String {
        let mut slowest: Vec<(&'static str, Duration)> = Vec::new();
        for (provider, spent, _) in &self.entries {
            match slowest.iter_mut().find(|(name, _)| name == provider) {
                Some((_, max)) => *max = (*max).max(*spent),
                None => slowest.push((provider, *spent)),
            }
        }
        slowest.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        slowest
            .iter()
            .map(|(name, spent)| format!("{name} {}", format_duration(*spent)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_switch_to_seconds_at_ten_seconds() {
        assert_eq!(format_duration(Duration::from_millis(0)), "0 ms");
        assert_eq!(format_duration(Duration::from_millis(9_999)), "9999 ms");
        assert_eq!(format_duration(Duration::from_millis(12_340)), "12.3 s");
    }

    #[test]
    fn bytes_round_up_to_whole_kilobytes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1025), "2 KB");
    }

    #[test]
    fn counters_subtract_without_underflow() {
        let later = Counters {
            file_writes: 5,
            file_write_bytes: 2048,
            credential_ops: 3,
        };
        let earlier = Counters {
            file_writes: 2,
            file_write_bytes: 4096,
            credential_ops: 1,
        };
        assert_eq!(
            later.since(earlier),
            Counters {
                file_writes: 3,
                file_write_bytes: 0,
                credential_ops: 2,
            }
        );
        assert_eq!(
            later.since(earlier).describe(),
            "3 file writes (0 B), 2 sign-in store calls"
        );
    }

    #[test]
    fn phases_name_each_span_in_order() {
        let mut phases = Phases::new();
        phases.mark("load");
        phases.mark("sweep");
        let text = phases.describe();
        assert!(text.starts_with("load "), "{text}");
        assert!(text.contains(", sweep "), "{text}");
        assert!(phases.total() >= Duration::ZERO);
    }

    #[test]
    fn a_wave_reports_the_slowest_refresh_per_provider() {
        let mut wave = WaveTimes::default();
        wave.record("openai", Duration::from_millis(820), true);
        wave.record("anthropic", Duration::from_millis(1_900), false);
        wave.record("openai", Duration::from_millis(300), true);
        assert_eq!(wave.ok(), 2);
        assert_eq!(wave.failed(), 1);
        assert_eq!(
            wave.slowest_by_provider(),
            "anthropic 1900 ms, openai 820 ms"
        );
        assert_eq!(WaveTimes::default().slowest_by_provider(), "");
    }
}
