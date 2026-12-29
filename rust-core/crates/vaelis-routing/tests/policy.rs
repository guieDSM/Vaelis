use vaelis_model::*;
use vaelis_routing::*;

fn route() -> Route {
    Route {
        name: "Work".into(),
        ..Route::default()
    }
}
fn line(v: &str) -> Rule {
    parse_line(v, Target::DIRECT).unwrap().unwrap()
}

#[test]
fn exceptions_are_atomic_and_compare_dns_labels() {
    let mut policy = route();
    assert_eq!(
        apply_exceptions(
            &mut policy,
            &[
                "https://BÜCHER.example/path?q=x".into(),
                "sub.bücher.example".into(),
                "anotherbücher.example".into()
            ],
            false
        ),
        Ok(2)
    );
    assert_eq!(policy.rules[1].domain_suffix, ["xn--bcher-kva.example"]);
    let old = policy.clone();
    assert!(
        apply_exceptions(&mut policy, &["ok.example".into(), "bad:bad".into()], false).is_err()
    );
    assert_eq!(policy, old);
    assert_eq!(
        apply_exceptions(&mut policy, &["bücher.example".into()], true),
        Ok(1)
    );
    assert!(parse_line("domain:*.example", Target::DIRECT).is_err());
    assert!(parse_line("ip:192.168.0.1/39", Target::DIRECT).is_err());
    assert_eq!(line("2001:db8::1").ip_cidr[0].prefix_len(), 128);
}

#[test]
fn application_routing_outlives_statistics_and_handles_unknowns() {
    let mut policy = route();
    let mut r = line("processName:Browser.exe");
    r.domain_suffix.push("example.com".into());
    r.ip_cidr.push("192.168.1.0/24".parse().unwrap());
    r.port_range.push("400:500".into());
    policy.rules.push(r);
    let mut p = Probe {
        domain: Some("www.example.com".into()),
        port: Some(443),
        ..Probe::default()
    };
    assert_eq!(explain(&policy, &p).unwrap().conditional, [0]);
    p.process_name = Some("browser.exe".into());
    assert_eq!(explain(&policy, &p).unwrap().target, Some(Target::DIRECT));
    p.domain = Some("evil-example.com".into());
    assert_eq!(explain(&policy, &p).unwrap().conditional, [0]);
    p.ip = Some("1.1.1.1".parse().unwrap());
    assert_eq!(explain(&policy, &p).unwrap().target, Some(Target::PROXY));
    assert_eq!(
        compile(&policy, false, false, false).unwrap()["find_process"],
        true
    );
    assert!(dns_rules(&policy).is_empty());
    policy.rules.push(line("processName:test.exe"));
    assert_eq!(dns_rules(&policy)[0]["process_name"][0], "test.exe");
}

#[test]
fn raw_plumbing_and_locked_policy() {
    let raw = r#"{"final":-1,"rules":[{"domain_suffix":"example.org","outbound":-2},{"process_name":"app.exe","outbound":-2}]}"#;
    let mut policy = from_share(raw).unwrap();
    let built = compile(&policy, true, false, true).unwrap();
    assert_eq!(built["rules"].as_array().unwrap().len(), 5);
    assert_eq!(built["rules"][0]["action"], "sniff");
    assert_eq!(built["rules"][1]["action"], "hijack-dns");
    assert_eq!(built["rules"][2]["inbound"], "dns-in");
    assert_eq!(dns_rules(&policy).len(), 2);
    policy.prevent_modifications = true;
    let built = compile(&policy, true, false, true).unwrap();
    assert_eq!(built["rules"].as_array().unwrap().len(), 2);
    assert_eq!(built["find_process"], true);
    assert!(built.get("auto_detect_interface").is_none());
    for link in [false, true] {
        assert_eq!(
            from_share(&to_share(&policy, link).unwrap()).unwrap(),
            policy
        );
    }
}

