// SPDX-License-Identifier: Apache-2.0
//! Parse a deliberately small Caddy JSON subset into immutable, validated state.
//!
//! Configuration is fully provisioned before any network sockets are opened.
//! Unsupported fields and modules are errors, including security settings that
//! this implementation cannot enforce. See `docs/compatibility.md`.

use std::{collections::BTreeMap, collections::HashSet, net::SocketAddr};

use http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use serde::Deserialize;
use thiserror::Error;

/// Maximum accepted UTF-8 configuration size (one MiB).
pub const MAX_CONFIG_BYTES: usize = 1024 * 1024;

/// A configuration that has passed parsing and all provisioning checks.
#[derive(Debug)]
pub struct Config {
    servers: Vec<Server>,
}

impl Config {
    /// Parse and provision configuration without opening sockets.
    ///
    /// # Errors
    /// Returns an error for invalid JSON, unsupported features, or invalid values.
    pub fn from_json(input: &str) -> Result<Self, ConfigError> {
        if input.len() > MAX_CONFIG_BYTES {
            return Err(invalid("configuration exceeds one MiB"));
        }
        let raw: RawConfig = serde_json::from_str(input)?;
        if !raw.admin.disabled {
            return Err(invalid(
                "the admin API is not implemented; set admin.disabled to true",
            ));
        }
        if raw.apps.http.servers.is_empty() {
            return Err(invalid(
                "apps.http.servers must contain at least one server",
            ));
        }

        let mut addresses = HashSet::new();
        let mut servers = Vec::new();
        for (name, raw_server) in raw.apps.http.servers {
            if !raw_server.automatic_https.disable {
                return Err(invalid(format!(
                    "server {name}: HTTPS is not implemented; set automatic_https.disable to true"
                )));
            }
            if raw_server.listen.is_empty() {
                return Err(invalid(format!("server {name}: listen must not be empty")));
            }
            let mut listen = Vec::new();
            for address in raw_server.listen {
                // Caddy's bare :port listens on all interfaces. Other network
                // address forms (DNS, Unix sockets, ranges) need separate work.
                let address = if address.starts_with(':') {
                    format!("0.0.0.0{address}")
                } else {
                    address
                };
                let address: SocketAddr = address.parse().map_err(|_| {
                    invalid(format!(
                        "server {name}: listen requires an IP:port or :port"
                    ))
                })?;
                if address.port() != 0 && !addresses.insert(address) {
                    return Err(invalid(format!("duplicate listen address {address}")));
                }
                listen.push(address);
            }
            let routes = raw_server
                .routes
                .into_iter()
                .map(provision_route)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| invalid(format!("server {name}: {error}")))?;
            servers.push(Server {
                name,
                listen,
                routes,
            });
        }
        Ok(Self { servers })
    }

    /// Validated HTTP servers, in deterministic name order.
    pub fn servers(&self) -> &[Server] {
        &self.servers
    }

    /// Consume this configuration to transfer ownership to the HTTP runtime.
    pub fn into_servers(self) -> Vec<Server> {
        self.servers
    }
}

/// An HTTP server with validated listeners and routes.
#[derive(Clone, Debug)]
pub struct Server {
    name: String,
    listen: Vec<SocketAddr>,
    routes: Vec<Route>,
}

impl Server {
    /// Configuration map key identifying this server.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Validated TCP addresses; port zero requests an ephemeral port.
    pub fn listen(&self) -> &[SocketAddr] {
        &self.listen
    }

    /// Routes in configuration order.
    pub fn routes(&self) -> &[Route] {
        &self.routes
    }
}

/// A route ending in a static response.
#[derive(Clone, Debug)]
pub struct Route {
    matcher_sets: Vec<Option<Vec<Method>>>,
    response: StaticResponse,
}

impl Route {
    /// Match using Caddy's OR between matcher sets and method alternatives.
    pub fn matches(&self, method: &Method) -> bool {
        self.matcher_sets.is_empty()
            || self.matcher_sets.iter().any(|methods| {
                methods
                    .as_ref()
                    .is_none_or(|methods| methods.contains(method))
            })
    }

    /// The provisioned terminating response.
    pub fn response(&self) -> &StaticResponse {
        &self.response
    }
}

/// A literal response; placeholders and connection control are not supported.
#[derive(Clone, Debug)]
pub struct StaticResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl StaticResponse {
    /// Final HTTP status (informational statuses are unsupported).
    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// Headers parsed and checked during provisioning.
    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// Literal UTF-8 response body.
    pub fn body(&self) -> &str {
        &self.body
    }
}

/// Parsing and provisioning failures.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// Malformed JSON or a field outside the supported subset.
    #[error("invalid or unsupported configuration: {0}")]
    Json(#[from] serde_json::Error),
    /// A supported field with an invalid or unsupported value.
    #[error("{0}")]
    Invalid(String),
}

