using NodeCanvas.Framework;
using Summer.Battle.Equipment.Runtime;
using Summer.Framework;
using Summer.Framework.Adapter;
using System.Collections.Generic;
using UnityEngine;

namespace Summer
{
    /// <summary>
    /// 单机 NPC 技能/法宝测试行为树（bt_skill_test）接入扩展（由 XYY_Win_Helper 托管）。
    /// 将黑板写入与自定义法宝同步构建集中在独立 partial 文件中，最小化对主文件的侵入。
    /// </summary>
    public partial class DemoGameLevelComp
    {
        private static bool _try_apply_npc_skill_test_bt(DemoCharModelCfg cfg, ulong net_id)
        {
            if (cfg is not DemoNpcModelCfg npc_cfg ||
                npc_cfg._skill_test_bt == null ||
                !npc_cfg._skill_test_bt._enable)
            {
                return false;
            }

            var test_cfg = npc_cfg._skill_test_bt;
            var bt_asset = test_cfg.ResolveBehaviourTree();
            if (bt_asset == null)
            {
                Log.Error(LogTags.OfflineModeSystem,
                    "单机NPC启用技能/法宝测试行为树失败：未配置测试行为树且未找到默认预设资产，单位rid={0}，单位tid={1}",
                    net_id, npc_cfg._unit_tid);
                return true;
            }

            var bt_instance = Object.Instantiate(bt_asset);
            bt_instance.name = bt_asset.name;

            var skill_1 = _load_skill_test_ga(test_cfg._skill_ga_1, "释放技能1", net_id);
            var skill_2 = _load_skill_test_ga(test_cfg._skill_ga_2, "释放技能2", net_id);
            var skill_3 = _load_skill_test_ga(test_cfg._skill_ga_3, "释放技能3", net_id);

            // 开启法宝装配且用户配置了自定义法宝槽位时，由 _create_npc_unit 装配自定义法宝；
            // 黑板开关置 false 避免 bt_skill_test 内置节点用默认法宝覆盖。
            var enable_bt_fabao_node = test_cfg._enable_fabao_loadout && !test_cfg.HasCustomFabaoOverride();

            AiNcApi._.RestartByUnit(net_id, bt_instance, (rid, _) =>
            {
                _apply_skill_test_blackboard(rid, enable_bt_fabao_node, skill_1, skill_2, skill_3);
            });
            return true;
        }

        private static BasicSpellAbilityAsset _load_skill_test_ga(string raw_path, string slot_name, ulong net_id)
        {
            if (string.IsNullOrWhiteSpace(raw_path))
                return null;

            var normalized = MockSpellGaDropdownProvider.NormalizeGaPath(raw_path);
            var asset = ResourceManager.LoadAssetDirect<BasicSpellAbilityAsset>(normalized);
            if (asset == null)
            {
                Log.Warn(LogTags.OfflineModeSystem,
                    "单机NPC技能测试加载GA失败，该槽位将留空跳过：单位rid={0}，槽位={1}，路径={2}",
                    net_id, slot_name, normalized);
            }

            return asset;
        }

        private static void _apply_skill_test_blackboard(
            ulong rid,
            bool enable_bt_fabao_node,
            BasicSpellAbilityAsset skill_1,
            BasicSpellAbilityAsset skill_2,
            BasicSpellAbilityAsset skill_3)
        {
            if (!AiNcApi._.TryGetBlackboard(rid, out var bb) || bb == null)
            {
                Log.Warn(LogTags.OfflineModeSystem,
                    "单机NPC技能测试写入黑板失败：未获取到运行中行为树黑板，单位rid={0}", rid);
                return;
            }

            _set_blackboard_var(bb, SingleModeSkillTestPreset.C_BB_KEY_ENABLE_FABAO_LOADOUT, enable_bt_fabao_node);
            _set_blackboard_var(bb, SingleModeSkillTestPreset.C_BB_KEY_SKILL_1, skill_1);
            _set_blackboard_var(bb, SingleModeSkillTestPreset.C_BB_KEY_SKILL_2, skill_2);
            _set_blackboard_var(bb, SingleModeSkillTestPreset.C_BB_KEY_SKILL_3, skill_3);

            Log.Info(LogTags.OfflineModeSystem,
                "单机NPC技能测试行为树黑板已生效：单位rid={0}，行为树内置法宝节点={1}，技能1={2}，技能2={3}，技能3={4}",
                rid,
                enable_bt_fabao_node,
                skill_1 != null ? skill_1.name : "<空>",
                skill_2 != null ? skill_2.name : "<空>",
                skill_3 != null ? skill_3.name : "<空>");
        }

