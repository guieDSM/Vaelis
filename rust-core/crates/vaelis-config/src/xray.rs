use super::*;
use serde_json::json;
use uuid::Uuid;
use vaelis_model::host;

pub(super) fn validate(v: &Value, full: bool) -> Result<()> {
    object(v, "protocol settings streamSettings mux")?;
    let protocol = string(v, "protocol")?;
    let settings = &v["settings"];
    match protocol {
        "blackhole" | "freedom" => {
            if v.get("settings").is_some() {
                object(settings, "")?;
            }
            if v.get("streamSettings").is_some() || v.get("mux").is_some() {
                return Err(BAD);
            }
            return Ok(());
        }
        "vless" | "vmess" | "trojan" | "shadowsocks" | "socks" | "http" => {}
        _ => return Err(BAD),
    }
    let peers = if let Some(key) = ["vnext", "servers"]
        .into_iter()
        .find(|k| settings.get(k).is_some())
    {
        object(settings, key)?;
        entries(&settings[key], full)?
    } else {
        std::slice::from_ref(settings)
    };
    for peer in peers {
        object(
            peer,
            "address port users id password user pass email security flow encryption level alterId method",
        )?;
        host(string(peer, "address")?)?;
        port(peer, "port")?;
        if let Some(users) = peer.get("users") {
            object(peer, "address port users")?;
            for user in entries(users, full)? {
                object(
                    user,
                    "id password user pass email security flow encryption level alterId",
                )?;
                validate_user(protocol, user)?;
            }
        } else {
            validate_user(protocol, peer)?;
        }
    }
    if let Some(m) = v.get("mux") {
        object(m, "enabled concurrency xudpConcurrency xudpProxyUDP443")?;
        optional_fields(m, "enabled", Value::is_boolean)?;
        optional_fields(m, "concurrency xudpConcurrency", |x| {
            x.as_i64().is_some_and(|n| (-1..=256).contains(&n))
        })?;
    }
    if let Some(s) = v.get("streamSettings") {
        stream(s, full)?;
    }
    Ok(())
}

fn entries(v: &Value, full: bool) -> Result<&[Value]> {
    v.as_array()
        .filter(|a| !a.is_empty() && a.len() <= if full { 128 } else { 1 })
        .map(Vec::as_slice)
        .ok_or(BAD)
}

fn validate_user(protocol: &str, user: &Value) -> Result<()> {
    match protocol {
        "vless" | "vmess" => {
            Uuid::parse_str(string(user, "id")?).map_err(|_| BAD)?;
        }
        "shadowsocks" => {
            string(user, "method")?;
            string(user, "password")?;
        }
        "trojan" => {
            string(user, "password")?;
        }
        _ => {}
    }
    optional_fields(
        user,
        "user pass email password id flow encryption security method",
        Value::is_string,
    )?;
    optional_fields(user, "level alterId", |x| {
        x.as_u64().is_some_and(|n| n <= 65535)
    })?;
    Ok(())
}

