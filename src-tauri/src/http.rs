//! How every HTTP client of the app is built: which servers it trusts, HTTP/2, compression and the
//! system proxy. The desktop updater plugin builds its own (`updater/desktop.rs`).

use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Shorter than the time between refreshes, so a refresh starts on a new connection rather than on
/// one that may have died while the device slept.
const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

/// A request that has waited this long asks the server, over HTTP/2, whether the connection still
/// works. Without it a dead HTTP/2 connection stays in the pool and every later request to that
/// host waits for its own timeout on it.
const KEEP_ALIVE: Duration = Duration::from_secs(5);

/// The TLS settings of every client. reqwest's own choice, the operating system's verifier, needs
/// a Java part and a setup call on Android and would also trust certificates added to the device.
/// The app trusts Mozilla's root certificates and no others, on every platform.
fn tls_config() -> rustls::ClientConfig {
    static CONFIG: OnceLock<rustls::ClientConfig> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let roots = rustls::RootCertStore {
                roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
            };
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let mut config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .expect("ring supports the default TLS versions")
                .with_root_certificates(roots)
                .with_no_client_auth();
            // reqwest leaves this to whoever makes the TLS settings; without it no server is
            // ever offered HTTP/2.
            config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
            config
        })
        .clone()
}

/// The start of every client the app builds. `reqwest::Client::new()` and `Client::builder()` are
/// not used anywhere else (a test checks), because they would verify servers differently.
pub(crate) fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls_config())
        .pool_idle_timeout(POOL_IDLE_TIMEOUT)
        .http2_keep_alive_interval(KEEP_ALIVE)
        .http2_keep_alive_timeout(KEEP_ALIVE)
}

/// [`client_builder`] for downloading a file whose bytes are checked and counted: it does not ask
/// for compression, so what arrives is the file itself and its announced size is the real one.
#[cfg(any(target_os = "android", test))]
pub(crate) fn download_client_builder() -> reqwest::ClientBuilder {
    client_builder().no_gzip().no_brotli()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{read_capped_bytes, CappedBodyError};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// `data` as a gzip file.
    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut crc = !0u32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
            }
        }
        let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
        out.extend(miniz_oxide::deflate::compress_to_vec(data, 9));
        out.extend((!crc).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out
    }

    /// Answers one request with `body`, marked as gzip. Returns the address and what was asked.
    async fn serve_gzip(body: Vec<u8>) -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let request = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            socket.write_all(head.as_bytes()).await.unwrap();
            // The client may hang up once it has read enough.
            let _ = socket.write_all(&body).await;
            String::from_utf8(request).unwrap().to_lowercase()
        });
        (url, request)
    }

    #[tokio::test]
    async fn a_compressed_answer_is_asked_for_and_read() {
        let (url, request) = serve_gzip(gzip(b"{\"usage\":1}")).await;
        let client = client_builder().no_proxy().build().unwrap();
        let response = client.get(url).send().await.unwrap();
        assert_eq!(
            read_capped_bytes(response, 100).await.unwrap(),
            b"{\"usage\":1}"
        );
        let request = request.await.unwrap();
        assert!(request.contains("accept-encoding: gzip,br"), "{request}");
    }

    /// The cap is on what the app keeps, not on what was sent: a few kilobytes can unpack to
    /// many megabytes.
    #[tokio::test]
    async fn the_body_cap_counts_the_unpacked_bytes() {
        let packed = gzip(&vec![b'a'; 4 * 1024 * 1024]);
        let cap = 64 * 1024;
        assert!(packed.len() < cap, "the announced size alone must pass");
        let (url, _request) = serve_gzip(packed).await;
        let client = client_builder().no_proxy().build().unwrap();
        let response = client.get(url).send().await.unwrap();
        assert!(matches!(
            read_capped_bytes(response, cap).await,
            Err(CappedBodyError::TooLarge)
        ));
    }

    #[tokio::test]
    async fn a_download_is_kept_as_it_was_sent() {
        let sent = gzip(b"package");
        let (url, request) = serve_gzip(sent.clone()).await;
        let client = download_client_builder().no_proxy().build().unwrap();
        let response = client.get(url).send().await.unwrap();
        assert_eq!(response.content_length(), Some(sent.len() as u64));
        assert_eq!(response.bytes().await.unwrap(), sent);
        assert!(!request.await.unwrap().contains("accept-encoding"));
    }

    #[test]
    fn servers_are_offered_http2_and_checked_against_mozillas_roots() {
        let config = tls_config();
        assert_eq!(
            config.alpn_protocols,
            [b"h2".to_vec(), b"http/1.1".to_vec()]
        );
        assert!(!webpki_roots::TLS_SERVER_ROOTS.is_empty());
    }

    /// Another way of making a client verifies servers differently, and on Android it panics.
    #[test]
    fn no_other_file_makes_its_own_client() {
        fn visit(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    visit(&path, found);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    let source = std::fs::read_to_string(&path).unwrap();
                    for call in ["Client::new()", "Client::builder()", "reqwest::get("] {
                        // `NoRedirectClient::new()` is the app's own type.
                        let calls = source.matches(call).count()
                            - source.matches(&format!("NoRedirect{call}")).count();
                        if calls > 0 {
                            found.push(format!("{}: {call}", path.display()));
                        }
                    }
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        visit(&src, &mut found);
        found.retain(|line| !line.contains("http.rs"));
        // The updater plugin builds its own client; its test makes one the same way.
        found.retain(|line| !line.ends_with("desktop.rs: Client::builder()"));
        assert_eq!(found, Vec::<String>::new());
    }
}
