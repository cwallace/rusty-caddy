#!/usr/bin/env python3
"""Validate the port plan and render read-only, dependency-aware agent packets."""

import argparse
from datetime import datetime, timedelta
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
KINDS = {"specification", "coordination", "contract", "implementation", "integration", "qualification"}
STATES = {"planned", "claimed", "in_progress", "implemented", "integrated", "verified", "released"}
COMPLETE = {"verified", "released"}
IMPLEMENTED = {"implemented", "integrated", "verified", "released"}
STATE_FIELDS = {"status", "owner", "base_commit", "lease_expires_at", "evidence", "contract_refs", "validation_commands", "acceptance_bound"}


class PlanError(ValueError):
    pass


def read_json(file):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise PlanError(f"duplicate JSON key {key} in {file}")
            result[key] = value
        return result
    return json.loads(file.read_text(), object_pairs_hook=unique)


def require(condition, message):
    if not condition:
        raise PlanError(message)


def unique_index(records, label):
    result = {}
    for record in records:
        identifier = record["id"]
        require(identifier not in result, f"duplicate {label}: {identifier}")
        result[identifier] = record
    return result


def safe_path(value):
    if not isinstance(value, str) or not value or "\\" in value or any(ch in value for ch in "*?[\0"):
        return False
    canonical = PurePosixPath(value).as_posix()
    return canonical not in {".", ".."} and not PurePosixPath(value).is_absolute() and ".." not in PurePosixPath(value).parts and canonical == value.removesuffix("/")


def overlaps(left, right):
    if left == right:
        return True
    return (left.endswith("/") and right.startswith(left)) or (right.endswith("/") and left.startswith(right))


def file_digest(root, files):
    digest = hashlib.sha256()
    for file in sorted(files):
        require(safe_path(file), f"unsafe contract path: {file}")
        digest.update(file.encode() + b"\0")
        digest.update((root / file).read_bytes() + b"\0")
    return digest.hexdigest()


def artifact(root, reference, label):
    require(safe_path(reference["path"]) and (root / reference["path"]).is_file(), f"{label}: missing artifact")
    require((root / reference["path"]).resolve().is_relative_to(root.resolve()), f"{label}: artifact escapes repository")
    require(hashlib.sha256((root / reference["path"]).read_bytes()).hexdigest() == reference["sha256"], f"{label}: artifact digest mismatch")
    return root / reference["path"]


def dependencies(task):
    return task["build_dependencies"] + [edge["id"] for edge in task["integration_dependencies"]]


def ancestors(tasks):
    visiting, completed = set(), {}
    def visit(identifier):
        if identifier in visiting:
            raise PlanError(f"dependency cycle at {identifier}")
        if identifier in completed:
            return completed[identifier]
        visiting.add(identifier)
        values = set()
        for dependency in dependencies(tasks[identifier]):
            require(dependency in tasks, f"{identifier}: missing dependency {dependency}")
            values.add(dependency)
            values.update(visit(dependency))
        visiting.remove(identifier)
        completed[identifier] = values
        return values
    for identifier in tasks:
        visit(identifier)
    return completed


def load(root=ROOT, state_file=None):
    plan = read_json(root / "planning/work-packages.json")
    components = read_json(root / "planning/components.json")
    contracts = read_json(root / "planning/contracts.json")
    inventory = read_json(root / "planning/upstream-modules.json")
    if state_file:
        updates = read_json(state_file)
        tasks = unique_index(plan["tasks"], "task")
        require(set(updates) == {"tasks"}, "state snapshot must contain only a tasks map")
        for identifier, update in updates["tasks"].items():
            require(identifier in tasks, f"state refers to unknown task {identifier}")
            require(set(update) <= STATE_FIELDS, f"state snapshot cannot change ownership/dependencies: {identifier}")
            if "contract_refs" in update:
                expected = {(ref["id"], ref["version"]) for ref in tasks[identifier]["contract_refs"]}
                actual = [(ref["id"], ref["version"]) for ref in update["contract_refs"]]
                require(len(actual) == len(expected) and set(actual) == expected, f"state snapshot cannot erase/change required contracts: {identifier}")
            tasks[identifier].update(update)
    return plan, components, contracts, inventory


