//! The Java VM and current `MainActivity` for the Rust-to-Kotlin JNI helpers
//! (APK install, notifications, Keystore, LAN binding).
//!
//! Neither Tauri, tao nor wry initialize `ndk_context`, so reading it panics.
//! Inside an async command that panic drops the invoke without a reply, which
//! left the Update button stuck on "Downloading…". `MainActivity.onCreate`
//! registers itself here instead, and every lookup returns an error rather
//! than panicking.

use std::sync::OnceLock;
use std::time::Duration;

use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue, JValueOwned};
use jni::{JNIEnv, JavaVM};
use parking_lot::{Condvar, Mutex};

static VM: OnceLock<JavaVM> = OnceLock::new();
static ACTIVITY: Mutex<Option<GlobalRef>> = Mutex::new(None);
/// `CredentialVault`, handed over by the background refresh worker so the
/// Keystore works when no activity exists (the phone was rebooted, or Android
/// ended the app while it was closed).
static VAULT: Mutex<Option<GlobalRef>> = Mutex::new(None);
static REGISTERED: Condvar = Condvar::new();

/// The Rust runtime can start before the first activity is created, so a
/// lookup made during startup waits briefly for the registration.
const REGISTRATION_WAIT: Duration = Duration::from_secs(10);

#[no_mangle]
pub extern "C" fn Java_com_dubba_ai_usage_tracker_MainActivity_registerActivity(
    env: JNIEnv,
    _class: JClass,
    activity: JObject,
) {
    let Ok(activity) = env.new_global_ref(activity) else {
        return;
    };
    if VM.get().is_none() {
        let Ok(vm) = env.get_java_vm() else {
            return;
        };
        let _ = VM.set(vm);
    }
    // A recreated activity replaces the old one; clones held by in-flight
    // calls keep the previous reference alive until they finish.
    *ACTIVITY.lock() = Some(activity);
    REGISTERED.notify_all();
}

/// Registers the Java VM and the Keystore helper for a run without an activity
/// (see `background_refresh.rs`). Safe to call on every run.
pub fn register_vault(env: &JNIEnv, vault: &JObject) -> Result<(), String> {
    let vault = env
        .new_global_ref(vault)
        .map_err(|_| "Secure storage is unavailable.".to_string())?;
    if VM.get().is_none() {
        let vm = env
            .get_java_vm()
            .map_err(|_| "Secure storage is unavailable.".to_string())?;
        let _ = VM.set(vm);
    }
    *VAULT.lock() = Some(vault);
    Ok(())
}

/// Runs `f` with a JNI environment and the object that implements
/// `encryptCredential` / `decryptCredential`: the activity when one is
/// registered, otherwise the vault helper from a background run. Waits for an
/// activity only when neither exists yet, as at app startup.
pub fn with_credential_target<T>(
    unavailable: &str,
    f: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T, String>,
) -> Result<T, String> {
    let vault = if ACTIVITY.lock().is_some() {
        None
    } else {
        VAULT.lock().clone()
    };
    let (Some(vault), Some(vm)) = (vault, VM.get()) else {
        return with_activity(unavailable, f);
    };
    let mut env = vm
        .attach_current_thread()
        .map_err(|_| unavailable.to_string())?;
    f(&mut env, vault.as_obj())
}

