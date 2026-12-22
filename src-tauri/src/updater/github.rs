use super::*;
use std::time::Instant;

pub(super) const GITHUB_RELEASES_PAGE_URL: &str =
    "https://github.com/dubba/AI-Usage-Tracker/releases/latest";

pub(super) const GITHUB_RELEASES_TAG_PAGE_URL: &str =
    "https://github.com/dubba/AI-Usage-Tracker/releases/tag/";

pub(super) const GITHUB_RELEASES_LIST_URL: &str =
    "https://api.github.com/repos/dubba/AI-Usage-Tracker/releases?per_page=30";

pub(super) const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/dubba/AI-Usage-Tracker/releases/latest";

/// Most of a GitHub release listing (30 releases with their notes and asset
/// lists, well under 1 MiB in practice) the app will read. A bigger answer is
/// refused instead of buffered.
pub(super) const MAX_RELEASE_JSON_BYTES: usize = 4 * 1024 * 1024;

/// How long one fetched release listing answers later requests. A single
/// update check reads the listing up to three times (the beta manifest, the
/// newest release, the notes the user missed); this keeps that to one request.
const RELEASE_LISTING_REUSE: Duration = Duration::from_secs(60);

static RELEASE_LISTING: parking_lot::Mutex<Option<(Instant, Arc<serde_json::Value>)>> =
    parking_lot::Mutex::new(None);

/// Hosts a release download may be redirected through: GitHub itself, then the
/// storage hosts it hands asset downloads to.
#[cfg(any(desktop, target_os = "android", test))]
pub(super) const RELEASE_DOWNLOAD_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// A hop an update download may follow: HTTPS on one of GitHub's download hosts.
#[cfg(any(desktop, target_os = "android", test))]
pub(super) fn is_release_download_host(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url
            .host_str()
            .is_some_and(|host| RELEASE_DOWNLOAD_HOSTS.contains(&host))
}

/// Redirect policy for update downloads: at most 10 hops, each to a GitHub
/// download host. A redirect anywhere else fails the download.
#[cfg(any(desktop, target_os = "android", test))]
pub(super) fn release_download_redirects() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 10 {
            attempt.error("too many redirects")
        } else if is_release_download_host(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("the update download was redirected away from GitHub")
        }
    })
}

/// Where this repository's release assets are downloaded from. The API's
/// `browser_download_url` is always under this prefix.
pub(super) const RELEASE_ASSET_URL_PREFIX: &str =
    "https://github.com/dubba/AI-Usage-Tracker/releases/download/";

/// A release asset of this repository, as listed by the GitHub API. Anything
/// else in a release listing is ignored, so a tampered or misdirected API
/// response cannot point the updater at another host.
pub(super) fn is_repo_release_asset_url(url: &str) -> bool {
    // Checked on the parsed URL, so `..` segments, a `user@` prefix, or a port
    // cannot make a different URL look like it starts with the prefix.
    reqwest::Url::parse(url).is_ok_and(|url| {
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.host_str() == Some("github.com")
            && url.as_str().starts_with(RELEASE_ASSET_URL_PREFIX)
    })
}

/// A release tag safe to place in a URL path: letters, digits, `.`, `-`, `_`,
/// such as `v0.4.1` or `v0.4.2-beta.1`. Rejects `/`, `?`, `#`, `%`, and `..`,
/// which would change which page or file a URL built from it points at.
pub(super) fn is_safe_release_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 64
        && !tag.contains("..")
        && tag
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
}

pub(super) fn github_latest_http_is_inaccessible(status: reqwest::StatusCode) -> bool {
    matches!(
        status,
        reqwest::StatusCode::NOT_FOUND
            | reqwest::StatusCode::UNAUTHORIZED
            | reqwest::StatusCode::FORBIDDEN
    )
}

pub(super) struct GitHubLatestRelease {
    pub(super) version: String,
    pub(super) tag: String,
    pub(super) published_at: Option<String>,
    pub(super) body: Option<String>,
    // Only the Android installer reads the two APK addresses.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(super) apk_url: Option<String>,
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(super) apk_sha256_url: Option<String>,
}

pub(super) fn is_expected_apk_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".apk")
        && !name.contains("unsigned")
        && name
            .replace(['.', '_', ' '], "-")
            .contains("ai-usage-tracker")
}

pub(super) fn apk_assets_from_github(json: &serde_json::Value) -> (Option<String>, Option<String>) {
    let Some(assets) = json.get("assets").and_then(|value| value.as_array()) else {
        return (None, None);
    };
    let mut apk_url = None;
    let mut apk_fallback = None;
    let mut apk_name = None;
    let mut sha_by_name = std::collections::HashMap::new();
    for asset in assets {
        let Some(name) = asset.get("name").and_then(|value| value.as_str()) else {
            continue;
        };
        let Some(url) = asset
            .get("browser_download_url")
            .and_then(|value| value.as_str())
            .filter(|url| is_repo_release_asset_url(url))
            .map(str::to_string)
        else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".apk.sha256") || lower.ends_with(".apk.sha256.txt") {
            let stem = lower
                .trim_end_matches(".txt")
                .trim_end_matches(".sha256")
                .to_string();
            sha_by_name.insert(stem, url);
            continue;
        }
        if !is_expected_apk_name(name) {
            continue;
        }
        let has_arch =
            lower.contains("arm") || lower.contains("x86") || lower.contains("universal");
        if !has_arch && apk_url.is_none() {
            apk_url = Some(url);
            apk_name = Some(lower);
        } else if apk_fallback.is_none() {
            apk_fallback = Some((url, lower));
        }
    }
    let (url, name) = match (apk_url, apk_name) {
        (Some(url), Some(name)) => (Some(url), Some(name)),
        _ => match apk_fallback {
            Some((url, name)) => (Some(url), Some(name)),
            None => (None, None),
        },
    };
    let sha = name.and_then(|name| sha_by_name.remove(&name));
    (url, sha)
}

