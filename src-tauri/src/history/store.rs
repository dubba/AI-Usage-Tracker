//! The month files: `<app data dir>/activity-history/YYYY-MM.json`.
//!
//! Each file holds the readings of one UTC month as compact JSON,
//! `{"version":1,"trackers":{"<account id>|<window id>":[[t,u,r],...]}}`. A refresh rewrites only
//! the current month's file, about 100 KB per account at most. The current and the previous month
//! are read when they are first needed (the first refresh, or the first look at the Usage page), not
//! while the app starts, and then stay in memory; older months are read from disk when the page asks
//! for a long range.
//!
//! Files are written like every other file the app keeps (`atomic_write_private`: owner-only, and
//! either the old or the new contents on disk, never a partial file). A file that cannot be read is
//! moved aside to `*.invalid` and treated as empty, so it never stops the app from starting.

use super::{account_prefix, parse_timestamp, tracker_key, tracker_windows, Reading};
use crate::{
    diagnostics,
    model::{Account, UsageFreshness},
    platform::fs_util::{atomic_write_private, ensure_private_dir, ensure_private_file},
};
use chrono::{DateTime, Datelike, Utc};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};
use usage_core::history::activity::RESET_JITTER_SECONDS;

const DIR_NAME: &str = "activity-history";
const FORMAT_VERSION: u32 = 1;
/// A reading is stored at least this often while the app is refreshing, even if nothing changed,
/// so a flat 0% can be told apart from a time when nothing was watching.
const HEARTBEAT_SECONDS: i64 = 60 * 60;
/// Month files older than this many months before the current one are deleted.
const RETENTION_MONTHS: i32 = 13;
/// A month file larger than this is not loaded (a full month is about 100 KB per account).
/// `persist` shortens a month before writing so the file stays within this size and the next
/// launch can read it instead of setting it aside.
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// A UTC calendar month. Ordered oldest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct MonthKey {
    year: i32,
    month: u32,
}

impl MonthKey {
    fn from_timestamp(t: i64) -> Option<Self> {
        let time = DateTime::<Utc>::from_timestamp(t, 0)?;
        (1970..=9999).contains(&time.year()).then(|| Self {
            year: time.year(),
            month: time.month(),
        })
    }

    /// Months since year 0, so that months can be added and subtracted.
    fn index(self) -> i32 {
        self.year * 12 + self.month as i32 - 1
    }

    fn from_index(index: i32) -> Self {
        Self {
            year: index.div_euclid(12),
            month: index.rem_euclid(12) as u32 + 1,
        }
    }

    fn minus_months(self, months: i32) -> Self {
        Self::from_index(self.index() - months)
    }

    fn previous(self) -> Self {
        self.minus_months(1)
    }

    fn file_name(self) -> String {
        format!("{:04}-{:02}.json", self.year, self.month)
    }

    /// The month a file name stands for. Only the exact `YYYY-MM.json` shape counts, so quarantined
    /// (`*.invalid`) and temporary files are never taken for months.
    fn from_file_name(name: &str) -> Option<Self> {
        let stem = name.strip_suffix(".json")?;
        let (year, month) = stem.split_once('-')?;
        let is_digits = |text: &str, len: usize| {
            text.len() == len && text.bytes().all(|byte| byte.is_ascii_digit())
        };
        if !is_digits(year, 4) || !is_digits(month, 2) {
            return None;
        }
        let (year, month) = (year.parse().ok()?, month.parse().ok()?);
        (1..=12).contains(&month).then_some(Self { year, month })
    }
}

#[derive(Deserialize)]
struct MonthFile {
    version: u32,
    #[serde(default)]
    trackers: BTreeMap<String, Vec<Reading>>,
}

#[derive(Serialize)]
struct MonthFileRef<'a> {
    version: u32,
    trackers: &'a BTreeMap<String, Vec<Reading>>,
}

#[derive(Default)]
struct Month {
    /// Readings per tracker key, oldest first.
    trackers: BTreeMap<String, Vec<Reading>>,
    /// Bumped on every change in memory.
    generation: u64,
    /// The generation last written to disk. Behind `generation` while a write is pending or
    /// after one failed.
    written: u64,
}

