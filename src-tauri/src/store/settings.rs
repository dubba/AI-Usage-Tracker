use crate::store::credentials::cache::keep_secrets_for_refresh_interval;
use crate::store::json_file::JsonFileStore;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::sync::Notify;

const SETTINGS_FILE_NAME: &str = "app-settings.json";
pub const DEFAULT_ACCOUNT_REFRESH_MINUTES: u64 = 15;
pub const MIN_ACCOUNT_REFRESH_MINUTES: u64 = 5;
pub const MAX_ACCOUNT_REFRESH_MINUTES: u64 = 60;
pub const ACCOUNT_REFRESH_STEP_MINUTES: u64 = 5;
/// The intervals the Settings dropdown offers; stored values are snapped to the closest one.
pub(crate) const OFFERED_REFRESH_MINUTES: [u64; 6] = [5, 10, 15, 30, 45, 60];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct AppSettings {
    pub account_refresh_minutes: u64,
    pub automatic_updates_enabled: bool,
    pub include_beta_updates: bool,
    pub autostart_enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct StoredAppSettings {
    #[serde(default = "settings_version")]
    version: u32,
    #[serde(default = "default_account_refresh_minutes")]
    account_refresh_minutes: u64,
    #[serde(default = "default_automatic_updates_enabled")]
    automatic_updates_enabled: bool,
    #[serde(default)]
    include_beta_updates: bool,
    #[serde(default)]
    autostart_enabled: bool,
    #[serde(default)]
    last_notified_update_version: Option<String>,
}

impl Default for StoredAppSettings {
    fn default() -> Self {
        Self {
            version: settings_version(),
            account_refresh_minutes: DEFAULT_ACCOUNT_REFRESH_MINUTES,
            automatic_updates_enabled: true,
            include_beta_updates: false,
            autostart_enabled: false,
            last_notified_update_version: None,
        }
    }
}

impl StoredAppSettings {
    fn public(&self) -> AppSettings {
        AppSettings {
            account_refresh_minutes: self.account_refresh_minutes,
            automatic_updates_enabled: self.automatic_updates_enabled,
            include_beta_updates: self.include_beta_updates,
            autostart_enabled: self.autostart_enabled,
        }
    }
}

pub struct SettingsStore {
    file: JsonFileStore<StoredAppSettings>,
    settings: RwLock<StoredAppSettings>,
    refresh_schedule_changed: Notify,
}

impl SettingsStore {
    pub fn load(data_dir: &Path) -> Result<Self, String> {
        let (file, mut settings) = JsonFileStore::<StoredAppSettings>::open(
            data_dir,
            SETTINGS_FILE_NAME,
            "Unable to read app settings",
        )?;

        settings.account_refresh_minutes = snap_refresh_minutes(settings.account_refresh_minutes)
            .unwrap_or(DEFAULT_ACCOUNT_REFRESH_MINUTES);
        settings.version = settings_version();
        keep_secrets_for_refresh_interval(settings.account_refresh_minutes);

        Ok(Self {
            file,
            settings: RwLock::new(settings),
            refresh_schedule_changed: Notify::new(),
        })
    }

    pub fn get(&self) -> AppSettings {
        self.settings.read().public()
    }

    pub fn account_refresh_minutes(&self) -> u64 {
        self.settings.read().account_refresh_minutes
    }

    pub fn set_account_refresh_minutes(&self, minutes: u64) -> Result<AppSettings, String> {
        if !OFFERED_REFRESH_MINUTES.contains(&minutes) {
            return Err("Account updates must be 5, 10, 15, 30, 45 or 60 minutes.".into());
        }

        let mut settings = self.settings.write();
        if settings.account_refresh_minutes == minutes {
            return Ok(settings.public());
        }

        let mut next = settings.clone();
        next.account_refresh_minutes = minutes;
        self.persist(&next)?;
        *settings = next;
        keep_secrets_for_refresh_interval(minutes);
        self.refresh_schedule_changed.notify_one();

        Ok(settings.public())
    }

    pub async fn wait_for_refresh_schedule_change(&self) {
        self.refresh_schedule_changed.notified().await;
    }

    pub fn automatic_updates_enabled(&self) -> bool {
        self.settings.read().automatic_updates_enabled
    }

    pub fn set_automatic_updates_enabled(&self, enabled: bool) -> Result<AppSettings, String> {
        let mut settings = self.settings.write();
        if settings.automatic_updates_enabled == enabled {
            return Ok(settings.public());
        }

        let mut next = settings.clone();
        next.automatic_updates_enabled = enabled;
        self.persist(&next)?;
        *settings = next;

        Ok(settings.public())
    }

    pub fn include_beta_updates(&self) -> bool {
        self.settings.read().include_beta_updates
    }

    pub fn set_include_beta_updates(&self, enabled: bool) -> Result<AppSettings, String> {
        let mut settings = self.settings.write();
        if settings.include_beta_updates == enabled {
            return Ok(settings.public());
        }

        let mut next = settings.clone();
        next.include_beta_updates = enabled;
        self.persist(&next)?;
        *settings = next;

        Ok(settings.public())
    }

    #[allow(dead_code)]
    pub fn autostart_enabled(&self) -> bool {
        self.settings.read().autostart_enabled
    }

    pub fn set_autostart_enabled(&self, enabled: bool) -> Result<AppSettings, String> {
        let mut settings = self.settings.write();
        if settings.autostart_enabled == enabled {
            return Ok(settings.public());
        }

        let mut next = settings.clone();
        next.autostart_enabled = enabled;
        self.persist(&next)?;
        *settings = next;

        Ok(settings.public())
    }

    /// Puts every setting back to its default, including what the app remembers (the last update
    /// announced). Wakes the refresh loop so it follows.
    pub fn reset(&self) -> Result<AppSettings, String> {
        let mut settings = self.settings.write();
        let next = StoredAppSettings::default();
        if *settings == next {
            return Ok(settings.public());
        }

        self.persist(&next)?;
        *settings = next;
        keep_secrets_for_refresh_interval(settings.account_refresh_minutes);
        self.refresh_schedule_changed.notify_one();

        Ok(settings.public())
    }

    pub fn update_notification_needed(&self, version: &str) -> bool {
        self.settings.read().last_notified_update_version.as_deref() != Some(version)
    }

    pub fn mark_update_notified(&self, version: &str) -> Result<(), String> {
        let mut settings = self.settings.write();
        if settings.last_notified_update_version.as_deref() == Some(version) {
            return Ok(());
        }

        let mut next = settings.clone();
        next.last_notified_update_version = Some(version.to_string());
        self.persist(&next)?;
        *settings = next;
        Ok(())
    }

    fn persist(&self, settings: &StoredAppSettings) -> Result<(), String> {
        self.file.save(settings)
    }
}

fn settings_version() -> u32 {
    3
}

fn default_account_refresh_minutes() -> u64 {
    DEFAULT_ACCOUNT_REFRESH_MINUTES
}

fn default_automatic_updates_enabled() -> bool {
    true
}

fn valid_refresh_minutes(minutes: u64) -> bool {
    (MIN_ACCOUNT_REFRESH_MINUTES..=MAX_ACCOUNT_REFRESH_MINUTES).contains(&minutes)
        && minutes.is_multiple_of(ACCOUNT_REFRESH_STEP_MINUTES)
}

/// Closest offered interval for a valid stored value, or `None` if the value is not valid.
pub fn snap_refresh_minutes(minutes: u64) -> Option<u64> {
    if !valid_refresh_minutes(minutes) {
        return None;
    }
    OFFERED_REFRESH_MINUTES
        .into_iter()
        .min_by_key(|offered| offered.abs_diff(minutes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn saves_supported_refresh_intervals() {
        let directory = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(directory.path()).unwrap();
        assert_eq!(store.get().account_refresh_minutes, 15);
        assert_eq!(
            store
                .set_account_refresh_minutes(45)
                .unwrap()
                .account_refresh_minutes,
            45
        );
        assert_eq!(
            SettingsStore::load(directory.path())
                .unwrap()
                .get()
                .account_refresh_minutes,
            45
        );
    }

    #[test]
    fn a_settings_file_from_before_the_paseo_bridge_was_removed_still_loads_and_drops_it() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(SETTINGS_FILE_NAME);
        fs::write(
            &path,
            r#"{"version":3,"accountRefreshMinutes":10,"paseoBridgeEnabled":true,"apiIntegrationWindowSize":[1000,1100]}"#,
        )
        .unwrap();
        let store = SettingsStore::load(directory.path()).unwrap();
        assert_eq!(store.get().account_refresh_minutes, 10);
        store.set_account_refresh_minutes(30).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(!saved.contains("paseoBridge"), "{saved}");
        assert!(!saved.contains("apiIntegration"), "{saved}");
        let public = serde_json::to_string(&store.get()).unwrap();
        assert!(!public.contains("paseoBridge"), "{public}");
    }

    #[test]
    fn snaps_refresh_intervals_to_the_closest_offered_value() {
        for (stored, snapped) in [
            (5, 5),
            (10, 10),
            (15, 15),
            (20, 15),
            (25, 30),
            (30, 30),
            (35, 30),
            (40, 45),
            (45, 45),
            (50, 45),
            (55, 60),
            (60, 60),
        ] {
            assert_eq!(snap_refresh_minutes(stored), Some(snapped), "{stored}");
        }
        for invalid in [0, 7, 65] {
            assert_eq!(snap_refresh_minutes(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn load_snaps_stored_refresh_interval() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(
            directory.path().join(SETTINGS_FILE_NAME),
            r#"{"accountRefreshMinutes":35}"#,
        )
        .unwrap();
        let store = SettingsStore::load(directory.path()).unwrap();
        assert_eq!(store.get().account_refresh_minutes, 30);
    }

    #[test]
    fn rejects_unsupported_refresh_intervals() {
        let directory = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(directory.path()).unwrap();
        assert!(store.set_account_refresh_minutes(0).is_err());
        assert!(store.set_account_refresh_minutes(7).is_err());
        assert!(store.set_account_refresh_minutes(65).is_err());
        assert!(store.set_account_refresh_minutes(35).is_err());
    }

    #[test]
    fn remembers_notified_update_versions() {
        let directory = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(directory.path()).unwrap();
        assert!(store.update_notification_needed("0.2.23"));
        store.mark_update_notified("0.2.23").unwrap();
        assert!(!SettingsStore::load(directory.path())
            .unwrap()
            .update_notification_needed("0.2.23"));
        assert!(store.update_notification_needed("0.2.24"));
    }

    #[test]
    fn automatic_updates_are_enabled_by_default_and_persist_when_disabled() {
        let directory = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(directory.path()).unwrap();
        assert!(store.get().automatic_updates_enabled);
        assert!(
            !store
                .set_automatic_updates_enabled(false)
                .unwrap()
                .automatic_updates_enabled
        );
        assert!(
            !SettingsStore::load(directory.path())
                .unwrap()
                .get()
                .automatic_updates_enabled
        );
    }

    #[test]
    fn beta_updates_are_off_by_default_and_persist_when_enabled() {
        let directory = tempfile::tempdir().unwrap();
        let store = SettingsStore::load(directory.path()).unwrap();
        assert!(!store.get().include_beta_updates);
        assert!(
            store
                .set_include_beta_updates(true)
                .unwrap()
                .include_beta_updates
        );
        assert!(
            SettingsStore::load(directory.path())
                .unwrap()
                .get()
                .include_beta_updates
        );
    }

    #[cfg(unix)]
    #[test]
    fn settings_file_is_restricted_to_the_owner() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(SETTINGS_FILE_NAME);
        fs::write(
            &path,
            r#"{"version":3,"accountRefreshMinutes":10,"paseoBridgeEnabled":false,"automaticUpdatesEnabled":true}"#,
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        let store = SettingsStore::load(directory.path()).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        store.set_account_refresh_minutes(30).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn missing_automatic_updates_setting_defaults_to_enabled() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(
            directory.path().join(SETTINGS_FILE_NAME),
            r#"{"version":2,"accountRefreshMinutes":10,"paseoBridgeEnabled":false}"#,
        )
        .unwrap();
        let store = SettingsStore::load(directory.path()).unwrap();
        assert!(store.get().automatic_updates_enabled);
        assert_eq!(store.get().account_refresh_minutes, 10);
    }
}