/// Picks the newest non-draft release from a GitHub `/releases` listing,
/// pre-releases included. GitHub's `/releases/latest` never returns a
/// pre-release, so beta builds are only visible through the listing.
///
/// `required_asset` skips releases that do not carry an asset with that exact
/// name, so a beta published without desktop installers is never offered to
/// desktop users.
pub(super) fn newest_release_in_listing<'a>(
    listing: &'a serde_json::Value,
    required_asset: Option<&str>,
) -> Option<&'a serde_json::Value> {
    let mut best: Option<(&serde_json::Value, &str)> = None;
    for release in listing.as_array()? {
        if release.get("draft").and_then(|value| value.as_bool()) == Some(true) {
            continue;
        }
        if let Some(name) = required_asset {
            let has_asset = release
                .get("assets")
                .and_then(|value| value.as_array())
                .is_some_and(|assets| {
                    assets.iter().any(|asset| {
                        asset.get("name").and_then(|value| value.as_str()) == Some(name)
                    })
                });
            if !has_asset {
                continue;
            }
        }
        let version = release
            .get("tag_name")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .trim()
            .trim_start_matches(['v', 'V']);
        if version.is_empty() {
            continue;
        }
        if best.is_none_or(|(_, best_version)| is_newer_version(version, best_version)) {
            best = Some((release, version));
        }
    }
    best.map(|(release, _)| release)
}

/// Fetches one of the repository's release endpoints as JSON, with the error wording the update
/// window shows.
pub(super) async fn fetch_github_json(url: &str) -> Result<serde_json::Value, String> {
    let client = crate::http::client_builder()
        .timeout(Duration::from_secs(8))
        // HTTPS only on every hop, like the provider clients.
        .redirect(crate::state::provider_redirects())
        .build()
        .map_err(|error| format!("Unable to check for updates: {error}"))?;

    let response = client
        .get(url)
        .header("User-Agent", "AI-Usage-Tracker")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| crate::providers::request_failed("Unable to check for updates", &error))?;

    let status = response.status();
    if github_latest_http_is_inaccessible(status) {
        return Err(format!(
            "Unable to check for updates: GitHub returned HTTP {status}. In-app checks only work when the GitHub repository is public."
        ));
    }
    if !status.is_success() {
        return Err(format!(
            "Unable to check for updates: GitHub returned HTTP {status}"
        ));
    }

    let text = read_capped_text(response, MAX_RELEASE_JSON_BYTES)
        .await
        .map_err(|error| match error {
            CappedBodyError::TooLarge => {
                "Unable to check for updates: GitHub's answer was larger than expected.".to_string()
            }
            CappedBodyError::Unreadable(_) => {
                "Unable to check for updates: GitHub's answer could not be read.".to_string()
            }
        })?;
    let body = serde_json::from_str::<serde_json::Value>(&text)
        .map_err(|_| "Unable to check for updates: GitHub's answer could not be read.")?;
    Ok(body)
}

/// The repository's release listing, reusing one fetched in the last
/// [`RELEASE_LISTING_REUSE`]. Only a successful answer is kept.
async fn fetch_release_listing() -> Result<Arc<serde_json::Value>, String> {
    if let Some(listing) = reusable_listing(&RELEASE_LISTING.lock(), Instant::now()) {
        return Ok(listing);
    }
    let listing = Arc::new(fetch_github_json(GITHUB_RELEASES_LIST_URL).await?);
    *RELEASE_LISTING.lock() = Some((Instant::now(), listing.clone()));
    Ok(listing)
}

pub(super) fn reusable_listing(
    cached: &Option<(Instant, Arc<serde_json::Value>)>,
    now: Instant,
) -> Option<Arc<serde_json::Value>> {
    cached
        .as_ref()
        .filter(|(fetched, _)| now.saturating_duration_since(*fetched) < RELEASE_LISTING_REUSE)
        .map(|(_, listing)| listing.clone())
}

