//! Synthetic records only. No application database or network access.
use super::dto::*;
use crate::routes::Target as Selector;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone)]
pub struct Records {
    pub groups: BTreeMap<Id, Group>,
    pub profiles: BTreeMap<Id, (Id, Profile)>,
    pub routes: BTreeMap<Id, Route>,
    pub updated: BTreeMap<Id, i64>,
    pub latency_at: BTreeMap<Id, i64>,
    pub latency: BTreeMap<Id, i32>,
    pub traffic: BTreeMap<Id, u64>,
}

impl Records {
    pub fn history(&self, subject: &Subject, from: i64, until: i64) -> Vec<Bucket> {
        let weight = match subject {
            Subject::Profile(id) => self.traffic.get(id).copied().unwrap_or(0) / 10_000_000,
            Subject::App(name) => 15 + name.len() as u64 * 6,
        };
        if weight == 0 || until <= from {
            return vec![];
        }
        let step = (until - from) / 24;
        (0..24)
            .map(|i| Bucket {
                start: from + i * step,
                seconds: step as u32,
                bytes: Bytes {
                    down: ((i + 2) * 3746935 % 17534083) as u64 * weight / 100,
                    up: ((i + 3) * 134583 % 927010) as u64 * weight / 100,
                },
            })
            .collect()
    }

