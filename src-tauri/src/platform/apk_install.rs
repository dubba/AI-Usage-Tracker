use std::path::Path;

use crate::platform::android_context::{call_on, with_activity, Arg, CallError, FromJava};

pub fn update_download_path() -> Result<std::path::PathBuf, String> {
    let path = call::<String>("updateDownloadPath", "()Ljava/lang/String;", &[])?;
    if path.is_empty() {
        Err("Unable to save the update.".into())
    } else {
        Ok(std::path::PathBuf::from(path))
    }
}

pub fn prompt_apk_install(path: &Path) -> Result<(), String> {
    let path = path.to_string_lossy();
    call(
        "installDownloadedApk",
        "(Ljava/lang/String;)V",
        &[Arg::Str(&path)],
    )
}

pub fn show_update_available(version: &str) -> Result<(), String> {
    let result: String = call(
        "showUpdateAvailable",
        "(Ljava/lang/String;)Ljava/lang/String;",
        &[Arg::Str(version)],
    )?;
    if result == "shown" {
        Ok(())
    } else {
        Err(result)
    }
}

pub fn verify_apk_signature(path: &Path) -> Result<(), String> {
    let result: String = call(
        "verifyDownloadedApk",
        "(Ljava/lang/String;)Ljava/lang/String;",
        &[Arg::Str(&path.to_string_lossy())],
    )?;
    if result == "ok" {
        Ok(())
    } else {
        Err(result)
    }
}

pub fn show_download_progress(percent: i32, indeterminate: bool) {
    let args = [Arg::Int(percent), Arg::Bool(indeterminate)];
    let _ = call::<()>("showUpdateDownloadProgress", "(IZ)V", &args);
}

pub fn show_installing() {
    let _ = call::<()>("showUpdateInstalling", "()V", &[]);
}

pub fn clear_update_notification() {
    let _ = call::<()>("clearUpdateNotification", "()V", &[]);
}

/// Kotlin's exception message is a sentence for the person, so it is passed on as it is.
fn call<T: FromJava>(method: &str, signature: &str, args: &[Arg]) -> Result<T, String> {
    const UNAVAILABLE: &str = "Unable to start the Android installer.";
    with_activity(UNAVAILABLE, |env, activity| {
        call_on(env, activity, method, signature, args).map_err(|error| match error {
            CallError::Threw(message) => message.unwrap_or_else(|| UNAVAILABLE.into()),
            error => error.explain("Unable to start the Android installer"),
        })
    })
}
