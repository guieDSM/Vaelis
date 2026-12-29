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
        Ok(decoded.trim_start_matches('\u{feff}').trim().to_owned())
    }
}

/// A failed row fails the whole refresh so an incomplete document cannot delete
/// existing servers. Format detection unwraps base64 only once.
pub fn parse(input: &str) -> Result<Vec<Profile>> {
    decode(input, false)
}

fn is_pure_banner_xray(entry: &Profile) -> bool {
    if entry.kind != Protocol::XrayConfig {
        return false;
    }
    let Some(obj) = entry.settings.as_object() else {
        return false;
    };
    if obj.keys().any(|k| k != "outbounds") {
        return false;
    }
    let Some(nodes) = obj.get("outbounds").and_then(Value::as_array) else {
        return false;
    };
    !nodes.is_empty()
        && nodes
            .iter()
            .all(|node| matches!(node["protocol"].as_str(), Some("freedom" | "blackhole")))
        && check_remote(&entry.settings).is_ok()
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
    decode(input, true)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SubscriptionShape {
    Links,
    Clash,
    WireGuard,
    SingOutboundCollection,
    XrayOutboundCollection,
    XrayFullDocument,
    XrayFullDocumentArray,
    MixedJson,
}

fn linked_outbound(ob: &Value) -> bool {
    ob["streamSettings"]["sockopt"].get("dialerProxy").is_some()
        || ob.get("proxySettings").is_some()
}

fn json_shape(v: &Value) -> SubscriptionShape {
    use SubscriptionShape::*;
    if let Some(items) = v.as_array() {
        if !items.is_empty()
            && items
                .iter()
                .all(|item| !item.is_array() && json_shape(item) == XrayFullDocument)
        {
            return XrayFullDocumentArray;
        }
        if items.iter().all(|ob| ob.get("protocol").is_some()) {
            return if items.iter().any(linked_outbound) {
                XrayFullDocument
            } else {
                XrayOutboundCollection
            };
        }
        return MixedJson;
    }
    if v["kind"] == "xrayconfig" {
        return XrayFullDocument;
    }
    if let Some(nodes) = v["outbounds"].as_array() {
        if nodes.iter().any(|ob| ob.get("protocol").is_some()) {
            let direct_first =
                matches!(nodes[0]["protocol"].as_str(), Some("freedom" | "blackhole"));
            let linked = nodes.iter().any(linked_outbound);
            return if direct_first && !linked && v.as_object().is_some_and(|m| m.len() == 1) {
                XrayOutboundCollection
            } else {
                XrayFullDocument
            };
        }
        if nodes.iter().any(|node| node.get("type").is_some())
            || matches!(v["type"].as_str(), Some("selector" | "urltest"))
        {
            return SingOutboundCollection;
        }
    }
    // A malformed or empty configuration must not disappear as banner text.
    if v.get("outbounds").is_some() && v.get("endpoints").is_none()
        || ["routing", "observatory", "burstObservatory"]
            .iter()
            .any(|k| v.get(k).is_some())
    {
        return XrayFullDocument;
    }
    MixedJson
}

fn decode(input: &str, remote: bool) -> Result<Vec<Profile>> {
    use SubscriptionShape::*;
    let raw = decode_outer(input)?;
    let mut json = None;
    let mut multi_array = false;
    let shape = if raw.starts_with("[Interface]")
        || (raw.starts_with('#') && raw.contains("[Interface]") && raw.contains("[Peer]"))
    {
        WireGuard
    } else if raw.starts_with(['{', '[']) {
        let v = strict_json(raw.as_bytes(), MAX_DOCUMENT)?;
        let shape = json_shape(&v);
        multi_array = v.as_array().is_some_and(|a| a.len() > 1);
        json = Some(v);
        shape
    } else if raw.lines().any(|l| l.trim_start().starts_with("proxies:")) {
        Clash
    } else {
        Links
    };
    let mut out = Vec::new();
    match shape {
        WireGuard => push(&mut out, wireguard::parse_ini(&raw)?)?,
        Clash => clash::parse(&raw, &mut out)?,
        Links => {
            let lines = raw
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.starts_with(['#', ';']) && !s.starts_with("//"));
            let recover = remote && lines.clone().nth(1).is_some();
            for line in lines {
                push_link(line, &mut out, recover)?;
            }
        }
        _ => {
            let v = json.ok_or(BAD)?;
            if shape == XrayFullDocument {
                let v = if v.is_array() {
                    json!({"outbounds":v})
                } else {
                    v
                };
                json_entry(v, shape, &mut out, remote)?;
            } else if let Value::Array(items) = v {
                for item in items {
                    if let Some(line) = item.as_str() {
                        push_link(line, &mut out, remote)?;
                    } else {
                        if item.is_array() {
                            return Err(BAD);
                        }
                        let member = if shape == XrayFullDocumentArray {
                            XrayFullDocument
                        } else {
                            json_shape(&item)
                        };
                        json_entry(item, member, &mut out, remote)?;
                    }
                }
            } else {
                json_entry(v, shape, &mut out, remote)?;
            }
        }
    }
    if out.is_empty() {
        return Err(BAD);
    }
    if remote {
        let mut kept = Vec::with_capacity(out.len());
        for entry in out {
            match validate_remote_entry(&entry) {
                Ok(()) => kept.push(entry),
                Err(Error::Unsupported) if multi_array && is_pure_banner_xray(&entry) => {}
                Err(e) => {
                    return Err(if entry.kind == Protocol::XrayConfig {
                        BAD
                    } else {
                        e
                    });
                }
            }
        }
        out = kept;
        if out.is_empty() {
            return Err(BAD);
        }
    }
    Ok(out)
}

