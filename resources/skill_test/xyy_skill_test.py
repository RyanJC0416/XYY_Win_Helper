#!/usr/bin/env python3
"""
Windows-native Offline Mode Skill/Fabao Test Behavior Tree (bt_skill_test) backend for XYY_Win_Helper.

Pure Python 3.9+ stdlib implementation:
  1. Minimal invasion: 100+ lines of blackboard injection & fabao sync live in
     `DemoGameLevelComp.SkillTestBt.cs`; only 2-line entry branches are injected into
     `DemoGameLevelComp.cs` and `DemoGameLevelComp.NpcLoadout.cs`.
  2. Semantic anchors + structured patches: `.asmdef` via JSON parser, 5 `.cs` files via
     method/field semantic anchors (no brittle line numbers; skips if upstream already merged).
  3. Atomic in-memory Dry-Run precheck across all 6 controlled files before touching disk.
  4. Dedicated isolated P4 CL (`[LOCAL·勿提]`), coordinated with `xyy_submit.py` submit guard,
     with safe backup-before-revert one-click uninstall and optional Unity MCP compile verification.
"""
from __future__ import annotations

import argparse
import hashlib
import io
import json
import marshal
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path
from typing import Any, Optional

_SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
_RESOURCES_DIR = os.path.dirname(_SCRIPT_DIR)
if _RESOURCES_DIR not in sys.path:
    sys.path.insert(0, _RESOURCES_DIR)
import p4_helper  # noqa: E402

p4_helper.ensure_utf8_stdio()

TEMPLATE_ROOT = Path(_RESOURCES_DIR) / "skill_test_bt"
CL_MARKER = "[LOCAL·勿提] 单机技能法宝测试行为树"
CL_DESC = (
    f"{CL_MARKER}\n"
    "由 XYY_Win_Helper 托管的本地单机测试能力，请勿提交到主干；更新 P4 前可在工具台一键还原。"
)

BEGIN_MARK = "// [XYY_SKILL_TEST_BT:BEGIN]"
END_MARK = "// [XYY_SKILL_TEST_BT:END]"

BT_ASSET_REL = "Assets/design/battle_assets/ai/fightfuture/bt_npc_normal/bt_skill_test.asset"
BT_META_REL = BT_ASSET_REL + ".meta"

DEFAULT_MCP_HTTP_PORT = 47124

# Independent template files (relative to Unity project root)
TEMPLATE_FILES: list[tuple[str, str, bool]] = [
    (BT_ASSET_REL, "测试行为树资产 (bt_skill_test)", True),
    (BT_META_REL, "测试行为树 .meta", True),
    ("Assets/design/public_editor/single_mode.meta", "预设目录 .meta", False),
    ("Assets/design/public_editor/single_mode/SingleModeSkillTestPreset.asset", "测试行为树默认预设 SO", False),
    ("Assets/design/public_editor/single_mode/SingleModeSkillTestPreset.asset.meta", "默认预设 SO .meta", False),
    ("Assets/Packages/GameSystems/Summer.OfflineModeSystem/Runtime/cfg/SingleModeSkillTestPreset.cs", "预设配置类 (SingleModeSkillTestPreset)", False),
    ("Assets/Packages/GameSystems/Summer.OfflineModeSystem/Runtime/cfg/SingleModeSkillTestPreset.cs.meta", "预设配置类 .meta", False),
    ("Assets/Packages/GameSystems/Summer.OfflineModeSystem/Runtime/cfg/MockNpcSkillTestBtCfg.cs", "NPC 测试配置与技能下拉源", False),
    ("Assets/Packages/GameSystems/Summer.OfflineModeSystem/Runtime/cfg/MockNpcSkillTestBtCfg.cs.meta", "NPC 测试配置 .meta", False),
    ("Assets/Packages/GameSystems/Summer.OfflineModeSystem/Runtime/comp/DemoGameLevelComp.SkillTestBt.cs", "黑板注入与法宝同步扩展 (partial)", False),
    ("Assets/Packages/GameSystems/Summer.OfflineModeSystem/Runtime/comp/DemoGameLevelComp.SkillTestBt.cs.meta", "partial 扩展 .meta", False),
]

# Controlled workspace source files (relative to Unity project root)
PATCH_TARGETS: list[tuple[str, str]] = [
    (
        "Assets/Packages/GameSystems/Summer.OfflineModeSystem/Runtime/Summer.OfflineModeSystem.Runtime.asmdef",
        "补充 Summer.Battle.Spell.Runtime / Variant.Runtime 引用",
    ),
    (
        "Assets/Packages/GameSystems/Summer.AI/Runtime/AiNcApi.cs",
        "为 RestartByUnit 增加 on_started 回调重载",
    ),
    (
        "Assets/Packages/GameSystems/Summer.OfflineModeSystem/Runtime/cfg/DemoCharModelCfg.cs",
        "行为树 / 法宝装配字段增加覆盖置灰与提示",
    ),
    (
        "Assets/Packages/GameSystems/Summer.OfflineModeSystem/Runtime/cfg/DemoNpcModelCfg.cs",
        "嵌入【技能与法宝测试】配置分组与覆盖属性",
    ),
    (
        "Assets/Packages/GameSystems/Summer.OfflineModeSystem/Runtime/comp/DemoGameLevelComp.cs",
        "_try_apply_demo_ai_path 入口注入 2 行分流",
    ),
    (
        "Assets/Packages/GameSystems/Summer.OfflineModeSystem/Runtime/comp/DemoGameLevelComp.NpcLoadout.cs",
        "_try_apply_npc_fabao 入口注入 2 行分流",
    ),
]


@dataclass
class PatchResult:
    rel: str
    desc: str
    status: str  # applied | applied_upstream | applied_legacy | pending | conflict | missing
    detail: str
    new_text: Optional[str] = None
    changed: bool = False


class EventEmitter:
    def __init__(self, stream: bool = False) -> None:
        self.stream = stream

    @staticmethod
    def _ts() -> str:
        return time.strftime("%H:%M:%S")

    def emit(self, event: str, **payload: Any) -> None:
        if not self.stream:
            return
        obj = {"event": event, "ts": self._ts(), **payload}
        sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
        sys.stdout.flush()

    def log(self, level: str, message: str) -> None:
        self.emit("log", level=level, message=message)

    def progress(self, fraction: float, stage: str, message: str = "") -> None:
        self.emit("progress", fraction=round(max(0.0, min(1.0, fraction)), 3), stage=stage)
        if message:
            self.log("INFO", message)


def _human_size(num_bytes: int) -> str:
    val = float(max(0, num_bytes))
    for unit in ("B", "KB", "MB", "GB"):
        if val < 1024.0 or unit == "GB":
            return f"{int(val)} B" if unit == "B" else f"{val:.1f} {unit}"
        val /= 1024.0
    return f"{num_bytes} B"


# ---------------------------------------------------------------------------
# Workspace & File I/O Helpers
# ---------------------------------------------------------------------------

def resolve_unity_root(workspace: str = "", unity_project: str = "") -> Optional[Path]:
    raw_u = (unity_project or "").strip()
    if raw_u:
        p = Path(raw_u)
        if (p / "Assets").is_dir():
            return p
        cand = p / "client" / "unity"
        if cand.is_dir():
            return cand
        if p.exists():
            return p

    raw_ws = (workspace or os.environ.get("XYY_WORKSPACE") or "").strip()
    if raw_ws:
        p = Path(raw_ws)
        cand = p / "client" / "unity"
        if cand.is_dir():
            return cand
        if (p / "Assets").is_dir():
            return p

    cfg = p4_helper.load_helper_config()
    cfg_u = str(cfg.get("unity_project_path") or "").strip()
    if cfg_u:
        p = Path(cfg_u)
        cand = p / "client" / "unity"
        if cand.is_dir():
            return cand
        if p.exists():
            return p
    return None


