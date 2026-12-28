//! Bounded decoders for profile and subscription formats.
#![forbid(unsafe_code)]

mod clash;
mod export;
mod link;
mod wireguard;

pub use link::parse_link;
use serde_json::{Value, json};
use std::collections::HashSet;
use url::Url;
use vaelis_config::{from_value, normalize};
use vaelis_model::*;

const BAD: Error = Error::InvalidSubscription;

fn decode_outer(input: &str) -> Result<String> {
    if input.len() > MAX_DOCUMENT {
        return Err(Error::LimitExceeded);
    }
    let raw = input.trim_start_matches('\u{feff}').trim();
    if raw.is_empty() {
        return Err(BAD);
    }
    if raw.starts_with(['[', '{']) || raw.contains("://") || raw.contains("proxies:") {
        Ok(raw.to_owned())
    } else {
        let b64: String = raw.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        let bytes = decode64(&b64)?;
        let decoded = std::str::from_utf8(&bytes).map_err(|_| BAD)?;
        Ok(decoded.trim().to_owned())
    }
}

/// A failed row fails the whole refresh so an incomplete document cannot delete
/// existing servers. Format detection unwraps base64 only once.
pub fn parse(input: &str) -> Result<Vec<Profile>> {
    let raw = decode_outer(input)?;
    let mut result = Vec::new();
    document(&raw, &mut result)?;
    if result.is_empty() {
        return Err(BAD);
    }
    Ok(result)
}

fn validate_remote_entry(entry: &Profile) -> Result<()> {
    if matches!(
        entry.kind,
        Protocol::Direct
            | Protocol::Chain
            | Protocol::Autoselector
            | Protocol::Tailscale
            | Protocol::SingConfig
    ) || matches!(
        entry.settings["protocol"].as_str(),
        Some("freedom" | "blackhole")
    ) {
        return Err(Error::Unsupported);
    }
    if entry.kind == Protocol::XrayConfig {
        let nodes = entry.settings["outbounds"].as_array().ok_or(BAD)?;
        if !nodes
            .iter()
            .any(|node| !matches!(node["protocol"].as_str(), Some("freedom" | "blackhole")))
        {
            return Err(Error::Unsupported);
        }
    }
    check_remote(&entry.settings)
}

pub fn parse_remote(input: &str) -> Result<Vec<Profile>> {
    let raw = decode_outer(input)?;
    let mut entries = Vec::new();
    // Handle Xray documents before the generic collection decoder can split
    // them. Recovery uses the same atomic validation for every array member.
    let parsed = if raw.starts_with(['{', '[']) && !raw.starts_with("[Interface]") {
        let value = strict_json(raw.as_bytes(), MAX_DOCUMENT)?;
        if is_xray_document(&value)
            || value
                .as_array()
                .is_some_and(|a| a.iter().any(is_xray_document))
        {
            extract_remote_json(value, &mut entries)?;
            return if entries.is_empty() {
                Err(BAD)
            } else {
                Ok(entries)
            };
        }
        json_entries(value, &mut entries)
    } else {
        document(&raw, &mut entries)
    };
    let strict = parsed.and_then(|()| {
        if entries.is_empty() {
            return Err(BAD);
        }
        for entry in &entries {
            validate_remote_entry(entry)?;
        }
        Ok(entries)
    });
    if strict.is_ok() {
        return strict;
    }

    // Remote subscriptions from real panels (Remnawave, Marzban, 3x-ui, Happ)
    // commonly include status/expiry banner lines pointing at `127.0.0.1` or
    // `0.0.0.0`, or full sing-box/Xray JSON configs containing auxiliary
    // `direct`/`block`/`selector` outbounds alongside real proxy nodes.
    // Recover valid, SSRF-checked remote entries without weakening single-entry
    // validation or ever letting a local/insecure node slip through.
    if raw.starts_with(['{', '[']) {
        if let Ok(value) = strict_json(raw.as_bytes(), MAX_DOCUMENT) {
            let mut extracted = Vec::new();
            if extract_remote_json(value, &mut extracted).is_ok() && !extracted.is_empty() {
                return Ok(extracted);
            }
        }
        return strict;
    }
    if !raw.starts_with("[Interface]")
        && !raw.lines().any(|l| l.trim_start().starts_with("proxies:"))
    {
        let lines: Vec<&str> = raw
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with(['#', ';']) && !s.starts_with("//"))
            .collect();
        if lines.len() >= 2 {
            let mut valid = Vec::new();
            for line in lines {
                if let Ok(p) = parse_link(line)
                    && validate_remote_entry(&p).is_ok()
                {
                    push(&mut valid, p)?;
                }
            }
            if !valid.is_empty() {
                return Ok(valid);
            }
        }
    }
    strict
}

