//! Rebuild search keys on catalog changes. Scrolling only reads visible indices.
use crate::model::{Id, Profile};
use std::collections::BTreeSet;
use std::sync::{Arc, Weak};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Original,
    Country,
    Name,
    Latency,
    Traffic,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub text: String,
    pub group: Option<Id>,
    pub favorites: bool,
    pub recent: Option<Vec<Id>>,
    pub hide_failed: bool,
    pub active: Option<Id>,
    pub sort: Sort,
}

#[derive(Default)]
pub struct ProfileIndex {
    source: Weak<Vec<Profile>>,
    keys: Vec<String>,
    countries: Vec<Option<&'static str>>,
    pub failed: usize,
    groups: std::collections::BTreeMap<Id, String>,
    archived: BTreeSet<Id>,
    by_id: std::collections::HashMap<Id, usize>,
    previous: Option<Filter>,
    pub rows: Vec<usize>,
}

enum Term {
    Contains(String),
    Port(u16, u16),
    Invalid,
}

impl Term {
    fn parse(text: &str) -> Self {
        let Some(raw) = text.strip_prefix("port:") else {
            return Self::Contains(text.to_owned());
        };
        if let Some((low, high)) = raw.split_once([':', '-']) {
            let low = if low.is_empty() { Ok(1) } else { low.parse() };
            let high = if high.is_empty() {
                Ok(u16::MAX)
            } else {
                high.parse()
            };
            if let (Ok(l), Ok(h)) = (low, high) {
                return Self::Port(l, h);
            }
        } else if let Ok(p) = raw.parse() {
            return Self::Port(p, p);
        }
        Self::Invalid
    }

    fn matches(&self, key: &str, port: u16) -> bool {
        match self {
            Self::Contains(s) => key.contains(s),
            Self::Port(l, h) => (*l..=*h).contains(&port),
            Self::Invalid => false,
        }
    }
}

fn push_lower(dst: &mut String, src: &str) {
    if src.is_ascii() {
        let start = dst.len();
        dst.push_str(src);
        dst[start..].make_ascii_lowercase();
    } else {
        for c in src.chars() {
            for lc in c.to_lowercase() {
                dst.push(lc);
            }
        }
    }
}

fn push_u16(dst: &mut String, mut value: u16) {
    let mut buf = [0u8; 5];
    let mut i = buf.len();
    if value == 0 {
        dst.push('0');
        return;
    }
    while value > 0 {
        i -= 1;
        buf[i] = b'0' + (value % 10) as u8;
        value /= 10;
    }
    if let Ok(s) = std::str::from_utf8(&buf[i..]) {
        dst.push_str(s);
    }
}