def _read_text_preserve(path: Path) -> tuple[str, bool, str]:
    """Read UTF-8 text returning (body_without_bom, has_bom, primary_newline)."""
    raw = path.read_bytes()
    has_bom = raw.startswith(b"\xef\xbb\xbf")
    text = raw[3:].decode("utf-8") if has_bom else raw.decode("utf-8")
    nl = "\r\n" if "\r\n" in text else "\n"
    return text, has_bom, nl


def _write_text_preserve(path: Path, text: str, has_bom: bool, nl: str) -> None:
    norm = text.replace("\r\n", "\n").replace("\r", "\n")
    if nl == "\r\n":
        norm = norm.replace("\n", "\r\n")
    data = norm.encode("utf-8")
    if has_bom:
        data = b"\xef\xbb\xbf" + data
    path.parent.mkdir(parents=True, exist_ok=True)
    try:
        if path.exists():
            os.chmod(path, 0o666)
    except OSError:
        pass
    path.write_bytes(data)


def _sha256_bytes(path: Path) -> str:
    if not path.is_file():
        return ""
    h = hashlib.sha256()
    with path.open("rb") as fh:
        while True:
            chunk = fh.read(65536)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def _find_matching_brace(text: str, open_idx: int) -> int:
    """Find matching closing brace starting at `open_idx`, skipping comments & string/char literals."""
    n = len(text)
    depth = 0
    i = open_idx
    in_line_comment = False
    in_block_comment = False
    in_str = False
    in_char = False
    verbatim = False

    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else ""

        if in_line_comment:
            if ch == "\n":
                in_line_comment = False
            i += 1
            continue
        if in_block_comment:
            if ch == "*" and nxt == "/":
                in_block_comment = False
                i += 2
                continue
            i += 1
            continue
        if in_str:
            if verbatim:
                if ch == '"' and nxt == '"':
                    i += 2
                    continue
                if ch == '"':
                    in_str = False
                    verbatim = False
            else:
                if ch == "\\" and i + 1 < n:
                    i += 2
                    continue
                if ch == '"':
                    in_str = False
            i += 1
            continue
        if in_char:
            if ch == "\\" and i + 1 < n:
                i += 2
                continue
            if ch == "'":
                in_char = False
            i += 1
            continue

        if ch == "/" and nxt == "/":
            in_line_comment = True
            i += 2
            continue
        if ch == "/" and nxt == "*":
            in_block_comment = True
            i += 2
            continue
        if ch == "@" and nxt == '"':
            in_str = True
            verbatim = True
            i += 2
            continue
        if ch == '"':
            in_str = True
            verbatim = False
            i += 1
            continue
        if ch == "'":
            in_char = True
            i += 1
            continue

        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return -1


# ---------------------------------------------------------------------------
# 6 Controlled-File Semantic Patchers
# ---------------------------------------------------------------------------

def _patch_asmdef(rel: str, desc: str, text: str) -> PatchResult:
    required = ["Summer.Battle.Spell.Runtime", "Variant.Runtime"]
    try:
        obj = json.loads(text)
    except Exception as exc:
        return PatchResult(rel, desc, "conflict", f"JSON 解析失败：{exc}")
    refs = obj.get("references")
    if not isinstance(refs, list):
        return PatchResult(rel, desc, "conflict", "未找到 references 数组")
    missing = [r for r in required if r not in refs]
    if not missing:
        return PatchResult(rel, desc, "applied", "所需程序集引用已就绪")

    norm = text.replace("\r\n", "\n")
    m = re.search(r'(^[ \t]*"Summer\.Battle\.Runtime",?[ \t]*$)', norm, re.M)
    if m:
        line = m.group(1)
        indent = re.match(r"^[ \t]*", line).group(0)
        has_comma = line.rstrip().endswith(",")
        if has_comma:
            insert = "\n".join(f'{indent}"{r}",' for r in missing)
            patched = norm[: m.end()] + "\n" + insert + norm[m.end() :]
        else:
            insert = "\n".join(
                f'{indent}"{r}"' + ("," if idx < len(missing) - 1 else "")
                for idx, r in enumerate(missing)
            )
            patched = norm[: m.end()] + ",\n" + insert + norm[m.end() :]
    else:
        obj["references"] = refs + missing
        patched = json.dumps(obj, indent=4, ensure_ascii=False) + "\n"

    try:
        verify = json.loads(patched)
        if not all(r in (verify.get("references") or []) for r in required):
            return PatchResult(rel, desc, "conflict", "生成的 asmdef 缺少目标引用")
    except Exception as exc:
        return PatchResult(rel, desc, "conflict", f"生成结果 JSON 校验失败：{exc}")

    return PatchResult(rel, desc, "pending", f"待补充引用：{', '.join(missing)}", patched, True)


def _patch_ai_nc_api(rel: str, desc: str, text: str) -> PatchResult:
    norm = text.replace("\r\n", "\n")
    if BEGIN_MARK in norm and END_MARK in norm:
        return PatchResult(rel, desc, "applied", "已通过工具台接入 on_started 重载")

    if re.search(
        r"public\s+void\s+RestartByUnit\s*\(\s*ulong\s+\w+\s*,\s*BehaviourTree\s+\w+\s*,\s*"
        r"(?:System\.)?Action<\s*ulong\s*,\s*IBlackboard\s*>\s+\w+",
        norm,
    ):
        return PatchResult(rel, desc, "applied_legacy", "已存在 RestartByUnit(..., on_started) 重载（无需重复注入）")

    sig_re = re.compile(
        r"(?P<indent>^[ \t]*)public\s+void\s+RestartByUnit\s*\(\s*ulong\s+(?P<p1>\w+)\s*,\s*BehaviourTree\s+(?P<p2>\w+)\s*\)",
        re.M,
    )
    m = sig_re.search(norm)
    if not m:
        return PatchResult(rel, desc, "conflict", "未找到锚点：public void RestartByUnit(ulong, BehaviourTree)")

    brace_open = norm.find("{", m.end())
    if brace_open < 0:
        return PatchResult(rel, desc, "conflict", "RestartByUnit 缺少方法体大括号")
    brace_close = _find_matching_brace(norm, brace_open)
    if brace_close < 0:
        return PatchResult(rel, desc, "conflict", "RestartByUnit 大括号未闭合")

    indent = m.group("indent")
    p1 = m.group("p1")
    p2 = m.group("p2")
    body = norm[brace_open : brace_close + 1]

    call_re = re.compile(r"(AiNcUnitLoadMgr\.AddUnitStart\s*\()([^;]*?)(\)\s*;)", re.S)
    cm = call_re.search(body)
    if not cm:
        return PatchResult(rel, desc, "conflict", "RestartByUnit 内未找到 AiNcUnitLoadMgr.AddUnitStart(...) 调用")

    args_str = cm.group(2).strip()
    if "on_started" in args_str:
        return PatchResult(rel, desc, "applied_upstream", "AddUnitStart 已传递 on_started")

    new_body = body[: cm.start()] + f"{cm.group(1)}{args_str}, on_started{cm.group(3)}" + body[cm.end() :]
    replacement = (
        f"{indent}{BEGIN_MARK}\n"
        f"{indent}public void RestartByUnit(ulong {p1}, BehaviourTree {p2})\n"
        f"{indent}{{\n"
        f"{indent}    RestartByUnit({p1}, {p2}, null);\n"
        f"{indent}}}\n\n"
        f"{indent}public void RestartByUnit(ulong {p1}, BehaviourTree {p2}, System.Action<ulong, IBlackboard> on_started)\n"
        f"{indent}{new_body}\n"
        f"{indent}{END_MARK}"
    )
    patched = norm[: m.start()] + replacement + norm[brace_close + 1 :]
    return PatchResult(rel, desc, "pending", "锚点匹配：将基于当前最新方法体派生 on_started 重载", patched, True)


