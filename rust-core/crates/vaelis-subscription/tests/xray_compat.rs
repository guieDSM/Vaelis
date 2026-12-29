use serde_json::json;
use vaelis_model::Protocol;
use vaelis_subscription::parse_remote;

fn valid_vless_outbound(tag: &str, host: &str) -> serde_json::Value {
    json!({
        "tag": tag,
        "protocol": "vless",
        "settings": {
            "vnext": [{
                "address": host,
                "port": 443,
                "users": [{
                    "id": "11111111-2222-3333-4444-555555555555",
                    "encryption": "none"
                }]
            }]
        },
        "streamSettings": {
            "network": "raw",
            "security": "tls",
            "tlsSettings": {
                "serverName": ""
            },
            "tcpSettings": {
                "header": { "type": "none" }
            },
            "sockopt": {
                "tcpFastOpen": true,
                "tcpKeepAliveInterval": 30
            }
        }
    })
}

#[test]
fn xray_panel_document_with_nulls_freedom_fragment_and_long_routing_list_parses() {
    let domains: Vec<String> = (0..300)
        .map(|i| format!("domain:node{i}.example.test"))
        .collect();
    let doc = json!({
        "remarks": "EzNode DE",
        "metrics": null,
        "fakedns": null,
        "dns": { "servers": ["1.1.1.1"] },
        "inbounds": [{
            "tag": "mixed-in",
            "protocol": "mixed",
            "listen": "",
            "port": 10808,
            "allocate": { "strategy": "always" }
        }],
        "outbounds": [
            valid_vless_outbound("proxy", "edge.example.net"),
            {
                "tag": "relay",
                "protocol": "vless",
                "proxySettings": { "tag": "proxy" },
                "settings": {
                    "vnext": [{
                        "address": "hop.example.net",
                        "port": 8443,
                        "users": [{
                            "id": "11111111-2222-3333-4444-555555555555",
                            "encryption": "none"
                        }]
                    }]
                }
            },
            {
                "tag": "direct",
                "protocol": "freedom",
                "settings": {
                    "domainStrategy": "UseIPv4",
                    "fragment": { "packets": "tlshello", "length": "100-200", "interval": "10-20" },
                    "noises": [{ "type": "rand", "packet": "10-20", "delay": "10-16" }]
                },
                "proxySettings": null
            },
            {
                "tag": "block",
                "protocol": "blackhole",
                "settings": { "response": { "type": "http" } }
            }
        ],
        "routing": {
            "domainStrategy": "IPIfNonMatch",
            "domainMatcher": "hybrid",
            "balancers": [{
                "tag": "auto",
                "selector": ["proxy"],
                "fallbackTag": ""
            }],
            "rules": [{
                "type": "field",
                "ruleTag": "panel-ru",
                "domain": domains,
                "regexp": serde_json::Value::Null,
                "outboundTag": "direct"
            }, {
                "type": "field",
                "domain": ["regexp:.*\\.ru$"],
                "balancerTag": "auto",
                "outboundTag": ""
            }]
        },
        "burstObservatory": {
            "subjectSelector": ["proxy"],
            "pingConfig": {
                "destination": "https://www.gstatic.com/generate_204",
                "connectivity": "",
                "interval": ""
            }
        }
    });

    let profiles = parse_remote(&doc.to_string()).expect("panel Xray doc should parse");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].kind, Protocol::XrayConfig);
    assert_eq!(profiles[0].name, "EzNode DE");
}

#[test]
fn xray_panel_array_skips_pure_freedom_banner_and_keeps_proxies() {
    let payload = json!([
        {
            "remarks": "Russia Edge",
            "outbounds": [
                valid_vless_outbound("proxy", "ru.example.net"),
                { "tag": "direct", "protocol": "freedom" },
                { "tag": "block", "protocol": "blackhole" }
            ]
        },
        {
            "remarks": "Subscription Expired Info",
            "outbounds": [
                { "tag": "direct", "protocol": "freedom" },
                { "tag": "block", "protocol": "blackhole" }
            ]
        }
    ]);

    let profiles = parse_remote(&payload.to_string()).expect("banner entry should be skipped");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].name, "Russia Edge");
    assert_eq!(profiles[0].kind, Protocol::XrayConfig);
}

#[test]
fn xray_panel_still_rejects_unsafe_mark_or_inbound_tag_in_array() {
    let mut bad_mark = json!({
        "remarks": "Bad Mark",
        "outbounds": [valid_vless_outbound("proxy", "de.example.net")]
    });
    bad_mark["outbounds"][0]["streamSettings"]["sockopt"]["mark"] = json!(1);

    let with_mark = json!([
        { "remarks": "OK", "outbounds": [valid_vless_outbound("proxy", "nl.example.net")] },
        bad_mark
    ]);
    assert!(parse_remote(&with_mark.to_string()).is_err());

    let with_inbound_tag = json!([
        { "remarks": "OK", "outbounds": [valid_vless_outbound("proxy", "nl.example.net")] },
        {
            "remarks": "Bad Rule",
            "outbounds": [valid_vless_outbound("proxy", "fi.example.net")],
            "routing": {
                "rules": [{
                    "type": "field",
                    "inboundTag": ["socks"],
                    "outboundTag": "proxy"
                }]
            }
        }
    ]);
    assert!(parse_remote(&with_inbound_tag.to_string()).is_err());
}

#[test]
fn reality_settings_with_server_names_without_singular_server_name_parses() {
    let doc = json!({
        "remarks": "Reality Multi SNI",
        "outbounds": [{
            "tag": "proxy",
            "protocol": "vless",
            "settings": {
                "vnext": [{
                    "address": "edge.example.net",
                    "port": 443,
                    "users": [{
                        "id": "11111111-2222-3333-4444-555555555555",
                        "encryption": "none"
                    }]
                }]
            },
            "streamSettings": {
                "network": "raw",
                "security": "reality",
                "realitySettings": {
                    "serverNames": ["edge.example.net"],
                    "fingerprint": "chrome",
                    "publicKey": "A".repeat(43),
                    "shortId": "ab"
                }
            }
        }]
    });
    let profiles = parse_remote(&doc.to_string()).expect("reality serverNames without serverName");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].kind, Protocol::XrayConfig);
}

#[test]
fn routed_direct_only_xray_config_in_array_fails_closed() {
    let payload = json!([
        {
            "remarks": "Valid Edge",
            "outbounds": [valid_vless_outbound("proxy", "edge.example.net")]
        },
        {
            "remarks": "Routed Direct Only",
            "outbounds": [
                { "tag": "direct", "protocol": "freedom" },
                { "tag": "block", "protocol": "blackhole" }
            ],
            "routing": {
                "rules": [{
                    "type": "field",
                    "domain": ["domain:example.org"],
                    "outboundTag": "direct"
                }]
            }
        }
    ]);
    assert!(parse_remote(&payload.to_string()).is_err());
}