pub(super) async fn fetch_github_latest_release(
    include_prereleases: bool,
    required_asset: Option<&str>,
) -> Result<GitHubLatestRelease, String> {
    let listing;
    let latest;
    let json = if include_prereleases {
        listing = fetch_release_listing().await?;
        newest_release_in_listing(&listing, required_asset)
            .ok_or("Unable to check for updates: GitHub returned no matching releases.")?
    } else {
        latest = fetch_github_json(GITHUB_LATEST_RELEASE_URL).await?;
        &latest
    };
    let tag = json
        .get("tag_name")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let version = tag.trim().trim_start_matches(['v', 'V']);
    if version.is_empty() {
        return Err(
            "Unable to check for updates: latest GitHub release has no version tag.".into(),
        );
    }
    // The tag is placed in URLs (beta manifest, release page), so it must not be
    // able to change their path or add a query.
    if !is_safe_release_tag(tag.trim()) {
        return Err(
            "Unable to check for updates: the latest GitHub release has an unexpected tag.".into(),
        );
    }

    let (apk_url, apk_sha256_url) = apk_assets_from_github(json);
    Ok(GitHubLatestRelease {
        version: version.to_string(),
        tag: tag.trim().to_string(),
        published_at: json
            .get("published_at")
            .and_then(|value| value.as_str())
            .map(str::to_string),
        body: json
            .get("body")
            .and_then(|value| value.as_str())
            .map(str::to_string),
        apk_url,
        apk_sha256_url,
    })
}

/// How many releases' notes the update window shows at most, newest first.
pub(super) const MAX_MISSED_RELEASE_NOTES: usize = 10;

/// The release notes of every release after `current` up to and including `target`, newest first,
/// from a GitHub `/releases` listing, so someone several versions behind sees everything they
/// missed. Drafts are skipped, and pre-releases unless `include_prereleases` (the beta opt-in).
/// At most `MAX_MISSED_RELEASE_NOTES` releases are joined, the newest ones, so the window stays
/// readable for someone far behind. Returns the joined notes and the publish time of `target`, or
/// `None` when the listing has no notes for `target` itself, so the caller falls back to that one
/// release's notes.
pub(super) fn notes_since(
    listing: &serde_json::Value,
    current: &str,
    target: &str,
    include_prereleases: bool,
) -> Option<(String, Option<String>)> {
    let bare = |value: &str| value.trim().trim_start_matches(['v', 'V']).to_string();
    let target = bare(target);
    let mut picked: Vec<(String, &str, Option<&str>)> = Vec::new();
    for release in listing.as_array()? {
        let flag = |key: &str| release.get(key).and_then(|value| value.as_bool()) == Some(true);
        if flag("draft") || (flag("prerelease") && !include_prereleases) {
            continue;
        }
        let Some(version) = release
            .get("tag_name")
            .and_then(|value| value.as_str())
            .map(bare)
            .filter(|version| !version.is_empty())
        else {
            continue;
        };
        if !is_newer_version(&version, current) || is_newer_version(&version, &target) {
            continue;
        }
        let Some(body) = release
            .get("body")
            .and_then(|value| value.as_str())
            .filter(|body| !body.trim().is_empty())
        else {
            continue;
        };
        let published = release.get("published_at").and_then(|value| value.as_str());
        picked.push((version, body, published));
    }
    let date = picked
        .iter()
        .find(|(version, _, _)| *version == target)?
        .2
        .map(str::to_string);
    picked.sort_by(|a, b| {
        if is_newer_version(&a.0, &b.0) {
            std::cmp::Ordering::Less
        } else if is_newer_version(&b.0, &a.0) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let joined = picked
        .iter()
        .take(MAX_MISSED_RELEASE_NOTES)
        .map(|(_, body, _)| body.trim())
        .collect::<Vec<_>>()
        .join("\n\n");
    Some((joined, date))
}

/// The notes of every release between `current` and `target` (see `notes_since`). `None` when
/// the listing cannot be fetched or lacks `target`; the caller then keeps the single release's
/// notes it already has.
pub(super) async fn fetch_notes_since(
    current: &str,
    target: &str,
    include_prereleases: bool,
) -> Option<(String, Option<String>)> {
    let listing = fetch_release_listing().await.ok()?;
    notes_since(&listing, current, target, include_prereleases)
}

/// Beta releases are an opt-in on every platform. Betas are published as
/// GitHub pre-releases, which `/releases/latest` never returns.
pub(super) fn beta_updates_wanted(state: &AppState) -> bool {
    state.settings.include_beta_updates()
}

/// Desktop can only install releases that publish the signed updater manifest.
/// Android installs straight from the APK listed on the release.
pub(super) fn required_update_asset() -> Option<&'static str> {
    cfg!(desktop).then_some("latest.json")
}

/// Opens the page to download the update from in the browser. With betas enabled that is the page
/// of the release being offered rather than `/releases/latest`, which only ever shows the newest
/// stable one.
#[cfg(not(target_os = "android"))]
pub(super) async fn open_release_page(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let page = if beta_updates_wanted(state) {
        fetch_github_latest_release(true, required_update_asset())
            .await
            .map(|release| format!("{GITHUB_RELEASES_TAG_PAGE_URL}{}", release.tag))
            .unwrap_or_else(|_| GITHUB_RELEASES_PAGE_URL.to_string())
    } else {
        GITHUB_RELEASES_PAGE_URL.to_string()
    };
    app.opener()
        .open_url(page, None::<&str>)
        .map_err(|error| format!("Unable to open download page: {error}"))
}
