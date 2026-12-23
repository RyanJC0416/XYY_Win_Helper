using System;
using System.Collections.Generic;
using System.IO;
using NodeCanvas.BehaviourTrees;
using Sirenix.OdinInspector;
using UnityEngine;

namespace Summer
{
    /// <summary>
    /// 单机 NPC 技能/法宝测试行为树配置（嵌入 <see cref="DemoNpcModelCfg"/>）。
    /// 勾选后，该 NPC 运行时自动替换为测试行为树（默认 bt_skill_test），并将法宝装配开关及 3 个技能 GA 槽位写入黑板。
    /// </summary>
    [Serializable]
    public sealed class MockNpcSkillTestBtCfg
    {
        [LabelText("启用技能/法宝测试行为树")]
        [Tooltip("勾选后，NPC 运行时行为树自动替换为技能/法宝测试行为树（默认 bt_skill_test），并展开法宝装配与技能下拉选择")]
        [OnValueChanged(nameof(_on_enable_changed))]
        public bool _enable;

        [LabelText("测试行为树")]
        [ShowIf(nameof(_enable))]
        [ValidateInput(nameof(_validate_behaviour_tree), "未绑定测试行为树资产，请拖入 bt_skill_test 或确认 SingleModeSkillTestPreset 资产存在")]
        [Tooltip("勾选时自动从 SingleModeSkillTestPreset 绑定 bt_skill_test；也可按需替换为其他测试行为树")]
        public BehaviourTree _skill_test_bt;

        [LabelText("是否启用法宝装配")]
        [ShowIf(nameof(_enable))]
        [ValueDropdown(nameof(_get_enable_fabao_options), SortDropdownItems = false)]
        [Tooltip("是：开启法宝装配（下方槽位选了法宝时优先用下方配置覆盖 bt_skill_test 内置装配；全空时沿用 bt_skill_test 内置默认法宝）\n否：关闭 bt_skill_test 中的法宝装配分支")]
        public bool _enable_fabao_loadout;

        [LabelText("测试法宝装配")]
        [ShowIf(nameof(_should_show_fabao_slots))]
        [Tooltip("单机测试法宝槽位（不校验穿戴等级）。配置任意槽位将覆盖 bt_skill_test 内置法宝装配；全部留空时沿用 bt_skill_test 内置默认法宝。")]
        public MockFabaoEquipCfg _fabao_slots = new();

        [LabelText("释放技能1")]
        [ShowIf(nameof(_enable))]
        [ValueDropdown(nameof(_get_spell_ga_options), SortDropdownItems = false, DropdownTitle = "选择释放技能1 (GA)")]
        [ValidateInput(nameof(_validate_skill_ga_path))]
        [Tooltip("写入黑板【技能GA#功法技能测试】；选空槽时跳过该槽位")]
        public string _skill_ga_1 = string.Empty;

        [LabelText("释放技能2")]
        [ShowIf(nameof(_enable))]
        [ValueDropdown(nameof(_get_spell_ga_options), SortDropdownItems = false, DropdownTitle = "选择释放技能2 (GA)")]
        [ValidateInput(nameof(_validate_skill_ga_path))]
        [Tooltip("写入黑板【技能GA#道具法宝测试】；选空槽时跳过该槽位")]
        public string _skill_ga_2 = string.Empty;

        [LabelText("释放技能3")]
        [ShowIf(nameof(_enable))]
        [ValueDropdown(nameof(_get_spell_ga_options), SortDropdownItems = false, DropdownTitle = "选择释放技能3 (GA)")]
        [ValidateInput(nameof(_validate_skill_ga_path))]
        [Tooltip("写入黑板【技能GA#扩展技能测试】；选空槽时跳过该槽位")]
        public string _skill_ga_3 = string.Empty;

        /// <summary>
        /// 解析运行时要启动的测试行为树资产；Editor 下若字段为空则兜底读取 <see cref="SingleModeSkillTestPreset"/>。
        /// </summary>
        public BehaviourTree ResolveBehaviourTree()
        {
            if (_skill_test_bt != null)
                return _skill_test_bt;

#if UNITY_EDITOR
            return SingleModeSkillTestPreset.TryGetDefaultSkillTestBt();
#else
            return null;
#endif
        }

        /// <summary>
        /// 是否启用了自定义测试法宝槽位覆盖（勾选测试树 + 开启法宝装配 + 至少配置了 1 个法宝槽位）。
        /// </summary>
        public bool HasCustomFabaoOverride()
        {
            return _enable && _enable_fabao_loadout && HasAnyFabaoSlotConfigured(_fabao_slots);
        }