def validate(plan, component_doc, contract_doc, inventory, root=ROOT, source=None):
    pin = read_json(root / "upstream.json")
    for document in [plan, component_doc, contract_doc, inventory]:
        require(document["schema_version"] == 1, "unsupported planning schema version")
    for document in [plan, component_doc, inventory]:
        require(document["upstream_commit"] == pin["commit"], "planning/upstream pin mismatch")
    components = unique_index(component_doc["components"], "component")
    contracts = unique_index(contract_doc["contracts"], "contract")
    tasks = unique_index(plan["tasks"], "task")
    modules = unique_index(inventory["modules"], "stock module")
    require(inventory["module_count"] == len(modules), "stock module count mismatch")
    dependency_doc = read_json(root / "planning/upstream-dependencies.json")
    require(dependency_doc["schema_version"] == 1 and dependency_doc["upstream_commit"] == pin["commit"], "dependency inventory pin/schema mismatch")
    requirements = dependency_doc["requirements"]
    require(dependency_doc["requirement_count"] == len(requirements) == len({item["module"] for item in requirements}), "dependency requirement count/uniqueness mismatch")
    require(safe_path(dependency_doc["source_file"]) and re.fullmatch(r"[0-9a-f]{64}", dependency_doc["source_sha256"]), "invalid dependency source provenance")
    if source:
        dependency_source = source / dependency_doc["source_file"]
        require(hashlib.sha256(dependency_source.read_bytes()).hexdigest() == dependency_doc["source_sha256"], "dependency source digest mismatch")
        dependency_lines = dependency_source.read_text().splitlines()
        for item in requirements:
            require(0 < item["source_line"] <= len(dependency_lines), "dependency source line outside file")
            fields = dependency_lines[item["source_line"] - 1].split()
            require(fields[:2] == [item["module"], item["version"]] and item["indirect"] == ("indirect" in fields[2:]), f"dependency source anchor mismatch: {item['module']}")
    for component in components.values():
        file, anchor = component["profile"].split("#", 1)
        require(safe_path(file) and (root / file).is_file(), f"missing component profile: {file}")
        require(f"## {anchor}" in (root / file).read_text(), f"missing component anchor: {component['profile']}")
        for file in component["upstream_paths"]:
            require(safe_path(file), f"unsafe upstream path: {file}")
            if source:
                require((source / file).exists(), f"missing pinned source: {file}")
    for identifier, contract in contracts.items():
        require(contract["owner_task"] in tasks and tasks[contract["owner_task"]]["kind"] == "contract", f"{identifier}: missing interface owner")
        require(contract["state"] in {"proposed", "accepted", "retired"}, f"{identifier}: invalid contract state")
        file, anchor = contract["proposal"].split("#", 1)
        require(safe_path(file) and (root / file).is_file() and f"## {anchor}" in (root / file).read_text(), f"{identifier}: missing contract proposal")
        if contract["state"] == "accepted":
            require(re.fullmatch(r"[0-9a-f]{40}", contract["provider_commit"] or ""), f"{identifier}: missing provider commit")
            require(contract["sha256"] == file_digest(root, contract["files"]), f"{identifier}: contract content digest mismatch")
            require(tasks[contract["owner_task"]]["status"] in COMPLETE, f"{identifier}: contract owner has not been verified")
    for identifier, task in tasks.items():
        require(task["component"] in components, f"{identifier}: unknown component")
        require(task["kind"] in KINDS and task["status"] in STATES, f"{identifier}: invalid kind/status")
        require(task["upstream_commit"] == pin["commit"], f"{identifier}: wrong source pin")
        require(task["write_scopes"], f"{identifier}: no exclusive write scopes")
        require(task["deliverables"] and task["validation_commands"], f"{identifier}: empty acceptance or checks")
        require(task["execution_role"] in {"worker", "interface_owner", "coordinator"}, f"{identifier}: invalid role")
        require(isinstance(task["acceptance_bound"], bool), f"{identifier}: acceptance_bound must be boolean")
        for scope in task["write_scopes"]:
            require(safe_path(scope), f"{identifier}: unsafe write scope: {scope}")
            if any(overlaps(scope, reserved) for reserved in plan["reserved_write_scopes"]):
                require(task["execution_role"] == "coordinator", f"{identifier}: worker owns a reserved integration path: {scope}")
        for reference in task["contract_refs"]:
            require(reference["id"] in contracts, f"{identifier}: unknown contract {reference['id']}")
            require(reference["version"] == contracts[reference["id"]]["version"], f"{identifier}: stale contract version")
        reference_ids = [reference["id"] for reference in task["contract_refs"]]
        require(len(reference_ids) == len(set(reference_ids)) and set(reference_ids) == set(task["required_contracts"]), f"{identifier}: required contract set mismatch")
        for edge in task["integration_dependencies"]:
            require(edge["minimum_state"] in {"implemented", "verified"}, f"{identifier}: invalid integration gate")
        if task["status"] not in {"planned"}:
            require(task["owner"], f"{identifier}: active/completed task lacks owner")
            require(re.fullmatch(r"[0-9a-f]{40}", task.get("base_commit") or ""), f"{identifier}: missing exact base commit")
        if task["status"] in {"claimed", "in_progress"}:
            expiry = datetime.fromisoformat((task.get("lease_expires_at") or "").replace("Z", "+00:00"))
            require(expiry.tzinfo is not None and expiry.utcoffset() == timedelta(0), f"{identifier}: lease expiry must be UTC")
        if task["status"] in IMPLEMENTED:
            require(task["acceptance_bound"], f"{identifier}: implementation acceptance not bound")
            require(re.fullmatch(r"[0-9a-f]{40}", task["evidence"]["implementation_commit"] or ""), f"{identifier}: missing implementation commit")
        if task["status"] in COMPLETE:
            evidence = task["evidence"]
            require(re.fullmatch(r"[0-9a-f]{40}", evidence["integrated_commit"] or ""), f"{identifier}: missing integrated head")
            require(evidence["ci_commit"] == evidence["integrated_commit"], f"{identifier}: stale CI head")
            require(evidence["ci_url"] and evidence["reviewed_by"] and evidence["verified_by"] and evidence["reports"], f"{identifier}: incomplete independent evidence")
            require(task["owner"] != evidence["reviewed_by"] and task["owner"] != evidence["verified_by"], f"{identifier}: implementer cannot self-verify")
            for report in evidence["reports"]:
                artifact(root, report, identifier)
    graph = ancestors(tasks)
    for identifier, task in tasks.items():
        if task["status"] != "planned":
            require(not prerequisite_reasons(task, tasks, contracts), f"{identifier}: status advanced without prerequisites: " + "; ".join(prerequisite_reasons(task, tasks, contracts)))
    identifiers = list(tasks)
    for index, left_id in enumerate(identifiers):
        for right_id in identifiers[index+1:]:
            if left_id in graph[right_id] or right_id in graph[left_id]:
                continue
            for left in tasks[left_id]["write_scopes"]:
                for right in tasks[right_id]["write_scopes"]:
                    require(not overlaps(left, right), f"concurrent ownership overlap: {left_id}/{right_id}: {left} <> {right}")
    for identifier, module in modules.items():
        require(module["component"] in components, f"{identifier}: unowned stock module")
        require(module["rust_support"] in {"not_started", "partial", "verified"}, f"{identifier}: invalid support state")
        require(safe_path(module["source_file"]) and isinstance(module["source_line"], int) and module["source_line"] > 0, f"{identifier}: invalid source location")
        require(re.fullmatch(r"[0-9a-f]{64}", module["source_sha256"]), f"{identifier}: invalid source digest")
        require(module["implementation_tasks"] and all(task in tasks for task in module["implementation_tasks"]), f"{identifier}: missing implementation ownership")
        require(all(tasks[task]["kind"] == "implementation" and tasks[task]["component"] == module["component"] for task in module["implementation_tasks"]), f"{identifier}: implementation owner kind/component mismatch")
        require(module["integration_gate"] in tasks, f"{identifier}: missing integration gate")
        require(tasks[module["integration_gate"]]["kind"] in {"integration", "qualification"}, f"{identifier}: invalid integration gate kind")
        require(all(owner in graph[module["integration_gate"]] for owner in module["implementation_tasks"]), f"{identifier}: integration gate does not consume implementation owners")
        if module["rust_support"] == "verified":
            require(tasks[module["integration_gate"]]["status"] in COMPLETE, f"{identifier}: real integration gate is not verified")
            require(module["verified_profiles"], f"{identifier}: verified module lacks named support profiles")
            for profile in module["verified_profiles"]:
                verify_support_profile(identifier, module, profile, inventory, tasks, graph, root, pin)
        if source:
            file = source / module["source_file"]
            require(file.is_file(), f"{identifier}: missing source file")
            require(hashlib.sha256(file.read_bytes()).hexdigest() == module["source_sha256"], f"{identifier}: source digest mismatch")
            lines = file.read_text().splitlines()
            require(module["source_line"] <= len(lines), f"{identifier}: source line outside file")
            line = lines[module["source_line"]-1]
            expected = 'RegisterAdapter("caddyfile"' if module["registry_kind"] == "adapter" else f'"{identifier}"'
            require(expected in line, f"{identifier}: source anchor no longer matches")
    return tasks, components, contracts


