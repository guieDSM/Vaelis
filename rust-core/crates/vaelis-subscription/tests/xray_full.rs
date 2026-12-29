use serde_json::{Value, json};
use vaelis_config::endpoint;
use vaelis_model::{Protocol, encode64};
use vaelis_subscription::{parse, parse_remote};

fn node(tag: &str) -> Value {
    json!({"tag":tag,"protocol":"socks","settings":{"servers":[{"address":"edge.example.org","port":443}]}})
}
fn document() -> Value {
    let mut exit = node("HUB:exit");
    exit["streamSettings"] = json!({"sockopt":{"dialerProxy":"HUB:relay"}});
    json!({
        "remarks":"🇪🇺 Авто | Самый быстрый","name":"ignore","tag":"internal",
        "log":{"loglevel":"warning","access":"none","error":""},"meta":{"version":1},"dns":{"servers":["localhost"]},
        "inbounds":[{"tag":"local","protocol":"socks","listen":"127.0.0.1","port":10808,"settings":{"udp":true}},{"protocol":"http","port":10809}],
        "outbounds":[exit,node("HUB:relay")],
        "routing":{"rules":[{"network":"tcp,udp","balancerTag":"best"}],"balancers":[{"tag":"best","selector":["HUB:exit"],"strategy":{"type":"leastPing"}}]},
        "observatory":{"subjectSelector":["HUB:"],"probeURL":"https://probe.example.org/check","probeInterval":"30s","enableConcurrency":true}
    })
}

#[test]
fn shared_decoder_keeps_titles_order_links_and_routing() {
    let first = document();
    let mut second = first.clone();
    second["remarks"] = json!(" ");
    second["name"] = json!("Name");
    let mut third = second.clone();
    third["name"] = json!("bad\nname");
    third["tag"] = json!("Tag");
    let mut fourth = third.clone();
    fourth["tag"] = json!(null);
    let list = json!([first, second, third, fourth]).to_string();
    for decode in [parse, parse_remote] {
        for input in [&list, &encode64(list.as_bytes())] {
            let entries = decode(input).unwrap();
            assert_eq!(
                entries.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
                [
                    "🇪🇺 Авто | Самый быстрый",
                    "Name",
                    "Tag",
                    "Конфигурация Xray 4"
                ]
            );
            for p in entries {
                assert_eq!(p.kind, Protocol::XrayConfig);
                assert_eq!(endpoint(&p), None);
                assert_eq!(
                    p.settings,
                    json!({"outbounds":first["outbounds"],"routing":first["routing"],"observatory":first["observatory"]})
                );
            }
        }
        let linked = decode(&first["outbounds"].to_string()).unwrap();
        assert_eq!(linked.len(), 1);
        assert_eq!(linked[0].kind, Protocol::XrayConfig);
        assert_eq!(linked[0].settings["outbounds"], first["outbounds"]);
        let wrapper = json!({"type":"custom","name":"wrapper","config":first.to_string(),"subtype":"fullconfig"});
        for raw in [
            wrapper.to_string(),
            format!("throne://add/{}", encode64(first.to_string().as_bytes())),
        ] {
            assert_eq!(decode(&raw).unwrap()[0].name, first["remarks"]);
        }
    }
}

#[test]
fn invalid_atomic_member_aborts_replacement_without_relay_recovery() {
    for (path, bad) in [
        ("/outbounds/1/tag", json!("HUB:exit")),
        ("/outbounds/1/settings/servers/0/address", json!("10.0.0.2")),
        (
            "/outbounds/0/streamSettings/sockopt",
            json!({"dialerProxy":"missing"}),
        ),
        (
            "/outbounds/0/streamSettings/sockopt",
            json!({"dialerProxy":"HUB:relay","interface":"eth0"}),
        ),
        ("/outbounds/0/streamSettings/sockopt", json!({"mark":1})),
        ("/inbounds/0/protocol", json!("dokodemo-door")),
        ("/log/error", json!("output.txt")),
        (
            "/routing/rules/0",
            json!({"inboundTag":["local"],"outboundTag":"HUB:exit"}),
        ),
        ("/observatory/probeURL", json!("https://localhost/")),
        ("/routing/balancers/0/selector", json!(["no-match"])),
    ] {
        let mut v = document();
        *v.pointer_mut(path).unwrap() = bad;
        for data in [
            json!([document(), v, "banner"]).to_string(),
            format!(
                "socks5://edge.example.org:1080\nthrone://add/{}",
                encode64(v.to_string().as_bytes())
            ),
        ] {
            assert!(parse_remote(&data).is_err(), "{path}");
        }
    }
    let mut cycle = document();
    cycle["outbounds"][1]["streamSettings"] = json!({"sockopt":{"dialerProxy":"HUB:exit"}});
    let mut chain = Vec::new();
    for i in 0..17 {
        let mut item = node(&format!("hop{i}"));
        if i < 16 {
            item["streamSettings"] = json!({"sockopt":{"dialerProxy":format!("hop{}",i+1)}});
        }
        chain.push(item);
    }
    for v in [
        cycle,
        json!({"outbounds":chain}),
        json!({"outbounds":[node("relay")],"api":{"tag":"control"}}),
        json!(["banner", document()["outbounds"][0], node("HUB:relay")]),
    ] {
        assert!(parse(&v.to_string()).is_err());
        assert!(parse_remote(&json!([node("safe"), v]).to_string()).is_err());
    }
    assert!(
        parse_remote(&json!(["banner", document()["outbounds"][0], node("HUB:relay")]).to_string())
            .is_err()
    );
}

#[test]
fn all_targets_and_users_survive_and_are_validated() {
    let user = json!({"id":format!("{:032x}",1),"encryption":"none"});
    let peer = json!({"address":"edge.example.org","port":443,"users":[user,user]});
    let mut v = json!({"remarks":"Multi","outbounds":[{"tag":"HUB:one","protocol":"vless","settings":{"vnext":[peer,peer]}}]});
    let p = parse_remote(&v.to_string()).unwrap().remove(0);
    assert_eq!(p.settings["outbounds"], v["outbounds"]);
    assert!(parse_remote(&v["outbounds"].to_string()).is_err());
    v["outbounds"][0]["settings"]["vnext"][1]["address"] = json!("router.local");
    assert!(parse_remote(&v.to_string()).is_err());
    assert!(parse(&v.to_string()).is_ok());
    v["outbounds"][0]["settings"]["vnext"][1]["users"][1]["id"] = json!("invalid");
    assert!(parse(&v.to_string()).is_err());
}