/// An argument for [`call`].
pub enum Arg<'a> {
    Str(&'a str),
    Bytes(&'a [u8]),
    Int(i32),
    Bool(bool),
}

/// What [`call`] can read a Kotlin method's answer as.
pub trait FromJava: Sized {
    fn from_java(env: &mut JNIEnv, value: JValueOwned) -> jni::errors::Result<Self>;
}

impl FromJava for () {
    fn from_java(_env: &mut JNIEnv, _value: JValueOwned) -> jni::errors::Result<Self> {
        Ok(())
    }
}

impl FromJava for bool {
    fn from_java(_env: &mut JNIEnv, value: JValueOwned) -> jni::errors::Result<Self> {
        value.z()
    }
}

impl FromJava for i32 {
    fn from_java(_env: &mut JNIEnv, value: JValueOwned) -> jni::errors::Result<Self> {
        value.i()
    }
}

impl FromJava for String {
    fn from_java(env: &mut JNIEnv, value: JValueOwned) -> jni::errors::Result<Self> {
        let text = JString::from(value.l()?);
        let text = env.get_string(&text)?;
        Ok(text.to_string_lossy().into_owned())
    }
}

impl FromJava for Vec<u8> {
    fn from_java(env: &mut JNIEnv, value: JValueOwned) -> jni::errors::Result<Self> {
        env.convert_byte_array(JByteArray::from(value.l()?))
    }
}

/// Why a Kotlin method gave no answer.
pub enum CallError {
    /// It threw, with this message if it had one.
    Threw(Option<String>),
    /// The call itself went wrong.
    Jni(jni::errors::Error),
}

impl CallError {
    /// `"<what>: <reason>"`, for the log.
    pub fn explain(self, what: &str) -> String {
        match self {
            Self::Threw(message) => {
                let message = message.as_deref().unwrap_or("the call failed");
                format!("{what}: {message}")
            }
            Self::Jni(error) => format!("{what}: {error}"),
        }
    }
}

/// Calls `method` on the current activity. Every failure is reported as the sentence `failed`.
pub fn call<T: FromJava>(
    failed: &str,
    method: &str,
    signature: &str,
    args: &[Arg],
) -> Result<T, String> {
    with_activity(failed, |env, activity| {
        call_on(env, activity, method, signature, args).map_err(|_| failed.to_string())
    })
}

/// [`call`], but a failure also says why (see [`CallError::explain`]).
pub fn call_explained<T: FromJava>(
    what: &str,
    method: &str,
    signature: &str,
    args: &[Arg],
) -> Result<T, String> {
    with_activity(what, |env, activity| {
        call_on(env, activity, method, signature, args).map_err(|error| error.explain(what))
    })
}

/// Calls `method` on `target`. A Java exception, pending or thrown by the method, is cleared, so
/// the attached thread stays usable.
pub fn call_on<T: FromJava>(
    env: &mut JNIEnv,
    target: &JObject,
    method: &str,
    signature: &str,
    args: &[Arg],
) -> Result<T, CallError> {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    let mut objects = Vec::with_capacity(args.len());
    for arg in args {
        objects.push(match arg {
            Arg::Str(text) => env.new_string(text).map_err(CallError::Jni)?.into(),
            Arg::Bytes(bytes) => env
                .byte_array_from_slice(bytes)
                .map_err(CallError::Jni)?
                .into(),
            Arg::Int(_) | Arg::Bool(_) => JObject::null(),
        });
    }
    let values: Vec<JValue> = args
        .iter()
        .zip(&objects)
        .map(|(arg, object)| match arg {
            Arg::Str(_) | Arg::Bytes(_) => JValue::Object(object),
            Arg::Int(number) => JValue::Int(*number),
            Arg::Bool(flag) => JValue::Bool(u8::from(*flag)),
        })
        .collect();
    let result = env.call_method(target, method, signature, &values);
    if env.exception_check().unwrap_or(false) {
        return Err(CallError::Threw(take_exception_message(env)));
    }
    result
        .and_then(|value| T::from_java(env, value))
        .map_err(CallError::Jni)
}

/// Clears the pending exception and returns its message.
fn take_exception_message(env: &mut JNIEnv) -> Option<String> {
    let throwable = env.exception_occurred();
    let _ = env.exception_clear();
    let message = env
        .call_method(throwable.ok()?, "getMessage", "()Ljava/lang/String;", &[])
        .ok()?;
    String::from_java(env, message)
        .ok()
        .filter(|message| !message.is_empty())
}

/// Runs `f` with a JNI environment attached to the current thread and the
/// current activity. `unavailable` is the error returned when the activity
/// has not registered or the thread cannot attach.
pub fn with_activity<T>(
    unavailable: &str,
    f: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T, String>,
) -> Result<T, String> {
    let activity = {
        let mut guard = ACTIVITY.lock();
        if guard.is_none() {
            let _ = REGISTERED.wait_while_for(&mut guard, |slot| slot.is_none(), REGISTRATION_WAIT);
        }
        guard.clone()
    };
    let (Some(vm), Some(activity)) = (VM.get(), activity) else {
        crate::diagnostics::warn("Android activity is not available for a native call.");
        return Err(unavailable.to_string());
    };
    let mut env = vm
        .attach_current_thread()
        .map_err(|_| unavailable.to_string())?;
    f(&mut env, activity.as_obj())
}
