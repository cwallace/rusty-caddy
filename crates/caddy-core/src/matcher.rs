// Copyright 2015 Matthew Holt and The Caddy Authors
// Copyright 2026 Rusty Caddy contributors
// SPDX-License-Identifier: Apache-2.0
// Reimplemented in Rust from Caddy v2.11.9 MatchPath, MatchHost, and CleanPath.
//! Provisioned matchers with bounded, non-backtracking glob evaluation.

use http::{Method, Uri};
use regex::{Regex, RegexBuilder};
use serde::Deserialize;

use crate::{ConfigError, invalid};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawMatchers {
    #[serde(default, deserialize_with = "optional_list")]
    method: Option<Vec<String>>,
    #[serde(default, deserialize_with = "optional_list")]
    path: Option<Vec<String>>,
    #[serde(default, deserialize_with = "optional_list")]
    host: Option<Vec<String>>,
}

fn optional_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Vec<String>>, D::Error> {
    // Explicit null must not broaden a matcher into an omitted matcher.
    Vec::<String>::deserialize(d).map(Some)
}

#[derive(Clone, Debug)]
pub(crate) struct Matchers {
    methods: Option<Vec<Method>>,
    paths: Option<Vec<PathPattern>>,
    hosts: Option<Vec<String>>,
}

