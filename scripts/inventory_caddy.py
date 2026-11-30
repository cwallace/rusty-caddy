#!/usr/bin/env python3
"""Map the pinned stock binary's module IDs to exact source locations."""

import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import platform
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def component_for(identifier):
    exact = {
        "http": "http-engine", "tls": "tls-handshake", "pki": "pki-acme-server",
        "events": "events-tracing", "caddy.adapters.caddyfile": "caddyfile",
        "caddy.filesystems": "file-serving", "http.matchers.file": "file-serving",
        "http.handlers.acme_server": "pki-acme-server", "admin.api.pki": "pki-acme-server",
        "admin.api.metrics": "logging-metrics", "admin.api.reverse_proxy": "proxy-upstreams",
        "admin.api.load": "admin-api", "http.handlers.reverse_proxy": "proxy-core",
        "http.handlers.copy_response": "proxy-core", "http.handlers.copy_response_headers": "proxy-core",
        "http.handlers.templates": "templates", "http.handlers.file_server": "file-serving",
        "http.handlers.encode": "compression", "http.handlers.authentication": "authentication",
        "http.handlers.metrics": "logging-metrics", "http.handlers.tracing": "events-tracing",
        "http.handlers.subroute": "http-engine", "http.handlers.invoke": "http-engine",
        "http.handlers.vars": "request-context", "http.handlers.map": "request-context",
        "http.handlers.log_append": "request-context",
        "http.reverse_proxy.transport.fastcgi": "fastcgi",
        "tls.certificates.automate": "certificate-automation",
    }
    if identifier in exact:
        return exact[identifier]
    prefixes = [
        ("http.matchers.vars", "request-context"),
        ("http.matchers.", "http-matchers"), ("http.ip_sources.", "http-matchers"),
        ("http.handlers.", "http-transforms"),
        ("http.authentication.", "authentication"),
        ("http.encoders.", "compression"), ("http.precompressed.", "compression"),
        ("http.reverse_proxy.selection_policies.", "proxy-upstreams"),
        ("http.reverse_proxy.upstreams.", "proxy-upstreams"),
        ("http.reverse_proxy.transport.", "proxy-transports"),
        ("caddy.network_proxy.", "proxy-transports"),
        ("caddy.listeners.", "listeners"), ("caddy.config_loaders.", "remote-config"),
        ("caddy.logging.", "logging-metrics"), ("caddy.storage.", "storage"),
        ("tls.issuance.", "certificate-automation"), ("tls.permission.", "certificate-automation"),
        ("tls.get_certificate.", "certificate-automation"),
        ("tls.", "tls-handshake"),
    ]
    for prefix, component in prefixes:
        if identifier.startswith(prefix):
            return component
    raise ValueError(f"unclassified module ID: {identifier}")


