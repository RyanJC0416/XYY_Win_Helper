#!/usr/bin/env python3
"""
Unit tests for Perforce special-character path handling (%, @, #, *, UTF-8)
across `p4_helper.py` and `xyy_submit.py`.

Run with:
    python3 tools/test_p4_path_escaping.py
"""
from __future__ import annotations

import os
import sys
import tempfile
import unittest

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RESOURCES = os.environ.get("XYY_TEST_RESOURCES_DIR", os.path.join(REPO_ROOT, "resources"))
sys.path.insert(0, RESOURCES)
sys.path.insert(0, os.path.join(RESOURCES, "submit"))

import p4_helper  # noqa: E402
import xyy_submit  # noqa: E402


class FakeP4Runner:
    """Minimal mock P4Runner recording every command and -x arg_file_lines."""

    def __init__(
        self,
        client_root: str,
        stream_root: str,
        opened_records: list[dict] | None = None,
        sync_stream_records: list[dict] | None = None,
    ) -> None:
        self.workspace = client_root
        self._client_root = client_root
        self._stream_root = stream_root
        self._opened_records = opened_records or []
        self._sync_stream_records = sync_stream_records or []
        self.calls: list[tuple[str, list[str], list[str] | None]] = []

    def get_info(self) -> dict[str, str]:
        return {
            "clientRoot": self._client_root,
            "clientStream": self._stream_root,
            "userName": "tester",
            "clientName": "TestClient",
        }

    def resolve_stream_root(self, stream_name: str) -> str:
        return self._stream_root

    def run_json(self, args: list[str], arg_file_lines=None, **kwargs):
        self.calls.append(("run_json", list(args), list(arg_file_lines) if arg_file_lines else None))
        if args and args[0] == "opened":
            return list(self._opened_records)
        return []

    def run_batched_json(self, prefix_args: list[str], items: list[str], **kwargs):
        self.calls.append(("run_batched_json", list(prefix_args), list(items)))
        return []

    def run_json_stream(self, args: list[str], arg_file_lines=None, **kwargs):
        self.calls.append(("run_json_stream", list(args), list(arg_file_lines) if arg_file_lines else None))
        for rec in self._sync_stream_records:
            yield rec


