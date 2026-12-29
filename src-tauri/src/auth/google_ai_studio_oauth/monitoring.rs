//! Cloud Monitoring on the chosen project: whether it is enabled, and turning it on.

use super::*;

const MONITORING_SERVICE: &str = "monitoring.googleapis.com";

#[derive(Debug, Deserialize)]
pub(super) struct ServiceResponse {
    state: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct OperationResponse {
    name: Option<String>,
    done: Option<bool>,
    error: Option<Value>,
}

impl OperationResponse {
    /// What a finished operation came to.
    fn result(&self) -> Result<(), String> {
        match self.error {
            Some(_) => Err("Google could not enable Cloud Monitoring for this project.".into()),
            None => Ok(()),
        }
    }
}

pub(super) async fn monitoring_enabled(
    app: &AppState,
    project: &CloudProjectOption,
    access_token: &str,
) -> Result<bool, String> {
    let request = app
        .client
        .get(format!(
            "https://serviceusage.googleapis.com/v1/projects/{}/services/{MONITORING_SERVICE}",
            project.project_number
        ))
        .bearer_auth(access_token);
    let service: ServiceResponse = GoogleCall {
        unreachable: "Unable to check Cloud Monitoring",
        name: "Cloud Monitoring status",
        invalid: "Google returned an invalid service status.",
        refusals: &[
            (401, "Google authorization expired while checking Cloud Monitoring."),
            (403, "The signed-in account cannot inspect services for this project. Ask a project owner for Service Usage Viewer access."),
        ],
    }
    .send(request)
    .await?;
    Ok(service.state.as_deref() == Some("ENABLED"))
}

pub(super) async fn enable_monitoring(
    app: &AppState,
    project: &CloudProjectOption,
    access_token: &str,
) -> Result<(), String> {
    let request = app
        .client
        .post(format!(
            "https://serviceusage.googleapis.com/v1/projects/{}/services/{MONITORING_SERVICE}:enable",
            project.project_number
        ))
        .bearer_auth(access_token)
        .json(&json!({}));
    const NOT_ALLOWED: &str = "Google did not allow this account to enable Cloud Monitoring. A project owner or Service Usage Admin must enable it.";
    let operation: OperationResponse = GoogleCall {
        unreachable: "Unable to enable Cloud Monitoring",
        name: "Enabling Cloud Monitoring",
        invalid: "Google returned an invalid enable operation.",
        refusals: &[(401, NOT_ALLOWED), (403, NOT_ALLOWED)],
    }
    .send(request)
    .await?;
    if operation.done == Some(true) {
        return operation.result();
    }
    let Some(name) = operation.name.filter(|value| !value.trim().is_empty()) else {
        return Ok(());
    };
    poll_operation(app, &name, access_token).await
}

pub(super) async fn poll_operation(
    app: &AppState,
    name: &str,
    access_token: &str,
) -> Result<(), String> {
    for _ in 0..30 {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let request = app
            .client
            .get(format!("https://serviceusage.googleapis.com/v1/{name}"))
            .bearer_auth(access_token);
        let operation: OperationResponse = GoogleCall {
            unreachable: "Unable to check Cloud Monitoring enablement",
            name: "Cloud Monitoring enablement check",
            invalid: "Google returned an invalid operation status.",
            refusals: &[],
        }
        .send(request)
        .await?;
        if operation.done == Some(true) {
            return operation.result();
        }
    }
    Err("Cloud Monitoring is still being enabled. Wait a minute and connect usage again.".into())
}
