//! HTTP clients with distinct remote and loopback policies.
#![forbid(unsafe_code)]

pub mod capture;
mod diagnostics;
mod subscription;
pub mod update;
pub use diagnostics::{
    Control, DownloadProvider, SPEED_DOWNLOAD, SPEED_DOWNLOAD_FALLBACK, SPEED_LATENCY,
    SPEED_UPLOAD, TransferIssue, UploadSize, probe, probe_with_agent, proxy_agent,
    speed_download_attempt, speed_upload_sized, tcp_latency, tcp_latency_on,
};
pub use subscription::{Downloaded, download, download_asset, download_with, quota};

use flate2::read::{GzDecoder, ZlibDecoder};
use std::{io::Read, time::Duration};
use ureq::{
    Agent,
    config::Config,
    http::Uri,
    tls::{RootCerts, TlsConfig, TlsProvider},
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};
use vaelis_model::{Error, Result, public_ip};

fn map_error(error: ureq::Error) -> Error {
    match error {
        ureq::Error::Timeout(_) => Error::Timeout,
        ureq::Error::BodyExceedsLimit(_) => Error::LimitExceeded,
        _ => Error::Network,
    }
}

fn config(timeout: Duration) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    Config::builder()
        .proxy(None)
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .max_response_header_size(32 * 1024)
        .timeout_global(Some(timeout))
        .timeout_connect(Some(timeout.min(Duration::from_secs(8))))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
}

/// The connector receives exactly the addresses checked here. There is no
/// second hostname lookup between validation and opening the TCP socket.
#[derive(Debug)]
struct InternetOnly;
impl Resolver for InternetOnly {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> std::result::Result<ResolvedSocketAddrs, ureq::Error> {
        let addresses = DefaultResolver::default().resolve(uri, config, timeout)?;
        if addresses.is_empty()
            || addresses
                .iter()
                .any(|a| !public_ip(a.ip()) || a.port() == 0)
        {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(addresses)
    }
}

fn remote(timeout: Duration) -> Agent {
    Agent::with_parts(
        config(timeout).https_only(true).build(),
        DefaultConnector::default(),
        InternetOnly,
    )
}

fn decompress_bounded(mut decoder: impl Read, max: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    decoder
        .by_ref()
        .take(max as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|_| Error::Network)?;
    if out.len() > max {
        return Err(Error::LimitExceeded);
    }
    Ok(out)
}

fn decode_body(raw: Vec<u8>, encoding: Option<&str>, max: usize) -> Result<Vec<u8>> {
    let enc = encoding
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    match enc.as_deref() {
        None | Some("identity") => Ok(raw),
        Some("gzip" | "x-gzip") => decompress_bounded(GzDecoder::new(&raw[..]), max),
        Some("deflate") => decompress_bounded(ZlibDecoder::new(&raw[..]), max),
        _ => Err(Error::Unsupported),
    }
}

fn body(mut response: ureq::http::Response<ureq::Body>, max: usize) -> Result<Vec<u8>> {
    if !response.status().is_success() {
        return Err(Error::Network);
    }
    let encoding = response
        .headers()
        .get("content-encoding")
        .map(|v| {
            v.to_str()
                .map(str::to_owned)
                .map_err(|_| Error::Unsupported)
        })
        .transpose()?;
    if response
        .headers()
        .get("content-length")
        .and_then(|s| s.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .is_some_and(|n| n > max as u64)
    {
        return Err(Error::LimitExceeded);
    }
    let raw = response
        .body_mut()
        .with_config()
        .limit(max as u64)
        .read_to_vec()
        .map_err(map_error)?;
    decode_body(raw, encoding.as_deref(), max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;

    #[test]
    fn decodes_gzip_and_blocks_decompression_bombs() {
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(b"vless://example").unwrap();
        let gz = enc.finish().unwrap();
        assert_eq!(
            decode_body(gz, Some("gzip"), 1024).unwrap(),
            b"vless://example"
        );

        let mut bomb = GzEncoder::new(Vec::new(), Compression::best());
        bomb.write_all(&vec![b'A'; 4096]).unwrap();
        let gz_bomb = bomb.finish().unwrap();
        assert_eq!(
            decode_body(gz_bomb, Some("gzip"), 256),
            Err(Error::LimitExceeded)
        );
        assert_eq!(
            decode_body(b"raw".to_vec(), Some("br"), 256),
            Err(Error::Unsupported)
        );
    }
}