    pub fn new(empty: bool) -> Self {
        let mut data = Self {
            groups: BTreeMap::from([(
                1,
                Group {
                    name: "Локальные".into(),
                    ..Group::default()
                },
            )]),
            profiles: BTreeMap::new(),
            routes: BTreeMap::from([(
                1,
                Route {
                    name: "Default".into(),
                    ..Route::default()
                },
            )]),
            updated: BTreeMap::new(),
            latency_at: BTreeMap::new(),
            latency: BTreeMap::new(),
            traffic: BTreeMap::new(),
        };
        if empty {
            return data;
        }
        let sampled_at = now();
        for (id, name, host) in [
            (2, "Durev", "durev.example.test"),
            (3, "monkvpn", "monk.example.test"),
        ] {
            data.groups.insert(
                id,
                Group {
                    name: name.into(),
                    auto_clear_unavailable: id == 2,
                    subscription: Some(Secret(format!("https://{host}/list"))),
                    ..Group::default()
                },
            );
            data.updated.insert(id, sampled_at - id * 569);
        }
        data.groups.insert(
            4,
            Group {
                name: "Архив (тест)".into(),
                archived: true,
                ..Group::default()
            },
        );
        for (id, (group, name, region, kind, port, latency)) in [
            (
                2,
                "Auto 🇪🇺 → [🚀 Оптимальная]",
                "eu",
                Protocol::Vless,
                443,
                26,
            ),
            (
                2,
                "Auto 2 🇪🇺 → [🚀 Оптимальная]",
                "eu",
                Protocol::Trojan,
                443,
                33,
            ),
            (3, "🌐 Авто", "eu", Protocol::Autoselector, 443, 40),
            (
                2,
                "Auto 4 🇩🇪 → [🚀 Оптимальная]",
                "de",
                Protocol::Hysteria2,
                443,
                47,
            ),
            (2, "France 🇫🇷", "fr", Protocol::Vless, 443, 54),
            (
                3,
                "🏳️ Обход белых списков №1",
                "nl",
                Protocol::Trojan,
                443,
                61,
            ),
            (1, "London", "gb", Protocol::Socks, 1080, 68),
            (
                3,
                "🎮 Игровой [Supercell №1]",
                "pl",
                Protocol::Hysteria2,
                443,
                75,
            ),
            (1, "Direct", "ch", Protocol::Direct, 443, 82),
            (2, "🇪🇺 🤖 AI", "eu", Protocol::Trojan, 443, -1),
            (2, "Germany 🇩🇪", "de", Protocol::Shadowsocks, 443, 96),
            (2, "Poland 🇵🇱", "pl", Protocol::Hysteria2, 443, 103),
            (2, "United Kingdom 🇬🇧", "gb", Protocol::Vless, 443, 110),
            (
                2,
                "Albania 🇦🇱 → [📺 YouTube без рекламы]",
                "al",
                Protocol::Trojan,
                443,
                117,
            ),
            (2, "🇩🇪 ⚡ ULTRA", "de", Protocol::Shadowsocks, 443, 124),
            (2, "🇫🇷 ⚡ ULTRA → [2]", "fr", Protocol::Hysteria2, 443, 131),
            (2, "Nigeria 🇳🇬", "ng", Protocol::Vless, 443, 138),
            (2, "🇫🇷 Paris 02 VIP ×2", "fr", Protocol::Trojan, 443, 32),
            (
                2,
                "🇫🇷 Paris 02 VIP ×2",
                "fr",
                Protocol::Shadowsocks,
                443,
                39,
            ),
            (
                3,
                "📺 Youtube 4K без рекламы",
                "nl",
                Protocol::Hysteria2,
                443,
                46,
            ),
            (3, "🇷🇺 Россия", "ru", Protocol::Vless, 443, 53),
            (3, "🇩🇪 Германия", "de", Protocol::Trojan, 443, 60),
            (3, "🇪🇸 Испания", "es", Protocol::Shadowsocks, 443, 67),
            (3, "🇨🇭 Швейцария", "ch", Protocol::Hysteria2, 443, 74),
            (3, "France 🇫🇷", "fr", Protocol::Vless, 443, 81),
            (4, "Stockholm 01", "se", Protocol::Trojan, 443, 88),
        ]
        .into_iter()
        .enumerate()
        {
            let id = id as i64 + 1;
            data.profiles.insert(
                id,
                (
                    group,
                    Profile {
                        name: name.into(),
                        kind,
                        settings: match kind {
                            Protocol::Direct => json!({"type": "direct"}),
                            Protocol::Autoselector => json!(super::dto::Selector {
                                gid: 2,
                                ..Default::default()
                            }),
                            _ => sample_settings(kind, id, region, port),
                        },
                    },
                ),
            );
            data.latency.insert(id, latency);
            data.latency_at.insert(id, sampled_at - 15 - id);
            data.traffic.insert(id, (30 - id as u64) * 87_349_921);
        }
        let direct = |v| {
            Selector::site(v)
                .ok()
                .map(|s| s.for_rule(Target::DIRECT, true))
        };
        let mut rules: Vec<Rule> = ["198.51.100.0/25", "203.0.113.0/25"]
            .into_iter()
            .filter_map(direct)
            .collect();
        rules.extend([
            Selector::Suffix("demo.example.test".into()).for_rule(Target::DIRECT, true),
            Selector::App(r"C:\Apps\Player\player.exe".into()).for_rule(Target::DIRECT, true),
            Rule {
                name: "ads.demo.example.test".into(),
                domain_suffix: vec!["ads.demo.example.test".into()],
                action: Action::Reject,
                kind: "custom".into(),
                ..Rule::default()
            },
        ]);
        data.routes.insert(
            1,
            Route {
                name: "Default".into(),
                rules,
                ..Route::default()
            },
        );
        data.routes.insert(
            2,
            Route {
                name: "Work".into(),
                rules: direct("203.0.113.128/25").into_iter().collect(),
                ..Route::default()
            },
        );
        data
    }

    pub fn info(&self, id: Id, group_id: Id, profile: &Profile) -> ProfileInfo {
        let server = profile.settings["server"].as_str().map(str::to_owned);
        let country = server
            .as_deref()
            .and_then(|s| s.strip_suffix(".demo.example.test"))
            .and_then(|s| s.split_once('-').map(|(region, _)| region))
            .filter(|s| s.len() == 2)
            .map(str::to_uppercase);
        ProfileInfo {
            id,
            group_id,
            name: profile.name.clone(),
            kind: profile.kind,
            port: profile.settings["server_port"]
                .as_u64()
                .and_then(|n| n.try_into().ok()),
            server,
            latency_ms: self.latency.get(&id).copied(),
            latency_at: self.latency_at.get(&id).copied().unwrap_or_default(),
            upload: 0,
            download: self.traffic.get(&id).copied().unwrap_or_default(),
            country,
            exit_ip: None,
            download_bps: None,
            upload_bps: None,
        }
    }
}

