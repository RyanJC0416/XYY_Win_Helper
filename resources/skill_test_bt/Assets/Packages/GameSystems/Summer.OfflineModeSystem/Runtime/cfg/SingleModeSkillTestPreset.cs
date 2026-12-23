using NodeCanvas.BehaviourTrees;
using Sirenix.OdinInspector;
using UnityEngine;

namespace Summer
{
    /// <summary>
    /// 单机模式技能/法宝测试行为树默认预设资产，避免在代码中写死行为树资源路径。
    /// </summary>
    [CreateAssetMenu(menuName = "Summer/OfflineMode/SingleModeSkillTestPreset", fileName = "SingleModeSkillTestPreset")]
    public sealed class SingleModeSkillTestPreset : ScriptableObject
    {
        public const string C_BB_KEY_ENABLE_FABAO_LOADOUT = "测试配置#启用法宝装配";
        public const string C_BB_KEY_SKILL_1 = "技能GA#功法技能测试";
        public const string C_BB_KEY_SKILL_2 = "技能GA#道具法宝测试";
        public const string C_BB_KEY_SKILL_3 = "技能GA#扩展技能测试";

        [LabelText("默认技能/法宝测试行为树")]
        [Tooltip("勾选 NPC 的【启用技能/法宝测试行为树】时默认自动绑定的行为树资产（bt_skill_test）")]
        public BehaviourTree _default_skill_test_bt;

#if UNITY_EDITOR
        private static SingleModeSkillTestPreset _cached_preset;
        private static bool _project_changed_registered;

        static SingleModeSkillTestPreset()
        {
            _ensure_project_changed_hook();
        }

        private static void _ensure_project_changed_hook()
        {
            if (_project_changed_registered)
                return;

            _project_changed_registered = true;
            UnityEditor.EditorApplication.projectChanged += () => _cached_preset = null;
        }

        /// <summary>
        /// 从工程内唯一的 <see cref="SingleModeSkillTestPreset"/> 资产读取默认测试行为树。
        /// </summary>
        public static BehaviourTree TryGetDefaultSkillTestBt()
        {
            _ensure_project_changed_hook();

            if (_cached_preset != null)
                return _cached_preset._default_skill_test_bt;

            var guids = UnityEditor.AssetDatabase.FindAssets($"t:{nameof(SingleModeSkillTestPreset)}");
            for (var i = 0; i < guids.Length; i++)
            {
                var path = UnityEditor.AssetDatabase.GUIDToAssetPath(guids[i]);
                var preset = UnityEditor.AssetDatabase.LoadAssetAtPath<SingleModeSkillTestPreset>(path);
                if (preset != null && preset._default_skill_test_bt != null)
                {
                    _cached_preset = preset;
                    return preset._default_skill_test_bt;
                }
            }

            return null;
        }
#endif
    }
}
