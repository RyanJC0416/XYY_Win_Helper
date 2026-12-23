import { useEffect, useState } from "react";
import {
  Terminal, RefreshCw, CloudDownload, Send, Upload, MapPin, Shield, Users, ScrollText, Activity, FastForward, Flame, Gauge, Shuffle,
} from "lucide-react";
import { api } from "../api";
import { Badge, Btn, Card, EmptyState, Input, LogPanel, PageHeader, SectionHeader, ToastBanner } from "../components/ui";

type QagmTab = "cmd" | "tp" | "combat" | "npc" | "mission" | "monitor";

const DAMAGE_PRESETS = [0.5, 1, 2, 5, 10];
const SPEED_PRESETS = [0.5, 1, 1.5, 2, 3];

function clampRatio(val: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(val)) return fallback;
  return Math.round(Math.min(max, Math.max(min, val)) * 100) / 100;
}

function formatRatio(val: number): string {
  const n = Math.round(val * 100) / 100;
  return Number.isInteger(n) ? n.toFixed(1) : String(n);
}

function generateRandomAccountId(): string {
  // 10-digit numeric account ID (matches QAGMPanel 9~12 digit convention)
  return String(Math.floor(1_000_000_000 + Math.random() * 9_000_000_000));
}

export default function QagmPage({ onConnectedChange }: { onConnectedChange?: (c: boolean) => void }) {
  const [settings, setSettings] = useState<any>({
    bridge_url: "http://127.0.0.1:8790",
    share_server_url: "",
    last_buff_tid: "",
    last_buff_ms: "60000",
    show_log_drawer: true,
  });
  const [status, setStatus] = useState<any>(null);
  const [tab, setTab] = useState<QagmTab>("cmd");

  const [gmInput, setGmInput] = useState("");
  const [presets, setPresets] = useState<any[]>([]);
  const [presetFilter, setPresetFilter] = useState("");
  const [newGroup, setNewGroup] = useState("常用");
  const [newName, setNewName] = useState("");

  const [account, setAccount] = useState("");
  const [accHistory, setAccHistory] = useState<string[]>([]);
  const [tpMaps, setTpMaps] = useState<any[]>([]);
  const [tpPoints, setTpPoints] = useState<any[]>([]);
  const [initPos, setInitPos] = useState<any>(null);
  const [newTpGroup, setNewTpGroup] = useState("常用");
  const [newTpName, setNewTpName] = useState("");

  const [combat, setCombat] = useState<any>({
    playerInvincible: false,
    infiniteHp: false,
    infiniteMp: false,
    infiniteSp: false,
    infiniteEssenceBlood: false,
    hitActionImmune: false,
    hitMoveImmune: false,
    damageNumbers: true,
    clientAi: true,
    runtimeCollisionWire: false,
    damageRatio: 1.0,
    speedRatio: 1.0,
  });
  const [noCd, setNoCd] = useState(false);
  const [ffSec, setFfSec] = useState("3600");
  const [damageRatioInput, setDamageRatioInput] = useState("1.0");
  const [speedRatioInput, setSpeedRatioInput] = useState("1.0");

  const [npcFilter, setNpcFilter] = useState("");
  const [npcs, setNpcs] = useState<any[]>([]);
  const [npcDetail, setNpcDetail] = useState<any>(null);
  const [attrVals, setAttrVals] = useState<Record<number, string>>({});
  const [entities, setEntities] = useState<any[]>([]);

  const [missions, setMissions] = useState<any[]>([]);
  const [missionSummary, setMissionSummary] = useState("");
  const [cutscene, setCutscene] = useState<any>(null);
  const [questId, setQuestId] = useState("");

  const [monitorOn, setMonitorOn] = useState(false);
  const [monitorSeq, setMonitorSeq] = useState(0);
  const [monitorItems, setMonitorItems] = useState<any[]>([]);
  const [llmSeq, setLlmSeq] = useState(0);
  const [llmItems, setLlmItems] = useState<any[]>([]);

  const [gmLogs, setGmLogs] = useState<string[]>([]);
  const [toast, setToast] = useState<{ ok: boolean; msg: string } | null>(null);

  const discover = async (pref?: string) => {
    try {
      const [url, st] = await api.invoke<[string, any]>("qagm_discover", {
        preferredUrl: pref ?? settings.bridge_url,
      });
      setStatus(st);
      onConnectedChange?.(!!st?.running);
      setSettings((s: any) => {
        const next = { ...s, bridge_url: url };
        api.invoke("qagm_save_settings", { settings: next });
        return next;
      });
    } catch {
      setStatus(null);
      onConnectedChange?.(false);
    }
  };

  useEffect(() => {
    api.invoke<any>("qagm_bootstrap").then((b) => {
      setSettings(b.settings);
      setPresets(b.presets || []);
      setTpMaps(b.tp_maps || []);
      setTpPoints(b.tp_points || []);
      setAccHistory(b.account_history || []);
      if (b.account_history?.[0]) setAccount(b.account_history[0]);
      discover(b.settings.bridge_url);
    });
  }, []);

  // 10s heartbeat
  useEffect(() => {
    const t = setInterval(() => discover(settings.bridge_url), 10000);
    return () => clearInterval(t);
  }, [settings.bridge_url]);

  // 800ms monitor polling
  useEffect(() => {
    if (!monitorOn) return;
    const t = setInterval(async () => {
      try {
        const r = await api.invoke<any>("qagm_monitor", { baseUrl: settings.bridge_url, enable: null, since: monitorSeq });
        setMonitorSeq(r.lastSeq || monitorSeq);
        if (r.items?.length) setMonitorItems((prev) => [...prev.slice(-400), ...r.items]);
      } catch {
        // ignore transient poll error
      }
    }, 800);
    return () => clearInterval(t);
  }, [monitorOn, monitorSeq, settings.bridge_url]);

  const sendRaw = async (raw: string) => {
    if (!raw.trim()) return;
    try {
      const lines = await api.invoke<string[]>("qagm_send_batch", { baseUrl: settings.bridge_url, raw });
      setGmLogs((prev) => [...prev.slice(-400), ...lines]);
    } catch (e: any) {
      setToast({ ok: false, msg: String(e) });
    }
  };

  const commitDamageRatio = (rawVal: number) => {
    const v = clampRatio(rawVal, 0.1, 20.0, 1.0);
    setCombat((c: any) => ({ ...c, damageRatio: v }));
    setDamageRatioInput(formatRatio(v));
    sendRaw(`client: set_damage_ratio ${v}`);
  };

  const commitSpeedRatio = (rawVal: number) => {
    const v = clampRatio(rawVal, 0.2, 5.0, 1.0);
    setCombat((c: any) => ({ ...c, speedRatio: v }));
    setSpeedRatioInput(formatRatio(v));
    sendRaw(`client: set_speed_ratio ${v}`);
  };

  const loggedIn = status && status.roleName && status.roleRid && status.roleRid !== "0";

  return (
    <div className="flex flex-1 flex-col gap-4 min-h-0">
      <PageHeader
        icon={<Terminal className="h-5 w-5" />}
        title="QA 御令台"
        subtitle="直连 Unity QAGM Bridge · 批量混合 GM、账号传送、战斗、NPC、任务与监控"
        badges={
          status?.running ? (
            <Badge tone="green" dot>
              {loggedIn ? `${status.roleName} (Map ${status.mapId} · :${status.port})` : `Bridge :${status.port} 已连`}
            </Badge>
          ) : (
            <Badge tone="neutral" dot>未检测到 Unity Bridge</Badge>
          )
        }
        actions={
          <>
            <Input
              value={settings.bridge_url}
              onChange={(e) => setSettings({ ...settings, bridge_url: e.target.value })}
              className="w-52 text-[12px] font-mono"
            />
            <Btn onClick={() => discover(settings.bridge_url)}>
              <RefreshCw className="h-3.5 w-3.5" /> 探测
            </Btn>
            {settings.share_server_url && (
              <Btn
                onClick={async () => {
                  try {
                    const [p, m, pts] = await api.invoke<[any[], any[], any[]]>("qagm_share_sync", {
                      shareUrl: settings.share_server_url,
                    });
                    setPresets(p);
                    setTpMaps(m);
                    setTpPoints(pts);
                    setToast({ ok: true, msg: "已从云端洞府同步预设与传送点" });
                  } catch (e: any) {
                    setToast({ ok: false, msg: String(e) });
                  }
                }}
              >
                <CloudDownload className="h-3.5 w-3.5" /> 同步云端洞府
              </Btn>
            )}
          </>
        }
      />

      <ToastBanner toast={toast} onClose={() => setToast(null)} />

      {/* Sub-tabs */}
      <div className="flex flex-wrap rounded-xl bg-slate-200/70 dark:bg-[#18181a] dark:border dark:border-[#2a2a2e] p-1 gap-1 w-fit">
        {[
          { id: "cmd", label: "快捷指令 & 预设", icon: <Terminal className="h-3.5 w-3.5" /> },
          { id: "tp", label: "账号与传送", icon: <MapPin className="h-3.5 w-3.5" /> },
          { id: "combat", label: "战斗与环境", icon: <Shield className="h-3.5 w-3.5" /> },
          { id: "npc", label: "NPC 与实体", icon: <Users className="h-3.5 w-3.5" /> },
          { id: "mission", label: "任务与演出", icon: <ScrollText className="h-3.5 w-3.5" /> },
          { id: "monitor", label: "监控 & LLM", icon: <Activity className="h-3.5 w-3.5" /> },
        ].map((t) => (
          <button
            key={t.id}
            onClick={() => setTab(t.id as QagmTab)}
            className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12px] font-medium transition-all ${
              tab === t.id
                ? "bg-white text-slate-900 shadow-sm dark:bg-[#2c2c31] dark:text-[#f3f3f5]"
                : "text-slate-600 hover:text-slate-900 dark:text-[#a1a1aa] dark:hover:text-[#f3f3f5]"
            }`}
          >
            {t.icon} {t.label}
          </button>
        ))}
      </div>

      {/* Tab: Commands & Presets */}
      {tab === "cmd" && (
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
          <Card>
            <SectionHeader title="批量混合 GM 指令" subtitle="支持 client: / server: 前缀，默认 server" />
            <textarea
              rows={7}
              value={gmInput}
              onChange={(e) => setGmInput(e.target.value)}
              placeholder={"示例:\nclear_cd\nclient: set_infinite_hp 1"}
              className="w-full resize-none rounded-xl border border-slate-200/90 bg-white p-3 font-mono text-[12px] focus:border-blue-500 focus:outline-none dark:border-[#2e2e33] dark:bg-[#141416] dark:text-[#f3f3f5] dark:placeholder:text-[#71717a]"
            />
            <div className="mt-2.5 flex flex-wrap items-center gap-2">
              <Btn variant="primary" onClick={() => sendRaw(gmInput)}>
                <Send className="h-3.5 w-3.5" /> 发送执行
              </Btn>
              <Btn onClick={() => setGmInput("")}>清空</Btn>
            </div>
            <div className="mt-3 pt-3 border-t border-slate-100 dark:border-[#2a2a2e] flex items-center gap-2">
              <span className="text-[11.5px] text-slate-400 dark:text-[#71717a] shrink-0">分组</span>
              <Input value={newGroup} onChange={(e) => setNewGroup(e.target.value)} placeholder="分组" className="w-20 text-[12px]" />
              <Input value={newName} onChange={(e) => setNewName(e.target.value)} placeholder="预设名称" className="flex-1 text-[12px]" />
              <Btn
                size="sm"
                disabled={!newName.trim() || !gmInput.trim()}
                onClick={() => {
                  const item = { group: newGroup.trim() || "常用", name: newName.trim(), command: gmInput };
                  const next = [...presets, item];
                  setPresets(next);
                  setNewName("");
                  api.invoke("qagm_save_presets", { presets: next, pushItem: item, shareUrl: settings.share_server_url });
                  setToast({ ok: true, msg: "已保存预设" });
                }}
              >
                存为预设
              </Btn>
            </div>
          </Card>

          <Card className="flex flex-col min-h-[340px]">
            <SectionHeader
              title="复合指令预设"
              subtitle={`${presets.length} 条`}
              right={
                <Btn
                  size="sm"
                  onClick={async () => {
                    const p = await api.pickFile("导入 TXT 预设", ["txt"]);
                    if (!p) return;
                    const imported = await api.invoke<any[]>("qagm_import_txt_presets", { path: p });
                    const next = [...presets, ...imported];
                    setPresets(next);
                    api.invoke("qagm_save_presets", { presets: next, pushItem: null, shareUrl: "" });
                    setToast({ ok: true, msg: `已导入 ${imported.length} 条预设` });
                  }}
                >
                  <Upload className="h-3.5 w-3.5" /> 导入 TXT
                </Btn>
              }
            />
            <Input placeholder="搜索预设..." value={presetFilter} onChange={(e) => setPresetFilter(e.target.value)} className="mb-2.5 w-full py-1" />
            <div className="flex-1 overflow-y-auto space-y-1.5 pr-1 flex flex-col">
              {presets.length === 0 ? (
                <EmptyState
                  icon={<Terminal className="h-5 w-5" />}
                  title="暂无复合指令预设"
                  hint="在左侧输入指令并「存为预设」，或点击右上角「导入 TXT」"
                />
              ) : (
                presets
                  .filter((p) => !presetFilter.trim() || p.name.toLowerCase().includes(presetFilter.toLowerCase()) || p.group.toLowerCase().includes(presetFilter.toLowerCase()))
                  .map((p, idx) => (
                  <div key={`${p.group}-${p.name}-${idx}`} className="flex items-center justify-between gap-2 rounded-xl border border-slate-200/70 dark:border-[#2e2e33] px-3 py-2">
                    <div className="flex items-center gap-2 min-w-0">
                      <Badge tone="blue">{p.group}</Badge>
                      <span className="text-[12.5px] font-medium truncate">{p.name}</span>
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <Btn size="sm" variant="primary" onClick={() => sendRaw(p.command)}>执行</Btn>
                      <Btn size="sm" onClick={() => setGmInput(p.command)}>填入</Btn>
                      <Btn
                        size="sm"
                        variant="ghost"
                        onClick={() => {
                          const next = presets.filter((_, i) => i !== idx);
                          setPresets(next);
                          api.invoke("qagm_save_presets", { presets: next, pushItem: null, shareUrl: "" });
                        }}
                      >
                        删
                      </Btn>
                    </div>
                  </div>
                )))}
            </div>
          </Card>
        </div>
      )}

      {/* Tab: Account & Teleport */}
      {tab === "tp" && (
        <div className="space-y-4">
          <Card>
            <SectionHeader title="账号快速登录与当前坐标" />
            <div className="flex flex-wrap items-center gap-2">
              <Input value={account} onChange={(e) => setAccount(e.target.value)} placeholder="1~12 字符账号" className="w-40 font-mono" />
              <Btn
                onClick={() => {
                  const rid = generateRandomAccountId();
                  setAccount(rid);
                  setToast({ ok: true, msg: `已生成随机账号：${rid}` });
                }}
              >
                <Shuffle className="h-3.5 w-3.5" /> 随机账号
              </Btn>
              <Btn
                variant="primary"
                onClick={() => {
                  const a = account.trim();
                  if (!a) return;
                  sendRaw(`client: loginwithaccount ${a}`);
                  const next = [a, ...accHistory.filter((x) => x !== a)].slice(0, 20);
                  setAccHistory(next);
                  api.invoke("qagm_save_accounts", { accounts: next });
                }}
              >
                登录账号
              </Btn>
              <Btn
                onClick={() => {
                  const rid = generateRandomAccountId();
                  setAccount(rid);
                  sendRaw(`client: loginwithaccount ${rid}`);
                  const next = [rid, ...accHistory.filter((x) => x !== rid)].slice(0, 20);
                  setAccHistory(next);
                  api.invoke("qagm_save_accounts", { accounts: next });
                }}
                title="生成 10 位随机数字账号并立即发送登录指令"
              >
                随机登号
              </Btn>
              <Btn onClick={() => sendRaw("client: logout")}>登出</Btn>
              <Btn
                onClick={async () => {
                  try {
                    const p = await api.invoke<any>("qagm_init_pos", { baseUrl: settings.bridge_url });
                    setInitPos(p);
                  } catch (e: any) {
                    setToast({ ok: false, msg: String(e) });
                  }
                }}
              >
                读取当前坐标
              </Btn>
            </div>
            {accHistory.length > 0 && (
              <div className="mt-2.5 flex flex-wrap gap-1.5">
                {accHistory.slice(0, 12).map((a) => (
                  <button
                    key={a}
                    onClick={() => { setAccount(a); sendRaw(`client: loginwithaccount ${a}`); }}
                    className="rounded-full bg-slate-100 hover:bg-blue-100 dark:bg-[#26262a] dark:hover:bg-blue-500/20 px-2.5 py-0.5 text-[11.5px] font-mono"
                  >
                    {a}
                  </button>
                ))}
              </div>
            )}
            {initPos && (
              <div className="mt-3 flex flex-wrap items-center gap-2 rounded-xl bg-blue-50/70 dark:bg-blue-500/10 px-3 py-2 text-[12px]">
                <span className="font-mono font-semibold text-blue-700 dark:text-blue-300">
                  Map {initPos.currentMapId} ({initPos.currentX?.toFixed(1)}, {initPos.currentY?.toFixed(1)}, {initPos.currentZ?.toFixed(1)})
                </span>
                <Input value={newTpGroup} onChange={(e) => setNewTpGroup(e.target.value)} placeholder="分组" className="w-20 py-0.5" />
                <Input value={newTpName} onChange={(e) => setNewTpName(e.target.value)} placeholder="坐标点名称" className="w-36 py-0.5" />
                <Btn
                  size="sm"
                  variant="primary"
                  disabled={!newTpName.trim()}
                  onClick={() => {
                    const pt = {
                      group: newTpGroup.trim() || "常用",
                      name: newTpName.trim(),
                      mapId: initPos.currentMapId,
                      x: initPos.currentX,
                      y: initPos.currentY,
                      z: initPos.currentZ,
                    };
                    const next = [...tpPoints, pt];
                    setTpPoints(next);
                    setNewTpName("");
                    api.invoke("qagm_save_points", { points: next, pushItem: pt, shareUrl: settings.share_server_url });
                    setToast({ ok: true, msg: "已保存坐标传送点" });
                  }}
                >
                  保存当前位置
                </Btn>
              </div>
            )}
          </Card>
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 flex-1 min-h-[220px]">
            <Card className="flex flex-col min-h-[200px]">
              <SectionHeader title="切图列表" subtitle={`${tpMaps.length} 张`} />
              <div className="flex-1 overflow-y-auto space-y-1.5 flex flex-col">
                {tpMaps.length === 0 ? (
                  <EmptyState icon={<MapPin className="h-5 w-5" />} title="暂无切图预设" hint="配置工作区或同步云端洞府后自动加载" />
                ) : (
                  tpMaps.map((m, i) => (
                    <div key={i} className="flex items-center justify-between text-[12.5px] py-1">
                      <span>{m.name} <span className="font-mono text-slate-400">(Map {m.mapId})</span></span>
                      <Btn size="sm" onClick={() => sendRaw(`server: tp_to_inst ${m.mapId} 0`)}>切图</Btn>
                    </div>
                  ))
                )}
              </div>
            </Card>
            <Card className="flex flex-col min-h-[200px]">
              <SectionHeader title="坐标传送点" subtitle={`${tpPoints.length} 个`} />
              <div className="flex-1 overflow-y-auto space-y-1.5 flex flex-col">
                {tpPoints.length === 0 ? (
                  <EmptyState icon={<MapPin className="h-5 w-5" />} title="暂无坐标传送点" hint="点击上方「读取当前坐标」即可将当前位置存为传送点" />
                ) : (
                  tpPoints.map((pt, i) => (
                    <div key={i} className="flex items-center justify-between text-[12.5px] py-1">
                      <span><Badge tone="neutral" className="mr-1.5">{pt.group}</Badge>{pt.name}</span>
                      <Btn
                        size="sm"
                        variant="primary"
                        onClick={() => {
                          const cmds = [];
                          if (pt.mapId > 0 && status?.mapId !== pt.mapId) cmds.push(`server: tp_to_inst ${pt.mapId} 0`);
                          cmds.push(`client: teleport ${pt.x.toFixed(2)} ${pt.y.toFixed(2)} ${pt.z.toFixed(2)}`);
                          sendRaw(cmds.join("\n"));
                        }}
                      >
                        传送
                      </Btn>
                    </div>
                  ))
                )}
              </div>
            </Card>
          </div>
        </div>
      )}

      {/* Tab: Combat & Env */}
      {tab === "combat" && (
        <Card>
          <SectionHeader
            title="战斗调试开关与环境控制"
            right={
              <Btn
                size="sm"
                onClick={async () => {
                  try {
                    const st = await api.invoke<any>("qagm_combat_state", { baseUrl: settings.bridge_url });
                    const dmg = Number(st?.damageRatio) > 0 ? clampRatio(Number(st.damageRatio), 0.1, 20.0, 1.0) : 1.0;
                    const spd = Number(st?.speedRatio) > 0 ? clampRatio(Number(st.speedRatio), 0.2, 5.0, 1.0) : 1.0;
                    setCombat({ ...st, damageRatio: dmg, speedRatio: spd });
                    setDamageRatioInput(formatRatio(dmg));
                    setSpeedRatioInput(formatRatio(spd));
                    setToast({ ok: true, msg: `已同步战斗状态（伤害 ${formatRatio(dmg)}x · 移速 ${formatRatio(spd)}x）` });
                  } catch (e: any) {
                    setToast({ ok: false, msg: String(e) });
                  }
                }}
              >
                <RefreshCw className="h-3.5 w-3.5" /> 同步状态
              </Btn>
            }
          />
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-2.5 text-[12.5px]">
            {[
              ["playerInvincible", "玩家无敌", "set_player_invincible"],
              ["infiniteHp", "无限血", "set_infinite_hp"],
              ["infiniteMp", "无限蓝", "set_infinite_mp"],
              ["infiniteSp", "无限体力", "set_infinite_sp"],
              ["infiniteEssenceBlood", "无限精血", "set_infinite_essence_blood"],
              ["hitActionImmune", "霸体(免受击)", "set_hit_action_immune"],
              ["hitMoveImmune", "免击退", "set_hit_move_immune"],
              ["damageNumbers", "伤害飘字", "set_damage_numbers"],
              ["clientAi", "客户端 AI", "set_client_ai"],
              ["runtimeCollisionWire", "碰撞线框", "set_runtime_collision_wire"],
            ].map(([key, label, cmd]) => (
              <label
                key={key}
                className={`flex items-center gap-2 rounded-xl border px-3 py-2 cursor-pointer transition-colors ${
                  combat[key]
                    ? "border-blue-500/60 bg-blue-50/70 text-blue-700 dark:border-blue-500/50 dark:bg-blue-500/15 dark:text-blue-200"
                    : "border-slate-200/70 dark:border-[#2e2e33] hover:bg-slate-50 dark:hover:bg-neutral-800/60"
                }`}
              >
                <input
                  type="checkbox"
                  checked={!!combat[key]}
                  onChange={(e) => {
                    const v = e.target.checked;
                    setCombat((c: any) => ({ ...c, [key]: v }));
                    sendRaw(`client: ${cmd} ${v ? 1 : 0}`);
                  }}
                />
                <span>{label}</span>
              </label>
            ))}
            <label
              className={`flex items-center gap-2 rounded-xl border px-3 py-2 cursor-pointer transition-colors ${
                noCd
                  ? "border-blue-500/60 bg-blue-50/70 text-blue-700 dark:border-blue-500/50 dark:bg-blue-500/15 dark:text-blue-200"
                  : "border-slate-200/70 dark:border-[#2e2e33] hover:bg-slate-50 dark:hover:bg-neutral-800/60"
              }`}
            >
              <input
                type="checkbox"
                checked={noCd}
                onChange={(e) => {
                  setNoCd(e.target.checked);
                  sendRaw(e.target.checked ? "server: cd 0\nserver: clear_cd" : "server: cd 1");
                }}
              />
              <span>全局无 CD</span>
            </label>
          </div>

          {/* Damage Ratio & Speed Ratio Controls */}
          <div className="mt-4 pt-4 border-t border-slate-100 dark:border-[#2a2a2e] grid grid-cols-1 md:grid-cols-2 gap-3">
            {/* Damage Ratio */}
            <div className="rounded-xl border border-slate-200/80 bg-slate-50/60 dark:border-[#2e2e33] dark:bg-[#151518] p-3 space-y-2.5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 text-[12.5px] font-semibold text-slate-800 dark:text-[#f3f3f5]">
                  <Flame className="h-4 w-4 text-amber-500 shrink-0" />
                  <span>伤害倍率</span>
                  <span className="text-[11px] font-normal text-slate-400 dark:text-[#71717a]">(0.1 ~ 20.0)</span>
                </div>
                <Badge tone={Math.abs((combat.damageRatio ?? 1) - 1) > 0.01 ? "amber" : "neutral"} className="font-mono tabular-nums">
                  {formatRatio(combat.damageRatio ?? 1.0)}x
                </Badge>
              </div>
              <div className="flex items-center gap-2.5">
                <input
                  type="range"
                  min={0.1}
                  max={20.0}
                  step={0.1}
                  value={clampRatio(Number(combat.damageRatio ?? 1.0), 0.1, 20.0, 1.0)}
                  onChange={(e) => {
                    const v = clampRatio(parseFloat(e.target.value), 0.1, 20.0, 1.0);
                    setCombat((c: any) => ({ ...c, damageRatio: v }));
                    setDamageRatioInput(formatRatio(v));
                  }}
                  onPointerUp={(e) => commitDamageRatio(parseFloat((e.target as HTMLInputElement).value))}
                  onKeyUp={(e) => {
                    if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"].includes(e.key)) {
                      commitDamageRatio(parseFloat((e.target as HTMLInputElement).value));
                    }
                  }}
                  className="flex-1 h-1.5 cursor-pointer"
                />
                <Input
                  type="number"
                  min={0.1}
                  max={20.0}
                  step={0.1}
                  value={damageRatioInput}
                  onChange={(e) => setDamageRatioInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") commitDamageRatio(parseFloat(damageRatioInput));
                  }}
                  className="w-16 h-[30px] px-2 text-center font-mono text-[12px] tabular-nums"
                />
                <Btn size="sm" onClick={() => commitDamageRatio(parseFloat(damageRatioInput))}>
                  应用
                </Btn>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                {DAMAGE_PRESETS.map((preset) => {
                  const active = Math.abs((combat.damageRatio ?? 1.0) - preset) < 0.01;
                  return (
                    <button
                      key={preset}
                      onClick={() => commitDamageRatio(preset)}
                      className={`rounded-lg px-2.5 py-1 text-[11.5px] font-mono font-medium transition-colors ${
                        active
                          ? "bg-blue-600 text-white shadow-sm"
                          : "bg-white text-slate-600 border border-slate-200/90 hover:bg-slate-100 dark:bg-[#242428] dark:text-[#d4d4d8] dark:border-[#34343a] dark:hover:bg-[#2f2f35]"
                      }`}
                    >
                      {preset}x
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Speed Ratio */}
            <div className="rounded-xl border border-slate-200/80 bg-slate-50/60 dark:border-[#2e2e33] dark:bg-[#151518] p-3 space-y-2.5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 text-[12.5px] font-semibold text-slate-800 dark:text-[#f3f3f5]">
                  <Gauge className="h-4 w-4 text-blue-500 shrink-0" />
                  <span>移速倍率</span>
                  <span className="text-[11px] font-normal text-slate-400 dark:text-[#71717a]">(0.2 ~ 5.0)</span>
                </div>
                <Badge tone={Math.abs((combat.speedRatio ?? 1) - 1) > 0.01 ? "blue" : "neutral"} className="font-mono tabular-nums">
                  {formatRatio(combat.speedRatio ?? 1.0)}x
                </Badge>
              </div>
              <div className="flex items-center gap-2.5">
                <input
                  type="range"
                  min={0.2}
                  max={5.0}
                  step={0.1}
                  value={clampRatio(Number(combat.speedRatio ?? 1.0), 0.2, 5.0, 1.0)}
                  onChange={(e) => {
                    const v = clampRatio(parseFloat(e.target.value), 0.2, 5.0, 1.0);
                    setCombat((c: any) => ({ ...c, speedRatio: v }));
                    setSpeedRatioInput(formatRatio(v));
                  }}
                  onPointerUp={(e) => commitSpeedRatio(parseFloat((e.target as HTMLInputElement).value))}
                  onKeyUp={(e) => {
                    if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"].includes(e.key)) {
                      commitSpeedRatio(parseFloat((e.target as HTMLInputElement).value));
                    }
                  }}
                  className="flex-1 h-1.5 cursor-pointer"
                />
                <Input
                  type="number"
                  min={0.2}
                  max={5.0}
                  step={0.1}
                  value={speedRatioInput}
                  onChange={(e) => setSpeedRatioInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") commitSpeedRatio(parseFloat(speedRatioInput));
                  }}
                  className="w-16 h-[30px] px-2 text-center font-mono text-[12px] tabular-nums"
                />
                <Btn size="sm" onClick={() => commitSpeedRatio(parseFloat(speedRatioInput))}>
                  应用
                </Btn>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                {SPEED_PRESETS.map((preset) => {
                  const active = Math.abs((combat.speedRatio ?? 1.0) - preset) < 0.01;
                  return (
                    <button
                      key={preset}
                      onClick={() => commitSpeedRatio(preset)}
                      className={`rounded-lg px-2.5 py-1 text-[11.5px] font-mono font-medium transition-colors ${
                        active
                          ? "bg-blue-600 text-white shadow-sm"
                          : "bg-white text-slate-600 border border-slate-200/90 hover:bg-slate-100 dark:bg-[#242428] dark:text-[#d4d4d8] dark:border-[#34343a] dark:hover:bg-[#2f2f35]"
                      }`}
                    >
                      {preset}x
                    </button>
                  );
                })}
              </div>
            </div>
          </div>

          <div className="mt-4 pt-3 border-t border-slate-100 dark:border-[#2a2a2e] flex flex-wrap items-center gap-3 text-[12.5px]">
            <Btn onClick={() => sendRaw("server: clear_cd")}>立即清 CD</Btn>
            <Btn variant="danger" onClick={() => sendRaw("server: suicide")}>自杀测试</Btn>
            <div className="h-4 w-px bg-slate-200 dark:bg-[#2e2e33]" />
            <span className="text-slate-600 dark:text-[#a1a1aa]">时间快进(秒):</span>
            <Input value={ffSec} onChange={(e) => setFfSec(e.target.value)} className="w-24 py-1" />
            <Btn
              onClick={async () => {
                try {
                  const m = await api.invoke<string>("qagm_fast_forward", { baseUrl: settings.bridge_url, seconds: ffSec });
                  setToast({ ok: true, msg: m });
                } catch (e: any) {
                  setToast({ ok: false, msg: String(e) });
                }
              }}
            >
              <FastForward className="h-3.5 w-3.5" /> 快进并同步
            </Btn>
            <Btn size="sm" onClick={() => sendRaw("client: mute all 1")}>全部静音</Btn>
            <Btn size="sm" onClick={() => sendRaw("client: mute all 0")}>取消静音</Btn>
          </div>
        </Card>
      )}

      {/* Tab: NPC & Entities */}
      {tab === "npc" && (
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
          <Card className="flex flex-col min-h-[340px]">
            <SectionHeader
              title="场景 NPC 与实体"
              right={
                <div className="flex gap-1.5">
                  <Btn
                    size="sm"
                    onClick={async () => {
                      try {
                        const list = await api.invoke<any[]>("qagm_npc_list", {
                          baseUrl: settings.bridge_url,
                          filter: npcFilter,
                          selfRid: status?.roleRid || "",
                        });
                        setNpcs(list);
                      } catch (e: any) {
                        setToast({ ok: false, msg: String(e) });
                      }
                    }}
                  >
                    刷新 NPC
                  </Btn>
                  <Btn
                    size="sm"
                    onClick={async () => {
                      const list = await api.invoke<any[]>("qagm_entities", { baseUrl: settings.bridge_url });
                      setEntities(list);
                    }}
                  >
                    刷新实体
                  </Btn>
                </div>
              }
            />
            <Input placeholder="筛选 NPC..." value={npcFilter} onChange={(e) => setNpcFilter(e.target.value)} className="mb-2 py-1" />
            <div className="flex-1 overflow-y-auto space-y-1">
              {npcs.map((n) => (
                <div key={n.rid} className="flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 hover:bg-slate-50 dark:hover:bg-neutral-800/60 text-[12px]">
                  <button
                    onClick={async () => {
                      const d = await api.invoke<any>("qagm_npc_detail", {
                        baseUrl: settings.bridge_url,
                        rid: n.rid,
                        attrFilter: "",
                      });
                      setNpcDetail(d);
                      const vals: Record<number, string> = {};
                      (d.attrs || []).forEach((a: any) => { vals[a.attrId] = a.value; });
                      setAttrVals(vals);
                    }}
                    className="font-medium text-left truncate hover:text-blue-600"
                  >
                    {n.name} <span className="font-mono text-slate-400">({n.rid})</span>
                  </button>
                  <div className="flex gap-1 shrink-0">
                    <Btn size="sm" onClick={() => sendRaw(`client: npcdbg tp ${n.rid}`)}>飞去</Btn>
                    <Btn size="sm" onClick={() => sendRaw(`server: mon_drag_to_actor ${n.rid}`)}>拉来</Btn>
                  </div>
                </div>
              ))}
              {entities.length > 0 && (
                <div className="pt-2 mt-2 border-t border-slate-100 dark:border-[#2a2a2e]">
                  <div className="text-[11px] font-semibold text-slate-400 dark:text-[#71717a] mb-1">附近实体 ({entities.length})</div>
                  {entities.map((e) => (
                    <div key={e.rid} className="text-[11.5px] text-slate-500 dark:text-[#a1a1aa] py-0.5">
                      {e.name} (TID {e.tid} · 阶段 {e.stage} · {e.distance}m)
                    </div>
                  ))}
                </div>
              )}
            </div>
          </Card>

          <Card className="flex flex-col min-h-[340px]">
            <SectionHeader title="NPC 属性与 Buff 调试" subtitle={npcDetail ? `${npcDetail.name} (TID ${npcDetail.tid})` : ""} />
            {npcDetail ? (
              <>
                <div className="flex items-center gap-1.5 mb-2 text-[12px]">
                  <Input
                    placeholder="Buff TID"
                    value={settings.last_buff_tid}
                    onChange={(e) => setSettings({ ...settings, last_buff_tid: e.target.value })}
                    className="w-24 py-1"
                  />
                  <Input
                    placeholder="ms"
                    value={settings.last_buff_ms}
                    onChange={(e) => setSettings({ ...settings, last_buff_ms: e.target.value })}
                    className="w-20 py-1"
                  />
                  <Btn size="sm" variant="primary" onClick={() => sendRaw(`server: add_buff ${settings.last_buff_tid} ${npcDetail.rid} ${settings.last_buff_ms}`)}>
                    挂 Buff
                  </Btn>
                  <Btn size="sm" onClick={() => sendRaw(`server: del_buff ${settings.last_buff_tid} ${npcDetail.rid}`)}>清 Buff</Btn>
                </div>
                <div className="flex-1 overflow-y-auto space-y-1 text-[12px]">
                  {(npcDetail.attrs || []).map((a: any) => (
                    <div key={a.attrId} className="flex items-center justify-between gap-2 py-0.5">
                      <span className="truncate">{a.label} ({a.attrId})</span>
                      {a.editable ? (
                        <div className="flex items-center gap-1 shrink-0">
                          <Input
                            value={attrVals[a.attrId] ?? a.value}
                            onChange={(e) => setAttrVals({ ...attrVals, [a.attrId]: e.target.value })}
                            className="w-24 py-0.5 text-[11.5px]"
                          />
                          <Btn
                            size="sm"
                            onClick={async () => {
                              const line = await api.invoke<string>("qagm_npc_set_attr", {
                                baseUrl: settings.bridge_url,
                                rid: npcDetail.rid,
                                attr: a,
                                newVal: attrVals[a.attrId] ?? a.value,
                              });
                              setGmLogs((p) => [...p, line]);
                            }}
                          >
                            改
                          </Btn>
                        </div>
                      ) : (
                        <span className="font-mono text-slate-400">{a.value}</span>
                      )}
                    </div>
                  ))}
                </div>
              </>
            ) : (
              <div className="m-auto text-[12.5px] text-slate-400">请在左侧点击一个 NPC 查看属性</div>
            )}
          </Card>
        </div>
      )}

      {/* Tab: Mission & CS */}
      {tab === "mission" && (
        <Card>
          <SectionHeader
            title="任务与剧情演出 (Cutscene)"
            subtitle={missionSummary}
            right={
              <div className="flex gap-2">
                <Btn
                  size="sm"
                  onClick={async () => {
                    try {
                      const [m, cs] = await api.invoke<[any, any]>("qagm_missions", { baseUrl: settings.bridge_url });
                      setMissions(m.items || []);
                      setMissionSummary(m.summary || "");
                      setCutscene(cs);
                    } catch (e: any) {
                      setToast({ ok: false, msg: String(e) });
                    }
                  }}
                >
                  刷新任务
                </Btn>
                <Btn
                  size="sm"
                  variant="primary"
                  onClick={async () => {
                    const r = await api.invoke<any>("qagm_skip_cs", { baseUrl: settings.bridge_url });
                    setToast({ ok: !!r.ok, msg: r.msg || r.error || "已尝试跳过演出" });
                  }}
                >
                  跳过当前演出 (CS)
                </Btn>
              </div>
            }
          />
          <div className="flex flex-wrap items-center gap-2 mb-3">
            <Input value={questId} onChange={(e) => setQuestId(e.target.value)} placeholder="任务 ID" className="w-28 py-1" />
            <Btn size="sm" onClick={() => sendRaw(`server: quest_accept ${questId}`)}>接取</Btn>
            <Btn size="sm" onClick={() => sendRaw(`server: quest_step ${questId} 1`)}>完成步</Btn>
            <Btn size="sm" onClick={() => sendRaw(`server: quest_commit ${questId} 1`)}>提交</Btn>
            <Btn size="sm" variant="danger" onClick={() => sendRaw(`server: quest_reset ${questId}`)}>重置</Btn>
            {cutscene?.playing && <Badge tone="amber">演出播放中: {cutscene.names}</Badge>}
          </div>
          <div className="max-h-56 overflow-y-auto divide-y divide-slate-100 dark:divide-[#27272b]">
            {missions.map((m, idx) => (
              <div key={idx} className="flex items-center gap-2 py-1.5 text-[12px]">
                <Badge tone={m.trk ? "blue" : "neutral"}>{m.st}</Badge>
                <span className="font-medium">{m.n}</span>
                <span className="font-mono text-slate-400">GID {m.gid} · Step {m.step}</span>
              </div>
            ))}
          </div>
        </Card>
      )}

      {/* Tab: Monitor & LLM */}
      {tab === "monitor" && (
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
          <Card className="flex flex-col min-h-[310px]">
            <SectionHeader
              title="属性 / 货币 / 道具变化监控"
              right={
                <Btn
                  size="sm"
                  variant={monitorOn ? "danger" : "primary"}
                  onClick={async () => {
                    const next = !monitorOn;
                    setMonitorOn(next);
                    if (next) { setMonitorItems([]); setMonitorSeq(0); }
                    await api.invoke("qagm_monitor", { baseUrl: settings.bridge_url, enable: next, since: next ? 0 : null });
                  }}
                >
                  {monitorOn ? "停止监控" : "开启监控"}
                </Btn>
              }
            />
            <div className="flex-1 overflow-y-auto font-mono text-[11.5px] space-y-1">
              {monitorItems.map((it, i) => (
                <div key={i} className={it.delta >= 0 ? "text-emerald-600 dark:text-emerald-400" : "text-rose-500"}>
                  [{it.kind}] {it.target}: {it.before} → {it.after} ({it.delta >= 0 ? `+${it.delta}` : it.delta})
                </div>
              ))}
            </div>
          </Card>
          <Card className="flex flex-col min-h-[310px]">
            <SectionHeader
              title="LLM 行为动词"
              right={
                <Btn
                  size="sm"
                  onClick={async () => {
                    const r = await api.invoke<any>("qagm_llm_verbs", { baseUrl: settings.bridge_url, after: llmSeq });
                    setLlmSeq(r.lastSeq || llmSeq);
                    if (r.items?.length) setLlmItems((p) => [...p.slice(-400), ...r.items]);
                  }}
                >
                  拉取最新
                </Btn>
              }
            />
            <div className="flex-1 overflow-y-auto text-[12px] space-y-1">
              {llmItems.map((v, i) => (
                <div key={i} className="text-slate-600 dark:text-neutral-300">
                  [{v.timestamp}] <span className="font-semibold">{v.sourceName}</span> → {v.targetName} ({v.actionType}) {v.content}
                </div>
              ))}
            </div>
          </Card>
        </div>
      )}

      <LogPanel title="GM 指令回执日志" lines={gmLogs} onClear={() => setGmLogs([])} fill />
    </div>
  );
}