def _patch_demo_char_model_cfg(rel: str, desc: str, text: str) -> PatchResult:
    norm = text.replace("\r\n", "\n")
    if BEGIN_MARK in norm and "IsAiPathOverridden" in norm and "IsFabaoOverridden" in norm:
        return PatchResult(rel, desc, "applied", "已通过工具台接入覆盖置灰与虚属性")
    if "IsAiPathOverridden" in norm and "IsFabaoOverridden" in norm:
        return PatchResult(rel, desc, "applied_legacy", "已存在 IsAiPathOverridden / IsFabaoOverridden（旧手改版本）")

    out = norm

    m1 = re.search(r"(?P<indent>^[ \t]*)public\s+string\s+_ai_path\s*;", out, re.M)
    if not m1:
        return PatchResult(rel, desc, "conflict", "未找到锚点：public string _ai_path;")
    ind1 = m1.group("indent")
    ins1 = (
        f"{ind1}{BEGIN_MARK}\n"
        f"{ind1}[DisableIf(nameof(IsAiPathOverridden))]\n"
        f'{ind1}[InfoBox("已启用下方技能/法宝测试行为树，运行时自动替换为此测试行为树（取消勾选即恢复此处配置）", InfoMessageType.Info, VisibleIf = nameof(IsAiPathOverridden))]\n'
        f"{ind1}{END_MARK}\n"
    )
    out = out[: m1.start()] + ins1 + out[m1.start() :]

    m2 = re.search(r"(?P<indent>^[ \t]*)public\s+MockFabaoEquipCfg\s+_fabao_slots\b", out, re.M)
    if not m2:
        return PatchResult(rel, desc, "conflict", "未找到锚点：public MockFabaoEquipCfg _fabao_slots")
    ind2 = m2.group("indent")
    ins2 = (
        f"{ind2}{BEGIN_MARK}\n"
        f"{ind2}[DisableIf(nameof(IsFabaoOverridden))]\n"
        f'{ind2}[InfoBox("已启用技能/法宝测试行为树的法宝装配，运行时将优先使用测试法宝装配（槽位全空时沿用 bt_skill_test 内置法宝）", InfoMessageType.Info, VisibleIf = nameof(IsFabaoOverridden))]\n'
        f"{ind2}{END_MARK}\n"
    )
    out = out[: m2.start()] + ins2 + out[m2.start() :]

    m3 = re.search(r"(?P<indent>^[ \t]*)public\s+abstract\s+E_CHAR_TYPE\s+CharType\b", out, re.M)
    if not m3:
        return PatchResult(rel, desc, "conflict", "未找到锚点：public abstract E_CHAR_TYPE CharType")
    ind3 = m3.group("indent")
    ins3 = (
        f"{ind3}{BEGIN_MARK}\n"
        f"{ind3}/// <summary>行为树是否被子类测试配置接管。</summary>\n"
        f"{ind3}public virtual bool IsAiPathOverridden => false;\n\n"
        f"{ind3}/// <summary>法宝装配是否被子类测试配置接管。</summary>\n"
        f"{ind3}public virtual bool IsFabaoOverridden => false;\n"
        f"{ind3}{END_MARK}\n\n"
    )
    out = out[: m3.start()] + ins3 + out[m3.start() :]

    return PatchResult(rel, desc, "pending", "3 处锚点全部匹配（_ai_path / _fabao_slots / CharType）", out, True)


def _patch_demo_npc_model_cfg(rel: str, desc: str, text: str) -> PatchResult:
    norm = text.replace("\r\n", "\n")
    if BEGIN_MARK in norm and "_skill_test_bt" in norm:
        return PatchResult(rel, desc, "applied", "已通过工具台嵌入 _skill_test_bt 分组")
    if "_skill_test_bt" in norm:
        return PatchResult(rel, desc, "applied_legacy", "已存在 _skill_test_bt 字段（旧手改版本）")

    m = re.search(r"(?P<indent>^[ \t]*)public\s+override\s+E_CHAR_TYPE\s+CharType\b", norm, re.M)
    if not m:
        return PatchResult(rel, desc, "conflict", "未找到锚点：public override E_CHAR_TYPE CharType")

    ind = m.group("indent")
    ins = (
        f"{ind}{BEGIN_MARK}\n"
        f'{ind}[BoxGroup("技能与法宝测试", Order = 1)]\n'
        f"{ind}[HideLabel]\n"
        f"{ind}[InlineProperty]\n"
        f"{ind}public MockNpcSkillTestBtCfg _skill_test_bt = new();\n\n"
        f"{ind}public override bool IsAiPathOverridden => _skill_test_bt != null && _skill_test_bt._enable;\n\n"
        f"{ind}public override bool IsFabaoOverridden => _skill_test_bt != null && _skill_test_bt._enable && _skill_test_bt._enable_fabao_loadout;\n"
        f"{ind}{END_MARK}\n\n"
    )
    patched = norm[: m.start()] + ins + norm[m.start() :]
    return PatchResult(rel, desc, "pending", "锚点匹配：将在 CharType 前嵌入【技能与法宝测试】配置分组", patched, True)


def _patch_demo_game_level_comp(rel: str, desc: str, text: str) -> PatchResult:
    norm = text.replace("\r\n", "\n")
    if BEGIN_MARK in norm and "_try_apply_npc_skill_test_bt" in norm:
        return PatchResult(rel, desc, "applied", "已通过工具台注入 2 行测试行为树分流")
    if "_try_apply_npc_skill_test_bt" in norm:
        return PatchResult(rel, desc, "applied_legacy", "已存在 _try_apply_npc_skill_test_bt（旧手改版本）")

    sig_re = re.compile(
        r"(?P<indent>^[ \t]*)private\s+static\s+void\s+_try_apply_demo_ai_path\s*\(\s*DemoCharModelCfg\s+(?P<p1>\w+)\s*,\s*ulong\s+(?P<p2>\w+)\s*\)",
        re.M,
    )
    m = sig_re.search(norm)
    if not m:
        return PatchResult(rel, desc, "conflict", "未找到锚点：_try_apply_demo_ai_path(DemoCharModelCfg, ulong)")
    brace_open = norm.find("{", m.end())
    if brace_open < 0:
        return PatchResult(rel, desc, "conflict", "_try_apply_demo_ai_path 缺少方法体大括号")

    ind = m.group("indent") + "    "
    p1, p2 = m.group("p1"), m.group("p2")
    ins = (
        f"\n{ind}{BEGIN_MARK}\n"
        f"{ind}if (_try_apply_npc_skill_test_bt({p1}, {p2}))\n"
        f"{ind}    return;\n"
        f"{ind}{END_MARK}"
    )
    patched = norm[: brace_open + 1] + ins + norm[brace_open + 1 :]
    return PatchResult(rel, desc, "pending", "锚点匹配：将在 _try_apply_demo_ai_path 入口注入 2 行分流", patched, True)


def _patch_demo_npc_loadout(rel: str, desc: str, text: str) -> PatchResult:
    norm = text.replace("\r\n", "\n")
    if BEGIN_MARK in norm and "_try_apply_npc_skill_test_fabao" in norm:
        return PatchResult(rel, desc, "applied", "已通过工具台注入 2 行测试法宝分流")
    if "_try_apply_npc_skill_test_fabao" in norm or "_skill_test_bt" in norm:
        return PatchResult(rel, desc, "applied_legacy", "已存在技能测试法宝分流逻辑（旧手改版本）")

    sig_re = re.compile(
        r"(?P<indent>^[ \t]*)private\s+static\s+bool\s+_try_apply_npc_fabao\s*\(\s*ulong\s+(?P<p1>\w+)\s*,\s*DemoNpcModelCfg\s+(?P<p2>\w+)\s*\)",
        re.M,
    )
    m = sig_re.search(norm)
    if not m:
        return PatchResult(rel, desc, "conflict", "未找到锚点：_try_apply_npc_fabao(ulong, DemoNpcModelCfg)")
    brace_open = norm.find("{", m.end())
    if brace_open < 0:
        return PatchResult(rel, desc, "conflict", "_try_apply_npc_fabao 缺少方法体大括号")

    ind = m.group("indent") + "    "
    p1, p2 = m.group("p1"), m.group("p2")
    ins = (
        f"\n{ind}{BEGIN_MARK}\n"
        f"{ind}if (_try_apply_npc_skill_test_fabao({p1}, {p2}, out var skill_test_fabao_handled))\n"
        f"{ind}    return skill_test_fabao_handled;\n"
        f"{ind}{END_MARK}"
    )
    patched = norm[: brace_open + 1] + ins + norm[brace_open + 1 :]
    return PatchResult(rel, desc, "pending", "锚点匹配：将在 _try_apply_npc_fabao 入口注入 2 行分流", patched, True)