def verify_support_profile(identifier, module, claim, inventory, tasks, graph, root, pin):
    profiles = unique_index(inventory.get("support_profiles", []), "support profile")
    require(claim["id"] in profiles, f"{identifier}: unknown support profile")
    profile = profiles[claim["id"]]
    gate = profile["gate"]
    require(gate in tasks and tasks[gate]["kind"] in {"integration", "qualification"} and tasks[gate]["status"] in COMPLETE, f"{identifier}: invalid profile gate")
    require(gate == module["integration_gate"] or module["integration_gate"] in graph[gate], f"{identifier}: unrelated support gate")
    evidence = tasks[gate]["evidence"]
    require(profile["integrated_commit"] == evidence["integrated_commit"], f"{identifier}: stale profile head")
    manifest = read_json(artifact(root, profile["case_manifest"], identifier))
    report_path = artifact(root, profile["verification_report"], identifier)
    require(profile["verification_report"] in evidence["reports"], f"{identifier}: report is not bound to gate evidence")
    report = read_json(report_path)
    require(manifest["upstream_commit"] == pin["commit"] and report["upstream_commit"] == pin["commit"], f"{identifier}: profile source pin mismatch")
    require(report["integrated_commit"] == evidence["integrated_commit"] and report["ci_url"] == evidence["ci_url"], f"{identifier}: report head/CI mismatch")
    cases = unique_index(manifest["cases"], "profile case")
    require(claim["cases"], f"{identifier}: empty profile cases")
    for case_id in claim["cases"]:
        require(case_id in cases and identifier in cases[case_id]["modules"] and case_id in report["passed_cases"], f"{identifier}: unsupported case claim {case_id}")
        artifact(root, cases[case_id]["input"], identifier)
        artifact(root, cases[case_id]["expected"], identifier)