        public static bool HasAnyFabaoSlotConfigured(MockFabaoEquipCfg slots)
        {
            if (slots == null)
                return false;

            return slots.LifeBoundEquipTid > 0 ||
                   slots.GeneralSlot1EquipTid > 0 ||
                   slots.GeneralSlot2EquipTid > 0 ||
                   slots.GeneralSlot3EquipTid > 0 ||
                   slots.GeneralSlot4EquipTid > 0 ||
                   slots.GeneralSlot5EquipTid > 0 ||
                   slots.GeneralSlot6EquipTid > 0 ||
                   slots.GuardSlot1EquipTid > 0 ||
                   slots.GuardSlot2EquipTid > 0 ||
                   slots.GuardSlot3EquipTid > 0;
        }

        private bool _should_show_fabao_slots()
        {
            return _enable && _enable_fabao_loadout;
        }

        private void _on_enable_changed()
        {
#if UNITY_EDITOR
            if (_enable && _skill_test_bt == null)
            {
                _skill_test_bt = SingleModeSkillTestPreset.TryGetDefaultSkillTestBt();
            }
#endif
        }

        private bool _validate_behaviour_tree(BehaviourTree bt)
        {
            return !_enable || ResolveBehaviourTree() != null;
        }

        private bool _validate_skill_ga_path(string ga_path, ref string error_message)
        {
            if (!_enable || string.IsNullOrEmpty(ga_path))
                return true;

#if UNITY_EDITOR
            var normalized = MockSpellGaDropdownProvider.NormalizeGaPath(ga_path);
            var asset = UnityEditor.AssetDatabase.LoadAssetAtPath<BasicSpellAbilityAsset>(normalized);
            if (asset == null)
            {
                error_message = $"找不到对应的 BasicSpellAbilityAsset：{normalized}";
                return false;
            }
#endif
            return true;
        }

        private static ValueDropdownList<bool> _get_enable_fabao_options()
        {
            return new ValueDropdownList<bool>
            {
                { "否", false },
                { "是", true },
            };
        }

        private static IEnumerable<ValueDropdownItem<string>> _get_spell_ga_options()
        {
            return MockSpellGaDropdownProvider.GetSpellGaOptions();
        }
    }

    /// <summary>
    /// 技能 GA 合并下拉选项：
    /// 1. 优先按 <see cref="ResSpellNew"/> 列出 "[技能ID] 技能名 (GA名)"；
    /// 2. Editor 下追加未配表的工程内 <see cref="BasicSpellAbilityAsset"/>（含子类）。
    /// </summary>
    public static class MockSpellGaDropdownProvider
    {
        private const string C_EMPTY_LABEL = "[空槽] 不释放";

        private static IReadOnlyList<ResSpellNew> _cached_source;
        private static int _cached_count = -1;
        private static ValueDropdownList<string> _cached_options;
#if UNITY_EDITOR
        private static bool _project_changed_registered;
#endif

        public static string NormalizeGaPath(string raw_path)
        {
            if (string.IsNullOrWhiteSpace(raw_path))
                return string.Empty;

            var normalized = raw_path.Trim().Replace('\\', '/');
            if (!normalized.StartsWith("Assets/", StringComparison.OrdinalIgnoreCase))
            {
                if (!normalized.EndsWith(".asset", StringComparison.OrdinalIgnoreCase))
                    normalized += ".asset";
                normalized = "Assets/datas/" + normalized.TrimStart('/');
            }

            return normalized;
        }