fn invalid(message: impl Into<String>) -> ConfigError {
    ConfigError::Invalid(message.into())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    admin: Admin,
    apps: Apps,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Admin {
    #[serde(default)]
    disabled: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Apps {
    http: Http,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Http {
    servers: BTreeMap<String, RawServer>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawServer {
    listen: Vec<String>,
    automatic_https: AutoHttps,
    #[serde(default)]
    routes: Vec<RawRoute>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AutoHttps {
    #[serde(default)]
    disable: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRoute {
    #[serde(default, rename = "match")]
    matcher_sets: Vec<MatcherSet>,
    handle: Vec<RawHandler>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MatcherSet {
    #[serde(default, deserialize_with = "deserialize_methods")]
    method: Option<Vec<String>>,
}

fn deserialize_methods<'de, D>(deserializer: D) -> Result<Option<Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    // Missing means an empty matcher set. Explicit null must not silently
    // broaden a configured method matcher into a catch-all route.
    Vec::<String>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "handler", deny_unknown_fields)]
enum RawHandler {
    #[serde(rename = "static_response")]
    StaticResponse {
        status_code: Option<RawStatus>,
        #[serde(default)]
        headers: BTreeMap<String, Vec<String>>,
        #[serde(default)]
        body: String,
    },
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawStatus {
    Number(u16),
    String(String),
}

fn provision_route(raw: RawRoute) -> Result<Route, ConfigError> {
    if raw.handle.len() != 1 {
        return Err(invalid(
            "each route requires exactly one static_response handler",
        ));
    }
    let matcher_sets = raw
        .matcher_sets
        .into_iter()
        .map(|matcher| {
            matcher
                .method
                .map(|methods| {
                    methods
                        .into_iter()
                        .map(|method| {
                            Method::from_bytes(method.as_bytes())
                                .map_err(|_| invalid("invalid HTTP method"))
                        })
                        .collect::<Result<Vec<_>, _>>()
                })
                .transpose()
        })
        .collect::<Result<Vec<_>, _>>()?;

    let Some(RawHandler::StaticResponse {
        status_code,
        headers,
        body,
    }) = raw.handle.into_iter().next()
    else {
        return Err(invalid("missing static_response handler"));
    };
    let code = match status_code {
        None => 200,
        Some(RawStatus::Number(code)) => code,
        Some(RawStatus::String(code)) => code
            .parse::<u16>()
            .map_err(|_| invalid("status_code requires a literal integer"))?,
    };
    if !(200..=599).contains(&code) {
        return Err(invalid(
            "status_code must be between 200 and 599; 1xx is unsupported",
        ));
    }
    let status = StatusCode::from_u16(code).map_err(|_| invalid("invalid status_code"))?;
    if has_placeholder(&body) {
        return Err(invalid(
            "response placeholders are unsupported; bodies containing '{' must be JSON objects or arrays",
        ));
    }
    let mut parsed_headers = HeaderMap::new();
    for (name, values) in headers {
        let name: HeaderName = name
            .parse()
            .map_err(|_| invalid("invalid response header name"))?;
        if matches!(
            name.as_str(),
            "content-length" | "transfer-encoding" | "connection" | "trailer" | "upgrade"
        ) {
            return Err(invalid(format!(
                "transport header {name} is not configurable yet"
            )));
        }
        if parsed_headers.contains_key(&name) {
            return Err(invalid(format!("duplicate case-insensitive header {name}")));
        }
        if values.is_empty() {
            return Err(invalid("empty response header arrays are unsupported"));
        }
        for value in values {
            if value.contains('{') {
                return Err(invalid("response header placeholders are unsupported"));
            }
            let value: HeaderValue = value
                .parse()
                .map_err(|_| invalid("invalid response header value"))?;
            parsed_headers.append(name.clone(), value);
        }
    }
    // Match Caddy's conservative content-type selection without MIME sniffing.
    if !body.is_empty()
        && parsed_headers
            .get(header::CONTENT_TYPE)
            .is_none_or(|value| value.is_empty())
    {
        let content_type = if is_json_container(&body) {
            "application/json"
        } else {
            "text/plain; charset=utf-8"
        };
        parsed_headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    }
    if status == StatusCode::NOT_MODIFIED {
        parsed_headers.remove(header::CONTENT_TYPE);
    }
    let body = if status == StatusCode::NO_CONTENT || status == StatusCode::NOT_MODIFIED {
        String::new()
    } else {
        body
    };
    Ok(Route {
        matcher_sets,
        response: StaticResponse {
            status,
            headers: parsed_headers,
            body,
        },
    })
}

fn is_json_container(body: &str) -> bool {
    body.trim().len() > 2
        && matches!(
            serde_json::from_str::<serde_json::Value>(body),
            Ok(serde_json::Value::Object(_) | serde_json::Value::Array(_))
        )
}

// JSON braces describe structure. A brace inside a JSON string could instead
// introduce a Caddy placeholder, so reject it until replacers are implemented.
fn has_placeholder(body: &str) -> bool {
    fn has_brace(value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::String(value) => value.contains('{'),
            serde_json::Value::Array(values) => values.iter().any(has_brace),
            serde_json::Value::Object(values) => values
                .iter()
                .any(|(key, value)| key.contains('{') || has_brace(value)),
            _ => false,
        }
    }
    match serde_json::from_str::<serde_json::Value>(body) {
        Ok(value @ (serde_json::Value::Object(_) | serde_json::Value::Array(_))) => {
            has_brace(&value)
        }
        _ => body.contains('{'),
    }
}