fn normalize_xray_outbound(mut item: Value) -> Option<Value> {
    let proto = item.get("protocol").and_then(Value::as_str)?;
    if matches!(proto, "freedom" | "blackhole" | "dns" | "loopback") {
        return None;
    }
    if proto == "vless"
        && let Some(settings) = item.get("settings").and_then(Value::as_object)
        && !settings.contains_key("address")
        && let Some(first) = settings
            .get("vnext")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_object)
        && let Some(user) = first
            .get("users")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_object)
    {
        let mut simple = serde_json::Map::new();
        simple.insert("address".into(), first.get("address")?.clone());
        simple.insert("port".into(), first.get("port")?.clone());
        simple.insert("id".into(), user.get("id")?.clone());
        simple.insert(
            "encryption".into(),
            user.get("encryption")
                .cloned()
                .unwrap_or_else(|| json!("none")),
        );
        if let Some(flow) = user
            .get("flow")
            .filter(|v| v.as_str().is_some_and(|s| !s.is_empty()))
        {
            simple.insert("flow".into(), flow.clone());
        }
        item["settings"] = Value::Object(simple);
    }
    Some(item)
}

fn push_remote_outbound(item: Value, out: &mut Vec<Profile>) -> Result<()> {
    if matches!(
        item.get("type").and_then(Value::as_str),
        Some("direct" | "block" | "dns" | "selector" | "urltest")
    ) || matches!(
        item.get("protocol").and_then(Value::as_str),
        Some("freedom" | "blackhole" | "dns" | "loopback")
    ) {
        return Ok(());
    }
    let candidate = if item.get("protocol").is_some() {
        let Some(norm) = normalize_xray_outbound(item) else {
            return Ok(());
        };
        norm
    } else {
        item
    };
    if let Ok(p) = from_value(candidate)
        && validate_remote_entry(&p).is_ok()
    {
        push(out, p)?;
    }
    Ok(())
}

// A named or routed Xray document is atomic, even during partial recovery.
fn is_xray_document(v: &Value) -> bool {
    v["outbounds"]
        .as_array()
        .is_some_and(|a| a.iter().any(|ob| ob.get("protocol").is_some()))
}