impl Month {
    /// Changed in memory and not yet on disk.
    fn dirty(&self) -> bool {
        self.written != self.generation
    }

    fn changed(&mut self) {
        self.generation += 1;
    }
}

struct Inner {
    dir: PathBuf,
    /// The months held in memory: the current one, the one before it, and any that could not be
    /// written yet.
    months: BTreeMap<MonthKey, Month>,
    /// `None` until the history is first used ([`Inner::open`]).
    current: Option<MonthKey>,
}

/// The weekly readings of every tracker. `inner` guards memory and is never held while a refresh's
/// month file is written; `writer` lets one write happen at a time. Up to four accounts refresh at
/// once: each adds its readings in memory, and the write that runs next carries every reading added
/// so far, so the writes queued behind it find nothing left to write.
pub struct HistoryStore {
    inner: Mutex<Inner>,
    /// Taken before `inner`, never after it.
    writer: Mutex<()>,
}

impl HistoryStore {
    /// The history in `data_dir`. Reads nothing yet, so it costs the app's start nothing. Never
    /// fails: whatever cannot be read later is set aside and logged, and there is less history.
    pub fn new(data_dir: &Path) -> Self {
        Self {
            inner: Mutex::new(Inner {
                dir: data_dir.join(DIR_NAME),
                months: BTreeMap::new(),
                current: None,
            }),
            writer: Mutex::new(()),
        }
    }

    /// `new`, opened at a given time, so the tests of this module and its siblings can pin the
    /// clock.
    #[cfg(test)]
    pub(super) fn load_at(data_dir: &Path, now: i64) -> Self {
        let store = Self::new(data_dir);
        store.inner.lock().open(now);
        store
    }

    /// Stores what the live refresh of `account` found, for each of its trackers.
    ///
    /// Only live results count: a cached or stale snapshot says nothing new. A reading is written
    /// when the tracker has none yet, the used percent moved by more than 0.01, the reset time
    /// changed, or the last stored reading is an hour old (the heartbeat).
    pub fn record(&self, account: &Account) -> Result<(), String> {
        let Some(usage) = account.last_usage.as_ref() else {
            return Ok(());
        };
        if usage.freshness != UsageFreshness::Live {
            return Ok(());
        }
        let Some(t) = parse_timestamp(&usage.fetched_at) else {
            return Err("The refresh time could not be read.".into());
        };
        let readings: Vec<(String, Reading)> = tracker_windows(account)
            .into_iter()
            .filter_map(|window| {
                let resets_at = window.resets_at.as_deref().and_then(parse_timestamp);
                let reading = Reading::new(t, window.used_percent?, resets_at)?;
                Some((tracker_key(&account.id, &window.id), reading))
            })
            .collect();
        if readings.is_empty() {
            return Ok(());
        }
        // Bound first: a guard made in a `match` scrutinee would live into `flush` and deadlock.
        let to_write = self.inner.lock().record(t, readings)?;
        match to_write {
            Some(month) => self.flush(month),
            None => Ok(()),
        }
    }

    /// Writes `month` if memory holds changes the disk does not have yet. The file is encoded
    /// under `inner` and written after it is released, so the page can read the history meanwhile.
    fn flush(&self, key: MonthKey) -> Result<(), String> {
        let _writer = self.writer.lock();
        let (path, payload, generation) = {
            let mut inner = self.inner.lock();
            let dir = inner.dir.clone();
            let Some(month) = inner.months.get_mut(&key) else {
                return Ok(());
            };
            if !month.dirty() {
                // An earlier write already carried these readings.
                return Ok(());
            }
            let Some(payload) = prepare(&dir, key, month)? else {
                return Ok(());
            };
            (dir.join(key.file_name()), payload, month.generation)
        };
        atomic_write_private(&path, &payload)?;
        if let Some(month) = self.inner.lock().months.get_mut(&key) {
            month.written = month.written.max(generation);
        }
        Ok(())
    }

    /// The readings of the trackers in `keys` taken at or after `from` (unix seconds), oldest
    /// first. Months older than the two held in memory are read from disk and not kept; `inner` is
    /// free while they are, so a refresh that finishes meanwhile does not wait for them.
    pub fn readings(&self, keys: &[String], from: i64) -> HashMap<String, Vec<Reading>> {
        self.readings_with(keys, from, read_month)
    }

