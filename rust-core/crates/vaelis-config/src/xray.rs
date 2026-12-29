use super::*;
use serde_json::json;
use uuid::Uuid;
use vaelis_model::host;

pub(super) fn validate(v: &Value, full: bool) -> Result<()> {
    object(
        v,
        "protocol settings streamSettings mux proxySettings sendThrough domainStrategy",
    )?;
    optional_fields(v, "sendThrough", |x| {
        x.as_str().is_some_and(|s| s.is_empty() || host(s).is_ok())
    })?;
    optional_fields(v, "domainStrategy", |x| {
        matches!(
            x.as_str(),
            Some("AsIs" | "UseIP" | "UseIPv4" | "UseIPv6" | "ForceIP" | "ForceIPv4" | "ForceIPv6")
        )
    })?;
    if let Some(proxy) = v.get("proxySettings") {
        object(proxy, "tag")?;
        if !full || string(proxy, "tag")?.len() > 128 {
            return Err(BAD);
        }
    }
    let protocol = string(v, "protocol")?;
    let settings = &v["settings"];
    match protocol {
        "blackhole" => {
            if v.get("settings").is_some() {
                object(settings, "response")?;
                if let Some(resp) = settings.get("response") {
                    object(resp, "type")?;
                    optional_fields(resp, "type", |x| {
                        matches!(x.as_str(), Some("none" | "http"))
                    })?;
                }
            }
            if v.get("streamSettings").is_some() || v.get("mux").is_some() {
                return Err(BAD);
            }
            return Ok(());
        }
        "freedom" => {
            if v.get("settings").is_some() {
                object(
                    settings,
                    "domainStrategy redirect userLevel fragment noises",
                )?;
                optional_fields(settings, "domainStrategy", |x| {
                    matches!(
                        x.as_str(),
                        Some(
                            "AsIs"
                                | "UseIP"
                                | "UseIPv4"
                                | "UseIPv6"
                                | "ForceIP"
                                | "ForceIPv4"
                                | "ForceIPv6"
                        )
                    )
                })?;
                optional_fields(settings, "redirect", Value::is_string)?;
                optional_fields(settings, "userLevel", |x| {
                    x.as_u64().is_some_and(|n| n <= 65535)
                })?;
                if let Some(frag) = settings.get("fragment") {
                    object(frag, "packets length interval maxSplit")?;
                    optional_fields(frag, "packets length interval maxSplit", Value::is_string)?;
                }
                if let Some(noises) = settings.get("noises") {
                    for noise in noises.as_array().filter(|a| a.len() <= 32).ok_or(BAD)? {
                        object(noise, "type packet delay applyTo")?;
                        optional_fields(noise, "type packet applyTo", Value::is_string)?;
                        optional_fields(noise, "delay", |x| {
                            x.is_string() || x.as_u64().is_some_and(|n| n <= 60_000)
                        })?;
                    }
                }
            }
            if v.get("mux").is_some() {
                return Err(BAD);
            }
            if let Some(s) = v.get("streamSettings") {
                if !full {
                    return Err(BAD);
                }
                stream(s, full)?;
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
        "network method security tlsSettings realitySettings tcpSettings rawSettings kcpSettings httpSettings quicSettings wsSettings httpupgradeSettings grpcSettings xhttpSettings splithttpSettings sockopt",
    )?;
    if let Some(sock) = s.get("sockopt") {
        object(
            sock,
            "dialerProxy tcpFastOpen tcpKeepAliveInterval tcpKeepAliveIdle tcpNoDelay domainStrategy tcpCongestion tcpMptcp happyEyeballs tcpMaxSeg tcpUserTimeout tcpWindowClamp V6Only penetrate",
        )?;
        if let Some(dialer) = sock.get("dialerProxy") {
            let tag = dialer.as_str().ok_or(BAD)?;
            if !full || text(tag, 128).is_err() {
                return Err(BAD);
            }
        }
        optional_fields(
            sock,
            "tcpFastOpen tcpNoDelay tcpMptcp V6Only penetrate",
            Value::is_boolean,
        )?;
        optional_fields(
            sock,
            "tcpKeepAliveInterval tcpKeepAliveIdle tcpMaxSeg tcpUserTimeout tcpWindowClamp",
            |x| x.as_u64().is_some_and(|n| n <= 86400),
        )?;
        optional_fields(sock, "domainStrategy tcpCongestion", Value::is_string)?;
    }
    // Xray gives method precedence over network. Reject ambiguous declarations
    // unless one is the canonical raw/tcp or xhttp/splithttp alias pair.
    let same_transport = |a: &str, b: &str| {
        a == b
            || matches!(
                (a, b),
                ("raw", "tcp") | ("tcp", "raw") | ("xhttp", "splithttp") | ("splithttp", "xhttp")
            )
    };
    let network = s.get("method").unwrap_or(&s["network"]);
    if let (Some(n), Some(m)) = (s.get("network"), s.get("method"))
        && (n.as_str().zip(m.as_str())).is_none_or(|(a, b)| !same_transport(a, b))
    {
        return Err(BAD);
    }
    optional_fields(s, "network method", |v| {
        matches!(
            v.as_str(),
            Some(
                "raw"
                    | "tcp"
                    | "kcp"
                    | "http"
                    | "quic"
                    | "ws"
                    | "httpupgrade"
                    | "grpc"
                    | "xhttp"
                    | "splithttp"
            )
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
            "serverName allowInsecure alpn fingerprint minVersion maxVersion rejectUnknownSni pinnedPeerCertificateChainSha256 verifyPeerCertInNames echConfigList echForceQuery",
        )?;
        if t.get("allowInsecure").is_some_and(|x| x != false) {
            return Err(BAD);
        }
        optional_fields(
            t,
            "serverName fingerprint minVersion maxVersion echConfigList echForceQuery",
            Value::is_string,
        )?;
        optional_fields(
            t,
            "alpn pinnedPeerCertificateChainSha256 verifyPeerCertInNames",
            strings,
        )?;
        if let Some(name) = t.get("serverName") {
            let name = name.as_str().ok_or(BAD)?;
            if !name.is_empty() {
                host(name)?;
            }
        }
    }
    if s["security"] == "reality" {
        let r = &s["realitySettings"];
        object(
            r,
            "serverName serverNames fingerprint publicKey password shortId shortIds spiderX show mldsa65Verify pqv maxTimeDiff",
        )?;
        if let Some(sni) = r.get("serverName") {
            let sni = sni.as_str().ok_or(BAD)?;
            if !sni.is_empty() {
                host(sni)?;
            }
        }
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
        optional_fields(r, "serverNames shortIds", strings)?;
        optional_fields(r, "mldsa65Verify pqv", Value::is_string)?;
        optional_fields(r, "maxTimeDiff", |x| x.as_u64().is_some_and(|n| n <= 3600))?;
    }
    for key in [
        "tcpSettings",
        "rawSettings",
        "kcpSettings",
        "httpSettings",
        "quicSettings",
        "wsSettings",
        "httpupgradeSettings",
        "grpcSettings",
        "xhttpSettings",
        "splithttpSettings",
    ] {
        let Some(t) = s.get(key) else {
            continue;
        };
        let expected = key.trim_end_matches("Settings");
        if !network
            .as_str()
            .is_some_and(|n| same_transport(n, expected))
        {
            return Err(BAD);
        }
        match key {
            "tcpSettings" | "rawSettings" => {
                object(t, "header acceptProxyProtocol")?;
                optional_fields(t, "acceptProxyProtocol", Value::is_boolean)?;
                if let Some(h) = t.get("header") {
                    object(h, "type request response")?;
                    optional_fields(h, "type", |x| matches!(x.as_str(), Some("none" | "http")))?;
                    if let Some(req) = h.get("request") {
                        object(req, "version method path headers")?;
                        optional_fields(req, "version method", Value::is_string)?;
                        optional_fields(req, "path", strings)?;
                        if let Some(hdrs) = req.get("headers") {
                            headers(hdrs)?;
                        }
                    }
                    if let Some(resp) = h.get("response") {
                        object(resp, "version status reason headers")?;
                        optional_fields(resp, "version status reason", Value::is_string)?;
                        if let Some(hdrs) = resp.get("headers") {
                            headers(hdrs)?;
                        }
                    }
                }
            }
            "kcpSettings" => {
                object(
                    t,
                    "mtu tti uplinkCapacity downlinkCapacity congestion readBufferSize writeBufferSize header seed",
                )?;
                optional_fields(t, "congestion", Value::is_boolean)?;
                optional_fields(t, "seed", Value::is_string)?;
            }
            "httpSettings" => {
                object(
                    t,
                    "host path method headers read_idle_timeout health_check_timeout",
                )?;
                optional_fields(t, "host", strings)?;
                optional_fields(t, "path method", Value::is_string)?;
            }
            "quicSettings" => {
                object(t, "security key header")?;
                optional_fields(t, "security key", Value::is_string)?;
            }
            "grpcSettings" => {
                object(
                    t,
                    "authority serviceName multiMode idle_timeout health_check_timeout permit_without_stream initial_windows_size user_agent",
                )?;
                optional_fields(t, "user_agent", Value::is_string)?;
            }
            "wsSettings" | "httpupgradeSettings" => {
                object(
                    t,
                    "path host headers heartbeatPeriod ed acceptProxyProtocol",
                )?;
                optional_fields(t, "acceptProxyProtocol", Value::is_boolean)?;
                optional_fields(t, "ed", |x| x.as_u64().is_some_and(|n| n <= 65536))?;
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

fn prune_nulls(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.retain(|_, val| !val.is_null());
            for val in m.values_mut() {
                prune_nulls(val);
            }
        }
        Value::Array(a) => {
            for item in a {
                prune_nulls(item);
            }
        }
        _ => {}
    }
}

// Client listeners are never run. Recognize local HTTP/SOCKS/mixed listeners only,
// and leave inbound-dependent routing to the strict routing validator.
pub(super) fn strip_client_fields(v: &mut Value) -> Result<()> {
    prune_nulls(v);
    let m = v.as_object_mut().ok_or(BAD)?;
    m.remove("dns");
    m.remove("meta");
    m.remove("fakedns");
    m.remove("comment");
    m.remove("description");
    if let Some(log) = m.remove("log") {
        object(&log, "loglevel access error dnsLog maskAddress")?;
        optional_fields(&log, "access error", |x| {
            matches!(x.as_str(), Some("" | "none"))
        })?;
        optional_fields(&log, "loglevel", |x| {
            matches!(
                x.as_str(),
                Some("" | "none" | "error" | "warning" | "info" | "debug")
            )
        })?;
        optional_fields(&log, "dnsLog", Value::is_boolean)?;
        optional_fields(&log, "maskAddress", |x| {
            matches!(x.as_str(), Some("" | "quarter" | "half" | "full"))
        })?;
    }
    if let Some(list) = m.remove("inbounds") {
        for inbound in list.as_array().filter(|a| a.len() <= 16).ok_or(BAD)? {
            object(
                inbound,
                "tag listen port protocol settings sniffing allocate streamSettings",
            )?;
            if !matches!(string(inbound, "protocol")?, "http" | "socks" | "mixed") {
                return Err(BAD);
            }
            port(inbound, "port")?;
            optional_fields(inbound, "listen", |v| {
                matches!(
                    v.as_str(),
                    Some("" | "127.0.0.1" | "::1" | "localhost" | "0.0.0.0" | "::")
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
    if let Some(route) = m.get_mut("routing").and_then(Value::as_object_mut) {
        if let Some(balancers) = route.get_mut("balancers").and_then(Value::as_array_mut) {
            for b in balancers {
                if let Some(obj) = b.as_object_mut()
                    && obj.get("fallbackTag").and_then(Value::as_str) == Some("")
                {
                    obj.remove("fallbackTag");
                }
            }
        }
        if let Some(rules) = route.get_mut("rules").and_then(Value::as_array_mut) {
            for r in rules {
                if let Some(obj) = r.as_object_mut() {
                    if obj.get("outboundTag").and_then(Value::as_str) == Some("")
                        && obj
                            .get("balancerTag")
                            .and_then(Value::as_str)
                            .is_some_and(|s| !s.is_empty())
                    {
                        obj.remove("outboundTag");
                    }
                    if obj.get("balancerTag").and_then(Value::as_str) == Some("")
                        && obj
                            .get("outboundTag")
                            .and_then(Value::as_str)
                            .is_some_and(|s| !s.is_empty())
                    {
                        obj.remove("balancerTag");
                    }
                }
            }
        }
    }
    Ok(())
}