fn extract_remote_json(mut v: Value, out: &mut Vec<Profile>) -> Result<()> {
    // A bare, unnamed list with a direct default is a node collection.
    if is_xray_document(&v)
        && !(v.as_object().is_some_and(|m| m.len() == 1)
            && matches!(
                v["outbounds"][0]["protocol"].as_str(),
                Some("freedom" | "blackhole")
            ))
    {
        let m = v.as_object_mut().ok_or(BAD)?;
        m.remove("dns");
        m.remove("meta");
        if m.contains_key("remarks") {
            m.remove("name");
            m.remove("tag");
        }
        if let Ok(p) = from_value(v)
            && p.kind == Protocol::XrayConfig
            && validate_remote_entry(&p).is_ok()
        {
            push(out, p)?;
        }
        return Ok(());
    }
    match v {
        Value::Array(items) => {
            for item in items {
                if let Some(s) = item.as_str() {
                    if let Ok(p) = parse_link(s)
                        && validate_remote_entry(&p).is_ok()
                    {
                        push(out, p)?;
                    }
                } else if item.get("outbounds").is_some() || item.get("endpoints").is_some() {
                    extract_remote_json(item, out)?;
                } else {
                    push_remote_outbound(item, out)?;
                }
            }
        }
        Value::Object(mut m) if m.contains_key("outbounds") || m.contains_key("endpoints") => {
            for key in ["outbounds", "endpoints"] {
                if let Some(Value::Array(items)) = m.remove(key) {
                    for item in items {
                        push_remote_outbound(item, out)?;
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn check_remote(v: &Value) -> Result<()> {
    match v {
        Value::Object(m) => {
            for (key, value) in m {
                if matches!(
                    key.as_str(),
                    "bind_interface" | "inet4_bind_address" | "inet6_bind_address" | "reuse_addr"
                ) {
                    return Err(Error::Unsupported);
                }
                if matches!(key.as_str(), "server" | "address")
                    && let Some(addr) = value.as_str()
                {
                    let name = host(addr)?;
                    match name.parse::<std::net::IpAddr>() {
                        Ok(ip) if !public_ip(ip) => return Err(BAD),
                        Err(_)
                            if !name.contains('.')
                                || [
                                    ".localhost",
                                    ".local",
                                    ".internal",
                                    ".home.arpa",
                                    ".onion",
                                ]
                                .iter()
                                .any(|s| name.ends_with(s)) =>
                        {
                            return Err(BAD);
                        }
                        _ => {}
                    }
                }
                check_remote(value)?;
            }
        }
        Value::Array(a) => {
            for child in a {
                check_remote(child)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn push(result: &mut Vec<Profile>, p: Profile) -> Result<()> {
    if result.len() >= MAX_PROFILES {
        return Err(Error::LimitExceeded);
    }
    result.push(p);
    Ok(())
}

fn document(raw: &str, result: &mut Vec<Profile>) -> Result<()> {
    if raw.starts_with("[Interface]")
        || (raw.starts_with('#') && raw.contains("[Interface]") && raw.contains("[Peer]"))
    {
        return push(result, wireguard::parse_ini(raw)?);
    }
    if raw.starts_with(['{', '[']) {
        let value = strict_json(raw.as_bytes(), MAX_DOCUMENT)?;
        return json_entries(value, result);
    }
    if raw.lines().any(|l| l.trim_start().starts_with("proxies:")) {
        return clash::parse(raw, result);
    }
    for line in raw
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with(['#', ';']) && !s.starts_with("//"))
    {
        push(result, parse_link(line)?)?;
    }
    Ok(())
}

fn json_entries(v: Value, result: &mut Vec<Profile>) -> Result<()> {
    match v {
        Value::Array(a) => {
            for item in a {
                if let Some(s) = item.as_str() {
                    push(result, parse_link(s)?)?;
                } else {
                    push(result, from_value(item)?)?;
                }
            }
        }
        Value::Object(mut root) if root.contains_key("servers") && root.contains_key("version") => {
            if root["version"] != 1 {
                return Err(BAD);
            }
            let Some(Value::Array(list)) = root.remove("servers") else {
                return Err(BAD);
            };
            for mut item in list {
                let m = item.as_object_mut().ok_or(BAD)?;
                for k in ["id", "bytes_used", "bytes_remaining"] {
                    m.remove(k);
                }
                if let Some(opts) = m.remove("plugin_opts").or_else(|| m.remove("plugin-opts"))
                    && opts != ""
                {
                    m.insert("plugin_opts".into(), opts);
                }
                if m.get("plugin") == Some(&json!("")) {
                    m.remove("plugin");
                }
                m.insert("type".into(), json!("shadowsocks"));
                push(result, from_value(item)?)?;
            }
        }
        Value::Object(mut m)
            if (m.contains_key("outbounds") || m.contains_key("endpoints"))
                && m.keys()
                    .all(|k| matches!(k.as_str(), "outbounds" | "endpoints" | "remarks"))
                && !m
                    .get("outbounds")
                    .and_then(Value::as_array)
                    .is_some_and(|a| {
                        a.iter()
                            .any(|v| matches!(v["type"].as_str(), Some("selector" | "urltest")))
                    }) =>
        {
            for key in ["outbounds", "endpoints"] {
                let Some(v) = m.remove(key) else {
                    continue;
                };
                let Value::Array(items) = v else {
                    return Err(BAD);
                };
                for item in items {
                    if matches!(item["type"].as_str(), Some("direct" | "block" | "dns"))
                        || matches!(
                            item["protocol"].as_str(),
                            Some("freedom" | "blackhole" | "dns" | "loopback")
                        )
                    {
                        continue;
                    }
                    push(result, from_value(item)?)?;
                }
            }
        }
        _ => push(result, from_value(v)?)?,
    }
    Ok(())
}

/// Prefer interoperable links and preserve unrepresentable options using
/// the native share object.
pub fn export(profiles: &[Profile], links: bool, base64: bool) -> Result<Secret> {
    if profiles.is_empty() || profiles.len() > MAX_PROFILES {
        return Err(BAD);
    }
    let mut data = Secret(String::new());
    if !links {
        data.0.push('[');
    }
    for (i, p) in profiles.iter().enumerate() {
        if i > 0 {
            data.0.push(if links { '\n' } else { ',' });
        }
        if links {
            data.0.push_str(&export::link(p)?);
        } else {
            data.0.push_str(&serde_json::to_string(p).map_err(|_| BAD)?);
        }
        if data.0.len() >= MAX_DOCUMENT {
            return Err(Error::LimitExceeded);
        }
    }
    if !links {
        data.0.push(']');
    }
    if base64 {
        use base64::{Engine, engine::general_purpose::STANDARD};
        data = Secret(STANDARD.encode(&data.0));
    }
    if data.0.len() > MAX_DOCUMENT {
        return Err(Error::LimitExceeded);
    }
    Ok(data)
}

/// Parse a deep link without performing network requests or changing storage.
pub fn sources(link: &str) -> Result<Vec<(Secret, String)>> {
    let (prefix, data) = link.split_once("://").ok_or(BAD)?;
    if !prefix.eq_ignore_ascii_case("throne") {
        return Err(BAD);
    }
    let (op, b64) = data.split_once('/').ok_or(BAD)?;
    let batch = op.eq_ignore_ascii_case("remoteroute");
    if !batch && !op.eq_ignore_ascii_case("addsub") {
        return Err(BAD);
    }
    let bytes = decode64(b64)?;
    let raw = std::str::from_utf8(&bytes).map_err(|_| BAD)?;
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for line in raw.lines() {
        if result.len() >= if batch { 32 } else { 1 } {
            return Err(Error::LimitExceeded);
        }
        text(line, 8192)?;
        let mut url = Url::parse(line).map_err(|_| BAD)?;
        let name = link::decode(url.fragment().or_else(|| url.host_str()).ok_or(BAD)?)?;
        text(&name, 256)?;
        url.set_fragment(None);
        remote_url(url.as_str())?;
        if seen.insert(url.to_string()) {
            result.push((Secret(url.into()), name));
        }
    }
    if result.is_empty() {
        return Err(BAD);
    }
    Ok(result)
}

fn profile(v: Value, name: Option<String>) -> Result<Profile> {
    let mut p = from_value(v)?;
    if let Some(name) = name.filter(|s| !s.is_empty()) {
        p.name = name;
        normalize(&mut p)?;
    }
    Ok(p)
}

pub fn refresh_due(
    now: i64,
    last_success: i64,
    minutes: u32,
    since_attempt: Option<std::time::Duration>,
) -> bool {
    minutes >= 30
        && since_attempt.is_none_or(|v| v.as_secs() >= 300)
        && (last_success <= 0
            || last_success > now
            || now.saturating_sub(last_success) >= i64::from(minutes) * 60)
}

#[cfg(test)]
mod remote_tests {
    use super::*;

    fn fixture() -> Value {
        let mut edge = json!({
            "tag":"EDGE:a","protocol":"vless",
            "settings":{"address":"a.example.org","port":443,"id":format!("{:032x}",1),"encryption":"none"},
            "streamSettings":{"method":"xhttp","security":"reality",
                "realitySettings":{"fingerprint":"chrome","password":"A".repeat(43),"shortId":"ab","serverName":"a.example.org"},
                "xhttpSettings":{"host":"a.example.org","path":"/test","mode":"packet-up",
                    "scMaxEachPostBytes":"1000-2000","uplinkDataKey":"data","uplinkDataPlacement":"body",
                    "uplinkHTTPMethod":"POST","xmux":{"maxConcurrency":"2-4"}}}
        });
        let first = edge.clone();
        edge["tag"] = json!("EDGE:b");
        edge["settings"]["address"] = json!("b.example.org");
        edge["streamSettings"] = json!({"method":"tcp","security":"tls","tlsSettings":{
            "fingerprint":"chrome","serverName":"b.example.org","alpn":["h2"]}});
        json!({
            "remarks":"рџ‡Єрџ‡є РђРІС‚Рѕ","dns":{"servers":["localhost"]},"meta":{"panel":"example"},
            "outbounds":[first,edge,{"tag":"direct","protocol":"freedom"},{"tag":"block","protocol":"blackhole"}],
            "routing":{"rules":[{"protocol":["bittorrent"],"outboundTag":"direct"},
                {"domain":["domain:example.org"],"outboundTag":"EDGE:b"},
                {"network":"tcp,udp","balancerTag":"best"}],
                "balancers":[{"tag":"best","selector":["EDGE:"],"fallbackTag":"EDGE:b",
                "strategy":{"type":"leastLoad","settings":{"costs":[{"match":"EDGE:b","value":100000}],
                "expected":1,"maxRTT":"2s","tolerance":0.34}}}]},
            "burstObservatory":{"subjectSelector":["EDGE:"],"pingConfig":{"destination":"https://example.org/generate_204",
                "httpMethod":"HEAD","sampling":6,"timeout":"5s","interval":"30s"}}
        })
    }

    #[test]
    fn full_xray_survives_mixed_remote_arrays() {
        let v = fixture();
        let mut bad = v.clone();
        bad["outbounds"][1]["settings"]["address"] = json!("localhost");
        let mut second = v.clone();
        second["remarks"] = json!("Other");
        for input in [v.clone(), json!([v, "banner", bad, second])] {
            let entries = parse_remote(&input.to_string()).unwrap();
            assert_eq!(entries.len(), if input.is_array() { 2 } else { 1 });
            assert_eq!(entries[0].name, "рџ‡Єрџ‡є РђРІС‚Рѕ");
            if input.is_array() {
                assert_eq!(entries[1].name, "Other");
            }
            for p in entries {
                assert_eq!(p.kind, Protocol::XrayConfig);
                assert_eq!(
                    p.settings,
                    json!({"outbounds":v["outbounds"],"routing":v["routing"],"burstObservatory":v["burstObservatory"]})
                );
            }
        }
    }

    #[test]
    fn full_xray_keeps_distinct_profiles_with_shared_relays() {
        let mut configs = vec![fixture(); 33];
        for (i, config) in configs.iter_mut().enumerate() {
            config["remarks"] = json!(format!("Choice {i}"));
        }
        let entries = parse_remote(&Value::Array(configs).to_string()).unwrap();
        assert_eq!(entries.len(), 33);
        for (i, entry) in entries.iter().enumerate() {
            assert_eq!(entry.kind, Protocol::XrayConfig);
            assert_eq!(entry.name, format!("Choice {i}"));
        }
    }

    #[test]
    fn unsafe_full_xray_never_recovers_individual_hops() {
        for (path, value) in [
            ("/outbounds/1/settings/address", json!("127.0.0.1")),
            ("/outbounds/1/settings/address", json!("10.0.0.1")),
            ("/outbounds/1/settings/address", json!("router.local")),
            ("/outbounds/0/streamSettings/method", json!("unknown")),
            ("/routing/rules/0/protocol/0", json!("ext:bad")),
            ("/routing/rules/1/domain/0", json!("ext:bad.dat:test")),
            (
                "/routing/rules/1/domain/0",
                json!("ext-geosite:bad.dat:test"),
            ),
            ("/routing/rules/1/outboundTag", json!("missing")),
            ("/routing/rules/2/balancerTag", json!("missing")),
            ("/routing/balancers/0/fallbackTag", json!("missing")),
            (
                "/routing/balancers/0/strategy/settings/tolerance",
                json!(1.1),
            ),
            (
                "/burstObservatory/pingConfig/destination",
                json!("https://localhost/"),
            ),
            ("/burstObservatory/pingConfig/sampling", json!(65)),
        ] {
            let mut v = fixture();
            *v.pointer_mut(path).unwrap() = value;
            assert!(parse_remote(&v.to_string()).is_err(), "{path}");
        }
        for key in ["inbounds", "api", "log", "stats", "policy", "file"] {
            let mut v = fixture();
            v[key] = json!({});
            assert!(parse_remote(&v.to_string()).is_err());
        }
        for key in [
            "bind_interface",
            "inet4_bind_address",
            "inet6_bind_address",
            "reuse_addr",
        ] {
            let mut v = fixture();
            v["outbounds"][1][key] = json!(true);
            assert!(parse_remote(&v.to_string()).is_err());
        }
        let mut invalid_url = fixture();
        invalid_url["burstObservatory"]["pingConfig"]["connectivity"] = json!("https://127.0.0.1/");
        assert!(parse_remote(&invalid_url.to_string()).is_err());
        let mut v = fixture();
        v["routing"]["rules"][2]["outboundTag"] = json!("direct");
        assert!(parse_remote(&v.to_string()).is_err());
        v["routing"]["rules"][2] = json!({"network":"tcp"});
        assert!(parse_remote(&v.to_string()).is_err());
    }
}