    /// `readings` with the disk read injectable for tests.
    fn readings_with(
        &self,
        keys: &[String],
        from: i64,
        mut read: impl FnMut(&Path, MonthKey) -> Month,
    ) -> HashMap<String, Vec<Reading>> {
        let first = MonthKey::from_timestamp(from).unwrap_or(MonthKey {
            year: 1970,
            month: 1,
        });
        // What each month holds for these trackers; ordered, so the months join up oldest first.
        let mut parts: BTreeMap<MonthKey, TrackerReadings> = BTreeMap::new();
        let dir = {
            let mut inner = self.inner.lock();
            inner.open(Utc::now().timestamp());
            for (month, held) in inner.months.range(first..) {
                parts.insert(*month, select_readings(&held.trackers, keys, from));
            }
            inner.dir.clone()
        };
        for month in list_month_files(&dir) {
            if month >= first && !parts.contains_key(&month) {
                let loaded = read(&dir, month);
                parts.insert(month, select_readings(&loaded.trackers, keys, from));
            }
        }
        let mut found: HashMap<String, Vec<Reading>> = HashMap::new();
        for (key, readings) in parts.into_values().flatten() {
            found.entry(key).or_default().extend(readings);
        }
        found
    }

    /// Forgets everything recorded for one account, in every month file.
    pub fn remove_account(&self, account_id: &str) -> Result<(), String> {
        let prefix = account_prefix(account_id);
        let _writer = self.writer.lock();
        self.inner.lock().edit_months(|month| {
            let before = month.trackers.len();
            month.trackers.retain(|key, _| !key.starts_with(&prefix));
            month.trackers.len() != before
        })
    }

    /// Deletes all history, on disk and in memory.
    pub fn clear(&self) -> Result<(), String> {
        let _writer = self.writer.lock();
        let mut inner = self.inner.lock();
        inner.months.clear();
        let entries = match fs::read_dir(&inner.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(format!("Unable to list the usage history: {error}")),
        };
        let mut failure = None;
        for entry in entries.flatten() {
            let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
            if is_file {
                if let Err(error) = fs::remove_file(entry.path()) {
                    failure = Some(format!("Unable to delete usage history: {error}"));
                }
            }
        }
        failure.map_or(Ok(()), Err)
    }
}

impl Inner {
    /// Reads the current month and the one before it, the first time the history is used.
    fn open(&mut self, now: i64) {
        if self.current.is_some() {
            return;
        }
        if let Err(error) = ensure_private_dir(&self.dir) {
            diagnostics::warn(&format!("Usage history folder unavailable: {error}"));
        }
        if let Some(month) = MonthKey::from_timestamp(now) {
            self.advance_to(month);
        }
    }

    /// Adds the readings worth keeping and returns the month to write, if it has changes the disk
    /// does not have.
    fn record(
        &mut self,
        t: i64,
        readings: Vec<(String, Reading)>,
    ) -> Result<Option<MonthKey>, String> {
        let month = MonthKey::from_timestamp(t).ok_or("The refresh time is out of range.")?;
        self.open(t);
        match self.current {
            Some(current) if month < current => return Ok(None),
            Some(current) if month == current => self.ensure_loaded(month),
            _ => self.advance_to(month),
        }
        for (key, reading) in readings {
            if should_write(self.last_reading(&key), &reading) {
                let month = self.months.entry(month).or_default();
                month.trackers.entry(key).or_default().push(reading);
                month.changed();
            }
        }
        Ok(self
            .months
            .get(&month)
            .is_some_and(Month::dirty)
            .then_some(month))
    }

    /// The newest reading of a tracker among the months in memory.
    fn last_reading(&self, key: &str) -> Option<&Reading> {
        self.months
            .values()
            .rev()
            .find_map(|month| month.trackers.get(key).and_then(|list| list.last()))
    }

    fn ensure_loaded(&mut self, month: MonthKey) {
        if !self.months.contains_key(&month) {
            let loaded = read_month(&self.dir, month);
            self.months.insert(month, loaded);
        }
    }

