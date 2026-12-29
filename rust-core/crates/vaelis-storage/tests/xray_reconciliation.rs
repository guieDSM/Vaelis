use serde_json::json;
use std::collections::HashSet;
use vaelis_config::{Catalog, from_value};
use vaelis_model::*;
use vaelis_storage::Store;

fn choice(name: &str, credential: &str) -> Profile {
    from_value(json!({"remarks":name,"outbounds":[{"protocol":"trojan","tag":"HUB:relay","settings":{"servers":[{"address":"edge.example.org","port":443,"password":credential}]}}]})).unwrap()
}

fn setup() -> (Store, Id) {
    let store = Store::memory().unwrap();
    let gid = store
        .save_group(
            None,
            &Group {
                name: "Synthetic".into(),
                ..Default::default()
            },
        )
        .unwrap();
    (store, gid)
}

#[test]
fn shared_relays_preserve_all_choices_order_and_ids() {
    let (store, gid) = setup();
    let mut list: Vec<_> = (0..33)
        .map(|i| choice(&format!("Choice {i}"), "test"))
        .collect();
    list.push(choice(" Choice 0 ", "test"));
    let first = store
        .import(gid, list.clone(), true, &HashSet::new(), None)
        .unwrap();
    assert_eq!(first.added.len(), 33);
    list.pop();
    list.reverse();
    let second = store
        .import(gid, list, true, &HashSet::new(), None)
        .unwrap();
    assert_eq!(second.unchanged, 33);
    for (i, p) in store.members(gid).unwrap().iter().enumerate() {
        assert_eq!(p.name, format!("Choice {}", 32 - i));
        assert_eq!(p.id, first.added[32 - i]);
        assert_eq!(p.kind, Protocol::XrayConfig);
        assert!(p.server.is_none() && p.port.is_none());
    }
    assert_eq!(
        store
            .prune(gid, false, &HashSet::new())
            .unwrap()
            .removed
            .len(),
        32
    );
}

#[test]
fn rename_rotation_and_protection_preserve_history_transactionally() {
    let (store, gid) = setup();
    let id = store
        .save_profile(None, gid, choice("Original", "one"))
        .unwrap();
    store
        .record(120, &[(Subject::Profile(id), Bytes { up: 10, down: 20 })])
        .unwrap();
    store
        .save_probe(
            TestKind::Url,
            &TestResult {
                profile_id: id,
                latency_ms: Some(51),
                ..Default::default()
            },
        )
        .unwrap();
    let measured = store.members(gid).unwrap().remove(0);
    for error in [
        Error::Timeout,
        Error::Network,
        Error::Unsupported,
        Error::EngineMissing,
    ] {
        store
            .save_probe(
                TestKind::Url,
                &TestResult {
                    profile_id: id,
                    error: Some(error),
                    ..Default::default()
                },
            )
            .unwrap();
    }
    let renamed = store
        .import(
            gid,
            vec![choice("Renamed", "one")],
            true,
            &HashSet::new(),
            None,
        )
        .unwrap();
    assert_eq!(renamed.updated, [id]);
    let before = store.members(gid).unwrap();
    assert_eq!(before[0].latency_ms, Some(51));
    assert_eq!(before[0].latency_at, measured.latency_at);
    let next = vec![choice("Other", "three"), choice("Renamed", "two")];
    assert_eq!(
        store.import(gid, next.clone(), true, &HashSet::from([id]), None),
        Err(Error::Busy)
    );
    assert_eq!(store.members(gid).unwrap(), before);
    assert_eq!(
        store
            .import(gid, next, true, &HashSet::new(), None)
            .unwrap()
            .updated,
        [id]
    );
    let after = store.members(gid).unwrap().remove(1);
    assert_eq!((after.id, after.upload, after.download), (id, 10, 20));
    assert_eq!((after.latency_ms, after.latency_at), (None, 0));
}

#[test]
fn ambiguous_renames_never_steal_an_existing_id() {
    let (store, gid) = setup();
    let id = store.save_profile(None, gid, choice("A", "one")).unwrap();
    let incoming = vec![choice("B", "one"), choice("A", "two"), choice("C", "one")];
    let diff = store
        .import(gid, incoming, true, &HashSet::new(), None)
        .unwrap();
    assert_eq!(diff.updated, [id]);
    assert_eq!(diff.added.len(), 2);
    let current = store.members(gid).unwrap();
    assert_eq!(current[1].id, id);
    let diff = store
        .import(gid, vec![choice("D", "one")], true, &HashSet::new(), None)
        .unwrap();
    assert_eq!((diff.added.len(), diff.removed.len()), (1, 3));
}

#[test]
fn failed_diagnostic_probes_preserve_prior_throughput_and_exit_ip() {
    let (store, gid) = setup();
    let id = store
        .save_profile(None, gid, choice("Preserve", "one"))
        .unwrap();
    for (kind, out) in [
        (
            TestKind::Url,
            TestResult {
                profile_id: id,
                latency_ms: Some(44),
                ..Default::default()
            },
        ),
        (
            TestKind::Download,
            TestResult {
                profile_id: id,
                elapsed_ms: 1000,
                bytes: Bytes { down: 555, up: 0 },
                ..Default::default()
            },
        ),
        (
            TestKind::Upload,
            TestResult {
                profile_id: id,
                elapsed_ms: 1000,
                bytes: Bytes { down: 0, up: 999 },
                ..Default::default()
            },
        ),
        (
            TestKind::ExitIp,
            TestResult {
                profile_id: id,
                country: Some("DE".into()),
                exit_ip: Some("192.0.2.1".into()),
                ..Default::default()
            },
        ),
    ] {
        store.save_probe(kind, &out).unwrap();
    }
    for kind in [
        TestKind::Url,
        TestKind::Download,
        TestKind::Upload,
        TestKind::ExitIp,
    ] {
        store
            .save_probe(
                kind,
                &TestResult {
                    profile_id: id,
                    error: Some(Error::Timeout),
                    ..Default::default()
                },
            )
            .unwrap();
    }
    let row = store.members(gid).unwrap().remove(0);
    assert_eq!(row.latency_ms, Some(44));
    assert_eq!(row.download_bps, Some(555));
    assert_eq!(row.upload_bps, Some(999));
    assert_eq!(row.country.as_deref(), Some("DE"));

    // Rotating the underlying server configuration must clear stale probe history.
    let rotated = store
        .import(
            gid,
            vec![choice("Preserve", "two")],
            true,
            &HashSet::new(),
            None,
        )
        .unwrap();
    assert_eq!(rotated.updated, [id]);
    let row = store.members(gid).unwrap().remove(0);
    assert_eq!(row.latency_ms, None);
    assert_eq!(row.latency_at, 0);
    assert_eq!(row.country, None);
    assert_eq!(row.exit_ip, None);
    assert_eq!(row.download_bps, None);
    assert_eq!(row.upload_bps, None);
}