        private static void _set_blackboard_var<T>(IBlackboard bb, string key, T value)
        {
            if (bb.variables.ContainsKey(key))
            {
                bb.SetVariableValue(key, value, true);
                return;
            }

            if (value != null)
            {
                bb.SetVariableValue(key, value, true);
            }
        }

        /// <summary>
        /// 技能/法宝测试行为树法宝装配分流：
        /// 返回 true 表示已接管（handled 表示是否跳过默认本命法宝初始化）；返回 false 表示走原有逻辑。
        /// </summary>
        private static bool _try_apply_npc_skill_test_fabao(ulong rid, DemoNpcModelCfg cfg, out bool handled)
        {
            handled = false;
            var test_cfg = cfg?._skill_test_bt;
            if (test_cfg == null || !test_cfg._enable || !test_cfg._enable_fabao_loadout)
                return false;

            if (!test_cfg.HasCustomFabaoOverride())
            {
                // 开启了法宝装配但未配置自定义槽位：交由 bt_skill_test 内置 AiInitializeMonsterFabaoLoadout 接管
                handled = true;
                return true;
            }

            // 自定义测试法宝配置非法时直接返回 handled=false 退回默认本命法宝，不静默穿透到 NPC 原配置
            handled = _apply_npc_skill_test_fabao_slots(rid, cfg._unit_tid, test_cfg._fabao_slots);
            return true;
        }

        private static bool _apply_npc_skill_test_fabao_slots(ulong rid, int unit_tid, MockFabaoEquipCfg slots)
        {
            if (slots == null)
                return false;

            var slot_equip_tids = new Dictionary<int, int>(10);
            if (!slots.TryBuildSlotEquipTids(slot_equip_tids))
            {
                Log.Warn(LogTags.OfflineModeSystem, "单机NPC测试法宝装配无效，改用默认本命法宝：单位rid={0}，单位tid={1}", rid, unit_tid);
                return false;
            }

            if (slot_equip_tids.Count == 0)
                return false;

            var fabao_equip_service = GameInstance.Instance?.GetSystem<I_FabaoEquipService>();
            if (fabao_equip_service == null)
            {
                Log.Warn(LogTags.OfflineModeSystem, "单机NPC测试法宝装配跳过：法宝装备服务未就绪，单位rid={0}", rid);
                return false;
            }

            var equip_info = NPC_SYNC_EQUIP_INFO.Create();
            try
            {
                foreach (var pair in slot_equip_tids)
                    equip_info.AddSlots(_build_npc_equip_slot(pair.Key, pair.Value));
                fabao_equip_service.UpdateNpcEquipInfo(rid, equip_info);
            }
            finally
            {
                equip_info.Dispose();
            }

            // 同步构建法宝实体并完成 FabaoAbilityBinding 技能授予，避免同帧 AiNcApi.Update 首次 Tick 抢先 GiveAbility 无主 Spec
            if (GameActorUtils.GetUnit(rid, out var npc_unit))
            {
                var equipment_system = GameInstance.Instance?.GetSystem<I_EquipmentFabaoSystem>();
                if (equipment_system != null &&
                    !equipment_system.SyncFabaoEquipmentFromEquipTids(npc_unit, slot_equip_tids, ignore_wear_level: true))
                {
                    Log.Warn(LogTags.OfflineModeSystem, "单机NPC测试法宝装配同步构建法宝失败，等待帧末重建：单位rid={0}", rid);
                }
            }

            return true;
        }
    }
}