_PATCHERS = {
    PATCH_TARGETS[0][0]: _patch_asmdef,
    PATCH_TARGETS[1][0]: _patch_ai_nc_api,
    PATCH_TARGETS[2][0]: _patch_demo_char_model_cfg,
    PATCH_TARGETS[3][0]: _patch_demo_npc_model_cfg,
    PATCH_TARGETS[4][0]: _patch_demo_game_level_comp,
    PATCH_TARGETS[5][0]: _patch_demo_npc_loadout,
}


# ---------------------------------------------------------------------------
# Self-Contained Perforce Client (via p4_helper)
# ---------------------------------------------------------------------------

def _decode_marshal_obj(obj: Any) -> Any:
    if isinstance(obj, bytes):
        return obj.decode("utf-8", errors="replace")
    if isinstance(obj, dict):
        return {_decode_marshal_obj(k): _decode_marshal_obj(v) for k, v in obj.items()}
    if isinstance(obj, list):
        return [_decode_marshal_obj(x) for x in obj]
    return obj


class P4Client:
    def __init__(self, cwd: str) -> None:
        self.cwd = cwd
        cfg = p4_helper.resolve_p4_config()
        self.binary = cfg["binary"]
        self.port = cfg["port"]
        self.user = cfg["user"]
        self.client = cfg["client"]
        self.password = cfg["password"]
        self.env = p4_helper.build_p4_env(
            port=self.port,
            user=self.user,
            client=self.client,
            password=self.password,
            binary=self.binary,
        )

    def _base_cmd(self, extra_global: Optional[list[str]] = None) -> list[str]:
        cmd = [self.binary]
        cmd.extend(p4_helper.global_p4_flags(self.port, self.user, self.client))
        if extra_global:
            cmd.extend(extra_global)
        return cmd

    def _exec(
        self,
        args: list[str],
        *,
        marshal_mode: bool = False,
        stdin_text: Optional[str] = None,
        xargs_paths: Optional[list[str]] = None,
        timeout: int = 60,
        _retried: bool = False,
    ) -> tuple[int, bytes, str]:
        tmp_path = ""
        try:
            extra_global: list[str] = []
            if marshal_mode:
                extra_global.append("-G")
            if xargs_paths is not None:
                fd, tmp_path = tempfile.mkstemp(prefix="xyy_st_p4_", suffix=".txt")
                with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as fh:
                    for p in xargs_paths:
                        fh.write(p + "\n")
                extra_global.extend(["-x", tmp_path])

            cmd = self._base_cmd(extra_global) + args
            proc = subprocess.run(
                cmd,
                cwd=self.cwd if self.cwd and os.path.isdir(self.cwd) else None,
                env=self.env,
                input=stdin_text.encode("utf-8") if stdin_text is not None else None,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                timeout=timeout,
                **p4_helper.subproc_kwargs(),
            )
            err_txt = proc.stderr.decode("utf-8", errors="replace").strip()
            if proc.returncode != 0 and not _retried and self.password:
                probe_txt = err_txt or (
                    "" if marshal_mode else proc.stdout.decode("utf-8", errors="replace")
                )
                if p4_helper.is_p4_auth_error(probe_txt):
                    ok_login, _ = p4_helper.try_auto_login(
                        self.binary, self.env, self.port, self.user, self.password, self.cwd
                    )
                    if ok_login:
                        return self._exec(
                            args,
                            marshal_mode=marshal_mode,
                            stdin_text=stdin_text,
                            xargs_paths=xargs_paths,
                            timeout=timeout,
                            _retried=True,
                        )
            return proc.returncode, proc.stdout, err_txt
        finally:
            if tmp_path:
                try:
                    os.unlink(tmp_path)
                except OSError:
                    pass

    def run_marshal(
        self,
        args: list[str],
        *,
        xargs_paths: Optional[list[str]] = None,
        timeout: int = 60,
    ) -> tuple[bool, list[dict[str, Any]], str]:
        try:
            rc, out_b, err = self._exec(args, marshal_mode=True, xargs_paths=xargs_paths, timeout=timeout)
        except Exception as exc:
            return False, [], str(exc)

        records: list[dict[str, Any]] = []
        errors: list[str] = []
        stream = io.BytesIO(out_b)
        while stream.tell() < len(out_b):
            try:
                raw_obj = marshal.load(stream)
            except EOFError:
                break
            except Exception as exc:
                errors.append(f"marshal decode error: {exc}")
                break
            obj = _decode_marshal_obj(raw_obj)
            if isinstance(obj, dict):
                if obj.get("code") == "error":
                    errors.append(str(obj.get("data") or "").strip())
                else:
                    records.append(obj)
        if err:
            errors.append(err)
        return (rc == 0), records, "\n".join(e for e in errors if e).strip()

    def run_text(
        self,
        args: list[str],
        *,
        stdin_text: Optional[str] = None,
        xargs_paths: Optional[list[str]] = None,
        timeout: int = 60,
    ) -> tuple[bool, str, str]:
        try:
            rc, out_b, err = self._exec(
                args, marshal_mode=False, stdin_text=stdin_text, xargs_paths=xargs_paths, timeout=timeout
            )
            return rc == 0, out_b.decode("utf-8", errors="replace").strip(), err
        except Exception as exc:
            return False, "", str(exc)

    def info(self) -> tuple[bool, dict[str, Any], str]:
        ok, recs, err = self.run_marshal(["info"], timeout=15)
        if not ok or not recs:
            return False, {}, err or "p4 info 失败"
        return True, recs[0], ""

    def find_isolated_cl(self) -> Optional[dict[str, Any]]:
        ok_inf, inf, _ = self.info()
        if not ok_inf:
            return None
        user = str(inf.get("userName") or self.user or "").strip()
        client = str(inf.get("clientName") or self.client or "").strip()
        args = ["changes", "-s", "pending", "-l", "-m", "80"]
        if user:
            args.extend(["-u", user])
        if client:
            args.extend(["-c", client])
        ok, recs, _ = self.run_marshal(args, timeout=20)
        if not ok:
            return None
        for r in recs:
            cid = str(r.get("change") or "").strip()
            desc = str(r.get("desc") or "").strip()
            if cid.isdigit() and CL_MARKER in desc:
                _, opened_recs, _ = self.run_marshal(["opened", "-c", cid], timeout=15)
                return {
                    "change": cid,
                    "description": desc,
                    "file_count": len(opened_recs),
                }
        return None

    def create_isolated_cl(self) -> tuple[bool, str, str]:
        ok, raw_spec, err = self.run_text(["change", "-o"])
        if not ok:
            return False, "", err or "读取 CL 模板失败"
        out_lines: list[str] = []
        skip_section = ""
        desc_written = False
        for line in raw_spec.splitlines():
            if line.startswith("Description:"):
                out_lines.append("Description:")
                for dline in CL_DESC.splitlines():
                    out_lines.append(f"\t{dline}")
                out_lines.append("")
                skip_section = "desc"
                desc_written = True
                continue
            if line.startswith("Files:"):
                skip_section = "files"
                continue
            if skip_section:
                if line.startswith("\t") or line.strip() == "":
                    continue
                skip_section = ""
            out_lines.append(line)
        if not desc_written:
            out_lines.append("Description:")
            for dline in CL_DESC.splitlines():
                out_lines.append(f"\t{dline}")
        spec_text = "\n".join(out_lines) + "\n"
        ok_in, out_txt, err_in = self.run_text(["change", "-i"], stdin_text=spec_text)
        if not ok_in:
            return False, "", err_in or out_txt or "创建隔离 CL 失败"
        m = re.search(r"Change\s+(\d+)\s+created", out_txt)
        if not m:
            return False, "", f"无法解析新建 CL 号：{out_txt}"
        return True, m.group(1), ""

    def ensure_isolated_cl(self) -> tuple[bool, str, str]:
        existing = self.find_isolated_cl()
        if existing:
            return True, str(existing["change"]), ""
        return self.create_isolated_cl()

    def fstat_map(self, abs_paths: list[str]) -> dict[str, dict[str, Any]]:
        out: dict[str, dict[str, Any]] = {}
        if not abs_paths:
            return out
        _, recs, _ = self.run_marshal(["fstat"], xargs_paths=abs_paths, timeout=30)
        for r in recs:
            cf = str(r.get("clientFile") or "")
            if cf:
                out[os.path.normcase(os.path.normpath(cf))] = r
        return out

    def edit_files(self, cl: str, abs_paths: list[str]) -> tuple[bool, str]:
        if not abs_paths:
            return True, ""
        ok, out, err = self.run_text(["edit", "-c", cl], xargs_paths=abs_paths, timeout=30)
        return ok, (err or out)

    def add_files(self, cl: str, abs_paths: list[str]) -> tuple[bool, str]:
        if not abs_paths:
            return True, ""
        ok, out, err = self.run_text(["add", "-f", "-c", cl], xargs_paths=abs_paths, timeout=30)
        return ok, (err or out)

    def reopen_files(self, cl: str, abs_paths: list[str]) -> tuple[bool, str]:
        if not abs_paths:
            return True, ""
        ok, out, err = self.run_text(["reopen", "-c", cl], xargs_paths=abs_paths, timeout=30)
        return ok, (err or out)

    def sync_files(self, abs_paths: list[str]) -> tuple[bool, str]:
        if not abs_paths:
            return True, ""
        ok, out, err = self.run_text(["sync"], xargs_paths=abs_paths, timeout=60)
        return ok, (err or out)

    def backup_and_revert(self, cl: str, abs_paths: list[str]) -> tuple[bool, str, str]:
        if not abs_paths:
            return True, "", ""
        backup_root = (
            Path(p4_helper.get_local_data_dir())
            / "skill_test_backups"
            / f"revert_{cl or 'local'}_{datetime.now().strftime('%Y%m%d_%H%M%S')}"
        )
        backed = 0
        for p_str in abs_paths:
            fp = Path(p_str)
            if fp.is_file():
                backup_root.mkdir(parents=True, exist_ok=True)
                shutil.copy2(fp, backup_root / fp.name)
                backed += 1
        args = ["revert"]
        if cl and cl != "default":
            args.extend(["-c", cl])
        ok, out, err = self.run_text(args, xargs_paths=abs_paths, timeout=45)
        return ok, (str(backup_root) if backed else ""), (err or out)

    def delete_if_empty(self, cl: str) -> tuple[bool, str]:
        if not cl or cl == "default":
            return False, ""
        _, opened_recs, _ = self.run_marshal(["opened", "-c", cl], timeout=15)
        if opened_recs:
            return False, ""
        ok, out, err = self.run_text(["change", "-d", cl], timeout=20)
        return ok, (err or out)