class TestP4PathCodec(unittest.TestCase):
    def test_escape_unescape_bijection_all_special_chars(self) -> None:
        samples = [
            "ani_pc_10800@m_sm_skill01.fbx.meta",
            "Assets/中文目录/动作@1#2*3%4.meta",
            "literal_%40_and_@_and_%25_and_#_and_*.txt",
            "UserPackages/com.unity.render-pipelines.universal@14.0.12/Shaders/Lit.hlsl",
            "plain_ascii_path/file.cs",
            "file_ending_with_rev_like#3",
        ]
        for s in samples:
            esc = p4_helper.escape_p4_path(s)
            self.assertNotIn("@", esc)
            self.assertNotIn("#", esc)
            self.assertNotIn("*", esc)
            self.assertEqual(p4_helper.unescape_p4_path(esc), s, f"round-trip failed for {s!r}")

    def test_to_p4_file_arg_prevents_double_escaping(self) -> None:
        # Real-world case: P4 already returned depot path with %40 and #3
        already_escaped = "//proj/dev/Assets/ani_pc_10800%40m_sm_skill01.fbx.meta#3"
        expected = "//proj/dev/Assets/ani_pc_10800%40m_sm_skill01.fbx.meta"
        self.assertEqual(p4_helper.to_p4_file_arg(already_escaped), expected)
        # Idempotent on repeated calls
        self.assertEqual(p4_helper.to_p4_file_arg(expected), expected)
        self.assertNotIn("%2540", p4_helper.to_p4_file_arg(already_escaped))

        # Depot path whose literal filename contained "%40" (so P4 encoded it as %2540)
        literal_pct40_depot = "//proj/dev/Assets/foo%2540bar%401.txt"
        self.assertEqual(p4_helper.to_p4_file_arg(literal_pct40_depot), literal_pct40_depot)

        # Unescaped depot path accidentally containing raw @, #, *, bare %
        raw_depot = "//proj/dev/Assets/中文/ani@1#tag*2 100%ok.meta#5"
        self.assertEqual(
            p4_helper.to_p4_file_arg(raw_depot),
            "//proj/dev/Assets/中文/ani%401%23tag%2A2 100%25ok.meta",
        )

        # Local disk path must ALWAYS escape once (even if disk name contains literal %40!)
        local_path = "/ws/Assets/foo%40bar@1#2*3.meta"
        self.assertEqual(
            p4_helper.to_p4_file_arg(local_path),
            "/ws/Assets/foo%2540bar%401%232%2A3.meta",
        )


    def test_depot_local_roundtrip_on_real_filesystem(self) -> None:
        stream_root = "//proj/dev"
        with tempfile.TemporaryDirectory() as tmp_root:
            rel_literal = "client/Assets/中文/ani_pc_10800@m_sm_skill01#2a%b.fbx.meta"
            local_file = os.path.join(tmp_root, *rel_literal.split("/"))
            os.makedirs(os.path.dirname(local_file), exist_ok=True)
            with open(local_file, "w", encoding="utf-8") as f:
                f.write("meta-content")

            depot = p4_helper.local_to_depot_path(local_file, tmp_root, stream_root)
            self.assertEqual(
                depot,
                "//proj/dev/client/Assets/中文/ani_pc_10800%40m_sm_skill01%232a%25b.fbx.meta",
            )
            back_local = p4_helper.depot_to_local_path(depot, tmp_root, stream_root)
            self.assertEqual(os.path.normpath(back_local), os.path.normpath(local_file))
            self.assertTrue(os.path.isfile(back_local))
            self.assertEqual(
                xyy_submit.to_stream_relative(depot, stream_root),
                "/" + rel_literal,
            )

    def test_parse_sync_warning_record_at_filename(self) -> None:
        stream_root = "//proj/dev"
        with tempfile.TemporaryDirectory() as tmp_root:
            local_file = os.path.join(
                tmp_root, "client", "Assets", "ani_pc_10800@m_sm_skill01.fbx.meta"
            )
            os.makedirs(os.path.dirname(local_file), exist_ok=True)
            with open(local_file, "w", encoding="utf-8") as f:
                f.write("local-meta")

            # Format 1: depot + rev + clobber + local path
            raw1 = (
                f"//proj/dev/client/Assets/ani_pc_10800%40m_sm_skill01.fbx.meta#3 - "
                f"can't clobber writable file {local_file}"
            )
            rec1 = xyy_submit.parse_sync_warning_record(raw1, tmp_root, stream_root)
            assert rec1 is not None
            self.assertEqual(rec1["depotFile"], "//proj/dev/client/Assets/ani_pc_10800%40m_sm_skill01.fbx.meta")
            self.assertEqual(rec1["streamPath"], "/client/Assets/ani_pc_10800@m_sm_skill01.fbx.meta")
            self.assertEqual(rec1["clientFile"], local_file)
            self.assertEqual(rec1["rev"], "3")
            self.assertFalse(rec1["is_opened"])

            # Format 2: depot only (must unescape when probing local disk path!)
            raw2 = "//proj/dev/client/Assets/ani_pc_10800%40m_sm_skill01.fbx.meta#3 - can't clobber writable file"
            rec2 = xyy_submit.parse_sync_warning_record(raw2, tmp_root, stream_root)
            assert rec2 is not None
            self.assertEqual(rec2["clientFile"], local_file)
            self.assertEqual(rec2["streamPath"], "/client/Assets/ani_pc_10800@m_sm_skill01.fbx.meta")

            # Format 3: local path only (`Can't clobber writable file /.../@...`)
            raw3 = f"Can't clobber writable file {local_file}"
            rec3 = xyy_submit.parse_sync_warning_record(raw3, tmp_root, stream_root)
            assert rec3 is not None
            self.assertEqual(rec3["depotFile"], "//proj/dev/client/Assets/ani_pc_10800%40m_sm_skill01.fbx.meta")
            self.assertEqual(rec3["streamPath"], "/client/Assets/ani_pc_10800@m_sm_skill01.fbx.meta")

            # Format 3 edge case: literal filename ending in #3 must NOT be stripped
            local_hash = os.path.join(tmp_root, "client", "Assets", "note#3")
            with open(local_hash, "w", encoding="utf-8") as f:
                f.write("x")
            rec4 = xyy_submit.parse_sync_warning_record(
                f"Can't clobber writable file {local_hash}", tmp_root, stream_root
            )
            assert rec4 is not None
            self.assertEqual(rec4["clientFile"], local_hash)
            self.assertEqual(rec4["depotFile"], "//proj/dev/client/Assets/note%233")

    def test_cmd_sync_force_files_no_double_escape_and_backup_works(self) -> None:
        stream_root = "//proj/dev"
        depot_escaped = "//proj/dev/client/Assets/ani_pc_10800%40m_sm_skill01.fbx.meta"
        with tempfile.TemporaryDirectory() as tmp_root, tempfile.TemporaryDirectory() as tmp_backup:
            local_file = os.path.join(
                tmp_root, "client", "Assets", "ani_pc_10800@m_sm_skill01.fbx.meta"
            )
            os.makedirs(os.path.dirname(local_file), exist_ok=True)
            with open(local_file, "w", encoding="utf-8") as f:
                f.write("local-meta-body")

            orig_backup_root = xyy_submit.BACKUP_ROOT_DIR
            xyy_submit.BACKUP_ROOT_DIR = tmp_backup
            try:
                fake_p4 = FakeP4Runner(
                    client_root=tmp_root,
                    stream_root=stream_root,
                    sync_stream_records=[
                        {"depotFile": depot_escaped, "rev": "3", "action": "updated"}
                    ],
                )
                emitter = xyy_submit.EventEmitter(stream=False)
                # Deliberately omit clientFile to also test depot -> local unescaped backup lookup
                res = xyy_submit.cmd_sync_force_files(
                    fake_p4,
                    files=[{"depotFile": depot_escaped, "clientFile": ""}],
                    do_backup=True,
                    emitter=emitter,
                )
            finally:
                xyy_submit.BACKUP_ROOT_DIR = orig_backup_root

            self.assertTrue(res["success"], res)
            self.assertEqual(res["succeeded"], [depot_escaped])
            self.assertEqual(res["failed"], [])
            # Verify exact -x arg_file_lines sent to `p4 sync -f`: single-escaped %40, NEVER %2540
            stream_calls = [c for c in fake_p4.calls if c[0] == "run_json_stream"]
            self.assertEqual(len(stream_calls), 1)
            self.assertEqual(stream_calls[0][1], ["sync", "-f"])
            self.assertEqual(stream_calls[0][2], [depot_escaped])
            # Verify backup actually found & copied the real `@` file on disk
            self.assertTrue(res["backup_dir"] and os.path.isdir(res["backup_dir"]))
            backed_up = os.path.join(
                res["backup_dir"], "proj", "dev", "client", "Assets", "ani_pc_10800@m_sm_skill01.fbx.meta"
            )
            self.assertTrue(os.path.isfile(backed_up))

    @unittest.skipUnless(os.name == "nt", "Windows filesystem semantics")
    def test_windows_drive_case_and_separators(self) -> None:
        root = r"C:\Workspace"
        local = r"c:/WORKSPACE/Assets/中文/note#3"
        depot = "//proj/dev/Assets/中文/note%233"
        self.assertEqual(p4_helper.local_to_depot_path(local, root, "//proj/dev"), depot)
        self.assertEqual(
            p4_helper.depot_to_local_path(depot, root, "//proj/dev"),
            r"C:\Workspace\Assets\中文\note#3",
        )
        self.assertEqual(p4_helper.local_to_depot_path(r"D:\Elsewhere\note#3", root, "//proj/dev"), "")
        self.assertEqual(p4_helper.local_to_depot_path(r"C:\Workspace-other\note#3", root, "//proj/dev"), "")
        self.assertEqual(
            p4_helper.to_p4_file_arg(r"C:\Workspace\note#3", is_depot_escaped=False),
            r"C:\Workspace\note%233",
        )

    def test_force_sync_literal_percent_and_at_distinct(self) -> None:
        at = "//proj/dev/Assets/a%40b"
        pct = "//proj/dev/Assets/a%2540b"
        with tempfile.TemporaryDirectory() as root:
            fake = FakeP4Runner(root, "//proj/dev", sync_stream_records=[
                {"depotFile": at, "rev": "3", "action": "updated"},
                {"depotFile": pct, "rev": "3", "action": "updated"},
            ])
            res = xyy_submit.cmd_sync_force_files(fake, [at, pct], False, xyy_submit.EventEmitter(stream=False))
            self.assertTrue(res["success"], res)
            self.assertEqual(res["succeeded"], [at, pct])
            self.assertEqual([c[2] for c in fake.calls if c[0] == "run_json_stream"], [[at, pct]])

    def test_force_sync_skips_opened_file_not_literal_percent(self) -> None:
        at = "//proj/dev/Assets/a%40b"
        pct = "//proj/dev/Assets/a%2540b"
        with tempfile.TemporaryDirectory() as root:
            fake = FakeP4Runner(root, "//proj/dev", opened_records=[
                {"depotFile": at, "action": "edit", "change": "42"},
            ], sync_stream_records=[{"depotFile": pct, "rev": "3", "action": "updated"}])
            res = xyy_submit.cmd_sync_force_files(fake, [at, pct], False, xyy_submit.EventEmitter(stream=False))
            self.assertFalse(res["success"])
            self.assertEqual(res["succeeded"], [pct])
            self.assertEqual([f["depotFile"] for f in res["failed"]], [at])
            self.assertEqual([c[2] for c in fake.calls if c[0] == "run_json_stream"], [[pct]])

    def test_cmd_reconcile_apply_escaping_by_action(self) -> None:
        stream_root = "//proj/dev"
        with tempfile.TemporaryDirectory() as tmp_root:
            fake_p4 = FakeP4Runner(client_root=tmp_root, stream_root=stream_root)
            files = [
                {
                    "action": "edit",
                    "depotFile": "//proj/dev/a/ani@1.meta",  # unescaped depot
                    "clientFile": os.path.join(tmp_root, "a", "ani@1.meta"),
                },
                {
                    "action": "delete",
                    "depotFile": "",
                    "clientFile": os.path.join(tmp_root, "a", "del#2*3%4.meta"),
                },
                {
                    "action": "reopen",
                    "depotFile": "//proj/dev/a/ani_pc_10800%40m_sm_skill01.fbx.meta",  # already escaped!
                    "clientFile": os.path.join(tmp_root, "a", "ani_pc_10800@m_sm_skill01.fbx.meta"),
                },
                {
                    "action": "add",
                    "depotFile": "//proj/dev/a/new%40file.meta",
                    "clientFile": os.path.join(tmp_root, "a", "new@file.meta"),
                },
            ]
            res = xyy_submit.cmd_reconcile_apply(fake_p4, "12345", "", files)
            self.assertTrue(res["success"])
            by_cmd = {c[1][0]: c[2] for c in fake_p4.calls if c[0] == "run_batched_json"}
            self.assertEqual(by_cmd["edit"], ["//proj/dev/a/ani%401.meta"])
            self.assertEqual(
                by_cmd["delete"],
                [os.path.join(tmp_root, "a", "del%232%2A3%254.meta")],
            )
            # Must NOT double-escape %40 -> %2540
            self.assertEqual(
                by_cmd["reopen"],
                ["//proj/dev/a/ani_pc_10800%40m_sm_skill01.fbx.meta"],
            )
            # `p4 add -f` receives LITERAL unescaped local path
            self.assertEqual(by_cmd["add"], [os.path.join(tmp_root, "a", "new@file.meta")])


if __name__ == "__main__":
    unittest.main(verbosity=2)