fn push_link(line: &str, out: &mut Vec<Profile>, recover: bool) -> Result<()> {
    // Encoded configuration links are atomic even among provider banner lines.
    if let Some((scheme, _)) = line.split_once("://")
        && (scheme.eq_ignore_ascii_case("json") || scheme.eq_ignore_ascii_case("throne"))
    {
        return push(out, link::config_link(line, out.len() + 1)?);
    }
    match parse_link(line) {
        Ok(p) if !recover || validate_remote_entry(&p).is_ok() => push(out, p),
        _ if recover => Ok(()),
        Err(e) => Err(e),
        _ => Err(BAD),
    }
}

pub(crate) fn config_entry(mut v: Value, index: usize) -> Result<Profile> {
    // from_value resolves the inner provider title before the wrapper name.
    // Supply the ordinal only when no valid root title is available.
    if v.is_array() && json_shape(&v) == SubscriptionShape::XrayFullDocument {
        v = json!({"outbounds":v});
    }
    if v["type"] == "custom" {
        if !v["name"]
            .as_str()
            .is_some_and(|s| text(s.trim(), 256).is_ok())
        {
            let inner = strict_json(v["config"].as_str().ok_or(BAD)?.as_bytes(), MAX_PROFILE)?;
            if inner["outbounds"]
                .as_array()
                .is_some_and(|a| a.iter().any(|o| o.get("protocol").is_some()))
            {
                v["name"] = json!(format!("Конфигурация Xray {index}"));
            }
        }
    } else if v["kind"] != "xrayconfig"
        && json_shape(&v) == SubscriptionShape::XrayFullDocument
        && !["remarks", "name", "tag"]
            .iter()
            .any(|k| v[k].as_str().is_some_and(|s| text(s.trim(), 256).is_ok()))
    {
        v["name"] = json!(format!("Конфигурация Xray {index}"));
    }
    from_value(v)
}

fn json_entry(
    v: Value,
    shape: SubscriptionShape,
    out: &mut Vec<Profile>,
    remote: bool,
) -> Result<()> {
    if shape == SubscriptionShape::XrayFullDocument || v["type"] == "custom" {
        // Fail closed on the first unsupported document. A partial replacement
        // would delete previously usable entries, even if other rows parsed.
        let p = config_entry(v, out.len() + 1).map_err(|_| BAD)?;
        if shape == SubscriptionShape::XrayFullDocument && p.kind != Protocol::XrayConfig {
            return Err(BAD);
        }
        return push(out, p);
    }
    if remote && (v.get("outbounds").is_some() || v.get("endpoints").is_some()) {
        let mut v = v;
        let root = v.as_object_mut().ok_or(BAD)?;
        for key in ["outbounds", "endpoints"] {
            if let Some(items) = root.remove(key) {
                let Value::Array(items) = items else {
                    return Err(BAD);
                };
                for item in items {
                    push_remote_outbound(item, out)?;
                }
            }
        }
        return Ok(());
    }
    if remote && v.get("version").is_none() {
        return push_remote_outbound(v, out);
    }
    json_entries(v, out)
}

fn normalize_xray_outbound(mut item: Value) -> Option<Value> {
    let proto = item.get("protocol").and_then(Value::as_str)?;
    if matches!(proto, "freedom" | "blackhole" | "dns" | "loopback") {
        return None;
    }
    if proto == "vless"
        && let Some(settings) = item.get("settings").and_then(Value::as_object)
        && settings.len() == 1
        && let Some(first) = settings
            .get("vnext")
            .and_then(Value::as_array)
            .filter(|a| a.len() == 1)
            .and_then(|a| a.first())
            .and_then(Value::as_object)
        && first.len() == 3
        && let Some(user) = first
            .get("users")
            .and_then(Value::as_array)
            .filter(|a| a.len() == 1)
            .and_then(|a| a.first())
            .and_then(Value::as_object)
        && user
            .keys()
            .all(|k| matches!(k.as_str(), "id" | "encryption" | "flow"))
        && user.get("flow").is_none_or(Value::is_string)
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
    // Linked chains cannot be split into standalone relay hops without changing routing.
    if linked_outbound(&item) {
        return Err(BAD);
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

fn json_entries(v: Value, result: &mut Vec<Profile>) -> Result<()> {
    match v {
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
            "remarks":"🇪🇺 Авто","dns":{"servers":["localhost"]},"meta":{"panel":"example"},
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
        assert_eq!(parse_remote(&json!([v, bad, second]).to_string()), Err(BAD));
        for input in [v.clone(), json!([v, "banner", second])] {
            let entries = parse_remote(&input.to_string()).unwrap();
            assert_eq!(entries.len(), if input.is_array() { 2 } else { 1 });
            assert_eq!(entries[0].name, "🇪🇺 Авто");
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
        for key in ["inbounds", "api", "stats", "policy", "file"] {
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