    /// Makes `month` the current one: holds it and the month before in memory, lets go of older
    /// ones, and deletes month files past the retention.
    fn advance_to(&mut self, month: MonthKey) {
        self.current = Some(month);
        let previous = month.previous();
        self.ensure_loaded(month);
        self.ensure_loaded(previous);
        self.months
            .retain(|key, held| *key == month || *key == previous || held.dirty());
        let oldest_kept = month.minus_months(RETENTION_MONTHS);
        for expired in list_month_files(&self.dir)
            .into_iter()
            .filter(|key| *key < oldest_kept)
        {
            self.months.remove(&expired);
            if let Err(error) = fs::remove_file(self.dir.join(expired.file_name())) {
                diagnostics::warn(&format!("Unable to delete old usage history: {error}"));
            }
        }
    }

    /// Runs `edit` on every month, on disk or in memory, and saves the ones it changed (a month
    /// left with no readings is deleted).
    fn edit_months(&mut self, mut edit: impl FnMut(&mut Month) -> bool) -> Result<(), String> {
        let mut keys: BTreeSet<MonthKey> = list_month_files(&self.dir).into_iter().collect();
        keys.extend(self.months.keys().copied());
        for key in keys {
            let held = self.months.contains_key(&key);
            let mut month = self
                .months
                .remove(&key)
                .unwrap_or_else(|| read_month(&self.dir, key));
            if edit(&mut month) {
                month.changed();
            }
            let saved = if month.dirty() {
                persist(&self.dir, key, &mut month)
            } else {
                Ok(())
            };
            if held {
                self.months.insert(key, month);
            }
            saved?;
        }
        Ok(())
    }
}

/// Readings per tracker key, oldest first.
type TrackerReadings = Vec<(String, Vec<Reading>)>;

/// The readings of the trackers in `keys` taken at or after `from`.
fn select_readings(
    trackers: &BTreeMap<String, Vec<Reading>>,
    keys: &[String],
    from: i64,
) -> TrackerReadings {
    keys.iter()
        .filter_map(|key| {
            let list = trackers.get(key)?;
            let kept: Vec<Reading> = list.iter().filter(|r| r.t >= from).copied().collect();
            (!kept.is_empty()).then(|| (key.clone(), kept))
        })
        .collect()
}

/// Whether `reading` is worth storing after `last`, the newest one the tracker has. A reading that
/// is not newer than the last is never stored: it adds nothing, and the clock may have stepped back.
/// A reset time that moved by no more than [`RESET_JITTER_SECONDS`] is the same reset (OpenAI works
/// it out from "seconds until reset", so it drifts between refreshes).
fn should_write(last: Option<&Reading>, reading: &Reading) -> bool {
    let Some(last) = last else {
        return true;
    };
    let reset_moved = match (reading.r, last.r) {
        (Some(now), Some(before)) => (now - before).abs() > RESET_JITTER_SECONDS,
        (now, before) => now.is_some() != before.is_some(),
    };
    reading.t > last.t
        && (reading.hundredths().abs_diff(last.hundredths()) > 1
            || reset_moved
            || reading.t - last.t >= HEARTBEAT_SECONDS)
}

/// The month files in `dir`, oldest first.
fn list_month_files(dir: &Path) -> Vec<MonthKey> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut months: Vec<MonthKey> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| MonthKey::from_file_name(entry.file_name().to_str()?))
        .collect();
    months.sort_unstable();
    months
}

/// Reads one month. A missing file is an empty month; one that cannot be read is moved aside
/// (`*.invalid`) and is an empty month too.
fn read_month(dir: &Path, month: MonthKey) -> Month {
    let path = dir.join(month.file_name());
    if !path.exists() {
        return Month::default();
    }
    match read_month_file(&path) {
        Ok(loaded) => loaded,
        Err(error) => {
            diagnostics::warn(&format!(
                "Usage history for {:04}-{:02} is unreadable and was set aside: {error}",
                month.year, month.month
            ));
            if let Err(error) = crate::state::quarantine_metadata_file(dir, &month.file_name()) {
                diagnostics::warn(&format!("Unable to set aside usage history: {error}"));
            }
            Month::default()
        }
    }
}