def prerequisite_reasons(task, tasks, contracts):
    reasons = []
    for identifier in task["build_dependencies"]:
        if tasks[identifier]["status"] not in COMPLETE:
            reasons.append(f"build dependency {identifier} is not verified")
    for edge in task["integration_dependencies"]:
        allowed = COMPLETE if edge["minimum_state"] == "verified" else IMPLEMENTED
        if tasks[edge["id"]]["status"] not in allowed:
            reasons.append(f"integration dependency {edge['id']} has not reached {edge['minimum_state']}")
    for reference in task["contract_refs"]:
        contract = contracts[reference["id"]]
        if contract["state"] != "accepted" or not contract["sha256"] or reference["sha256"] != contract["sha256"]:
            reasons.append(f"contract {reference['id']} is not accepted and pinned by content digest")
    if not task["acceptance_bound"]:
        reasons.append("coordinator has not bound concrete executable acceptance commands")
    return reasons


def blocked_reasons(task, tasks, contracts):
    reasons = prerequisite_reasons(task, tasks, contracts)
    if task["status"] != "planned" or task["owner"]:
        reasons.insert(0, "already claimed, running, or completed; expiry is not permission to steal a lease")
    return reasons


def ready_tasks(tasks, contracts, kind=None):
    return sorted((task for task in tasks.values() if (kind is None or task["kind"] == kind) and not blocked_reasons(task, tasks, contracts)), key=lambda task: (task["priority"], task["id"]))