fn stream(s: &Value, full: bool) -> Result<()> {
    object(
        s,
        "network method security tlsSettings realitySettings wsSettings httpupgradeSettings grpcSettings xhttpSettings splithttpSettings sockopt",
    )?;
    if let Some(sock) = s.get("sockopt") {
        object(sock, "dialerProxy")?;
        if !full || string(sock, "dialerProxy")?.len() > 128 {
            return Err(BAD);
        }
    }
    // Xray gives method precedence over network. Reject ambiguous declarations.
    let network = s.get("method").unwrap_or(&s["network"]);
    if s.get("network").is_some() && network != &s["network"] {
        return Err(BAD);
    }
    optional_fields(s, "network method", |v| {
        matches!(
            v.as_str(),
            Some("raw" | "tcp" | "ws" | "httpupgrade" | "grpc" | "xhttp" | "splithttp")
        )
    })?;
    optional_fields(s, "security", |v| {
        matches!(v.as_str(), Some("none" | "tls" | "reality"))
    })?;
    if s.get("tlsSettings").is_some() && s["security"] != "tls"
        || s.get("realitySettings").is_some() && s["security"] != "reality"
    {
        return Err(BAD);
    }
    if let Some(t) = s.get("tlsSettings") {
        object(
            t,
            "serverName allowInsecure alpn fingerprint minVersion maxVersion rejectUnknownSni pinnedPeerCertificateChainSha256",
        )?;
        if t.get("allowInsecure").is_some_and(|x| x != false) {
            return Err(BAD);
        }
        optional_fields(
            t,
            "serverName fingerprint minVersion maxVersion",
            Value::is_string,
        )?;
        optional_fields(t, "alpn pinnedPeerCertificateChainSha256", strings)?;
        if let Some(name) = t.get("serverName") {
            host(name.as_str().ok_or(BAD)?)?;
        }
    }
    if s["security"] == "reality" {
        let r = &s["realitySettings"];
        object(
            r,
            "serverName fingerprint publicKey password shortId spiderX show",
        )?;
        host(string(r, "serverName")?)?;
        let pk = string(r, "publicKey").or_else(|_| string(r, "password"))?;
        let sid = r["shortId"].as_str().unwrap_or("");
        if !key32(pk)
            || sid.len() > 16
            || !sid.len().is_multiple_of(2)
            || !sid.bytes().all(|c| c.is_ascii_hexdigit())
            || r["show"] == true
        {
            return Err(BAD);
        }
    }
    for key in [
        "wsSettings",
        "httpupgradeSettings",
        "grpcSettings",
        "xhttpSettings",
        "splithttpSettings",
    ] {
        let Some(t) = s.get(key) else {
            continue;
        };
        if network != key.trim_end_matches("Settings") {
            return Err(BAD);
        }
        match key {
            "grpcSettings" => {
                object(
                    t,
                    "authority serviceName multiMode idle_timeout health_check_timeout permit_without_stream initial_windows_size",
                )?;
            }
            "wsSettings" | "httpupgradeSettings" => {
                object(t, "path host headers heartbeatPeriod")?;
            }
            _ => {
                object(
                    t,
                    "path host headers mode extra scMaxEachPostBytes uplinkDataKey uplinkDataPlacement uplinkHTTPMethod xmux",
                )?;
                optional_fields(t, "mode", |x| {
                    matches!(
                        x.as_str(),
                        Some("auto" | "packet-up" | "stream-up" | "stream-one")
                    )
                })?;
                if let Some(extra) = t.get("extra") {
                    object(
                        extra,
                        "headers xPaddingBytes xPaddingObfsMode xPaddingKey xPaddingHeader xPaddingPlacement xPaddingMethod noGRPCHeader noSSEHeader uplinkHTTPMethod sessionPlacement sessionKey seqPlacement seqKey uplinkDataPlacement uplinkDataKey uplinkChunkSize scMaxEachPostBytes scMinPostsIntervalMs scMaxBufferedPosts scMaxConcurrentPosts scStreamUpServerSecs serverMaxHeaderBytes enableXmux xmux host path mode",
                    )?;
                    optional_fields(extra, "host path mode", |v| {
                        v.as_str().is_some_and(|s| s.len() <= 256)
                    })?;
                    if let Some(h) = extra.get("headers") {
                        headers(h)?;
                    }
                }
                for extra in std::iter::once(t).chain(t.get("extra")) {
                    if let Some(x) = extra.get("xmux") {
                        let fields = object(
                            x,
                            "maxConcurrency maxConnections cMaxReuseTimes hMaxRequestTimes hMaxReusableSecs hKeepAlivePeriod",
                        )?;
                        for v in fields.values() {
                            range(v)?;
                        }
                    }
                    for k in [
                        "xPaddingBytes",
                        "scMaxEachPostBytes",
                        "scMinPostsIntervalMs",
                        "scMaxBufferedPosts",
                        "scMaxConcurrentPosts",
                        "scStreamUpServerSecs",
                        "uplinkChunkSize",
                        "serverMaxHeaderBytes",
                    ] {
                        if let Some(x) = extra.get(k) {
                            range(x)?;
                        }
                    }
                    optional_fields(
                        extra,
                        "noGRPCHeader noSSEHeader xPaddingObfsMode enableXmux",
                        Value::is_boolean,
                    )?;
                    optional_fields(
                        extra,
                        "xPaddingKey xPaddingHeader xPaddingPlacement xPaddingMethod uplinkHTTPMethod sessionPlacement sessionKey seqPlacement seqKey uplinkDataPlacement uplinkDataKey",
                        |v| {
                            v.as_str()
                                .is_some_and(|s| s.len() <= 256 && !s.chars().any(char::is_control))
                        },
                    )?;
                }
            }
        }
        optional_fields(t, "path host authority serviceName", Value::is_string)?;
        if let Some(h) = t.get("headers") {
            headers(h)?;
        }
    }
    Ok(())
}