fn read_month_file(path: &Path) -> Result<Month, String> {
    let size = fs::metadata(path).map_err(|error| error.to_string())?.len();
    if size > MAX_FILE_BYTES {
        return Err("the file is too large".into());
    }
    let payload = fs::read(path).map_err(|error| error.to_string())?;
    let file: MonthFile = serde_json::from_slice(&payload).map_err(|error| error.to_string())?;
    if file.version != FORMAT_VERSION {
        return Err(format!("unsupported version {}", file.version));
    }
    ensure_private_file(path)?;
    let trackers = file
        .trackers
        .into_iter()
        .filter_map(|(key, mut list)| {
            list.retain(|reading| reading.t > 0 && (0.0..=100.0).contains(&reading.u));
            list.sort_by_key(|reading| reading.t);
            list.dedup_by_key(|reading| reading.t);
            (!list.is_empty()).then_some((key, list))
        })
        .collect();
    Ok(Month {
        trackers,
        ..Month::default()
    })
}

/// Writes `month` as `dir/YYYY-MM.json`, or deletes the file if the month is empty.
fn persist(dir: &Path, key: MonthKey, month: &mut Month) -> Result<(), String> {
    if let Some(payload) = prepare(dir, key, month)? {
        atomic_write_private(&dir.join(key.file_name()), &payload)?;
        month.written = month.generation;
    }
    Ok(())
}

/// The bytes to write for `month`, or `None` when nothing is to be written: an empty month (its
/// file is deleted here) or one where no reading fits the cap. Either way the month then counts as
/// written. A month that would exceed [`MAX_FILE_BYTES`] is shortened, oldest readings first, so
/// the file that lands on disk is one the next launch can read.
fn prepare(dir: &Path, key: MonthKey, month: &mut Month) -> Result<Option<Vec<u8>>, String> {
    if month.trackers.is_empty() {
        delete_month_file(&dir.join(key.file_name()))?;
        month.written = month.generation;
        return Ok(None);
    }

    let before = reading_count(month);
    let payload = fit_month_within_cap(month)?;
    if reading_count(month) < before {
        diagnostics::warn(&format!(
            "Usage history for {:04}-{:02} was shortened so the saved file stays readable.",
            key.year, key.month
        ));
    }
    if month.trackers.is_empty() {
        // No reading fit in the cap. Leave whatever file is already on disk.
        month.written = month.generation;
        return Ok(None);
    }
    if payload.len() as u64 > MAX_FILE_BYTES {
        return Err("Usage history for this month is too large to store.".into());
    }
    Ok(Some(payload))
}

fn reading_count(month: &Month) -> usize {
    month.trackers.values().map(|list| list.len()).sum()
}

fn encode_month(month: &Month) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&MonthFileRef {
        version: FORMAT_VERSION,
        trackers: &month.trackers,
    })
    .map_err(|error| error.to_string())
}

/// Drops the oldest readings until `month` encodes at or under [`MAX_FILE_BYTES`].
fn fit_month_within_cap(month: &mut Month) -> Result<Vec<u8>, String> {
    loop {
        let payload = encode_month(month)?;
        if payload.len() as u64 <= MAX_FILE_BYTES {
            return Ok(payload);
        }
        let total = reading_count(month);
        if total == 0 {
            return Ok(payload);
        }
        let over = payload.len() - MAX_FILE_BYTES as usize;
        let average = (payload.len() / total).max(1);
        let drop_count = (over / average).max(1).min(total);
        drop_oldest(month, drop_count);
    }
}

/// Removes the `count` oldest readings. Each tracker's list stays oldest first.
fn drop_oldest(month: &mut Month, count: usize) {
    let mut indexed = Vec::new();
    for (key, list) in &month.trackers {
        for reading in list {
            indexed.push((reading.t, key.clone(), *reading));
        }
    }
    if count >= indexed.len() {
        month.trackers.clear();
        return;
    }
    indexed.select_nth_unstable_by(count, |left, right| {
        left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1))
    });
    let kept = indexed.split_off(count);
    let mut trackers: BTreeMap<String, Vec<Reading>> = BTreeMap::new();
    for (_, key, reading) in kept {
        trackers.entry(key).or_default().push(reading);
    }
    for list in trackers.values_mut() {
        list.sort_by_key(|reading| reading.t);
    }
    month.trackers = trackers;
}

fn delete_month_file(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Unable to delete usage history: {error}")),
    }
}

#[cfg(test)]
mod tests;