def implementation_tasks(identifier, component, plan):
    special = {
        "http.handlers.static_response": ["IMPL-http-transforms-static-error"],
        "http.matchers.file": ["IMPL-file-serving-filesystem"],
        "admin.api.reverse_proxy": ["IMPL-proxy-upstreams-state"],
        "admin.api.pki": ["IMPL-pki-acme-server-identity"],
        "admin.api.metrics": ["IMPL-logging-metrics-metrics"],
        "http.handlers.metrics": ["IMPL-logging-metrics-metrics"],
        "http.handlers.tracing": ["IMPL-events-tracing-tracing"],
        "http.handlers.acme_server": ["IMPL-pki-acme-server-acme-server"],
        "http.handlers.authentication": ["IMPL-authentication-basic"],
        "http.handlers.vars": ["IMPL-request-context-original-vars"],
        "http.handlers.map": ["IMPL-request-context-original-vars"],
        "http.handlers.log_append": ["IMPL-request-context-original-vars"],
        "http.handlers.error": ["IMPL-http-transforms-static-error"],
        "http.handlers.headers": ["IMPL-http-transforms-headers"],
        "http.handlers.rewrite": ["IMPL-http-transforms-rewrite"],
        "http.handlers.intercept": ["IMPL-http-transforms-intercept"],
        "http.handlers.push": ["IMPL-http-transforms-push"],
        "http.handlers.request_body": ["IMPL-http-transforms-body-timeouts"],
        "http.handlers.timeouts": ["IMPL-http-transforms-body-timeouts"],
        "http.handlers.subroute": ["IMPL-http-engine-pipeline"],
        "http.handlers.invoke": ["IMPL-http-engine-pipeline"],
        "http.matchers.host": ["IMPL-http-matchers-path-host"],
        "http.matchers.path": ["IMPL-http-matchers-path-host"],
        "http.matchers.method": ["IMPL-http-matchers-path-host"],
        "http.matchers.header": ["IMPL-http-matchers-header-query"],
        "http.matchers.query": ["IMPL-http-matchers-header-query"],
        "http.matchers.expression": ["IMPL-http-matchers-cel"],
        "http.matchers.url_pattern": ["IMPL-http-matchers-urlpattern"],
        "http.matchers.path_regexp": ["IMPL-http-matchers-regex"],
        "http.matchers.header_regexp": ["IMPL-http-matchers-regex"],
        "http.handlers.copy_response": ["IMPL-proxy-core-response"],
        "http.handlers.copy_response_headers": ["IMPL-proxy-core-response"],
        "tls.certificates.automate": ["IMPL-certificate-automation-scheduler"],
    }
    if identifier in special:
        return special[identifier]
    if identifier.startswith("http.reverse_proxy.selection_policies."):
        suffix = identifier.rsplit(".", 1)[-1]
        family = "hash" if suffix in {"ip_hash", "client_ip_hash", "uri_hash", "query", "header", "cookie"} else "basic"
        return [f"IMPL-proxy-upstreams-balance-{family}"]
    if identifier.startswith("http.reverse_proxy.upstreams."):
        return ["IMPL-proxy-upstreams-dns"]
    for prefix, packet in [
        ("http.matchers.vars", "IMPL-request-context-original-vars"),
        ("http.authentication.hashes.", "IMPL-authentication-hashes"),
        ("http.authentication.providers.", "IMPL-authentication-basic"),
        ("caddy.logging.encoders.filter", "IMPL-logging-metrics-filters"),
        ("caddy.logging.encoders.append", "IMPL-logging-metrics-filters"),
        ("caddy.logging.", "IMPL-logging-metrics-sinks"),
        ("http.matchers.", "IMPL-http-matchers-ip-protocol"),
        ("http.ip_sources.", "IMPL-http-matchers-ip-protocol"),
        ("caddy.listeners.", "IMPL-listeners-wrappers"),
        ("http.precompressed.", "IMPL-compression-precompressed"),
        ("http.encoders.", "IMPL-compression-dynamic"),
        ("caddy.network_proxy.", "IMPL-proxy-transports-network"),
        ("http.reverse_proxy.transport.http", "IMPL-proxy-transports-http"),
        ("tls.ca_pool.", "IMPL-tls-handshake-client-auth"),
        ("tls.leaf_cert_loader.", "IMPL-tls-handshake-client-auth"),
        ("tls.client_auth.", "IMPL-tls-handshake-client-auth"),
        ("tls.stek.", "IMPL-tls-handshake-tickets"),
        ("tls.ech.", "IMPL-tls-handshake-ech"),
        ("tls.handshake_match.", "IMPL-tls-handshake-policies"),
        ("tls.certificates.", "IMPL-tls-handshake-loaders"),
        ("tls.permission.", "IMPL-certificate-automation-managers"),
        ("tls.get_certificate.", "IMPL-certificate-automation-managers"),
        ("tls.issuance.acme", "IMPL-certificate-automation-acme"),
        ("tls.issuance.", "IMPL-certificate-automation-issuers"),
    ]:
        if identifier.startswith(prefix):
            return [packet]
    return [task["id"] for task in plan["tasks"] if task["component"] == component and task["kind"] == "implementation"]