fn sample_settings(kind: Protocol, id: Id, region: &str, port: u16) -> Value {
    let mut data = json!({"type":kind.as_str(),"server":format!("{region}-{id:02}.demo.example.test"),"server_port":port});
    if matches!(kind, Protocol::Vless | Protocol::Vmess | Protocol::Tuic) {
        data["uuid"] = json!("00000000-0000-0000-0000-000000000001");
    }
    if matches!(
        kind,
        Protocol::Shadowsocks | Protocol::Tuic | Protocol::Hysteria2 | Protocol::Trojan
    ) {
        data["password"] = json!("demo");
    }
    if kind == Protocol::Shadowsocks {
        data["method"] = json!("aes-256-gcm");
    }
    data
}

pub fn import(data: &str) -> Result<Vec<Profile>> {
    let data = data.trim();
    if data.is_empty() || data.len() > MAX_DOCUMENT {
        return Err(Error::InvalidProfile);
    }
    let profiles = if data.starts_with(['[', '{']) {
        let raw = strict_json(data.as_bytes(), MAX_DOCUMENT)?;
        let items = match raw {
            Value::Array(v) => v,
            v => vec![v],
        };
        items
            .into_iter()
            .map(parse_json)
            .collect::<Result<Vec<_>>>()?
    } else {
        let raw = if data.contains("://") {
            data.to_owned()
        } else {
            String::from_utf8(decode64(data)?).map_err(|_| Error::InvalidProfile)?
        };
        raw.lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
            .map(parse_uri)
            .collect::<Result<Vec<_>>>()?
    };
    if profiles.is_empty() || profiles.len() > MAX_PROFILES {
        return Err(Error::InvalidProfile);
    }
    Ok(profiles)
}

fn parse_json(mut v: Value) -> Result<Profile> {
    if v.get("kind").is_some() {
        return serde_json::from_value(v).map_err(|_| Error::InvalidProfile);
    }
    let obj = v.as_object_mut().ok_or(Error::InvalidProfile)?;
    let kind = serde_json::from_value(obj.get("type").cloned().ok_or(Error::InvalidProfile)?)
        .map_err(|_| Error::InvalidProfile)?;
    let name = obj
        .remove("tag")
        .and_then(|v| v.as_str().map(str::to_owned))
        .or_else(|| obj.get("server")?.as_str().map(str::to_owned))
        .ok_or(Error::InvalidProfile)?;
    Ok(Profile {
        name,
        kind,
        settings: v,
    })
}

fn parse_uri(raw: &str) -> Result<Profile> {
    if let Some(encoded) = crate::routes::strip_scheme(raw, "throne://add/") {
        return parse_json(strict_json(&decode64(encoded)?, MAX_PROFILE)?);
    }
    let url = url::Url::parse(raw).map_err(|_| Error::InvalidProfile)?;
    let kind = match url.scheme() {
        "ss" => Protocol::Shadowsocks,
        "hy2" => Protocol::Hysteria2,
        "https" => Protocol::Http,
        "socks5" => Protocol::Socks,
        other => serde_json::from_value(json!(other)).map_err(|_| Error::InvalidProfile)?,
    };
    let server = host(url.host_str().ok_or(Error::InvalidProfile)?)?;
    let name = url
        .fragment()
        .filter(|v| !v.is_empty())
        .unwrap_or(&server)
        .to_owned();
    let mut settings = json!({"type":kind.as_str(),"server":server,"server_port":url.port_or_known_default().unwrap_or(443)});
    if !url.username().is_empty() {
        let key = match kind {
            Protocol::Vless | Protocol::Vmess | Protocol::Tuic => "uuid",
            Protocol::Socks | Protocol::Http | Protocol::Ssh => "username",
            _ => "password",
        };
        settings[key] = json!(url.username());
    }
    if let Some(password) = url.password() {
        settings["password"] = json!(password);
    }
    Ok(Profile {
        name,
        kind,
        settings,
    })
}