impl Matchers {
    pub(crate) fn provision(raw: RawMatchers) -> Result<Self, ConfigError> {
        let methods = raw
            .method
            .map(|methods| {
                methods
                    .into_iter()
                    .map(|method| {
                        Method::from_bytes(method.to_uppercase().as_bytes())
                            .map_err(|_| invalid("invalid HTTP method"))
                    })
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()?;
        let paths = raw
            .path
            .map(|paths| {
                paths
                    .into_iter()
                    .map(PathPattern::new)
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()?;
        let hosts = raw.host.map(|hosts| {
            let mut seen = std::collections::HashSet::new();
            hosts.into_iter().map(|host| {
                let host = host.to_ascii_lowercase();
                if !host.is_ascii() || host.is_empty() || host.contains(['{', '%', '/', ' ', '\\'])
                    || host.split('.').any(|label| label.contains('*') && label != "*") {
                    return Err(invalid("host matchers require literal ASCII hosts or whole-label wildcards; IDNA and placeholders are unsupported"));
                }
                if !seen.insert(host.clone()) { return Err(invalid("duplicate case-insensitive host matcher")); }
                Ok(host)
            }).collect::<Result<Vec<_>, _>>()
        }).transpose()?;
        Ok(Self {
            methods,
            paths,
            hosts,
        })
    }

    pub(crate) fn matches(&self, method: &Method, uri: &Uri, host: &str) -> bool {
        self.methods
            .as_ref()
            .is_none_or(|methods| methods.contains(method))
            && self
                .paths
                .as_ref()
                .is_none_or(|paths| paths.iter().any(|path| path.matches(uri.path())))
            && self.hosts.as_ref().is_none_or(|hosts| {
                let host = request_host(host);
                hosts.iter().any(|pattern| {
                    let expected: Vec<_> = pattern.split('.').collect();
                    let incoming: Vec<_> = host.split('.').collect();
                    expected.len() == incoming.len()
                        && expected.iter().zip(incoming).all(|(expected, incoming)| {
                            *expected == "*" || expected.eq_ignore_ascii_case(incoming)
                        })
                })
            })
    }
}

fn request_host(host: &str) -> &str {
    if let Some(rest) = host.strip_prefix('[')
        && let Some((address, tail)) = rest.split_once(']')
        && (tail.is_empty() || tail.starts_with(':'))
    {
        return address;
    }
    if host.bytes().filter(|byte| *byte == b':').count() == 1 {
        return host.split_once(':').map_or(host, |(host, _)| host);
    }
    host
}

#[derive(Clone, Debug)]
struct PathPattern {
    pattern: String,
    glob: Regex,
}

impl PathPattern {
    fn new(pattern: String) -> Result<Self, ConfigError> {
        if pattern.len() > 2048 || pattern.contains(['{', '[', ']', '\\']) {
            return Err(invalid(
                "path patterns are limited to 2048 bytes; placeholders, bracket classes, and backslash escapes are unsupported",
            ));
        }
        let pattern = lower(&pattern);
        let pattern = if cfg!(windows) {
            fold_backslashes(&pattern)
        } else {
            pattern
        };
        let mut regex = String::from("\\A");
        for ch in pattern.replace("%*", "*").chars() {
            match ch {
                '*' => regex.push_str("[^/]*"),
                '?' => regex.push_str("[^/]"),
                _ => regex.push_str(&regex::escape(&ch.to_string())),
            }
        }
        regex.push_str("\\z");
        let glob = RegexBuilder::new(&regex)
            .size_limit(256 * 1024)
            .build()
            .map_err(|error| invalid(format!("path glob: {error}")))?;
        Ok(Self { pattern, glob })
    }

    fn matches(&self, escaped: &str) -> bool {
        if self.pattern == "*" {
            return true;
        }
        let merge_slashes = !self.pattern.contains("//");
        if self.pattern.contains('%') {
            let escaped = normalize_windows_escaped(escaped);
            let pattern = if cfg!(windows) {
                fold_backslashes(&self.pattern)
            } else {
                self.pattern.clone()
            };
            let cleaned = clean(&escaped, merge_slashes);
            return self.escaped_match(&cleaned, &pattern);
        }
        let Some(decoded) = unescape(escaped.as_bytes()) else {
            return false;
        };
        let path = clean(
            &normalize_windows(&lower(&String::from_utf8_lossy(&decoded))),
            merge_slashes,
        );
        let count = self.pattern.matches('*').count();
        if count == 2 && self.pattern.starts_with('*') && self.pattern.ends_with('*') {
            return path.contains(&self.pattern[1..self.pattern.len() - 1]);
        }
        if count == 1 {
            if let Some(suffix) = self.pattern.strip_prefix('*') {
                return path.ends_with(suffix);
            }
            if let Some(prefix) = self.pattern.strip_suffix('*') {
                return path.starts_with(prefix);
            }
        }
        self.glob.is_match(&path)
    }

    fn escaped_match(&self, escaped: &str, pattern: &str) -> bool {
        let escaped = lower(escaped);
        let (path, pattern) = (escaped.as_bytes(), pattern.as_bytes());
        let (mut p, mut m) = (0, 0);
        let mut output = Vec::with_capacity(path.len());
        while p < path.len() && m < pattern.len() {
            let encoded = if path[p] == b'%' && p + 2 < path.len() {
                Some(&path[p..p + 3])
            } else {
                None
            };
            let Some(decoded) = unescape(encoded.unwrap_or(&path[p..p + 1])) else {
                return false;
            };
            if encoded.is_some() {
                p += 2;
            }
            match pattern[m] {
                b'%' if m + 2 < pattern.len() && pattern[m + 1] != b'*' => {
                    if let Some(encoded) = encoded {
                        output.extend_from_slice(encoded);
                    }
                    p += 1;
                    m += 2;
                }
                b'%' | b'*' => {
                    let normalize = pattern[m] != b'%';
                    if !normalize {
                        m += 1;
                    }
                    let remaining = &path[p..];
                    let until = if m + 1 < pattern.len() {
                        let Some(position) =
                            remaining.iter().position(|byte| *byte == pattern[m + 1])
                        else {
                            return false;
                        };
                        position
                    } else {
                        remaining.len()
                    };
                    let next = &remaining[..until];
                    if normalize {
                        let Some(next) = unescape(next) else {
                            return false;
                        };
                        output.extend(next);
                    } else {
                        output.extend_from_slice(next);
                    }
                    p += until;
                }
                _ => {
                    output.extend(decoded);
                    p += 1;
                }
            }
            m += 1;
        }
        if p < path.len() {
            let Some(rest) = unescape(&path[p..]) else {
                return false;
            };
            output.extend(rest);
        }
        self.glob
            .is_match(&lower(&String::from_utf8_lossy(&output)))
    }
}

pub(crate) fn unescape(input: &[u8]) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        if input[index] == b'%' {
            let pair = input.get(index + 1..index + 3)?;
            let high = (pair[0] as char).to_digit(16)?;
            let low = (pair[1] as char).to_digit(16)?;
            output.push((high * 16 + low) as u8);
            index += 3;
        } else {
            output.push(input[index]);
            index += 1;
        }
    }
    Some(output)
}

/// Check URI percent escapes before matching or dispatching a response.
pub fn valid_path(uri: &Uri) -> bool {
    unescape(uri.path().as_bytes()).is_some()
}

fn lower(value: &str) -> String {
    value
        .chars()
        .map(|ch| ch.to_lowercase().next().unwrap_or(ch))
        .collect()
}

fn clean(value: &str, merge_slashes: bool) -> String {
    let rooted = value.starts_with('/');
    let mut parts = Vec::new();
    for (index, part) in value.split('/').enumerate() {
        match part {
            "." => {}
            ".." if parts.last().is_some_and(|part| *part != "..") => {
                parts.pop();
            }
            ".." if !rooted => {
                parts.push(part);
            }
            ".." => {}
            "" if merge_slashes || index == 0 => {}
            _ => parts.push(part),
        }
    }
    let mut cleaned = format!("{}{}", if rooted { "/" } else { "" }, parts.join("/"));
    if cleaned.is_empty() {
        cleaned.push('.');
    }
    if cleaned != "/" && value.ends_with('/') && !cleaned.ends_with('/') {
        cleaned.push('/');
    }
    cleaned
}

fn normalize_windows(value: &str) -> String {
    if !cfg!(windows) {
        return value.to_string();
    }
    value
        .replace('\\', "/")
        .split('/')
        .map(|part| {
            if part == "." || part == ".." {
                part
            } else {
                part.trim_end_matches(['.', ' '])
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn fold_backslashes(value: &str) -> String {
    value
        .replace('\\', "%2f")
        .replace("%5c", "%2f")
        .replace("%5C", "%2f")
}

fn normalize_windows_escaped(value: &str) -> String {
    if !cfg!(windows) {
        return value.to_string();
    }
    let value = fold_backslashes(value);
    let bytes = value.as_bytes();
    let (mut start, mut index) = (0, 0);
    let mut output = String::new();
    while index < bytes.len() {
        let length = if bytes[index] == b'/' {
            1
        } else if bytes
            .get(index..index + 3)
            .is_some_and(|part| part.eq_ignore_ascii_case(b"%2f"))
        {
            3
        } else {
            index += 1;
            continue;
        };
        output.push_str(trim_windows_component(&value[start..index]));
        output.push_str(&value[index..index + length]);
        index += length;
        start = index;
    }
    output.push_str(trim_windows_component(&value[start..]));
    output
}

fn trim_windows_component(mut value: &str) -> &str {
    if value == "." || value == ".." {
        return value;
    }
    loop {
        let trimmed = value.trim_end_matches(['.', ' ']);
        if trimmed != value {
            value = trimmed;
            continue;
        }
        if value.len() >= 3
            && (value.as_bytes()[value.len() - 3..].eq_ignore_ascii_case(b"%2e")
                || value.ends_with("%20"))
        {
            value = &value[..value.len() - 3];
        } else {
            return value;
        }
    }
}