def generate(source, binary):
    pin = json.loads((ROOT / "upstream.json").read_text())
    plan = json.loads((ROOT / "planning/work-packages.json").read_text())
    version = subprocess.check_output([str(binary), "version"], text=True).strip()
    if version.split()[0] != pin["tag"]:
        raise ValueError("oracle version differs from upstream.json")
    locations = defaultdict(list)
    for file in sorted(source.rglob("*.go")):
        if file.name.endswith("_test.go"):
            continue
        content = file.read_text()
        for match in re.finditer(r'\bID:\s*"([\w.]+)"', content):
            locations[match[1]].append((file, content[:match.start()].count("\n") + 1))
    # Adapters use a separate registry. The stock CLI exposes its adapter as a
    # module ID even though Adapter is not a runtime caddy.Module.
    adapter = source / "caddyconfig/httpcaddyfile/httptype.go"
    match = re.search(r'RegisterAdapter\("caddyfile"', adapter.read_text())
    if match is None:
        raise ValueError("missing stock HTTP Caddyfile adapter registration")
    locations["caddy.adapters.caddyfile"].append((adapter, adapter.read_text()[:match.start()].count("\n") + 1))
    output = subprocess.check_output([str(binary), "list-modules", "--packages", "--versions"], text=True)
    entries = []
    partial = {"http", "http.handlers.static_response", "http.matchers.method", "http.matchers.path", "http.matchers.host"}
    for line in output.splitlines():
        if not line or line.startswith(" "):
            continue
        identifier, module_version, package = line.split()
        if len(locations[identifier]) != 1:
            raise ValueError(f"expected one source definition for {identifier}: {locations[identifier]}")
        file, number = locations[identifier][0]
        relative = file.relative_to(source).as_posix()
        entries.append({
            "id": identifier, "component": component_for(identifier),
            "registry_kind": "adapter" if identifier == "caddy.adapters.caddyfile" else "runtime_module",
            "source_file": relative, "source_line": number,
            "source_sha256": hashlib.sha256(file.read_bytes()).hexdigest(),
            "source_url": f"https://github.com/caddyserver/caddy/blob/{pin['commit']}/{relative}#L{number}",
            "package": package, "version": module_version,
            "rust_support": "partial" if identifier in partial else "not_started",
            "implementation_tasks": implementation_tasks(identifier, component_for(identifier), plan),
            "integration_gate": "GATE-CONTROL" if identifier in {"admin.api.reverse_proxy", "admin.api.pki", "admin.api.metrics"} else "INT-" + component_for(identifier), "verified_profiles": [],
        })
    entries.sort(key=lambda entry: entry["id"])
    if len({entry["id"] for entry in entries}) != len(entries):
        raise ValueError("duplicate binary module IDs")
    ids = {entry["id"] for entry in entries}
    return {
        "schema_version": 1, "upstream_commit": pin["commit"], "upstream_tag": pin["tag"],
        "profile": "official_stock_release_binary", "oracle_version": version,
        "oracle_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "oracle_platform": {"os": platform.system(), "architecture": platform.machine()},
        "module_count": len(entries), "modules": entries, "support_profiles": [],
        "source_only_ids": sorted(set(locations) - ids),
    }


def dependencies(source):
    pin = json.loads((ROOT / "upstream.json").read_text())
    file = source / "go.mod"
    content = file.read_text()
    requirements = []
    for number, line in enumerate(content.splitlines(), 1):
        match = re.fullmatch(r"\s*(\S+)\s+(v\S+)(?:\s+//\s*(indirect))?\s*", line)
        if match:
            requirements.append({"module": match[1], "version": match[2], "indirect": bool(match[3]), "source_line": number, "triage_status": "not_started"})
    return {"schema_version": 1, "upstream_commit": pin["commit"], "source_file": "go.mod",
            "source_sha256": hashlib.sha256(file.read_bytes()).hexdigest(),
            "go_directive": re.search(r"^go (\S+)$", content, re.MULTILINE)[1],
            "note": "go directive is not the oracle's compiler version; requirements are not a resolved binary SBOM or Rust dependency selection",
            "requirement_count": len(requirements), "requirements": requirements}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--caddy", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--dependencies-output", type=Path)
    args = parser.parse_args()
    result = generate(args.source.resolve(), args.caddy.resolve())
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n")
    if args.dependencies_output:
        args.dependencies_output.parent.mkdir(parents=True, exist_ok=True)
        args.dependencies_output.write_text(json.dumps(dependencies(args.source.resolve()), indent=2) + "\n")
    print(f"Mapped {result['module_count']} stock module IDs to pinned source")


if __name__ == "__main__":
    main()
