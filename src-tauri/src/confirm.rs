//! Native confirmation for commands the page must not be able to finish on its
//! own: spending a saved limit reset.
//!
//! The page asks for these when the user clicks, but code injected into the
//! page could ask too, and the backend cannot tell a real click from a script.
//! A dialog drawn by the operating system and opened here, in Rust, is outside
//! the page: page code cannot see, dismiss, or answer it, so the user decides.
//! The webview is not granted any dialog permission.

use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

pub(crate) struct SensitiveAction {
    pub title: &'static str,
    pub message: &'static str,
    pub confirm: &'static str,
    pub cancelled: &'static str,
}

pub(crate) const USE_LIMIT_RESET: SensitiveAction = SensitiveAction {
    title: "Use this limit reset?",
    message: "AI Usage Tracker is about to use one saved limit reset with the provider. \
              That cannot be undone.\n\n\
              Only continue if you just chose Use on an account card.",
    confirm: "Use Reset",
    cancelled: "The limit reset was cancelled.",
};

/// Shows `action` in a native dialog; resolves to whether the user confirmed.
/// A dialog that is closed without choosing counts as cancel.
pub(crate) async fn ask(app: &AppHandle, action: &SensitiveAction) -> bool {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .message(action.message)
        .title(action.title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            action.confirm.into(),
            "Cancel".into(),
        ))
        .show(move |confirmed| {
            let _ = sender.send(confirmed);
        });
    receiver.await.unwrap_or(false)
}

#[cfg(test)]
mod tests {

    /// Each sensitive command must go through the native confirmation before
    /// doing its work; a refactor that drops it should fail here.
    ///
    /// The sources are read as embedded text, which carries CRLF line endings
    /// when Windows checks the repository out with `core.autocrlf`, so they
    /// are normalized before looking for the end of the function.
    #[test]
    fn sensitive_commands_ask_before_they_act() {
        asks_before_it_acts(
            "commands/accounts.rs",
            include_str!("commands/accounts.rs"),
            "fn use_limit_reset(",
            "confirm::USE_LIMIT_RESET",
            "usage::use_limit_reset(",
        );
    }

    /// `command` in `source` must call `confirm::ask` with `action` before it reaches `work`.
    fn asks_before_it_acts(file: &str, source: &str, command: &str, action: &str, work: &str) {
        let source = source.replace("\r\n", "\n");
        let start = source
            .find(command)
            .unwrap_or_else(|| panic!("{file}: {command}"));
        let body = &source[start..];
        let body = &body[..body.find("\n}\n").expect("end of function")];
        let asked = body.find("confirm::ask(").unwrap_or_else(|| {
            panic!("{file}: {command} must call confirm::ask before doing its work")
        });
        assert!(body.contains(action), "{file}: {command} must use {action}");
        let worked = body[asked..].find(work).map(|offset| asked + offset);
        assert!(
            worked.is_some() && body[..asked].find(work).is_none(),
            "{file}: {command} must only reach {work} after the confirmation"
        );
    }
}