        public static ValueDropdownList<string> GetSpellGaOptions()
        {
#if UNITY_EDITOR
            _ensure_project_changed_hook();
#endif

            ExcelConfigProvider.TryGetListByType<ResSpellNew>(out var spell_configs);
            var spell_count = spell_configs?.Count ?? -1;

            if (_cached_options != null &&
                ReferenceEquals(_cached_source, spell_configs) &&
                _cached_count == spell_count)
            {
                return _cached_options;
            }

            var result = new ValueDropdownList<string>();
            result.Add(C_EMPTY_LABEL, string.Empty);

#if UNITY_EDITOR
            var all_ga_paths = _collect_all_editor_spell_ga_paths();
            var all_ga_path_set = new HashSet<string>(all_ga_paths, StringComparer.OrdinalIgnoreCase);
#endif
            var covered_paths = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            // 1. 优先列出 ResSpellNew 技能表中的技能 GA
            if (spell_configs != null && spell_configs.Count > 0)
            {
                var disp_names = _build_spell_disp_names();
                var sorted_configs = new List<ResSpellNew>(spell_configs.Count);
                for (var i = 0; i < spell_configs.Count; i++)
                {
                    if (spell_configs[i] != null && !string.IsNullOrWhiteSpace(spell_configs[i].spell_ga))
                        sorted_configs.Add(spell_configs[i]);
                }

                sorted_configs.Sort((left, right) => left.id.CompareTo(right.id));

                for (var i = 0; i < sorted_configs.Count; i++)
                {
                    var config = sorted_configs[i];
                    var ga_path = NormalizeGaPath(config.spell_ga);
                    if (string.IsNullOrEmpty(ga_path))
                        continue;

#if UNITY_EDITOR
                    // 只保留真实存在且属于 BasicSpellAbilityAsset（含子类）的条目，避免选到无效或非技能 GA
                    if (all_ga_path_set.Count > 0 && !all_ga_path_set.Contains(ga_path))
                        continue;
#endif

                    covered_paths.Add(ga_path);
                    result.Add(_format_table_option(config, ga_path, disp_names), ga_path);
                }
            }

#if UNITY_EDITOR
            // 2. 补充工程中未进入 ResSpellNew 的 BasicSpellAbilityAsset 资产
            for (var i = 0; i < all_ga_paths.Count; i++)
            {
                var ga_path = all_ga_paths[i];
                if (covered_paths.Contains(ga_path))
                    continue;

                result.Add(_format_unlisted_option(ga_path), ga_path);
            }
#endif

            _cached_source = spell_configs;
            _cached_count = spell_count;
            _cached_options = result;
            return result;
        }

        public static void InvalidateCache()
        {
            _cached_source = null;
            _cached_count = -1;
            _cached_options = null;
        }

        private static Dictionary<int, string> _build_spell_disp_names()
        {
            var disp_names = new Dictionary<int, string>();
            if (ExcelConfigProvider.TryGetListByType<ResSpellDisp>(out var disp_configs))
            {
                for (var i = 0; i < disp_configs.Count; i++)
                {
                    var disp = disp_configs[i];
                    if (disp != null && !string.IsNullOrEmpty(disp.name))
                        disp_names.TryAdd(disp.id, disp.name);
                }
            }

            return disp_names;
        }

        private static string _format_table_option(
            ResSpellNew config,
            string ga_path,
            Dictionary<int, string> disp_names)
        {
            var ga_name = Path.GetFileNameWithoutExtension(ga_path);
            string display_name = null;
            if (disp_names.TryGetValue(config.id, out var disp_name) && !string.IsNullOrEmpty(disp_name))
                display_name = disp_name;
            else if (!string.IsNullOrEmpty(config.ability_name))
                display_name = config.ability_name;

            string raw_label;
            if (string.IsNullOrEmpty(display_name) ||
                string.Equals(display_name, ga_name, StringComparison.OrdinalIgnoreCase))
            {
                raw_label = $"[{config.id}] {ga_name}";
            }
            else
            {
                raw_label = $"[{config.id}] {display_name} ({ga_name})";
            }

            // 「/」会被 Odin ValueDropdown 解析为层级分隔符，替换为全角「／」保持平铺可搜索
            return raw_label.Replace('/', '／');
        }

#if UNITY_EDITOR
        private static void _ensure_project_changed_hook()
        {
            if (_project_changed_registered)
                return;

            _project_changed_registered = true;
            UnityEditor.EditorApplication.projectChanged += InvalidateCache;
        }

        private static List<string> _collect_all_editor_spell_ga_paths()
        {
            var guids = UnityEditor.AssetDatabase.FindAssets($"t:{nameof(BasicSpellAbilityAsset)}");
            var paths = new List<string>(guids.Length);
            var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            for (var i = 0; i < guids.Length; i++)
            {
                var path = UnityEditor.AssetDatabase.GUIDToAssetPath(guids[i]);
                if (string.IsNullOrEmpty(path))
                    continue;

                var normalized = path.Replace('\\', '/');
                if (seen.Add(normalized))
                    paths.Add(normalized);
            }

            paths.Sort(StringComparer.OrdinalIgnoreCase);
            return paths;
        }

        private static string _format_unlisted_option(string ga_path)
        {
            var ga_name = Path.GetFileNameWithoutExtension(ga_path);
            var dir = Path.GetDirectoryName(ga_path)?.Replace('\\', '/') ?? string.Empty;
            var folder = Path.GetFileName(dir);
            var raw_label = string.IsNullOrEmpty(folder)
                ? $"[未配表] {ga_name}"
                : $"[未配表] {ga_name} ({folder})";
            return raw_label.Replace('/', '／');
        }
#endif
    }
}