# ---------------------------------------------------------------------------
# Unity MCP HTTP JSON-RPC Probe & Auto-Compile Verification
# ---------------------------------------------------------------------------

def _mcp_http_url(http_port: int = DEFAULT_MCP_HTTP_PORT) -> str:
    return f"http://127.0.0.1:{http_port}/mcp"


def _mcp_call(tool_name: str, arguments: dict[str, Any], timeout: float = 60.0) -> tuple[bool, Any, str]:
    url = _mcp_http_url()
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    headers = {"Content-Type": "application/json", "Accept": "application/json, text/event-stream"}

    def post(payload: dict[str, Any], sid: Optional[str] = None) -> tuple[Optional[str], dict[str, Any]]:
        hdrs = dict(headers)
        if sid:
            hdrs["Mcp-Session-Id"] = sid
        req = urllib.request.Request(
            url, data=json.dumps(payload).encode("utf-8"), headers=hdrs, method="POST"
        )
        with opener.open(req, timeout=timeout) as resp:
            new_sid = resp.headers.get("Mcp-Session-Id") or sid
            raw = resp.read().decode("utf-8", errors="replace").strip()
            if raw.startswith(("event:", "data:")):
                for ln in raw.splitlines():
                    if ln.startswith("data:"):
                        cand = ln[5:].strip()
                        if cand.startswith("{"):
                            raw = cand
                            break
            return new_sid, json.loads(raw)

    try:
        sid, _ = post(
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": {"name": "xyy-win-helper", "version": "0.2.1"},
                },
            }
        )
        _, resp = post(
            {
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {"name": tool_name, "arguments": arguments},
            },
            sid=sid,
        )
        if "error" in resp:
            return False, None, str(resp["error"])
        res_obj = resp.get("result") or {}
        if res_obj.get("isError"):
            content = res_obj.get("content") or []
            msg = str(content[0].get("text") or "") if content else "MCP 工具报错"
            return False, None, msg
        content = res_obj.get("content") or []
        txt = str(content[0].get("text") or "") if content else ""
        try:
            outer = json.loads(txt)
            if (
                isinstance(outer, dict)
                and isinstance(outer.get("content"), str)
                and outer["content"].strip().startswith("{")
            ):
                return True, json.loads(outer["content"]), ""
            return True, outer, ""
        except Exception:
            return True, txt, ""
    except Exception as exc:
        return False, None, str(exc)


def _probe_unity_mcp() -> dict[str, Any]:
    ok, data, _ = _mcp_call("editor_state", {}, timeout=2.5)
    if not ok:
        return {"editor_connected": False, "server_running": False, "is_compiling": False}
    d = data.get("data") if isinstance(data, dict) and isinstance(data.get("data"), dict) else (data if isinstance(data, dict) else {})
    return {
        "editor_connected": True,
        "server_running": True,
        "is_compiling": bool(d.get("is_compiling")),
    }


def _compile_and_verify_unity(emitter: EventEmitter) -> dict[str, Any]:
    probe = _probe_unity_mcp()
    if not probe.get("editor_connected"):
        emitter.log("INFO", "Unity MCP 未连接，跳过自动编译验收（切回 Unity Editor 即可自动编译）")
        return {"ran": False, "ok": True, "errors": [], "message": "Unity MCP 未连接，跳过自动编译"}

    emitter.log("INFO", "触发 Unity refresh_unity 编译验收…")
    ok, _, err = _mcp_call("refresh_unity", {"compile": "request", "wait_for_ready": True}, timeout=90.0)
    if not ok:
        emitter.log("ERROR", f"refresh_unity 调用失败：{err}")
        return {"ran": True, "ok": False, "errors": [err], "message": f"触发编译失败：{err}"}

    deadline = time.time() + 90.0
    time.sleep(2.5)
    while time.time() < deadline:
        st_ok, st_data, _ = _mcp_call("editor_state", {}, timeout=10.0)
        if st_ok and isinstance(st_data, dict):
            d = st_data.get("data") if isinstance(st_data.get("data"), dict) else st_data
            if not d.get("is_compiling") and d.get("ready_for_tools", True):
                break
        time.sleep(2.0)

    c_ok, c_data, c_err = _mcp_call("read_console", {"types": ["error"], "count": 20}, timeout=20.0)
    if not c_ok:
        emitter.log("ERROR", f"读取控制台失败：{c_err}")
        return {"ran": True, "ok": False, "errors": [c_err], "message": f"读取控制台失败：{c_err}"}

    items: list[dict[str, Any]] = []
    if isinstance(c_data, dict):
        d = c_data.get("data") if isinstance(c_data.get("data"), dict) else c_data
        raw_items = d.get("items") or []
        if isinstance(raw_items, list):
            items = [it for it in raw_items if isinstance(it, dict)]

    err_msgs = [
        str(it.get("message") or "")
        for it in items
        if "HEU_Platform.cs" not in str(it.get("message") or "")
    ]
    if err_msgs:
        emitter.log("ERROR", f"Unity 编译发现 {len(err_msgs)} 条错误：")
        for em in err_msgs[:6]:
            emitter.log("ERROR", f"  [Error] {em}")
        return {"ran": True, "ok": False, "errors": err_msgs, "message": f"Unity 控制台有 {len(err_msgs)} 条报错"}

    emitter.log("OK", "✓ Unity 编译验收通过（0 Error）")
    return {"ran": True, "ok": True, "errors": [], "message": "Unity 编译验收通过（0 Error）"}


