use crate::{body, map_error, remote};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use url::Url;
use vaelis_model::*;

pub struct Downloaded {
    pub data: Secret,
    pub quota: Quota,
    pub title: Option<String>,
}

pub use vaelis_model::subscription_quota as quota;

fn redirect(current: &Url, location: &str) -> Result<Url> {
    text(location, 8192)?;
    let mut next = current.join(location).map_err(|_| Error::InvalidUrl)?;
    // HTTP requests never carry fragments; some subscription gateways append
    // a display fragment (e.g. `#Provider`) on redirect targets.
    next.set_fragment(None);
    // Allows safe HTTPS -> HTTPS redirects across provider subdomains/CDNs
    // while strictly rejecting HTTP downgrades, credentials, and SSRF hosts.
    remote_url(next.as_str())
}

const SUBSCRIPTION_USER_AGENT: &str =
    concat!("Vaelis/", env!("CARGO_PKG_VERSION"), " (Throne/1.0.0)");
pub const THRONE_COMPAT_USER_AGENT: &str = "Throne/1.0.0";

fn subscription_request(
    agent: &ureq::Agent,
    url: &Url,
    initial_origin: &url::Origin,
    remaining: Duration,
    user_agent: &str,
    hwid: Option<&Secret>,
    device: Option<&vaelis_sys::DeviceInfo>,
) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
    let mut request = agent
        .get(url.as_str())
        .config()
        .timeout_global(Some(remaining))
        .build()
        .header("Accept-Encoding", "gzip, deflate, identity")
        .header("User-Agent", user_agent);
    // Never leak device HWID across a cross-origin redirect.
    if &url.origin() == initial_origin {
        let effective_hwid = hwid
            .filter(|s| !s.0.trim().is_empty())
            .or_else(|| device.map(|d| &d.hwid));
        if let Some(value) = effective_hwid {
            request = request.header("x-hwid", value.0.as_str());
            if let Some(dev) = device {
                request = request
                    .header("x-device-os", dev.os.as_str())
                    .header("x-ver-os", dev.os_version.as_str())
                    .header("x-device-model", dev.model.as_str());
            }
        }
    }
    request
}

fn fetch_once(
    source: &Secret,
    via: Option<(u16, &MixedAuth)>,
    user_agent: &str,
    hwid: Option<&Secret>,
    device: Option<&vaelis_sys::DeviceInfo>,
    cancel: &AtomicBool,
    budget: Duration,
) -> Result<ureq::http::Response<ureq::Body>> {
    let mut url = remote_url(&source.0)?;
    let initial_origin = url.origin();
    if let Some(value) = hwid.filter(|s| !s.0.trim().is_empty())
        && !text(&value.0, 128)?.is_ascii()
    {
        return Err(Error::InvalidInput);
    }
    let start = Instant::now();
    let agent = match via {
        Some((port, auth)) => crate::proxy_agent(port, auth, budget)?,
        None => remote(budget),
    };
    for _ in 0..=5 {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let remaining = budget.checked_sub(start.elapsed()).ok_or(Error::Timeout)?;
        let request = subscription_request(
            &agent,
            &url,
            &initial_origin,
            remaining,
            user_agent,
            hwid,
            device,
        );
        let response = request.call().map_err(map_error)?;
        let header = |key: &str| response.headers().get(key).and_then(|h| h.to_str().ok());
        if matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            url = redirect(&url, header("location").ok_or(Error::InvalidUrl)?)?;
            continue;
        }
        let status = response.status().as_u16();
        let hwid_notice = header("x-hwid-not-supported").is_some_and(truthy)
            || header("x-hwid-limit").is_some_and(truthy);
        if status != 200 && !(status == 403 && hwid_notice) {
            return Err(Error::Network);
        }
        return Ok(response);
    }
    Err(Error::LimitExceeded)
}

fn fetch(
    source: &Secret,
    via: Option<(u16, &MixedAuth)>,
    user_agent: &str,
    hwid: Option<&Secret>,
    device: Option<&vaelis_sys::DeviceInfo>,
    cancel: &AtomicBool,
) -> Result<ureq::http::Response<ureq::Body>> {
    let first = fetch_once(
        source,
        via,
        user_agent,
        hwid,
        device,
        cancel,
        Duration::from_secs(16),
    );
    if via.is_none() && matches!(first, Err(Error::Timeout | Error::Network)) {
        return fetch_once(
            source,
            None,
            user_agent,
            hwid,
            device,
            cancel,
            Duration::from_secs(14),
        );
    }
    first
}

