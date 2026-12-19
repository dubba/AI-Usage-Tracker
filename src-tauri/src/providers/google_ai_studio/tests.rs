use super::*;

#[test]
fn keeps_only_generate_content_models() {
    let models = filter_trackable_models(vec![
        GoogleModel {
            name: "models/gemini-test".into(),
            display_name: Some("Gemini Test".into()),
            supported_generation_methods: vec!["generateContent".into()],
        },
        GoogleModel {
            name: "models/embedding-test".into(),
            display_name: Some("Embedding Test".into()),
            supported_generation_methods: vec!["embedContent".into()],
        },
    ]);
    assert_eq!(
        models,
        vec![TrackableModel {
            name: "models/gemini-test".into(),
            label: "Gemini Test".into(),
        }]
    );
}

#[test]
fn classifies_google_quota_windows() {
    assert_eq!(
        classify_quota(
            "generate_content_free_tier_requests",
            "GenerateRequestsPerModelPerMinute-FreeTier",
        ),
        Some(QuotaKind::Rpm)
    );
    assert_eq!(
        classify_quota(
            "generate_content_free_tier_input_token_count",
            "GenerateContentInputTokensPerModelPerMinute-FreeTier",
        ),
        Some(QuotaKind::Tpm)
    );
    assert_eq!(
        classify_quota(
            "generate_content_free_tier_requests",
            "GenerateRequestsPerModelPerDay-FreeTier",
        ),
        Some(QuotaKind::Rpd)
    );
}

#[test]
fn matches_monitoring_model_labels_to_models_list_names() {
    let models = vec![TrackableModel {
        name: "models/gemini-3.1-flash-lite".into(),
        label: "Gemini 3.1 Flash Lite".into(),
    }];
    assert_eq!(
        match_selected_model("gemini-3.1-flash-lite", &models).map(|model| model.name.as_str()),
        Some("models/gemini-3.1-flash-lite")
    );
}

#[test]
fn pacific_daily_window_uses_midnight_and_handles_dst() {
    let summer = "2026-07-27T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
    assert_eq!(
        current_pacific_midnight(summer).to_rfc3339(),
        "2026-07-27T07:00:00+00:00"
    );
    let winter = "2026-01-27T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
    assert_eq!(
        current_pacific_midnight(winter).to_rfc3339(),
        "2026-01-27T08:00:00+00:00"
    );
}

#[test]
fn fingerprint_does_not_store_the_key() {
    let fingerprint = key_fingerprint("abcdefghijklmnopqrstuvwxyz123456");
    assert_eq!(fingerprint.len(), 16);
    assert!(!fingerprint.contains("abcdef"));
}

#[test]
fn monitoring_value_rejects_non_finite_values() {
    assert_eq!(
        monitoring_value(&serde_json::json!({ "int64Value": "NaN" })),
        None
    );
    assert_eq!(
        monitoring_value(&serde_json::json!({ "int64Value": "Infinity" })),
        None
    );
    assert_eq!(
        monitoring_value(&serde_json::json!({ "int64Value": "-Infinity" })),
        None
    );
    assert_eq!(
        monitoring_value(&serde_json::json!({ "int64Value": "123" })),
        Some(123.0)
    );
    assert_eq!(
        monitoring_value(&serde_json::json!({ "doubleValue": 45.6 })),
        Some(45.6)
    );
}

#[test]
fn normalize_quota_windows_drops_non_finite_windows() {
    let now = Utc::now();
    let models = vec![TrackableModel {
        name: "models/gemini-flash".into(),
        label: "Gemini Flash".into(),
    }];
    let series = vec![
        QuotaSeries {
            metric_type: "serviceruntime.googleapis.com/quota/allocation/usage".into(),
            model: "gemini-flash".into(),
            limit_name: "GenerateRequestsPerModelPerMinute-FreeTier".into(),
            points: vec![QuotaPoint {
                end_time: now,
                value: f64::NAN,
            }],
        },
        QuotaSeries {
            metric_type: "serviceruntime.googleapis.com/quota/rate/net_limit".into(),
            model: "gemini-flash".into(),
            limit_name: "GenerateRequestsPerModelPerMinute-FreeTier".into(),
            points: vec![QuotaPoint {
                end_time: now,
                value: 15.0,
            }],
        },
    ];
    let windows = normalize_quota_windows(series, &models, now);
    assert!(windows.is_empty());
}