# ---------------------------------------------------------------------------
# Commands: status / dry-run / apply / uninstall / sync-bt
# ---------------------------------------------------------------------------

def cmd_status(workspace: str = "", unity_project: str = "", include_p4: bool = True) -> dict[str, Any]:
    u_root = resolve_unity_root(workspace, unity_project)
    tpl_ok = TEMPLATE_ROOT.is_dir() and all((TEMPLATE_ROOT / rel).is_file() for rel, _, _ in TEMPLATE_FILES)

    if not u_root or not u_root.exists():
        return {
            "ok": False,
            "error": "未找到 Unity 工程目录，请先在「设置」中配置 Unity 工程路径 (client\\unity)",
            "unity_root": str(u_root or ""),
            "template_root": str(TEMPLATE_ROOT),
            "template_ready": tpl_ok,
            "overall": "error",
            "stale_count": 0,
            "conflict_count": 0,
            "other_cl_files": [],
            "patches": [],
            "templates": [],
            "isolated_cl": None,
            "mcp": {"editor_connected": False, "server_running": False, "is_compiling": False},
            "bt_modified_in_project": False,
        }

    p4 = P4Client(str(u_root)) if include_p4 else None
    patch_abs = [str(u_root / rel) for rel, _ in PATCH_TARGETS]
    tpl_abs = [str(u_root / rel) for rel, _, _ in TEMPLATE_FILES]
    fmap = p4.fstat_map(patch_abs + tpl_abs) if p4 else {}
    iso_cl = p4.find_isolated_cl() if p4 else None
    iso_cid = str(iso_cl["change"]) if iso_cl else ""

    patch_rows: list[dict[str, Any]] = []
    stale_count = 0
    conflict_count = 0
    other_cl_files: list[str] = []

    for rel, desc in PATCH_TARGETS:
        fp = u_root / rel
        key = os.path.normcase(os.path.normpath(str(fp)))
        fs = fmap.get(key) or {}
        have_rev = str(fs.get("haveRev") or "")
        head_rev = str(fs.get("headRev") or "")
        opened_action = str(fs.get("action") or "")
        opened_change = str(fs.get("change") or "")
        stale = bool(
            have_rev and head_rev and have_rev.isdigit() and head_rev.isdigit() and int(have_rev) < int(head_rev)
        )
        if stale:
            stale_count += 1
        in_other = bool(opened_action and opened_change and opened_change != iso_cid)
        if in_other:
            other_cl_files.append(f"{Path(rel).name} (CL {opened_change})")

        if not fp.is_file():
            pr = PatchResult(rel, desc, "missing", "工程中未找到该文件")
            conflict_count += 1
        else:
            text, _, _ = _read_text_preserve(fp)
            pr = _PATCHERS[rel](rel, desc, text)
            if pr.status == "conflict":
                conflict_count += 1

        patch_rows.append(
            {
                "rel": rel,
                "name": Path(rel).name,
                "path": str(fp),
                "desc": desc,
                "status": pr.status,
                "detail": pr.detail,
                "have_rev": have_rev,
                "head_rev": head_rev,
                "stale": stale,
                "p4_action": opened_action,
                "p4_change": opened_change,
                "in_other_cl": in_other,
            }
        )

    tpl_rows: list[dict[str, Any]] = []
    for rel, label, is_bt in TEMPLATE_FILES:
        src = TEMPLATE_ROOT / rel
        dst = u_root / rel
        src_hash = _sha256_bytes(src)
        dst_hash = _sha256_bytes(dst)
        if not src.is_file():
            st = "template_missing"
        elif not dst.is_file():
            st = "missing"
        elif src_hash == dst_hash:
            st = "synced"
        else:
            st = "modified"
        key = os.path.normcase(os.path.normpath(str(dst)))
        fs = fmap.get(key) or {}
        sz = dst.stat().st_size if dst.is_file() else (src.stat().st_size if src.is_file() else 0)
        tpl_rows.append(
            {
                "rel": rel,
                "name": Path(rel).name,
                "label": label,
                "is_bt": is_bt,
                "path": str(dst),
                "status": st,
                "size": sz,
                "size_text": _human_size(sz),
                "p4_action": str(fs.get("action") or ""),
                "p4_change": str(fs.get("change") or ""),
            }
        )

    applied_statuses = {"applied", "applied_upstream", "applied_legacy"}
    all_patches_applied = all(r["status"] in applied_statuses for r in patch_rows)
    any_patch_applied = any(r["status"] in applied_statuses for r in patch_rows)
    any_legacy = any(r["status"] == "applied_legacy" for r in patch_rows)
    all_tpl_present = all(r["status"] in ("synced", "modified") for r in tpl_rows)
    any_tpl_present = any(r["status"] in ("synced", "modified") for r in tpl_rows)

    if conflict_count > 0:
        overall = "conflict"
    elif all_patches_applied and all_tpl_present and not any_legacy:
        overall = "installed"
    elif all_patches_applied and any_legacy:
        overall = "legacy"
    elif any_patch_applied or any_tpl_present:
        overall = "partial"
    else:
        overall = "not_installed"

    return {
        "ok": True,
        "error": "",
        "unity_root": str(u_root),
        "template_root": str(TEMPLATE_ROOT),
        "template_ready": tpl_ok,
        "overall": overall,
        "stale_count": stale_count,
        "conflict_count": conflict_count,
        "other_cl_files": other_cl_files,
        "patches": patch_rows,
        "templates": tpl_rows,
        "isolated_cl": iso_cl,
        "mcp": _probe_unity_mcp(),
        "bt_modified_in_project": any(r["is_bt"] and r["status"] == "modified" for r in tpl_rows),
    }


def cmd_dry_run(workspace: str = "", unity_project: str = "") -> dict[str, Any]:
    st = cmd_status(workspace, unity_project, include_p4=True)
    if not st.get("ok"):
        return {
            "ok": False,
            "can_apply": False,
            "message": st.get("error") or "预检失败",
            "status": st,
        }
    conflicts = [r for r in st["patches"] if r["status"] in ("conflict", "missing")]
    can_apply = len(conflicts) == 0 and bool(st["template_ready"])
    msg = (
        "全部 6 个受控文件锚点预检通过，可安全接入"
        if can_apply
        else ("模板包文件不完整" if not st["template_ready"] else f"存在 {len(conflicts)} 个锚点失配/缺失，已阻止写入")
    )
    return {
        "ok": can_apply,
        "can_apply": can_apply,
        "message": msg,
        "status": st,
    }