def select_batch(candidates, slots):
    selected = []
    for candidate in candidates:
        if len(selected) == slots:
            break
        if candidate["execution_role"] == "coordinator" and any(task["execution_role"] == "coordinator" for task in selected):
            continue
        if any(overlaps(left, right) for task in selected for left in candidate["write_scopes"] for right in task["write_scopes"]):
            continue
        selected.append(candidate)
    return selected


def render_prompt(task, component):
    values = [
        f"Task: {task['id']} — {task['title']}",
        "Read AGENTS.md, docs/plan/README.md, and docs/plan/agents.md first.",
        f"Component dossier: {component['profile']}",
        f"Pinned upstream: https://github.com/caddyserver/caddy/tree/{task['upstream_commit']}",
        "Read upstream sources: " + ", ".join(task["upstream_paths"]),
        "Exclusive writes: " + ", ".join(task["write_scopes"]),
        "You are not alone. Do not revert others' changes or edit parent integration files. Obtain a coordinator lease and exact base commit/worktree before writing; this prompt is not a lease.",
        "Deliverables:", *[f"- {value}" for value in task["deliverables"]],
        "Validation commands:", *[f"- {value}" for value in task["validation_commands"]],
        "Report actual commit, changed paths, checks and remaining gaps in the packet handoff. Do not mark mock-only behavior as integrated compatibility or activate unsupported fixtures.",
    ]
    if task["contract_refs"]:
        values.append("Contract bindings: " + json.dumps(task["contract_refs"]))
    return "\n".join(values)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--state", type=Path, help="read a coordinator state snapshot; never claims or updates it")
    sub = parser.add_subparsers(dest="command", required=True)
    check = sub.add_parser("check")
    check.add_argument("--source", type=Path, help="optionally verify every source anchor/digest against a local pinned snapshot")
    for name in ["ready", "batch"]:
        item = sub.add_parser(name)
        item.add_argument("--kind", choices=sorted(KINDS))
        item.add_argument("--json", action="store_true")
        if name == "batch":
            item.add_argument("--slots", type=int, required=True)
    for name in ["show", "prompt"]:
        sub.add_parser(name).add_argument("id")
    args = parser.parse_args()
    try:
        data = load(state_file=args.state)
        tasks, components, contracts = validate(*data, source=getattr(args, "source", None))
        if args.command == "check":
            print(f"Valid plan: {len(components)} components, {len(data[3]['modules'])} stock modules, {len(contracts)} contracts, {len(tasks)} packages; {len(ready_tasks(tasks, contracts))} unclaimed candidates")
        elif args.command in {"ready", "batch"}:
            candidates = ready_tasks(tasks, contracts, args.kind)
            if args.command == "batch":
                require(1 <= args.slots <= 1000, "slots must be between 1 and 1000")
                candidates = select_batch(candidates, args.slots)
            if args.json:
                print(json.dumps(candidates, indent=2))
            else:
                for task in candidates:
                    print(f"{task['id']} [{task['execution_role']}/{task['resource_class']}] {task['title']}")
                print(f"{len(candidates)} candidates; read-only selection, not an exclusive lease")
        else:
            require(args.id in tasks, f"unknown task {args.id}")
            task = tasks[args.id]
            reasons = blocked_reasons(task, tasks, contracts)
            if args.command == "show":
                print(json.dumps({"task": task, "blocked_reasons": reasons}, indent=2))
            else:
                require(not reasons, "cannot dispatch blocked packet:\n" + "\n".join(reasons))
                print(render_prompt(task, components[task["component"]]))
    except (PlanError, KeyError, OSError, ValueError, TypeError) as error:
        print(f"plan error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