fn range(v: &Value) -> Result<()> {
    let raw = if let Some(raw) = v.as_str() {
        raw.trim().to_string()
    } else {
        v.as_u64().ok_or(BAD)?.to_string()
    };
    if raw.is_empty() {
        return Ok(());
    }
    let (a, b) = raw.split_once('-').unwrap_or((&raw, &raw));
    let lo = a.parse::<u32>().map_err(|_| BAD)?;
    let hi = b.parse::<u32>().map_err(|_| BAD)?;
    if lo > hi || hi > 64 * 1024 * 1024 {
        return Err(BAD);
    }
    Ok(())
}

pub(super) fn bridge(port: u16, key: &str) -> Value {
    json!({"protocol":"socks","tag":"bridge","listen":"127.0.0.1","port":port,
        "settings":{"auth":"password","accounts":[{"user":"throne","pass":key}],"udp":true,"ip":"127.0.0.1"}})
}

pub(super) fn egress(port: u16, key: &str) -> Value {
    json!({"tag":"return","protocol":"socks","settings":{"servers":[{"address":"127.0.0.1","port":port,
        "users":[{"user":"throne","pass":key}]}]}})
}

// Client listeners are never run. Recognize local HTTP/SOCKS listeners only,
// and leave inbound-dependent routing to the strict routing validator.
pub(super) fn strip_client_fields(v: &mut Value) -> Result<()> {
    let m = v.as_object_mut().ok_or(BAD)?;
    m.remove("dns");
    m.remove("meta");
    if let Some(log) = m.remove("log") {
        object(&log, "loglevel access error dnsLog maskAddress")?;
        optional_fields(&log, "access error", |x| {
            matches!(x.as_str(), Some("" | "none"))
        })?;
        optional_fields(&log, "loglevel", |x| {
            matches!(
                x.as_str(),
                Some("none" | "error" | "warning" | "info" | "debug")
            )
        })?;
        optional_fields(&log, "dnsLog", Value::is_boolean)?;
        optional_fields(&log, "maskAddress", |x| {
            matches!(x.as_str(), Some("" | "quarter" | "half" | "full"))
        })?;
    }
    if let Some(list) = m.remove("inbounds") {
        for inbound in list.as_array().filter(|a| a.len() <= 16).ok_or(BAD)? {
            object(inbound, "tag listen port protocol settings sniffing")?;
            if !matches!(string(inbound, "protocol")?, "http" | "socks") {
                return Err(BAD);
            }
            port(inbound, "port")?;
            optional_fields(inbound, "listen", |v| {
                matches!(
                    v.as_str(),
                    Some("127.0.0.1" | "::1" | "localhost" | "0.0.0.0" | "::")
                )
            })?;
            optional_fields(inbound, "tag", |v| {
                v.as_str().is_some_and(|s| text(s, 128).is_ok())
            })?;
            if let Some(settings) = inbound.get("settings") {
                object(settings, "auth udp ip userLevel allowTransparent accounts")?;
                optional_fields(settings, "udp allowTransparent", Value::is_boolean)?;
                optional_fields(settings, "auth", |v| {
                    matches!(v.as_str(), Some("noauth" | "password"))
                })?;
                if let Some(accounts) = settings.get("accounts") {
                    for account in accounts.as_array().filter(|a| a.len() <= 128).ok_or(BAD)? {
                        object(account, "user pass")?;
                        string(account, "user")?;
                        string(account, "pass")?;
                    }
                }
            }
            if let Some(sniff) = inbound.get("sniffing") {
                object(
                    sniff,
                    "enabled destOverride metadataOnly routeOnly domainsExcluded",
                )?;
                optional_fields(sniff, "enabled metadataOnly routeOnly", Value::is_boolean)?;
                optional_fields(sniff, "destOverride domainsExcluded", strings)?;
            }
        }
    }
    Ok(())
}