def cmd_apply(
    workspace: str = "",
    unity_project: str = "",
    sync_first: bool = False,
    compile_after: bool = True,
    overwrite_bt: bool = False,
    emitter: Optional[EventEmitter] = None,
) -> dict[str, Any]:
    em = emitter or EventEmitter(stream=False)

    def fail(msg: str) -> dict[str, Any]:
        em.log("ERROR", msg)
        res = {"success": False, "ok": False, "message": msg, "error": msg}
        em.emit("result", **res)
        return res

    u_root = resolve_unity_root(workspace, unity_project)
    if not u_root or not u_root.exists():
        return fail("未配置有效的 Unity 工程目录，请先在「设置」中配置")
    if not TEMPLATE_ROOT.is_dir():
        return fail(f"缺少模板目录：{TEMPLATE_ROOT}")
    missing_tpls = [rel for rel, _, _ in TEMPLATE_FILES if not (TEMPLATE_ROOT / rel).is_file()]
    if missing_tpls:
        return fail(f"模板包缺少文件：{', '.join(missing_tpls)}")

    em.progress(0.05, "检测 P4 连接与隔离 CL…", "开始接入单机技能/法宝测试行为树")
    p4 = P4Client(str(u_root))
    ok_inf, _, err_inf = p4.info()
    if not ok_inf:
        return fail(f"Perforce 未连接：{err_inf or '请先在设置中配置或登录 P4'}")

    pre = cmd_status(workspace, unity_project, include_p4=True)
    if not pre.get("ok"):
        return fail(pre.get("error") or "状态扫描失败")

    if pre.get("other_cl_files"):
        return fail(
            "以下目标文件当前被其他非隔离 CL 检出，为防污染你的业务 CL，已拒绝直接改写："
            + "、".join(pre["other_cl_files"])
            + "。请先处理对应 CL 后再一键接入。"
        )

    iso_cl = pre.get("isolated_cl")
    iso_cid = str(iso_cl["change"]) if iso_cl else ""

    patch_abs = [str(u_root / rel) for rel, _ in PATCH_TARGETS]
    if sync_first:
        em.progress(0.15, "同步 6 个受控文件到 P4 最新基线…", "启用了接入前同步：先对齐受控文件最新基线")
        if iso_cid:
            opened_in_iso = [r["path"] for r in pre["patches"] if r["p4_action"] and r["p4_change"] == iso_cid]
            if opened_in_iso:
                ok_rev, bdir, rev_err = p4.backup_and_revert(iso_cid, opened_in_iso)
                if not ok_rev:
                    return fail(f"同步前撤销旧补丁失败：{rev_err}")
                if bdir:
                    em.progress(0.20, "已备份旧补丁并撤销", f"旧改动已备份至：{bdir}")
        ok_sync, sync_msg = p4.sync_files(patch_abs)
        if not ok_sync:
            return fail(f"p4 sync 受控文件失败：{sync_msg}")
        em.progress(0.28, "P4 基线同步完成", sync_msg or "受控文件已是最新 #head")

    em.progress(0.35, "执行 6 个受控文件全量锚点预检…")
    planned: list[tuple[Path, PatchResult, bool, str]] = []
    conflicts: list[str] = []
    for rel, desc in PATCH_TARGETS:
        fp = u_root / rel
        if not fp.is_file():
            conflicts.append(f"{rel}：文件不存在")
            continue
        text, has_bom, nl = _read_text_preserve(fp)
        pr = _PATCHERS[rel](rel, desc, text)
        if pr.status == "conflict":
            conflicts.append(f"{rel}：{pr.detail}")
        elif pr.status == "applied_legacy":
            conflicts.append(f"{rel}：{pr.detail}（请先还原旧手改版本后再通过工具台接入）")
        planned.append((fp, pr, has_bom, nl))

    if conflicts:
        return fail("锚点预检失败，已中止且未改动任何工程文件：\n" + "\n".join("• " + c for c in conflicts))

    em.progress(0.45, "准备专属隔离 Pending CL…")
    ok_cl, cid, cl_err = p4.ensure_isolated_cl()
    if not ok_cl:
        return fail(cl_err)
    em.progress(0.50, f"已定位隔离 CL {cid}", f"使用专属隔离 CL {cid}（{CL_MARKER}）")

    need_edit = [(fp, pr, has_bom, nl) for fp, pr, has_bom, nl in planned if pr.changed and pr.new_text is not None]
    if need_edit:
        em.progress(0.58, f"p4 edit 检出 {len(need_edit)} 个受控文件…")
        ok_ed, ed_msg = p4.edit_files(cid, [str(fp) for fp, _, _, _ in need_edit])
        if not ok_ed:
            return fail(f"p4 edit 失败：{ed_msg}")
        for fp, pr, has_bom, nl in need_edit:
            _write_text_preserve(fp, pr.new_text or "", has_bom, nl)
            em.progress(0.65, f"写入补丁：{fp.name}", f"✓ 已接入补丁：{pr.rel}（{pr.detail}）")
    else:
        em.progress(0.65, "受控文件补丁已全部就绪", "6 个受控文件均已处于已接入状态")

    em.progress(0.72, "释放行为树资产与独立扩展脚本…")
    to_add: list[str] = []
    skipped_bt: list[str] = []
    for rel, _, is_bt in TEMPLATE_FILES:
        src = TEMPLATE_ROOT / rel
        dst = u_root / rel
        if is_bt and dst.is_file() and not overwrite_bt:
            if _sha256_bytes(src) != _sha256_bytes(dst):
                skipped_bt.append(rel)
                em.progress(0.76, f"保留本地修改：{dst.name}", f"保留工程内已有 {rel}（未覆盖本地修改）")
            else:
                em.progress(0.76, f"已同步：{dst.name}")
        else:
            dst.parent.mkdir(parents=True, exist_ok=True)
            try:
                if dst.exists():
                    os.chmod(dst, 0o666)
            except OSError:
                pass
            shutil.copy2(src, dst)
            em.progress(0.76, f"释放模板：{dst.name}", f"✓ 已释放：{rel}")
        to_add.append(str(dst))

    fmap_after = p4.fstat_map(to_add)
    add_list: list[str] = []
    edit_tpl_list: list[str] = []
    for p_str in to_add:
        key = os.path.normcase(os.path.normpath(p_str))
        fs = fmap_after.get(key) or {}
        if fs.get("action"):
            if str(fs.get("change") or "") != cid:
                p4.reopen_files(cid, [p_str])
            continue
        if fs.get("headRev") and fs.get("headAction") != "delete":
            edit_tpl_list.append(p_str)
        else:
            add_list.append(p_str)

    if add_list:
        ok_add, add_msg = p4.add_files(cid, add_list)
        if not ok_add:
            em.log("WARN", f"⚠ p4 add 提示：{add_msg}")
    if edit_tpl_list:
        p4.edit_files(cid, edit_tpl_list)

    compile_res: dict[str, Any] = {"ran": False, "ok": True, "errors": [], "message": "未启用自动编译"}
    if compile_after:
        em.progress(0.88, "触发 Unity 编译验收…")
        compile_res = _compile_and_verify_unity(em)

    ok_all = bool(compile_res.get("ok", True))
    summary = f"已接入到隔离 CL {cid}" + (f"（{compile_res['message']}）" if compile_res.get("ran") else "")
    em.progress(1.0, "接入完成" if ok_all else "接入完成但编译有报错", summary)
    res = {
        "success": ok_all,
        "ok": ok_all,
        "change": cid,
        "patched_count": len(need_edit),
        "skipped_bt": skipped_bt,
        "compile": compile_res,
        "message": summary,
        "error": "" if ok_all else compile_res.get("message", ""),
    }
    em.emit("result", **res)
    return res


