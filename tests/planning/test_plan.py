"""Regression checks for scheduling and evidence claims; no runtime oracle needed."""

import copy
import hashlib
import importlib.util
import itertools
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("caddy_plan", ROOT / "scripts/plan.py")
PLAN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PLAN)


class MiniPlan:
    """Temporary, fictional program that can progress to a verified profile."""

    def __init__(self, root):
        self.root = root
        upstream = json.loads((ROOT / "upstream.json").read_text())
        self.pin = upstream["commit"]
        self.write("upstream.json", upstream)
        self.write("planning/upstream-dependencies.json", json.loads(
            (ROOT / "planning/upstream-dependencies.json").read_text()))
        self.write("docs/architecture.md", "## demo\n")
        self.write("docs/proposals.md", "## demo\n")
        self.write("docs/demo-v1.md", "Fictional contract for planner tests.\n")
        self.write("api/demo.rs", "pub struct Demo;\n")
        self.component_doc = {
            "schema_version": 1, "upstream_commit": self.pin,
            "components": [{"id": "demo", "profile": "docs/architecture.md#demo",
                            "upstream_paths": []}],
        }
        self.contract = {
            "id": "DEMO", "version": 1, "state": "proposed",
            "proposal": "docs/proposals.md#demo",
            "files": ["docs/demo-v1.md", "api/demo.rs"],
            "sha256": None, "provider_commit": None, "owner_task": "IF-DEMO",
        }
        self.contract_doc = {"schema_version": 1, "contracts": [self.contract]}
        tasks = [self.task("SPEC-demo", "specification"),
                 self.task("IF-DEMO", "contract", ["SPEC-demo"]),
                 self.task("IMPL-demo", "implementation", ["SPEC-demo", "IF-DEMO"], True),
                 self.task("INT-demo", "integration", ["SPEC-demo", "IF-DEMO"], True)]
        tasks[-1]["integration_dependencies"] = [
            {"id": "IMPL-demo", "minimum_state": "implemented"}]
        self.tasks = {task["id"]: task for task in tasks}
        self.plan = {"schema_version": 1, "upstream_commit": self.pin,
                     "tasks": tasks, "reserved_write_scopes": ["Cargo.toml"]}
        self.module = {
            "id": "demo.handler", "component": "demo", "registry_kind": "runtime_module",
            "source_file": "demo.go", "source_line": 1, "source_sha256": "0" * 64,
            "rust_support": "not_started", "implementation_tasks": ["IMPL-demo"],
            "integration_gate": "INT-demo", "verified_profiles": [],
        }
        self.inventory = {"schema_version": 1, "upstream_commit": self.pin,
                          "module_count": 1, "modules": [self.module], "support_profiles": []}

    def task(self, identifier, kind, dependencies=None, contract=False):
        return {
            "id": identifier, "title": identifier, "component": "demo", "kind": kind,
            "status": "planned", "owner": None, "upstream_commit": self.pin,
            "upstream_paths": [], "build_dependencies": dependencies or [],
            "integration_dependencies": [], "required_contracts": ["DEMO"] if contract else [],
            "contract_refs": [{"id": "DEMO", "version": 1, "sha256": None}] if contract else [],
            "write_scopes": [f"packets/{identifier}/"], "deliverables": ["Fictional test packet"],
            "validation_commands": ["python3 -m unittest"], "acceptance_bound": True,
            "execution_role": "coordinator" if kind == "integration" else
                              "interface_owner" if kind == "contract" else "worker",
            "priority": 1, "resource_class": "documentation", "evidence": {},
        }

    def write(self, name, value):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        data = (json.dumps(value, indent=2) + "\n") if isinstance(value, (dict, list)) else value
        path.write_text(data)
        return {"path": name, "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}

    def advance(self, identifier, status):
        task = self.tasks[identifier]
        head = hashlib.sha1(identifier.encode()).hexdigest()
        task.update(status=status, owner="fictional-writer", base_commit="b" * 40,
                    lease_expires_at="2099-01-01T00:00:00+00:00")
        task["evidence"] = {
            "implementation_commit": "c" * 40, "integrated_commit": head, "ci_commit": head,
            "ci_url": f"https://ci.invalid/{identifier}", "reviewed_by": "fictional-reviewer",
            "verified_by": "fictional-verifier",
            "reports": [self.write(f"evidence/{identifier}.json", {"fixture": True})],
        }

    def accept_contract(self):
        self.advance("SPEC-demo", "verified")
        self.advance("IF-DEMO", "verified")
        self.contract.update(state="accepted", sha256=PLAN.file_digest(self.root, self.contract["files"]),
                             provider_commit=self.tasks["IF-DEMO"]["evidence"]["integrated_commit"])
        for task in self.tasks.values():
            for reference in task["contract_refs"]:
                reference["sha256"] = self.contract["sha256"]

    def publish_profile(self):
        self.accept_contract()
        self.advance("IMPL-demo", "implemented")
        self.advance("INT-demo", "verified")
        evidence = self.tasks["INT-demo"]["evidence"]
        manifest = self.write("evidence/cases.json", {
            "upstream_commit": self.pin,
            "cases": [{"id": "demo.success", "modules": [self.module["id"]],
                       "input": self.write("cases/input.json", {"fixture": "input"}),
                       "expected": self.write("cases/expected.json", {"fixture": "expected"})}],
        })
        report = self.write("evidence/verification.json", {
            "upstream_commit": self.pin, "integrated_commit": evidence["integrated_commit"],
            "ci_url": evidence["ci_url"], "passed_cases": ["demo.success"],
        })
        evidence["reports"].append(report)
        self.inventory["support_profiles"] = [{
            "id": "demo-v1", "gate": "INT-demo", "integrated_commit": evidence["integrated_commit"],
            "case_manifest": manifest, "verification_report": report,
        }]
        self.module.update(rust_support="verified", verified_profiles=[
            {"id": "demo-v1", "cases": ["demo.success"]}])

    def validate(self):
        return PLAN.validate(self.plan, self.component_doc, self.contract_doc,
                             self.inventory, root=self.root)

    def persist(self):
        for name, document in [("work-packages", self.plan), ("components", self.component_doc),
                               ("contracts", self.contract_doc), ("upstream-modules", self.inventory)]:
            self.write(f"planning/{name}.json", document)
        (self.root / "scripts").mkdir(exist_ok=True)
        shutil.copyfile(ROOT / "scripts/plan.py", self.root / "scripts/plan.py")


class PlanningTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.initial = PLAN.load(ROOT)

    def actual(self):
        return copy.deepcopy(self.initial)

    def test_checked_in_plan_has_only_28_specifications_and_boot_ready(self):
        tasks, _, contracts = PLAN.validate(*self.actual(), root=ROOT)
        ready = PLAN.ready_tasks(tasks, contracts)
        expected = {identifier for identifier in tasks if identifier.startswith("SPEC-")} | {"BOOT"}
        self.assertEqual(len(expected), 29)
        self.assertEqual({task["id"] for task in ready}, expected)
        self.assertEqual(PLAN.ready_tasks(tasks, contracts, "implementation"), [])

    def test_dependency_cycle_is_rejected(self):
        documents = self.actual()
        tasks = {task["id"]: task for task in documents[0]["tasks"]}
        tasks["SPEC-core-config"]["build_dependencies"] = ["IMPL-core-config-json"]
        with self.assertRaisesRegex(PLAN.PlanError, "cycle"):
            PLAN.validate(*documents, root=ROOT)

    def test_concurrent_packets_cannot_own_the_same_path(self):
        documents = self.actual()
        tasks = {task["id"]: task for task in documents[0]["tasks"]}
        tasks["SPEC-file-serving"]["write_scopes"] = tasks["SPEC-http-engine"]["write_scopes"][:]
        with self.assertRaisesRegex(PLAN.PlanError, "ownership overlap"):
            PLAN.validate(*documents, root=ROOT)

    def test_reserved_path_aliases_cannot_bypass_ownership(self):
        for path in ["Cargo.toml", "./Cargo.toml", ".github//workflows/extra.yml"]:
            with self.subTest(path=path):
                documents = self.actual()
                task = next(task for task in documents[0]["tasks"] if task["id"] == "SPEC-caddyfile")
                task["write_scopes"] = [path]
                with self.assertRaisesRegex(PLAN.PlanError, "reserved|unsafe write scope"):
                    PLAN.validate(*documents, root=ROOT)

    def test_state_overlay_cannot_erase_required_contracts(self):
        with tempfile.TemporaryDirectory() as directory:
            state = Path(directory) / "state.json"
            state.write_text(json.dumps({"tasks": {"IMPL-core-config-json": {"contract_refs": []}}}))
            with self.assertRaisesRegex(PLAN.PlanError, "required contracts"):
                PLAN.load(ROOT, state)

    def test_state_overlay_can_bind_existing_contract_digest(self):
        with tempfile.TemporaryDirectory() as directory:
            state = Path(directory) / "state.json"
            reference = {"id": "CONFIG", "version": 1, "sha256": "f" * 64}
            state.write_text(json.dumps({"tasks": {"IMPL-core-config-json": {"contract_refs": [reference]}}}))
            documents = PLAN.load(ROOT, state)
            task = next(task for task in documents[0]["tasks"] if task["id"] == "IMPL-core-config-json")
            self.assertEqual(task["contract_refs"], [reference])

    def test_active_and_completed_tasks_require_verified_prerequisites(self):
        for status in ["claimed", "in_progress", "implemented", "integrated", "verified", "released"]:
            with self.subTest(status=status), tempfile.TemporaryDirectory() as directory:
                fixture = MiniPlan(Path(directory))
                fixture.advance("IMPL-demo", status)
                with self.assertRaisesRegex(PLAN.PlanError, "without prerequisites"):
                    fixture.validate()

    def test_module_implementation_owner_must_match_kind_and_component(self):
        for owner in ["SPEC-admin-api", "IMPL-http-matchers-path-host"]:
            with self.subTest(owner=owner):
                documents = self.actual()
                module = next(module for module in documents[3]["modules"]
                              if module["id"] == "admin.api.load")
                module["implementation_tasks"] = [owner]
                with self.assertRaisesRegex(PLAN.PlanError, "owner kind/component mismatch"):
                    PLAN.validate(*documents, root=ROOT)

    def test_module_integration_gate_must_consume_implementation_owners(self):
        with tempfile.TemporaryDirectory() as directory:
            fixture = MiniPlan(Path(directory))
            unrelated = fixture.task("INT-unrelated", "integration", ["SPEC-demo", "IF-DEMO"])
            fixture.tasks[unrelated["id"]] = unrelated
            fixture.plan["tasks"].append(unrelated)
            fixture.module["integration_gate"] = unrelated["id"]
            with self.assertRaisesRegex(PLAN.PlanError, "does not consume implementation owners"):
                fixture.validate()

    def test_accepted_contract_and_bound_acceptance_unlock_a_consumer(self):
        with tempfile.TemporaryDirectory() as directory:
            fixture = MiniPlan(Path(directory))
            fixture.accept_contract()
            tasks, _, contracts = fixture.validate()
            self.assertEqual([task["id"] for task in PLAN.ready_tasks(tasks, contracts)], ["IMPL-demo"])

    def test_acceptance_and_exact_contract_digest_each_block_dispatch(self):
        for blocker in ["acceptance", "digest", "proposed"]:
            with self.subTest(blocker=blocker), tempfile.TemporaryDirectory() as directory:
                fixture = MiniPlan(Path(directory))
                fixture.accept_contract()
                task = fixture.tasks["IMPL-demo"]
                if blocker == "acceptance":
                    task["acceptance_bound"] = False
                elif blocker == "digest":
                    task["contract_refs"][0]["sha256"] = "0" * 64
                else:
                    fixture.contract["state"] = "proposed"
                tasks, _, contracts = fixture.validate()
                self.assertNotIn("IMPL-demo", [item["id"] for item in PLAN.ready_tasks(tasks, contracts)])
                self.assertTrue(PLAN.blocked_reasons(task, tasks, contracts))

    def test_contract_content_change_invalidates_accepted_digest(self):
        with tempfile.TemporaryDirectory() as directory:
            fixture = MiniPlan(Path(directory))
            fixture.accept_contract()
            fixture.write("api/demo.rs", "pub struct DifferentDemo;\n")
            with self.assertRaisesRegex(PLAN.PlanError, "contract content digest mismatch"):
                fixture.validate()

    def test_real_integration_and_bound_case_evidence_allow_a_profile(self):
        with tempfile.TemporaryDirectory() as directory:
            fixture = MiniPlan(Path(directory))
            fixture.publish_profile()
            fixture.validate()

    def test_verified_module_cannot_use_unrelated_specification_gate(self):
        with tempfile.TemporaryDirectory() as directory:
            fixture = MiniPlan(Path(directory))
            fixture.publish_profile()
            fixture.inventory["support_profiles"][0]["gate"] = "SPEC-demo"
            with self.assertRaisesRegex(PLAN.PlanError, "invalid profile gate"):
                fixture.validate()

    def test_verified_module_cannot_claim_nonexistent_case(self):
        with tempfile.TemporaryDirectory() as directory:
            fixture = MiniPlan(Path(directory))
            fixture.publish_profile()
            fixture.module["verified_profiles"][0]["cases"] = ["invented.case"]
            with self.assertRaisesRegex(PLAN.PlanError, "unsupported case claim"):
                fixture.validate()

    def test_verified_module_requires_its_real_integration_gate(self):
        with tempfile.TemporaryDirectory() as directory:
            fixture = MiniPlan(Path(directory))
            fixture.publish_profile()
            fixture.tasks["INT-demo"]["status"] = "planned"
            with self.assertRaisesRegex(PLAN.PlanError, "real integration gate is not verified"):
                fixture.validate()

    def test_batch_cli_is_read_only_and_selects_disjoint_unclaimed_packets(self):
        with tempfile.TemporaryDirectory() as directory:
            fixture = MiniPlan(Path(directory))
            for suffix in ["extra-a", "extra-b"]:
                fixture.plan["tasks"].append(fixture.task(f"SPEC-{suffix}", "specification"))
            fixture.persist()
            before = {str(path.relative_to(fixture.root)): path.read_bytes()
                      for path in fixture.root.rglob("*") if path.is_file()}
            result = subprocess.run([sys.executable, str(fixture.root / "scripts/plan.py"),
                                     "batch", "--kind", "specification", "--slots", "3", "--json"],
                                    cwd=fixture.root, capture_output=True, text=True, check=False)
            self.assertEqual(result.returncode, 0, result.stderr)
            selected = json.loads(result.stdout)
            self.assertEqual(len(selected), 3)
            self.assertTrue(all(task["status"] == "planned" and task["owner"] is None for task in selected))
            for left, right in itertools.combinations(selected, 2):
                self.assertFalse(any(PLAN.overlaps(a, b) for a in left["write_scopes"] for b in right["write_scopes"]))
            after = {str(path.relative_to(fixture.root)): path.read_bytes()
                     for path in fixture.root.rglob("*") if path.is_file()}
            self.assertEqual(after, before)

    def test_prompt_cli_refuses_a_blocked_packet(self):
        with tempfile.TemporaryDirectory() as directory:
            fixture = MiniPlan(Path(directory))
            fixture.persist()
            result = subprocess.run([sys.executable, str(fixture.root / "scripts/plan.py"),
                                     "prompt", "IMPL-demo"], cwd=fixture.root,
                                    capture_output=True, text=True, check=False)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("cannot dispatch blocked packet", result.stderr)
            self.assertEqual(result.stdout, "")


if __name__ == "__main__":
    unittest.main()