pub fn connections() -> Vec<Connection> {
    [
        ("browser.exe", "cdn.demo.example.test", "direct", "tcp"),
        ("reader.exe", "books.demo.example.test", "proxy", "tcp"),
        ("browser.exe", "video.demo.example.test", "proxy", "udp"),
        ("sync.exe", "files.demo.example.test", "proxy", "tcp"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (process, dest, out, net))| Connection {
        closed_at: (i == 3).then(|| now() - 15),
        id: i.to_string(),
        network: net.into(),
        destination: format!("198.51.100.{}:443", i + 1),
        domain: dest.into(),
        process: process.into(),
        chain: vec![out.into()],
        bytes: Bytes {
            up: 52719 * (i as u64 + 1),
            down: 492304 * (i as u64 + 3),
        },
    })
    .collect()
}

pub fn sources(link: &str) -> Result<Vec<super::Source>> {
    use crate::routes::strip_scheme;
    let (route, path) = if let Some(encoded) = strip_scheme(link, "throne://remoteroute/") {
        (true, encoded)
    } else if let Some(encoded) = strip_scheme(link, "throne://addsub/") {
        (false, encoded)
    } else {
        return Err(Error::InvalidUrl);
    };
    let raw = Secret(String::from_utf8(decode64(path)?).map_err(|_| Error::InvalidInput)?);
    let mut sources: Vec<super::Source> = Vec::new();
    for line in raw.0.lines() {
        if sources.len() >= if route { 32 } else { 1 } {
            return Err(Error::LimitExceeded);
        }
        let (src, fragment) = line.split_once('#').unwrap_or((line, ""));
        let url = remote_url(src)?;
        let name = if fragment.is_empty() {
            url.host_str().ok_or(Error::InvalidUrl)?.to_owned()
        } else {
            percent_encoding::percent_decode_str(fragment)
                .decode_utf8()
                .map_err(|_| Error::InvalidInput)?
                .into_owned()
        };
        text(&name, 256)?;
        if sources.iter().all(|entry| entry.url.0 != url.as_str()) {
            sources.push(super::Source {
                url: Secret(url.into()),
                name,
                route,
            });
        }
    }
    if sources.is_empty() {
        return Err(Error::InvalidUrl);
    }
    Ok(sources)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seeded_catalog_has_distinct_sources_and_timestamped_results() {
        let data = Records::new(false);
        for (group, count) in [(1, 2), (2, 14), (3, 9), (4, 1)] {
            assert_eq!(
                data.profiles
                    .values()
                    .filter(|(id, _)| *id == group)
                    .count(),
                count
            );
        }
        let france: Vec<_> = data
            .profiles
            .iter()
            .filter(|(_, (_, profile))| profile.name == "France 🇫🇷")
            .map(|(&id, (group, profile))| data.info(id, *group, profile))
            .collect();
        assert_eq!(france.len(), 2);
        assert_ne!(france[0].group_id, france[1].group_id);
        assert_ne!(france[0].server, france[1].server);
        assert_eq!(data.latency.get(&10), Some(&-1));
        assert!(data.latency_at.get(&10).is_some_and(|at| *at > 0));
        assert!(data.groups[&2].auto_clear_unavailable);
        assert!(data.groups[&4].archived);
    }

    #[test]
    fn remote_sources_are_checked_before_any_mutation() {
        let link = |text: &str| format!("throne://remoteroute/{}", encode64(text.as_bytes()));
        let items = sources(&link(
            "https://demo.example.test/a#Work%20VPN\nhttps://other.example.test/b",
        ))
        .unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Work VPN");
        assert_eq!(items[0].url.0, "https://demo.example.test/a");
        assert!(sources(&link("https://demo.example.test\nhttp://demo.example.test")).is_err());
    }
}