def cmd_uninstall(
    workspace: str = "",
    unity_project: str = "",
    keep_bt: bool = True,
    delete_empty_cl: bool = True,
    compile_after: bool = True,
    emitter: Optional[EventEmitter] = None,
) -> dict[str, Any]:
    em = emitter or EventEmitter(stream=False)

    def fail(msg: str) -> dict[str, Any]:
        em.log("ERROR", msg)
        res = {"success": False, "ok": False, "message": msg, "error": msg}
        em.emit("result", **res)
        return res

    u_root = resolve_unity_root(workspace, unity_project)
    if not u_root or not u_root.exists():
        return fail("未配置有效的 Unity 工程目录")

    em.progress(0.10, "检查隔离 CL 与本地状态…", "开始一键还原技能/法宝测试行为树改动")
    p4 = P4Client(str(u_root))
    iso_cl = p4.find_isolated_cl()
    iso_cid = str(iso_cl["change"]) if iso_cl else ""

    patch_abs = [str(u_root / rel) for rel, _ in PATCH_TARGETS]
    tpl_abs = [str(u_root / rel) for rel, _, _ in TEMPLATE_FILES]
    fmap = p4.fstat_map(patch_abs + tpl_abs)

    revert_targets: list[str] = []
    for p_str in patch_abs + tpl_abs:
        key = os.path.normcase(os.path.normpath(p_str))
        fs = fmap.get(key) or {}
        if fs.get("action") and (not iso_cid or str(fs.get("change") or "") == iso_cid):
            revert_targets.append(p_str)

    backup_dir = ""
    if revert_targets:
        em.progress(0.35, f"备份并 p4 revert {len(revert_targets)} 个文件…")
        ok_rev, backup_dir, rev_err = p4.backup_and_revert(iso_cid, revert_targets)
        if not ok_rev:
            return fail(f"p4 revert 失败：{rev_err}")
        if backup_dir:
            em.progress(0.50, "已完成备份并 revert", f"已备份至：{backup_dir}")
    else:
        em.progress(0.45, "未发现隔离 CL 中的检出文件")

    em.progress(0.65, "清理本地新增测试脚本与预设资产…")
    removed_files: list[str] = []
    for rel, _, is_bt in TEMPLATE_FILES:
        if is_bt and keep_bt:
            continue
        fp = u_root / rel
        if fp.is_file():
            try:
                os.chmod(fp, 0o666)
                fp.unlink()
                removed_files.append(rel)
                em.progress(0.70, f"已清理：{fp.name}", f"✓ 已移除本地新增文件：{rel}")
            except OSError as exc:
                em.log("WARN", f"⚠ 无法删除 {rel}：{exc}")

    sm_dir = u_root / "Assets/design/public_editor/single_mode"
    if sm_dir.is_dir() and not any(sm_dir.iterdir()):
        try:
            sm_dir.rmdir()
        except OSError:
            pass

    deleted_cl = ""
    if iso_cid and delete_empty_cl:
        ok_del, _ = p4.delete_if_empty(iso_cid)
        if ok_del:
            deleted_cl = iso_cid
            em.progress(0.82, f"已删除空隔离 CL {iso_cid}", f"✓ 已删除空隔离 CL {iso_cid}")

    compile_res: dict[str, Any] = {"ran": False, "ok": True, "errors": [], "message": "未启用自动编译"}
    if compile_after:
        em.progress(0.88, "触发 Unity 刷新编译确认干净还原…")
        compile_res = _compile_and_verify_unity(em)

    ok_all = bool(compile_res.get("ok", True))
    msg = (
        f"已还原受控代码并清理 {len(removed_files)} 个本地新增文件"
        + (f"，已删除空 CL {deleted_cl}" if deleted_cl else "")
        + ("（已保留 bt_skill_test.asset）" if keep_bt else "（含 bt_skill_test.asset）")
    )
    em.progress(1.0, "还原完成", msg)
    res = {
        "success": ok_all,
        "ok": ok_all,
        "backup_dir": backup_dir,
        "removed_files": removed_files,
        "deleted_cl": deleted_cl,
        "compile": compile_res,
        "message": msg,
        "error": "" if ok_all else compile_res.get("message", ""),
    }
    em.emit("result", **res)
    return res


def cmd_sync_bt(workspace: str = "", unity_project: str = "") -> dict[str, Any]:
    u_root = resolve_unity_root(workspace, unity_project)
    if not u_root or not u_root.exists():
        return {"ok": False, "error": "未配置有效的 Unity 工程目录"}
    src_bt = u_root / BT_ASSET_REL
    src_meta = u_root / BT_META_REL
    if not src_bt.is_file():
        return {"ok": False, "error": f"工程中不存在行为树文件：{src_bt}"}

    dst_bt = TEMPLATE_ROOT / BT_ASSET_REL
    dst_meta = TEMPLATE_ROOT / BT_META_REL

    backup_dir = (
        Path(p4_helper.get_local_data_dir())
        / "skill_test_backups"
        / f"tpl_{datetime.now().strftime('%Y%m%d_%H%M%S')}"
    )
    if dst_bt.is_file():
        backup_dir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(dst_bt, backup_dir / dst_bt.name)
        if dst_meta.is_file():
            shutil.copy2(dst_meta, backup_dir / dst_meta.name)

    dst_bt.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src_bt, dst_bt)
    if src_meta.is_file():
        shutil.copy2(src_meta, dst_meta)

    return {
        "ok": True,
        "message": "已将工程内最新 bt_skill_test.asset 同步保存到工具台模板库",
        "backup_dir": str(backup_dir) if backup_dir.exists() else "",
        "status": cmd_status(workspace, unity_project, include_p4=False),
    }


def main(argv: Optional[list[str]] = None) -> int:
    parser = argparse.ArgumentParser(description="XYY_Win_Helper Skill/Fabao Test BT Backend")
    parser.add_argument("--workspace", default="", help="Workspace root directory")
    parser.add_argument("--unity-project", default="", help="Unity project directory (client/unity)")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_st = sub.add_parser("status")
    p_st.add_argument("--no-p4", action="store_true")
    p_st.add_argument("--json", action="store_true")

    p_dr = sub.add_parser("dry-run")
    p_dr.add_argument("--json", action="store_true")

    p_ap = sub.add_parser("apply")
    p_ap.add_argument("--sync-first", action="store_true")
    p_ap.add_argument("--no-compile", action="store_true")
    p_ap.add_argument("--overwrite-bt", action="store_true")
    p_ap.add_argument("--stream", action="store_true")
    p_ap.add_argument("--json", action="store_true")

    p_un = sub.add_parser("uninstall")
    p_un.add_argument("--no-keep-bt", action="store_true")
    p_un.add_argument("--no-delete-cl", action="store_true")
    p_un.add_argument("--no-compile", action="store_true")
    p_un.add_argument("--stream", action="store_true")
    p_un.add_argument("--json", action="store_true")

    p_sb = sub.add_parser("sync-bt")
    p_sb.add_argument("--json", action="store_true")

    args = parser.parse_args(argv)
    ws = args.workspace
    up = args.unity_project

    if args.cmd == "status":
        res = cmd_status(ws, up, include_p4=not args.no_p4)
        sys.stdout.write(json.dumps(res, ensure_ascii=False) + "\n")
        return 0
    if args.cmd == "dry-run":
        res = cmd_dry_run(ws, up)
        sys.stdout.write(json.dumps(res, ensure_ascii=False) + "\n")
        return 0
    if args.cmd == "apply":
        em = EventEmitter(stream=args.stream)
        res = cmd_apply(
            ws,
            up,
            sync_first=args.sync_first,
            compile_after=not args.no_compile,
            overwrite_bt=args.overwrite_bt,
            emitter=em,
        )
        if not args.stream:
            sys.stdout.write(json.dumps(res, ensure_ascii=False) + "\n")
        return 0 if res.get("ok") else 1
    if args.cmd == "uninstall":
        em = EventEmitter(stream=args.stream)
        res = cmd_uninstall(
            ws,
            up,
            keep_bt=not args.no_keep_bt,
            delete_empty_cl=not args.no_delete_cl,
            compile_after=not args.no_compile,
            emitter=em,
        )
        if not args.stream:
            sys.stdout.write(json.dumps(res, ensure_ascii=False) + "\n")
        return 0 if res.get("ok") else 1
    if args.cmd == "sync-bt":
        res = cmd_sync_bt(ws, up)
        sys.stdout.write(json.dumps(res, ensure_ascii=False) + "\n")
        return 0 if res.get("ok") else 1
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
