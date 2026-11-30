use http::{Method, StatusCode};
use rusty_caddy_core::{Config, MAX_CONFIG_BYTES};
use serde_json::{Value, json};

fn config(handler: Value) -> Value {
    json!({
        "admin": {"disabled": true},
        "apps": {"http": {"servers": {"test": {
            "listen": ["127.0.0.1:0"],
            "automatic_https": {"disable": true},
            "routes": [{"handle": [handler]}]
        }}}}
    })
}

fn parse(value: Value) -> Result<Config, rusty_caddy_core::ConfigError> {
    Config::from_json(&value.to_string())
}

#[test]
fn provisions_literal_response_and_string_status() {
    let parsed = parse(config(json!({
        "handler": "static_response", "status_code": "201", "body": "created",
        "headers": {"X-Tag": ["one", "two"]}
    })))
    .unwrap();
    let response = parsed.servers()[0].routes()[0].response();
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(response.body(), "created");
    assert_eq!(response.headers().get_all("x-tag").iter().count(), 2);
    assert_eq!(
        response.headers()["content-type"],
        "text/plain; charset=utf-8"
    );
}

#[test]
fn rejects_unknown_fields_at_every_boundary() {
    let base = config(json!({"handler": "static_response"}));
    for pointer in [
        "",
        "/admin",
        "/apps",
        "/apps/http",
        "/apps/http/servers/test",
        "/apps/http/servers/test/automatic_https",
        "/apps/http/servers/test/routes/0",
        "/apps/http/servers/test/routes/0/handle/0",
    ] {
        let mut value = base.clone();
        value
            .pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("unsupported".into(), json!(true));
        assert!(parse(value).is_err(), "accepted unknown field at {pointer}");
    }
}

#[test]
fn rejects_unsupported_modules_and_matchers() {
    assert!(parse(config(json!({"handler": "reverse_proxy"}))).is_err());
    let mut value = config(json!({"handler": "static_response"}));
    value["apps"]["http"]["servers"]["test"]["routes"][0]["match"] =
        json!([{"unsupported_matcher": ["/admin"]}]);
    assert!(parse(value).is_err());
}

#[test]
fn rejects_null_method_matcher_instead_of_broadening_it() {
    let mut value = config(json!({"handler": "static_response"}));
    value["apps"]["http"]["servers"]["test"]["routes"][0]["match"] = json!([{"method": null}]);
    assert!(parse(value).is_err());
}

#[test]
fn requires_explicitly_disabled_admin_and_https() {
    let base = config(json!({"handler": "static_response"}));
    for pointer in [
        "/admin/disabled",
        "/apps/http/servers/test/automatic_https/disable",
    ] {
        let mut value = base.clone();
        *value.pointer_mut(pointer).unwrap() = json!(false);
        assert!(parse(value).is_err());
    }
}

#[test]
fn matches_methods_without_implicitly_adding_head() {
    let mut value = config(json!({"handler": "static_response"}));
    value["apps"]["http"]["servers"]["test"]["routes"][0]["match"] =
        json!([{"method": ["GET"]}, {"method": ["POST", "PATCH"]}]);
    let parsed = parse(value).unwrap();
    let route = &parsed.servers()[0].routes()[0];
    assert!(route.matches(&Method::GET));
    assert!(route.matches(&Method::PATCH));
    assert!(!route.matches(&Method::HEAD));
    assert!(!route.matches(&Method::DELETE));
}

#[test]
fn empty_method_list_matches_nothing_but_empty_set_matches_everything() {
    for (matcher, expected) in [
        (json!([{"method": []}]), false),
        (json!([{}]), true),
        (json!([]), true),
    ] {
        let mut value = config(json!({"handler": "static_response"}));
        value["apps"]["http"]["servers"]["test"]["routes"][0]["match"] = matcher;
        let parsed = parse(value).unwrap();
        assert_eq!(
            parsed.servers()[0].routes()[0].matches(&Method::GET),
            expected
        );
    }
}

#[test]
fn rejects_invalid_status_and_header_injection() {
    for code in [
        json!(0),
        json!(101),
        json!(600),
        json!("{http.error.status_code}"),
        json!(-1),
    ] {
        assert!(
            parse(config(
                json!({"handler": "static_response", "status_code": code})
            ))
            .is_err()
        );
    }
    for headers in [
        json!({"X-Test": ["ok\r\nInjected: yes"]}),
        json!({"Invalid Name": ["bad"]}),
        json!({"Content-Length": ["999"]}),
        json!({"X-Test": ["one"], "x-test": ["two"]}),
    ] {
        assert!(
            parse(config(
                json!({"handler": "static_response", "headers": headers})
            ))
            .is_err()
        );
    }
}

#[test]
fn rejects_placeholders_including_those_inside_json_strings() {
    for body in [
        "Hello {http.request.host}",
        r#"{"host":"{http.request.host}"}"#,
        r#"["{env.SECRET}"]"#,
    ] {
        assert!(parse(config(json!({"handler": "static_response", "body": body}))).is_err());
    }
    assert!(
        parse(config(
            json!({"handler": "static_response", "body": r#"{"ready":true}"#})
        ))
        .is_ok()
    );
}

#[test]
fn conservative_content_types_match_caddy() {
    for (body, content_type) in [
        ("hello", Some("text/plain; charset=utf-8")),
        ("{}", Some("text/plain; charset=utf-8")),
        ("[]", Some("text/plain; charset=utf-8")),
        (r#"{"ok":true}"#, Some("application/json")),
        ("[1]", Some("application/json")),
        ("", None),
    ] {
        let parsed = parse(config(json!({"handler": "static_response", "body": body}))).unwrap();
        assert_eq!(
            parsed.servers()[0].routes()[0]
                .response()
                .headers()
                .get("content-type")
                .map(|value| value.to_str().unwrap()),
            content_type
        );
    }
}

#[test]
fn rejects_empty_listeners_and_duplicate_fixed_addresses() {
    let mut value = config(json!({"handler": "static_response"}));
    value["apps"]["http"]["servers"]["test"]["listen"] = json!([]);
    assert!(parse(value.clone()).is_err());
    value["apps"]["http"]["servers"]["test"]["listen"] =
        json!(["127.0.0.1:8080", "127.0.0.1:8080"]);
    assert!(parse(value.clone()).is_err());
    value["apps"]["http"]["servers"]["test"]["listen"] = json!(["localhost:8080"]);
    assert!(parse(value).is_err());
}

#[test]
fn rejects_oversized_and_malformed_configuration() {
    assert!(Config::from_json(&" ".repeat(MAX_CONFIG_BYTES + 1)).is_err());
    assert!(Config::from_json("{").is_err());
}

#[test]
fn rejects_multiple_terminating_handlers() {
    let mut value = config(json!({"handler": "static_response"}));
    value["apps"]["http"]["servers"]["test"]["routes"][0]["handle"] =
        json!([{"handler": "static_response"}, {"handler": "static_response"}]);
    assert!(parse(value).is_err());
}
