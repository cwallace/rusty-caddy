use http::{Method, Uri};
use proptest::prelude::*;
use rusty_caddy_core::Config;
use serde_json::{Value, json};

fn configuration(matcher: Value) -> String {
    json!({"admin":{"disabled":true},"apps":{"http":{"servers":{"test":{
        "listen":["127.0.0.1:0"],"automatic_https":{"disable":true},
        "routes":[{"match":[matcher],"handle":[{"handler":"static_response"}]}]
    }}}}})
    .to_string()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn unreserved_escaping_and_case_do_not_bypass_literal_paths(segments in prop::collection::vec("[a-zA-Z0-9_-]{1,12}", 1..8)) {
        let path = format!("/{}", segments.join("/"));
        let configured = Config::from_json(&configuration(json!({"path":[path.to_lowercase()]}))).unwrap();
        let route = &configured.servers()[0].routes()[0];
        let escaped = path.bytes().map(|byte| if byte == b'/' { "/".to_string() } else { format!("%{byte:02X}") }).collect::<String>();
        for candidate in [path.clone(), path.to_uppercase(), escaped, format!("/discard/../{}", path.trim_start_matches('/'))] {
            let uri: Uri = candidate.parse().unwrap();
            prop_assert!(route.matches_request(&Method::GET, &uri, "example.com"));
        }
    }

    #[test]
    fn adding_a_host_or_method_constraint_never_broadens_a_route(path in "/[a-z*/?%0-9]{0,40}", candidate in "/[a-z/0-9%]{0,60}") {
        let Ok(uri) = candidate.parse::<Uri>() else { return Ok(()); };
        let base = Config::from_json(&configuration(json!({"path":[path]}))).unwrap();
        let narrow = Config::from_json(&configuration(json!({"path":[path],"host":["example.com"],"method":["get"]}))).unwrap();
        let base = &base.servers()[0].routes()[0];
        let narrow = &narrow.servers()[0].routes()[0];
        prop_assert!(!narrow.matches_request(&Method::POST, &uri, "example.com"));
        prop_assert!(!narrow.matches_request(&Method::GET, &uri, "other.test"));
        prop_assert_eq!(narrow.matches_request(&Method::GET, &uri, "EXAMPLE.COM:8080"), base.matches_request(&Method::GET, &uri, "example.com"));
    }

    #[test]
    fn arbitrary_unicode_patterns_and_paths_do_not_panic(pattern in ".{0,100}", candidate in "/[a-zA-Z0-9/%._-]{0,100}") {
        if let Ok(config) = Config::from_json(&configuration(json!({"path":[pattern]})))
            && let Ok(uri) = candidate.parse::<Uri>() {
            let _ = config.servers()[0].routes()[0].matches_request(&Method::GET, &uri, "host");
        }
    }

    #[test]
    fn arbitrary_config_bytes_never_panic(input in prop::collection::vec(any::<u8>(), 0..4096)) {
        let _ = Config::from_json(&String::from_utf8_lossy(&input));
    }
}

#[test]
fn limits_follow_caddy_defaults_and_duration_units() {
    let mut value: Value = serde_json::from_str(&configuration(json!({}))).unwrap();
    let server = &mut value["apps"]["http"]["servers"]["test"];
    server["read_header_timeout"] = json!("1m0.25s");
    server["read_timeout"] = json!(250_000_000);
    server["idle_timeout"] = json!("-1s");
    let config = Config::from_json(&value.to_string()).unwrap();
    let limits = config.servers()[0].limits();
    assert_eq!(limits.max_header_bytes, 16 * 1024);
    assert_eq!(limits.read_header_timeout.unwrap().as_millis(), 60_250);
    assert_eq!(limits.read_timeout.unwrap().as_millis(), 250);
    assert!(limits.idle_timeout.is_none());
    for invalid in [
        json!(null),
        json!("+"),
        json!("-"),
        json!("1fortnight"),
        json!("1e9s"),
        json!("999999999999999999999h"),
        json!(0.5),
    ] {
        value["apps"]["http"]["servers"]["test"]["read_timeout"] = invalid;
        assert!(Config::from_json(&value.to_string()).is_err());
    }
}