#[test]
fn google_status_error_mapping() {
    assert!(matches!(
        google_status_error(StatusCode::UNAUTHORIZED, None, "Monitoring"),
        Some(ProviderError::Auth)
    ));
    assert!(matches!(
        google_status_error(StatusCode::FORBIDDEN, None, "Monitoring"),
        Some(ProviderError::Transient(_))
    ));
    assert!(matches!(
        google_status_error(StatusCode::TOO_MANY_REQUESTS, Some("60"), "Monitoring"),
        Some(ProviderError::RateLimited { message, retry_after })
            if message.contains("Retry after 60")
                && retry_after == Some(std::time::Duration::from_secs(60))
    ));
    assert!(matches!(
        google_status_error(StatusCode::INTERNAL_SERVER_ERROR, None, "Monitoring"),
        Some(ProviderError::Transient(_))
    ));
    assert!(google_status_error(StatusCode::OK, None, "Monitoring").is_none());
}

fn series_named(metric_type: &str) -> QuotaSeries {
    QuotaSeries {
        metric_type: metric_type.into(),
        model: String::new(),
        limit_name: String::new(),
        points: Vec::new(),
    }
}

/// The answers come back out of order (a later type answers first), but the series are joined
/// in the order of the types, and no more than four queries run at once.
#[tokio::test]
async fn metric_types_are_queried_four_at_a_time_and_joined_in_order() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let types: Vec<String> = (0..10).map(|index| format!("type-{index}")).collect();
    let running = AtomicUsize::new(0);
    let most = AtomicUsize::new(0);
    let series = query_metric_types(&types, |metric_type| {
        let (running, most) = (&running, &most);
        async move {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            let index: u64 = metric_type.trim_start_matches("type-").parse().unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(40 - index * 3)).await;
            running.fetch_sub(1, Ordering::SeqCst);
            Ok(vec![series_named(&metric_type)])
        }
    })
    .await
    .unwrap();
    let order: Vec<&str> = series
        .iter()
        .map(|item| item.metric_type.as_str())
        .collect();
    assert_eq!(order, types.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(most.load(Ordering::SeqCst), METRIC_QUERY_CONCURRENCY);
}

#[tokio::test]
async fn a_failed_metric_query_fails_the_refresh_and_starts_no_more() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let types: Vec<String> = (0..20).map(|index| format!("type-{index}")).collect();
    let started = AtomicUsize::new(0);
    let result = query_metric_types(&types, |metric_type| {
        let started = &started;
        async move {
            started.fetch_add(1, Ordering::SeqCst);
            if metric_type == "type-0" {
                return Err(ProviderError::Transient("quota listing failed".into()));
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            Ok(Vec::new())
        }
    })
    .await;
    assert!(result.is_err());
    assert!(started.load(Ordering::SeqCst) <= METRIC_QUERY_CONCURRENCY);
}

#[test]
fn a_projects_metric_types_are_reused_until_forgotten() {
    let project = "metric-types-cache-test";
    forget_metric_types(project);
    assert_eq!(cached_metric_types(project), None);
    remember_metric_types(project, &["a".to_string()]);
    assert_eq!(cached_metric_types(project), Some(vec!["a".to_string()]));
    forget_metric_types(project);
    assert_eq!(cached_metric_types(project), None);
}

#[test]
fn the_model_matcher_matches_like_before_and_remembers_each_name() {
    let models = vec![
        TrackableModel {
            name: "models/gemini-3.1-flash-lite".into(),
            label: "Gemini 3.1 Flash Lite".into(),
        },
        TrackableModel {
            name: "models/gemini-3-pro".into(),
            label: "Gemini 3 Pro".into(),
        },
    ];
    let mut matcher = ModelMatcher::new(&models);
    for _ in 0..2 {
        assert_eq!(
            matcher
                .find("publishers/google/models/Gemini-3-Pro")
                .map(|m| m.name.as_str()),
            Some("models/gemini-3-pro")
        );
        assert!(matcher.find("other-model").is_none());
    }
    assert_eq!(matcher.found.len(), 2);
}