#[test]
fn logical_conditions_and_precedence() {
    let policy=from_share(r#"[{"type":"logical","mode":"and","rules":[{"domain":["site.example"]},{"port":443}],"action":"reject"},{"outbound":"direct"}]"#).unwrap();
    let mut probe = Probe {
        domain: Some("site.example".into()),
        ..Probe::default()
    };
    assert_eq!(explain(&policy, &probe).unwrap().conditional, [0]);
    probe.port = Some(443);
    assert_eq!(explain(&policy, &probe).unwrap().action, Action::Reject);
    probe.port = Some(80);
    assert_eq!(
        explain(&policy, &probe).unwrap().target,
        Some(Target::DIRECT)
    );
    let built = compile(&policy, false, false, false).unwrap();
    assert!(built["rules"][2]["rules"][0].get("action").is_none());
    assert_eq!(
        policy,
        from_share(&to_share(&policy, true).unwrap()).unwrap()
    );
}

#[test]
fn prevent_unintended_tun_bypass() {
    let policy=from_share(r#"{"rules":[{"ip_cidr":"10.1.0.0/16","action":"reject"},{"ip_cidr":"203.0.113.7","outbound":"direct"}]}"#).unwrap();
    let excluded = tun_exclusions(
        &policy,
        &Tun {
            bypass_direct: true,
            ..Tun::default()
        },
    )
    .unwrap();
    let has = |s: &str| {
        excluded
            .iter()
            .any(|n| n.contains(&s.parse::<std::net::IpAddr>().unwrap()))
    };
    assert!(has("127.0.0.1") && has("192.168.0.1") && has("203.0.113.7"));
    assert!(!has("10.1.1.2") && !has("172.28.0.1"));
}

#[test]
fn legacy_srs_tags_are_local_and_remote_urls_are_dormant() {
    let mut route = from_share(
        r#"{
        "final":"proxy",
        "rule_set":[{"tag":"local","format":"binary","type":"local","path":"local.srs"}],
        "rules":[{"rule_set":["geosite-ru","local"],"outbound":-2},
            {"rule_set":["geoip-ru"],"outbound":-2},
            {"rule_set":["https://lists.example/ads.srs?token=fixture"],"action":"reject"}]
    }"#,
    )
    .unwrap();
    assert_eq!(route.rule_set.len(), 4);
    assert_eq!(compile(&route, false, true, false), Err(Error::NotFound));
    assert_eq!(to_share(&route, false), Err(Error::NotFound));
    let file = RuleSet::managed_file(&"a".repeat(64)).unwrap();
    let entry = route
        .rule_set
        .iter_mut()
        .find(|s| s.origin.is_some())
        .unwrap();
    entry.file = file.clone();
    let share = to_share(&route, false).unwrap();
    assert!(!share.contains("fixture"));
    let cfg = compile(&from_share(&share).unwrap(), false, true, false).unwrap();
    let sets = cfg["rule_set"].as_array().unwrap();
    assert!(sets.iter().all(|s| s["type"] == "local"));
    for expected in ["geosite-ru.srs", "geoip-ru.srs", "local.srs", &file] {
        assert!(
            sets.iter()
                .any(|s| s["path"] == format!("rules/{expected}"))
        );
    }
    for doc in [
        r#"{"rule_set":[{"tag":"custom","format":"binary","type":"local","path":"data.srs","url":"bad"}]}"#,
        r#"{"rule_set":[{"tag":"custom","format":"binary","type":"remote","url":"http://example.org/data.srs"}]}"#,
        r#"[{"action":"reject","rule_set":["geoip-../path"]}]"#,
        r#"[{"action":"reject","rule_set":["https://127.0.0.1/private.srs"]}]"#,
    ] {
        assert!(from_share(doc).is_err());
    }
}

#[test]
fn invalid_fields_cannot_broaden_a_route() {
    for data in [
        r#"[{"domainz":"bad","outbound":"direct"}]"#,
        r#"[{"port":"0","outbound":-2}]"#,
        r#"[{"port_range":"100:10","outbound":-2}]"#,
        r#"[{"domain_regex":"(a)\\1","outbound":-2}]"#,
        r#"{"kind":"throne-route-profile","v":2}"#,
        r#"[{"process_name":"app.exe"}]"#,
        r#"[{"rule_set":["missing"],"outbound":"direct"}]"#,
    ] {
        assert!(from_share(data).is_err(), "{data}");
    }
    let wrapped = from_share(
        r#"{"name":"From File","route":{"final":"proxy","rules":[{"domain_suffix":["example.org"],"outbound":"direct"}]}}"#,
    )
    .unwrap();
    assert!(wrapped.raw);
    assert_eq!(wrapped.name, "From File");
    assert_eq!(wrapped.rules.len(), 1);
    assert!(from_share(r#"{"route":{"rules":[]},"outbounds":[]}"#).is_err());
    for name in [
        "../ad.srs",
        "C:bad.srs",
        "file.srs:stream",
        "NUL.srs",
        "prn.srs",
        "LPT1.srs",
        "x/y.srs",
        "bad .srs",
    ] {
        assert!(asset_name(name).is_err());
    }
    asset_name("geoip-private.srs").unwrap();
}

#[test]
fn capture_is_suggestions_only() {
    let payload = Capture {
        site: "one.example".into(),
        observed: vec!["other.example".into()],
        blocked: 1,
        events: vec![],
    };
    assert_eq!(
        validate_capture(payload.clone(), "two.example"),
        Err(Error::Conflict)
    );
    let mut invalid = payload.clone();
    invalid.observed.push("https://site.example/token".into());
    assert!(validate_capture(invalid, "one.example").is_err());
    assert_eq!(
        validate_capture(payload.clone(), "ONE.example").unwrap(),
        payload
    );
}

#[test]
fn locked_raw_route_rejects_exceptions_and_geosite_projects_to_dns() {
    let raw = r#"{"final":"proxy","rules":[{"rule_set":["geosite-ru"],"outbound":"direct"},{"rule_set":["geoip-ru"],"outbound":"direct"}]}"#;
    let mut policy = from_share(raw).unwrap();
    policy.prevent_modifications = true;
    assert_eq!(
        apply_exceptions(&mut policy, &["example.org".into()], false),
        Err(Error::Conflict)
    );
    let dns = dns_rules(&policy);
    assert_eq!(dns.len(), 1);
    assert_eq!(dns[0]["rule_set"][0], "geosite-ru");
    assert_eq!(dns[0]["server"], "dns-direct");

    let excluded = tun_exclusions(
        &Route::default(),
        &Tun {
            ipv6: Some("fd00::1/64".into()),
            ..Tun::default()
        },
    )
    .unwrap();
    assert!(
        excluded
            .iter()
            .any(|n| n.contains(&"fe80::1".parse::<std::net::IpAddr>().unwrap()))
    );
    assert!(
        excluded
            .iter()
            .any(|n| n.contains(&"ff02::1".parse::<std::net::IpAddr>().unwrap()))
    );
}

#[test]
fn direct_cidr_respects_first_match_and_opt_in() {
    let mut policy = from_share(r#"[{"ip_cidr":"203.0.113.8","outbound":"direct"},{"process_name":"game.exe","outbound":"proxy"},{"ip_cidr":"203.0.113.9","outbound":"direct"},{"rule_set":"geosite-games","outbound":"proxy"}]"#).unwrap();
    let tun = Tun {
        bypass_direct: true,
        ..Tun::default()
    };
    let ip = line("203.0.113.8").ip_cidr[0];
    assert!(
        !tun_exclusions(&policy, &Tun::default())
            .unwrap()
            .contains(&ip)
    );
    let bypass = tun_exclusions(&policy, &tun).unwrap();
    assert!(bypass.contains(&ip));
    assert!(!bypass.contains(&line("203.0.113.9").ip_cidr[0]));
    policy.rules[0].port.push(443);
    assert!(!tun_exclusions(&policy, &tun).unwrap().contains(&ip));
}

#[test]
fn quick_exception_precedes_shadowing_proxy_and_projects_to_dns() {
    let mut policy = from_share(r#"[{"domain_suffix":"example.test","outbound":"proxy"},{"domain_suffix":"play.example.test","outbound":"direct"}]"#).unwrap();
    let lines = ["play.example.test".into(), "processName:game.exe".into()];
    assert_eq!(apply_exceptions(&mut policy, &lines, false), Ok(2));
    assert_eq!(apply_exceptions(&mut policy, &lines, false), Ok(0));
    let dns = dns_rules(&policy);
    assert_eq!(dns[0]["process_name"][0], "game.exe");
    assert_eq!(dns[0]["server"], "dns-direct");
    assert_eq!(dns[1]["domain_suffix"][0], "play.example.test");
    assert_eq!(dns[1]["server"], "dns-direct");
    let mut rule = line("processName:game.exe");
    rule.rule_set.push("geosite-games".into());
    policy.rules = vec![rule];
    assert!(dns_rules(&policy).is_empty());
}

#[test]
fn capture_normalizes_and_deduplicates_before_suggesting() {
    let issue = CaptureIssue {
        host: "cdn.example.test".into(),
        reason: Reason::NetworkError,
    };
    let data = Capture {
        site: "site.example.test".into(),
        blocked: 0,
        events: vec![issue.clone(), issue],
        observed: [
            "CDN.example.test.",
            "site.example.test",
            "img.example.test",
            "IMG.example.test",
        ]
        .map(String::from)
        .into(),
    };
    let result = validate_capture(data, "site.example.test").unwrap();
    assert_eq!(result.events.len(), 1);
    assert_eq!(result.observed, ["img.example.test"]);
}

#[test]
fn private_bypass_cannot_preempt_process_policy() {
    let tun = Tun::default();
    let baseline = tun_exclusions(&route(), &tun).unwrap();
    let protected = tun_exclusions(
        &route(),
        &Tun {
            bypass_private: false,
            ..tun.clone()
        },
    )
    .unwrap();
    assert_ne!(baseline, protected);
    for rule in [
        r#"[{"process_name":"game.exe","outbound":"proxy"}]"#,
        r#"[{"process_name":"game.exe","action":"reject"}]"#,
    ] {
        assert_eq!(
            tun_exclusions(&from_share(rule).unwrap(), &tun).unwrap(),
            protected
        );
    }
    let direct = from_share(r#"[{"process_name":"game.exe","outbound":"direct"}]"#).unwrap();
    assert_eq!(tun_exclusions(&direct, &tun).unwrap(), baseline);
}

#[test]
fn destination_rewrites_require_engine_for_private_and_explicit_bypass() {
    let tun = Tun {
        bypass_direct: true,
        ..Tun::default()
    };
    let baseline = tun_exclusions(
        &route(),
        &Tun {
            bypass_private: false,
            ..tun.clone()
        },
    )
    .unwrap();
    let direct = line("203.0.113.8");
    for rewrite in [
        Rule {
            override_address: Some("target.example.test".into()),
            outbound: Some(Target::DIRECT),
            ..Rule::default()
        },
        Rule {
            override_port: Some(8443),
            outbound: Some(Target::DIRECT),
            ..Rule::default()
        },
        Rule {
            action: Action::RouteOptions,
            override_port: Some(8443),
            ..Rule::default()
        },
    ] {
        let mut policy = route();
        policy.rules = vec![rewrite, direct.clone()];
        assert_eq!(tun_exclusions(&policy, &tun).unwrap(), baseline);
        // A scoped rewrite must also claim the overlapping CIDR, while
        // unrelated ranges remain eligible for automatic exclusions.
        policy.rules[0].ip_cidr = direct.ip_cidr.clone();
        assert_eq!(
            tun_exclusions(&policy, &tun).unwrap(),
            tun_exclusions(&route(), &tun).unwrap()
        );
    }
}