pub fn download_asset(source: &Secret, cancel: &AtomicBool) -> Result<Vec<u8>> {
    let response = fetch(source, None, SUBSCRIPTION_USER_AGENT, None, None, cancel)?;
    let data = body(response, MAX_ASSET)?;
    if cancel.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    Ok(data)
}

fn truthy(value: &str) -> bool {
    let v = value.trim();
    v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes")
}

fn percent_decode(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn content_disposition_title(raw: &str) -> Option<String> {
    for part in raw.split(';').skip(1) {
        let (k, v) = part.split_once('=')?;
        let key = k.trim();
        let val = v.trim();
        if key.eq_ignore_ascii_case("filename*") {
            let encoded = val
                .strip_prefix("UTF-8''")
                .or_else(|| val.strip_prefix("utf-8''"))?;
            let decoded = percent_decode(encoded)?;
            let name = decoded.rsplit(['/', '\\']).next()?.trim();
            return text(name, 256).ok().map(str::to_owned);
        }
        if key.eq_ignore_ascii_case("filename") {
            let unquoted = val.trim_matches('"');
            let name = unquoted.rsplit(['/', '\\']).next()?.trim();
            return text(name, 256).ok().map(str::to_owned);
        }
    }
    None
}

pub fn download(source: &Secret, hwid: Option<&Secret>, cancel: &AtomicBool) -> Result<Downloaded> {
    download_with(source, hwid, None, false, cancel)
}

pub fn download_with(
    source: &Secret,
    hwid: Option<&Secret>,
    via: Option<(u16, &MixedAuth)>,
    compat_ua: bool,
    cancel: &AtomicBool,
) -> Result<Downloaded> {
    let ua = if compat_ua {
        THRONE_COMPAT_USER_AGENT
    } else {
        SUBSCRIPTION_USER_AGENT
    };
    let custom_hwid = hwid.filter(|s| !s.0.trim().is_empty());
    let device = hwid.and_then(|_| vaelis_sys::device_info());
    let response = fetch(source, via, ua, custom_hwid, device.as_ref(), cancel)?;
    let header = |key: &str| response.headers().get(key).and_then(|h| h.to_str().ok());
    if header("x-hwid-limit").is_some_and(truthy)
        || header("x-hwid-not-supported").is_some_and(truthy)
    {
        return Err(Error::InvalidSubscription);
    }
    if response.status().as_u16() != 200 {
        return Err(Error::Network);
    }
    let usage = header("subscription-userinfo")
        .and_then(|raw| quota(raw).ok())
        .unwrap_or_default();
    let title = header("profile-title")
        .and_then(|raw| {
            let trimmed = raw.trim();
            let plain = if trimmed.len() > 7 && trimmed[..7].eq_ignore_ascii_case("base64:") {
                String::from_utf8(decode64(&trimmed[7..]).ok()?).ok()?
            } else {
                trimmed.into()
            };
            text(&plain, 256).ok()?;
            Some(plain)
        })
        .or_else(|| header("content-disposition").and_then(content_disposition_title));
    let data =
        String::from_utf8(body(response, MAX_DOCUMENT)?).map_err(|_| Error::InvalidSubscription)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    Ok(Downloaded {
        data: Secret(data),
        quota: usage,
        title,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn subscription_headers_preserve_baseline_and_isolate_device_identity() {
        let agent = remote(Duration::from_secs(2));
        let origin = remote_url("https://sub.example/").unwrap().origin();
        for (host, expected) in [("sub.example", true), ("cdn.example", false)] {
            let url = remote_url(&format!("https://{host}/")).unwrap();
            let req_disabled = subscription_request(
                &agent,
                &url,
                &origin,
                Duration::from_secs(1),
                SUBSCRIPTION_USER_AGENT,
                None,
                None,
            );
            assert!(!req_disabled.headers_ref().unwrap().contains_key("x-hwid"));
            let req = subscription_request(
                &agent,
                &url,
                &origin,
                Duration::from_secs(1),
                SUBSCRIPTION_USER_AGENT,
                Some(&Secret("synthetic".into())),
                None,
            );
            let headers = req.headers_ref().unwrap();
            assert_eq!(headers["user-agent"], SUBSCRIPTION_USER_AGENT);
            assert_eq!(headers.contains_key("x-hwid"), expected);
        }
    }

    #[test]
    fn empty_hwid_override_uses_device_identity() {
        let agent = remote(Duration::from_secs(2));
        let url = remote_url("https://sub.example/").unwrap();
        let origin = url.origin();
        let dev = vaelis_sys::DeviceInfo {
            hwid: Secret("auto-machine-guid".into()),
            os: "Windows".into(),
            os_version: "10.0.26100".into(),
            model: "TestPC".into(),
        };
        let req_disabled = subscription_request(
            &agent,
            &url,
            &origin,
            Duration::from_secs(1),
            SUBSCRIPTION_USER_AGENT,
            None,
            None,
        );
        assert!(!req_disabled.headers_ref().unwrap().contains_key("x-hwid"));
        let req = subscription_request(
            &agent,
            &url,
            &origin,
            Duration::from_secs(1),
            SUBSCRIPTION_USER_AGENT,
            Some(&Secret(String::new())),
            Some(&dev),
        );
        let headers = req.headers_ref().unwrap();
        assert_eq!(headers["x-hwid"], "auto-machine-guid");
        assert_eq!(headers["x-device-os"], "Windows");
        assert_eq!(headers["x-ver-os"], "10.0.26100");
        assert_eq!(headers["x-device-model"], "TestPC");
    }

    #[test]
    fn redirect_policy_allows_https_subdomains_and_blocks_downgrade_or_ssrf() {
        let u = remote_url("https://sub.example/private").unwrap();
        assert_eq!(redirect(&u, "/next").unwrap().path(), "/next");
        assert_eq!(
            redirect(&u, "https://cdn.other.example/sub/token#DisplayName")
                .unwrap()
                .as_str(),
            "https://cdn.other.example/sub/token"
        );
        assert_eq!(
            redirect(&u, "//mirror.example/feed").unwrap().as_str(),
            "https://mirror.example/feed"
        );
        for value in [
            "http://sub.example/",
            "http://cdn.other.example/sub",
            "https://127.0.0.1/",
            "https://169.254.169.254/latest",
            "https://user@sub.example/",
            "https://host.local/sub",
        ] {
            assert!(redirect(&u, value).is_err(), "{value}");
        }
    }
    #[test]
    fn usage_is_bounded() {
        let q = quota("upload=123; download=47; total=1000; expire=800").unwrap();
        assert_eq!(
            (q.upload, q.download, q.total, q.expires_at),
            (Some(123), Some(47), Some(1000), Some(800))
        );
        assert!(quota("upload=1;upload=0").is_err());
        assert!(quota("expire=18446744073709551615").is_err());
    }
    #[test]
    fn cancelled_before_dns() {
        assert!(matches!(
            download(
                &Secret("https://sub.example/".into()),
                None,
                &AtomicBool::new(true)
            ),
            Err(Error::Cancelled)
        ));
    }
    #[test]
    fn content_disposition_and_truthy_headers() {
        assert!(truthy("TRUE") && truthy("yes") && truthy(" 1 ") && !truthy("false"));
        assert_eq!(
            content_disposition_title("attachment; filename*=UTF-8''My%20Sub.txt").as_deref(),
            Some("My Sub.txt")
        );
        assert_eq!(
            content_disposition_title("attachment; filename=\"../evil/Name.yaml\"").as_deref(),
            Some("Name.yaml")
        );
        assert!(content_disposition_title("attachment; filename=\"bad\x00name\"").is_none());
    }

    #[test]
    fn compat_ua_and_cancelled_download_with() {
        assert!(THRONE_COMPAT_USER_AGENT.starts_with("Throne/"));
        assert!(matches!(
            download_with(
                &Secret("https://sub.example/".into()),
                None,
                None,
                true,
                &AtomicBool::new(true)
            ),
            Err(Error::Cancelled)
        ));
    }
}
