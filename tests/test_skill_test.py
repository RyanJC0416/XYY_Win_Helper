"""Unit tests for resources/skill_test/xyy_skill_test.py semantic patch engine."""
from __future__ import annotations

import json
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "resources" / "skill_test"))

import xyy_skill_test as skill_test  # noqa: E402

FAILS: list[str] = []


def check(name: str, cond: bool, detail: str = "") -> None:
    if cond:
        print(f"  [OK] {name}")
    else:
        print(f"  [FAIL] {name} :: {detail}")
        FAILS.append(f"{name}: {detail}")


def main() -> int:
    print("== 1. Template bundle completeness ==")
    for rel, _, _ in skill_test.TEMPLATE_FILES:
        p = skill_test.TEMPLATE_ROOT / rel
        check(f"template exists: {Path(rel).name}", p.is_file(), str(p))

    print("== 2. asmdef JSON structured patch ==")
    sample_asmdef = json.dumps(
        {
            "name": "Summer.OfflineModeSystem.Runtime",
            "references": ["Summer.Utils", "Summer.Battle.Runtime", "Summer.Gongfa"],
        },
        indent=4,
    )
    r1 = skill_test._patch_asmdef("a.asmdef", "", sample_asmdef)
    check("asmdef pending", r1.status == "pending" and r1.changed, r1.detail)
    parsed = json.loads(r1.new_text or "{}")
    check(
        "asmdef contains both refs",
        "Summer.Battle.Spell.Runtime" in parsed["references"] and "Variant.Runtime" in parsed["references"],
    )
    r2 = skill_test._patch_asmdef("a.asmdef", "", r1.new_text or "")
    check("asmdef idempotent", r2.status == "applied" and not r2.changed, r2.status)

    print("== 3. AiNcApi dynamic overload derivation ==")
    sample_ai = """namespace Summer
{
    public partial class AiNcApi
    {
        public void RestartByUnit(ulong unit_rid, BehaviourTree behaviour_tree)
        {
            if (unit_rid == 0) return;
            StopByUnit(unit_rid);
            AiNcUnitLoadMgr.AddUnitStart(unit_rid, behaviour_tree, behaviour_tree.ShardBlackboardName, null);
        }
    }
}
"""
    ra1 = skill_test._patch_ai_nc_api("AiNcApi.cs", "", sample_ai)
    check("AiNcApi anchor match", ra1.status == "pending" and ra1.changed, ra1.detail)
    check("preserves upstream guard", "if (unit_rid == 0) return;" in (ra1.new_text or ""))
    check(
        "derives 3-arg overload",
        "RestartByUnit(unit_rid, behaviour_tree, null);" in (ra1.new_text or "")
        and "AddUnitStart(unit_rid, behaviour_tree, behaviour_tree.ShardBlackboardName, null, on_started);"
        in (ra1.new_text or ""),
    )
    ra2 = skill_test._patch_ai_nc_api("AiNcApi.cs", "", ra1.new_text or "")
    check("AiNcApi idempotent", ra2.status == "applied" and not ra2.changed, ra2.status)

    upstream_ai = """public void RestartByUnit(ulong uid, BehaviourTree bt, Action<ulong, IBlackboard> on_started) {}"""
    ra3 = skill_test._patch_ai_nc_api("AiNcApi.cs", "", upstream_ai)
    check("skips when upstream already has overload", ra3.status in ("applied_legacy", "applied_upstream") and not ra3.changed, ra3.status)

    broken_ai = """public class AiNcApi { public void ResetTree() {} }"""
    ra4 = skill_test._patch_ai_nc_api("AiNcApi.cs", "", broken_ai)
    check("reports conflict when anchor missing", ra4.status == "conflict" and not ra4.changed, ra4.status)

    print("== 4. DemoCharModelCfg / DemoNpcModelCfg / DemoGameLevelComp / NpcLoadout ==")
    sample_char = """namespace Summer {
    public abstract class DemoCharModelCfg {
        public string _ai_path;
        public MockFabaoEquipCfg _fabao_slots = new();
        public abstract E_CHAR_TYPE CharType { get; }
    }
}"""
    rc1 = skill_test._patch_demo_char_model_cfg("DemoCharModelCfg.cs", "", sample_char)
    check("DemoCharModelCfg 3 anchors", rc1.status == "pending" and rc1.changed, rc1.detail)
    rc2 = skill_test._patch_demo_char_model_cfg("DemoCharModelCfg.cs", "", rc1.new_text or "")
    check("DemoCharModelCfg idempotent", rc2.status == "applied" and not rc2.changed, rc2.status)

    sample_npc = """namespace Summer {
    public sealed class DemoNpcModelCfg : DemoCharModelCfg {
        public MockNpcGongfaCfg _npc_gongfa = new();
        public override E_CHAR_TYPE CharType => _char_type;
    }
}"""
    rn1 = skill_test._patch_demo_npc_model_cfg("DemoNpcModelCfg.cs", "", sample_npc)
    check("DemoNpcModelCfg embed", rn1.status == "pending" and "_skill_test_bt" in (rn1.new_text or ""), rn1.detail)
    rn2 = skill_test._patch_demo_npc_model_cfg("DemoNpcModelCfg.cs", "", rn1.new_text or "")
    check("DemoNpcModelCfg idempotent", rn2.status == "applied" and not rn2.changed, rn2.status)

    sample_lvl = """namespace Summer {
    public partial class DemoGameLevelComp {
        private static void _try_apply_demo_ai_path(DemoCharModelCfg cfg, ulong net_id)
        {
            if (string.IsNullOrEmpty(cfg._ai_path)) return;
        }
    }
}"""
    rl1 = skill_test._patch_demo_game_level_comp("DemoGameLevelComp.cs", "", sample_lvl)
    check("DemoGameLevelComp 2-line branch", rl1.status == "pending" and "_try_apply_npc_skill_test_bt(cfg, net_id)" in (rl1.new_text or ""), rl1.detail)
    rl2 = skill_test._patch_demo_game_level_comp("DemoGameLevelComp.cs", "", rl1.new_text or "")
    check("DemoGameLevelComp idempotent", rl2.status == "applied" and not rl2.changed, rl2.status)

    sample_loadout = """namespace Summer {
    public partial class DemoGameLevelComp {
        private static bool _try_apply_npc_fabao(ulong rid, DemoNpcModelCfg cfg)
        {
            return false;
        }
    }
}"""
    rlo1 = skill_test._patch_demo_npc_loadout("DemoGameLevelComp.NpcLoadout.cs", "", sample_loadout)
    check("DemoGameLevelComp.NpcLoadout 2-line branch", rlo1.status == "pending" and "_try_apply_npc_skill_test_fabao(rid, cfg, out var skill_test_fabao_handled)" in (rlo1.new_text or ""), rlo1.detail)
    rlo2 = skill_test._patch_demo_npc_loadout("DemoGameLevelComp.NpcLoadout.cs", "", rlo1.new_text or "")
    check("DemoGameLevelComp.NpcLoadout idempotent", rlo2.status == "applied" and not rlo2.changed, rlo2.status)

    print("== 5. BOM & CRLF preservation ==")
    with tempfile.TemporaryDirectory() as td:
        fp = Path(td) / "bom_crlf.cs"
        fp.write_bytes(b"\xef\xbb\xbfline1\r\nline2\r\n")
        txt, has_bom, nl = skill_test._read_text_preserve(fp)
        check("detects BOM and CRLF", has_bom and nl == "\r\n" and not txt.startswith("\ufeff"))
        skill_test._write_text_preserve(fp, txt + "line3\n", has_bom, nl)
        out = fp.read_bytes()
        check("preserves BOM and CRLF on write", out.startswith(b"\xef\xbb\xbf") and b"line3\r\n" in out)

    if FAILS:
        print(f"\nFAIL: {len(FAILS)} checks failed")
        return 1
    print("\nOK: all test_skill_test checks passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