impl ProfileIndex {
    pub fn update(
        &mut self,
        source: &Arc<Vec<Profile>>,
        filter: &Filter,
        groups: &crate::model::GroupNames,
        archived: &BTreeSet<Id>,
    ) -> bool {
        let groups_changed = &self.groups != groups || &self.archived != archived;
        if groups_changed {
            self.groups.clone_from(groups);
            self.archived.clone_from(archived);
        }
        // Never force a full catalog clone when the user stars a single row.
        if !self.source.ptr_eq(&Arc::downgrade(source)) {
            self.source = Arc::downgrade(source);
            self.keys.clear();
            self.countries.clear();
            self.keys.reserve(source.len());
            for p in source.iter() {
                let mut key = String::with_capacity(
                    p.name.len() + p.protocol.len() + p.host.len() + p.country.len() + 10,
                );
                push_lower(&mut key, &p.name);
                key.push('\n');
                push_lower(&mut key, &p.protocol);
                key.push('\n');
                push_lower(&mut key, &p.host);
                key.push('\n');
                push_lower(&mut key, &p.country);
                key.push('\n');
                push_u16(&mut key, p.port);
                for lang in [crate::i18n::Lang::En, crate::i18n::Lang::Ru] {
                    let label = p.label(lang);
                    if lang == crate::i18n::Lang::En {
                        self.countries.push(
                            label
                                .measured_country
                                .or(label.declared_country)
                                .map(|c| c.as_str()),
                        );
                    }
                    for alias in label.search_keys {
                        key.push('\n');
                        push_lower(&mut key, &alias);
                    }
                }
                self.keys.push(key);
            }
        } else if !groups_changed && self.previous.as_ref() == Some(filter) {
            return false;
        }

        let lower_query = filter.text.to_lowercase();
        let terms: Vec<_> = lower_query.split_whitespace().map(Term::parse).collect();
        let group_keys: std::collections::BTreeMap<_, _> = self
            .groups
            .iter()
            .map(|(&id, name)| (id, name.to_lowercase()))
            .collect();
        self.rows.clear();
        self.rows.reserve(source.len());
        self.rows.extend(
            source
                .iter()
                .enumerate()
                .filter(|(i, p)| {
                    let group_key = group_keys
                        .get(&p.group)
                        .map(String::as_str)
                        .unwrap_or_default();
                    (!filter.favorites || p.favorite)
                        && filter.recent.as_ref().is_none_or(|ids| ids.contains(&p.id))
                        && filter
                            .group
                            .map_or_else(|| !archived.contains(&p.group), |id| id == p.group)
                        && terms.iter().all(|t| {
                            t.matches(&self.keys[*i], p.port)
                                || matches!(t, Term::Contains(term) if group_key.contains(term))
                        })
                })
                .map(|(i, _)| i),
        );
        let failed = |i: &usize| source[*i].unavailable && Some(source[*i].id) != filter.active;
        self.failed = self.rows.iter().filter(|i| failed(i)).count();
        if filter.hide_failed {
            self.rows.retain(|i| !failed(i));
        }
        self.by_id.clear();
        self.by_id.reserve(self.rows.len());
        self.by_id
            .extend(self.rows.iter().map(|&i| (source[i].id, i)));
        match filter.sort {
            Sort::Original => {
                if let Some(ids) = &filter.recent {
                    self.rows
                        .sort_by_key(|i| ids.iter().position(|id| *id == source[*i].id));
                }
            }
            Sort::Country => self
                .rows
                .sort_by_key(|i| (self.countries[*i].unwrap_or("~"), source[*i].id)),
            Sort::Name => self.rows.sort_by(|a, b| {
                self.keys[*a]
                    .split_once('\n')
                    .map(|v| v.0)
                    .cmp(&self.keys[*b].split_once('\n').map(|v| v.0))
                    .then_with(|| source[*a].id.cmp(&source[*b].id))
            }),
            Sort::Latency => self.rows.sort_by_key(|i| {
                (
                    source[*i].unavailable,
                    source[*i].latency.unwrap_or(u32::MAX),
                    source[*i].id,
                )
            }),
            Sort::Traffic => self
                .rows
                .sort_by_key(|i| (std::cmp::Reverse(source[*i].traffic), source[*i].id)),
        }
        self.previous = Some(filter.clone());
        true
    }

