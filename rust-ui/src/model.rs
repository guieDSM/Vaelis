//! Only the store and adapters need to know the wire representation.
pub use crate::core_client::dto::{Id, Runtime, Settings, Start};
use crate::core_client::dto::{ProfileInfo, Stats};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub id: Id,
    pub group: Id,
    pub name: String,
    pub protocol: String,
    pub host: String,
    pub port: u16,
    pub country: String,
    pub latency_at: i64,
    pub exit_ip: Option<String>,
    pub download_bps: Option<u64>,
    pub upload_bps: Option<u64>,
    pub latency: Option<u32>,
    pub unavailable: bool,
    pub traffic: u64,
    pub favorite: bool,
}

pub(crate) type GroupNames = std::collections::BTreeMap<Id, String>;

pub(crate) fn group_names(groups: &[crate::core_client::dto::GroupInfo]) -> GroupNames {
    groups.iter().map(|g| (g.id, g.name.clone())).collect()
}

impl Profile {
    pub(crate) fn supports_tcp(&self) -> bool {
        !self.protocol.eq_ignore_ascii_case("xrayconfig")
            && !self.host.trim().is_empty()
            && self.port != 0
    }

    pub(crate) fn label(&self, lang: crate::i18n::Lang) -> crate::server_label::ServerLabel {
        if self.protocol.eq_ignore_ascii_case("xrayconfig") {
            crate::server_label::configuration_label(&self.name, lang, &self.country)
        } else if self.country.is_empty() {
            crate::server_label::parse_server_label(&self.name, lang)
        } else {
            crate::server_label::parse_server_label_with_measurement(
                &self.name,
                lang,
                Some(&self.country),
            )
        }
    }

    pub fn from_info(info: ProfileInfo, favorite: bool) -> Self {
        Self {
            id: info.id,
            group: info.group_id,
            name: info.name,
            protocol: info.kind.as_str().into(),
            host: info.server.unwrap_or_default(),
            port: info.port.unwrap_or_default(),
            country: info.country.unwrap_or_default(),
            latency_at: info.latency_at,
            exit_ip: info.exit_ip,
            download_bps: info.download_bps,
            upload_bps: info.upload_bps,
            latency: info.latency_ms.and_then(|t| t.try_into().ok()),
            unavailable: info.latency_ms.is_some_and(|t| t < 0),
            traffic: info.download.saturating_add(info.upload),
            favorite,
        }
    }

    pub fn endpoint(&self) -> String {
        if self.port == 0 {
            self.host.clone()
        } else if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Debug,
    #[default]
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub time: i64,
    pub level: Level,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rate {
    pub down: u64,
    pub up: u64,
    pub at: i64,
}

impl From<&Stats> for Rate {
    fn from(stats: &Stats) -> Self {
        let per_second = |bytes: u64| {
            bytes
                .saturating_mul(1000)
                .checked_div(stats.elapsed_ms)
                .unwrap_or_default()
        };
        Self {
            down: per_second(stats.delta.down),
            up: per_second(stats.delta.up),
            at: stats.at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates_use_sample_period() {
        let mut stats = Stats::default();
        stats.delta.down = 1234;
        assert_eq!(Rate::from(&stats).down, 0);
        stats.elapsed_ms = 500;
        assert_eq!(Rate::from(&stats).down, 2468);
    }
}