    pub fn position(&self, id: Id) -> Option<usize> {
        self.by_id.get(&id).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> Arc<Vec<Profile>> {
        Arc::new(
            (1..=3)
                .map(|n| Profile {
                    id: n,
                    group: if n == 1 { 1 } else { 2 },
                    name: format!("Варшава {n}"),
                    country: "PL".into(),
                    protocol: "VLESS".into(),
                    host: format!("pl{n}.example.org"),
                    port: if n == 1 { 80 } else { 443 },
                    favorite: n == 3,
                    traffic: 0,
                    latency: if n == 3 { None } else { Some(45 - n as u32) },
                    unavailable: false,
                    ..Default::default()
                })
                .collect(),
        )
    }

    #[test]
    fn large_catalog_stays_cached_until_a_mutation() {
        let template = &data()[0];
        let mut source = Arc::new(
            (0..20_000)
                .map(|id| Profile {
                    id,
                    name: format!("Сервер {id}"),
                    favorite: false,
                    ..template.clone()
                })
                .collect::<Vec<_>>(),
        );
        let mut index = ProfileIndex::default();
        let filter = Filter {
            text: "сервер 19999".into(),
            ..Default::default()
        };
        assert!(index.update(&source, &filter, &Default::default(), &Default::default()));
        assert_eq!(index.rows, [19999]);
        assert_eq!(index.position(2), None);
        assert_eq!(Arc::strong_count(&source), 1);
        for _ in 0..120 {
            assert!(!index.update(&source, &filter, &Default::default(), &Default::default()));
        }
        Arc::make_mut(&mut source).truncate(1);
        assert!(index.update(&source, &filter, &Default::default(), &Default::default()));
        assert!(index.rows.is_empty());
    }

    #[test]
    fn collapsing_failures_keeps_unknown_and_connected_rows() {
        let mut source = data();
        for p in &mut Arc::make_mut(&mut source)[..2] {
            p.unavailable = true;
            p.latency = None;
        }
        let mut index = ProfileIndex::default();
        let mut f = Filter {
            active: Some(2),
            hide_failed: true,
            ..Default::default()
        };
        index.update(&source, &f, &Default::default(), &Default::default());
        assert_eq!(index.rows, [1, 2]);
        assert_eq!(index.failed, 1);
        f.hide_failed = false;
        index.update(&source, &f, &Default::default(), &Default::default());
        assert_eq!(index.rows, [0, 1, 2]);
    }
    #[test]
    fn case_insensitive_combined_query_and_group() {
        let source = data();
        let mut index = ProfileIndex::default();
        for (text, rows) in [
            ("ВАРШАВА pl vless port:443", vec![1, 2]),
            ("port:1:100", vec![0]),
            ("port::443", vec![0, 1, 2]),
            ("port:bad", vec![]),
            ("PL2.exa", vec![1]),
            ("port:81-", vec![1, 2]),
        ] {
            let filter = Filter {
                text: text.into(),
                ..Filter::default()
            };
            assert!(index.update(&source, &filter, &Default::default(), &Default::default()));
            assert_eq!(index.rows, rows);
            assert!(!index.update(&source, &filter, &Default::default(), &Default::default()));
        }
        let mut filter = Filter {
            group: Some(2),
            favorites: true,
            ..Filter::default()
        };
        index.update(&source, &filter, &Default::default(), &Default::default());
        assert_eq!(index.rows, vec![2]);
        filter.group = None;
        filter.favorites = false;
        filter.sort = Sort::Latency;
        index.update(&source, &filter, &Default::default(), &Default::default());
        assert_eq!(index.rows, vec![1, 0, 2]);
        assert_eq!(index.position(2), Some(1));
    }
}

#[cfg(test)]
mod server_identity_search_tests {
    use super::*;

    #[test]
    fn aliases_and_subscription_names_keep_provider_order() {
        let profiles = Arc::new(
            [
                (8, 2, "Monko France VIP"),
                (3, 1, "Germany Обход"),
                (1, 2, "Monko FR VIP"),
            ]
            .into_iter()
            .map(|(id, group, name)| Profile {
                id,
                group,
                name: name.into(),
                protocol: "vless".into(),
                host: String::new(),
                port: 443,
                country: String::new(),
                latency: None,
                unavailable: false,
                traffic: 0,
                favorite: false,
                ..Default::default()
            })
            .collect(),
        );
        let mut groups =
            crate::model::GroupNames::from([(1, "Резерв".into()), (2, "Primary feed".into())]);
        let mut index = ProfileIndex::default();
        for (text, expected) in [
            ("monko fr vip", &[0, 2][..]),
            ("германия", &[1]),
            ("обход", &[1]),
            ("primary vless port:443", &[0, 2]),
            ("резерв", &[1]),
            ("", &[0, 1, 2]),
        ] {
            let filter = Filter {
                text: text.into(),
                ..Default::default()
            };
            assert!(index.update(&profiles, &filter, &groups, &Default::default()));
            assert_eq!(index.rows, expected, "{text}");
        }
        let filter = Filter {
            text: "primary".into(),
            ..Default::default()
        };
        index.update(&profiles, &filter, &groups, &Default::default());
        groups.insert(2, "Renamed feed".into());
        assert!(index.update(&profiles, &filter, &groups, &Default::default()));
        assert!(index.rows.is_empty());
    }
}
