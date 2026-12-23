import { useEffect, useRef, useState } from "react";
import {
  GitBranch,
  RefreshCw,
  Zap,
  Trash2,
  Save,
  FolderOpen,
  Square,
  ShieldCheck,
  FileCode2,
  Package,
  BookOpen,
  Terminal,
  AlertTriangle,
  Info,
} from "lucide-react";
import { api } from "../api";
import {
  Badge,
  Btn,
  Card,
  EmptyState,
  LogPanel,
  PageHeader,
  SectionHeader,
  ToastBanner,
  type Tone,
} from "../components/ui";

type DetailTab = "patches" | "templates" | "guide";

const OVERALL_META: Record<string, { tone: Tone; label: string }> = {
  installed: { tone: "green", label: "已完整接入" },
  partial: { tone: "amber", label: "部分接入（建议重新一键接入）" },
  legacy: { tone: "amber", label: "检测到旧手改版本（建议先还原再托管）" },
  not_installed: { tone: "neutral", label: "未接入" },
  conflict: { tone: "red", label: "存在锚点冲突（已阻止写入）" },
  error: { tone: "red", label: "未配置工程" },
};

const PATCH_STATUS_META: Record<string, { tone: Tone; label: string }> = {
  applied: { tone: "green", label: "已接入" },
  applied_upstream: { tone: "green", label: "上游已含" },
  applied_legacy: { tone: "amber", label: "旧手改版" },
  pending: { tone: "blue", label: "待接入 (锚点 OK)" },
  conflict: { tone: "red", label: "锚点失配" },
  missing: { tone: "red", label: "文件缺失" },
};

const TPL_STATUS_META: Record<string, { tone: Tone; label: string }> = {
  synced: { tone: "green", label: "已同步" },
  modified: { tone: "amber", label: "本地已改" },
  missing: { tone: "neutral", label: "未释放" },
  template_missing: { tone: "red", label: "模板缺失" },
};

export default function SkillTestPage({
  workspaceKey,
  onStatusChange,
}: {
  workspaceKey?: string;
  onStatusChange?: (overall: string) => void;
}) {
  const [data, setData] = useState<any>(null);
  const [detailTab, setDetailTab] = useState<DetailTab>("patches");

  const [syncFirst, setSyncFirst] = useState(false);
  const [compileAfter, setCompileAfter] = useState(true);
  const [overwriteBt, setOverwriteBt] = useState(false);
  const [keepBtOnUninstall, setKeepBtOnUninstall] = useState(true);

  const [busy, setBusy] = useState(false);
  const [streaming, setStreaming] = useState(false);
  const [progress, setProgress] = useState<{ fraction: number; stage: string } | null>(null);
  const [logs, setLogs] = useState<string[]>([]);
  const [toast, setToast] = useState<{ ok: boolean; msg: string } | null>(null);

  const refreshStatus = (includeP4 = true) => {
    setBusy(true);
    api.invoke("skilltest_status", { includeP4 });
  };

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | null = null;
    (async () => {
      const fn = await api.listen<any>("skilltest://event", (ev) => {
        const p = ev.payload;
        if (p.type === "status") {
          setBusy(false);
          if (p.ok) {
            setData(p.data);
            onStatusChange?.(p.data?.overall || "");
            if (!p.data?.ok && p.data?.error) {
              setToast({ ok: false, msg: p.data.error });
            }
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "dry_run") {
          setBusy(false);
          if (p.ok) {
            if (p.data?.status) {
              setData(p.data.status);
              onStatusChange?.(p.data.status?.overall || "");
            }
            setToast({
              ok: !!p.data?.can_apply,
              msg: p.data?.message || (p.data?.can_apply ? "锚点预检通过" : "存在锚点冲突"),
            });
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "sync_bt") {
          setBusy(false);
          if (p.ok) {
            if (p.data?.status) {
              setData(p.data.status);
              onStatusChange?.(p.data.status?.overall || "");
            }
            setToast({
              ok: !!p.data?.ok,
              msg: p.data?.ok ? p.data.message || "已存回模板库" : p.data?.error || "同步模板失败",
            });
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "log") {
          setLogs((prev) => [...prev.slice(-1500), p.line]);
        } else if (p.type === "progress") {
          setProgress(p.data);
        } else if (p.type === "stream_done") {
          setStreaming(false);
          setBusy(false);
          setProgress(null);
          setToast({ ok: !!p.ok, msg: p.ok ? p.message : p.error });
          api.invoke("skilltest_status", { includeP4: true });
        }
      });
      if (!alive) {
        fn();
        return;
      }
      unlisten = fn;
      refreshStatus(true);
    })();
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  // Reload status automatically when workspace changes in Settings
  const prevWsRef = useRef(workspaceKey);
  useEffect(() => {
    if (prevWsRef.current !== workspaceKey) {
      prevWsRef.current = workspaceKey;
      refreshStatus(true);
    }
  }, [workspaceKey]);

  const runApply = (forceSyncFirst: boolean) => {
    setStreaming(true);
    setBusy(true);
    setProgress({ fraction: 0.02, stage: "准备接入..." });
    setLogs([]);
    api.invoke("skilltest_apply", {
      syncFirst: forceSyncFirst,
      compileAfter,
      overwriteBt,
    });
  };

  const runUninstall = () => {
    const ok = window.confirm(
      "将自动备份后 p4 revert 专属隔离 CL 中的 6 个受控文件，并清理新增测试脚本与预设资产（" +
        (keepBtOnUninstall ? "保留工程内 bt_skill_test.asset" : "同时移除 bt_skill_test.asset") +
        "）。\n还原后即可无冲突执行 P4 更新，后续随时可再次一键接入。确认继续？",
    );
    if (!ok) return;
    setStreaming(true);
    setBusy(true);
    setProgress({ fraction: 0.05, stage: "准备还原..." });
    setLogs([]);
    api.invoke("skilltest_uninstall", {
      keepBt: keepBtOnUninstall,
      deleteEmptyCl: true,
      compileAfter,
    });
  };

  const runSyncBt = () => {
    const ok = window.confirm(
      "将把当前 Unity 工程中的 bt_skill_test.asset 与 .meta 保存为工具台默认模板（旧模板会自动时间戳备份到本机数据目录）。确认继续？",
    );
    if (!ok) return;
    setBusy(true);
    api.invoke("skilltest_sync_bt");
  };

  const ov = OVERALL_META[data?.overall || ""] || { tone: "neutral" as Tone, label: data ? data.overall : "扫描中" };
  const iso = data?.isolated_cl;
  const mcp = data?.mcp || {};
  const patches: any[] = data?.patches || [];
  const templates: any[] = data?.templates || [];
  const otherCls: string[] = data?.other_cl_files || [];
  const disabledActions = busy || streaming || !data?.ok || !data?.template_ready;

  return (
    <div className="flex flex-1 flex-col gap-4 min-h-0">
      <PageHeader
        icon={<GitBranch className="h-5 w-5" />}
        title="测试行为树"
        subtitle="单机模式技能/法宝测试行为树 (bt_skill_test) · 语义锚点最小侵入补丁 · 专属隔离 CL 防误提"
        badges={
          data && (
            <>
              <Badge tone={ov.tone} dot>{ov.label}</Badge>
              {iso ? (
                <Badge tone="purple">隔离 CL {iso.change} · {iso.file_count} 文件 · [LOCAL·勿提]</Badge>
              ) : (
                <Badge tone="neutral">未建隔离 CL</Badge>
              )}
              <Badge tone={mcp.editor_connected ? "green" : "neutral"} dot>
                {mcp.editor_connected ? (mcp.is_compiling ? "Unity 编译中" : "Unity MCP 就绪") : "Unity MCP 离线"}
              </Badge>
            </>
          )
        }
        actions={
          streaming ? (
            <Btn variant="danger" onClick={() => api.invoke("skilltest_cancel")}>
              <Square className="h-3.5 w-3.5" /> 中止
            </Btn>
          ) : (
            <>
              <Btn disabled={busy || !data?.ok} onClick={() => { setBusy(true); api.invoke("skilltest_dry_run"); }}>
                <ShieldCheck className="h-3.5 w-3.5" /> 仅做锚点预检
              </Btn>
              <Btn disabled={busy} onClick={() => refreshStatus(true)}>
                <RefreshCw className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} /> 刷新状态
              </Btn>
            </>
          )
        }
      />

      <ToastBanner toast={toast} onClose={() => setToast(null)} />

      {/* Contextual Alerts */}
      {otherCls.length > 0 && (
        <div className="flex items-center gap-2.5 rounded-xl border border-amber-300/90 bg-amber-50/80 px-3.5 py-2 text-[12px] text-amber-800 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-300 shrink-0">
          <AlertTriangle className="h-4 w-4 shrink-0" />
          <span>
            以下受控文件已在其他非隔离 CL 检出，为防污染业务提交已禁止强改：
            <strong className="font-mono ml-1">{otherCls.join("、")}</strong>
          </span>
        </div>
      )}

      {data?.stale_count > 0 && (
        <div className="flex items-center gap-2.5 rounded-xl border border-blue-200/90 bg-blue-50/70 px-3.5 py-2 text-[12px] text-blue-800 dark:border-blue-500/30 dark:bg-blue-500/10 dark:text-blue-300 shrink-0">
          <Info className="h-4 w-4 shrink-0" />
          <span>
            检测到 <strong>{data.stale_count}</strong> 个受控文件落后于 P4 #head，推荐点击下方「同步最新 P4 并重新接入」自动避开冲突。
          </span>
        </div>
      )}

      {/* Streaming Progress Bar */}
      {progress && (
        <Card className="border-blue-200 dark:border-blue-500/30 shrink-0">
          <div className="flex items-center justify-between text-[12px] mb-1.5 tabular-nums">
            <span className="font-semibold text-blue-700 dark:text-blue-300">{progress.stage}</span>
            <span className="text-slate-500 dark:text-[#a1a1aa]">{Math.round((progress.fraction || 0) * 100)}%</span>
          </div>
          <div className="h-2 w-full rounded-full bg-slate-200 dark:bg-[#27272b] overflow-hidden">
            <div
              className="h-full rounded-full bg-gradient-to-r from-blue-500 to-indigo-500 transition-all duration-200"
              style={{ width: `${Math.min(100, Math.max(0, (progress.fraction || 0) * 100))}%` }}
            />
          </div>
        </Card>
      )}

      {/* Top Action & Options Bar */}
      <Card className="shrink-0 space-y-3">
        <div className="flex flex-wrap items-center gap-2">
          <Btn variant="primary" disabled={disabledActions} onClick={() => runApply(syncFirst)}>
            <Zap className="h-3.5 w-3.5" /> 一键接入当前工程
          </Btn>
          <Btn disabled={disabledActions} onClick={() => runApply(true)}>
            <RefreshCw className="h-3.5 w-3.5" /> 同步最新 P4 并重新接入
          </Btn>
          <Btn variant="danger" disabled={busy || streaming || !data?.ok} onClick={runUninstall}>
            <Trash2 className="h-3.5 w-3.5" /> 一键还原
          </Btn>
          <div className="h-4 w-px bg-slate-200 dark:bg-[#2e2e33] mx-1 hidden sm:block" />
          <Btn size="sm" disabled={busy || streaming || !data?.ok} onClick={runSyncBt}>
            <Save className="h-3.5 w-3.5" /> 工程最新 bt_skill_test 存回模板
          </Btn>
          {data?.template_root && (
            <Btn size="sm" variant="ghost" onClick={() => api.invoke("reveal_path", { path: data.template_root })}>
              <FolderOpen className="h-3.5 w-3.5" /> 模板目录
            </Btn>
          )}
          {data?.bt_modified_in_project && (
            <Badge tone="amber">工程内 bt_skill_test.asset 有本地修改</Badge>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-x-5 gap-y-1.5 pt-2 border-t border-slate-100 dark:border-[#2a2a2e] text-[12px] text-slate-600 dark:text-[#d4d4d8]">
          <label className="inline-flex items-center gap-1.5 cursor-pointer">
            <input type="checkbox" checked={syncFirst} onChange={(e) => setSyncFirst(e.target.checked)} />
            <span>接入前同步 6 个受控文件到最新 P4 基线</span>
          </label>
          <label className="inline-flex items-center gap-1.5 cursor-pointer">
            <input type="checkbox" checked={compileAfter} onChange={(e) => setCompileAfter(e.target.checked)} />
            <span>接入/还原后自动触发 Unity MCP 编译验收</span>
          </label>
          <label className="inline-flex items-center gap-1.5 cursor-pointer">
            <input type="checkbox" checked={overwriteBt} onChange={(e) => setOverwriteBt(e.target.checked)} />
            <span>强制用模板覆盖本地 bt_skill_test.asset</span>
          </label>
          <label className="inline-flex items-center gap-1.5 cursor-pointer">
            <input type="checkbox" checked={keepBtOnUninstall} onChange={(e) => setKeepBtOnUninstall(e.target.checked)} />
            <span>一键还原时保留 bt_skill_test.asset</span>
          </label>
        </div>
      </Card>

      {/* Sub-tabs */}
      <div className="flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="inline-flex flex-wrap rounded-xl bg-slate-200/70 dark:bg-[#18181a] dark:border dark:border-[#2a2a2e] p-1 gap-1">
          {[
            { id: "patches" as const, label: `受控代码语义锚点 (${patches.length})`, icon: <FileCode2 className="h-3.5 w-3.5" /> },
            { id: "templates" as const, label: `独立模板文件包 (${templates.length})`, icon: <Package className="h-3.5 w-3.5" /> },
            { id: "guide" as const, label: "防报错流程指引", icon: <BookOpen className="h-3.5 w-3.5" /> },
          ].map((t) => (
            <button
              key={t.id}
              onClick={() => setDetailTab(t.id)}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-[12.5px] font-medium transition-all ${
                detailTab === t.id
                  ? "bg-white text-slate-900 shadow-sm dark:bg-[#2c2c31] dark:text-[#f3f3f5]"
                  : "text-slate-600 hover:text-slate-900 dark:text-[#a1a1aa] dark:hover:text-[#f3f3f5]"
              }`}
            >
              {t.icon} {t.label}
            </button>
          ))}
        </div>
        <span className="text-[11.5px] text-slate-400 dark:text-[#71717a]">
          任一锚点失配将全量中止且零写入，绝不留半截补丁导致 Unity 编译报错
        </span>
      </div>

      {/* Main Split Workspace */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-3.5 flex-1 min-h-0">
        {/* Left Detail Panel */}
        <Card className="lg:col-span-7 flex flex-col min-h-0 overflow-hidden">
          {!data?.ok && data?.error ? (
            <EmptyState
              icon={<GitBranch className="h-5 w-5" />}
              title="无法扫描测试行为树状态"
              hint={data.error}
            />
          ) : detailTab === "patches" ? (
            <>
              <SectionHeader
                icon={<FileCode2 className="h-4 w-4" />}
                title="受控代码语义锚点补丁"
                subtitle="归口专属 [LOCAL·勿提] 隔离 CL，按方法/字段语义注入"
              />
              <div className="flex-1 min-h-0 overflow-y-auto divide-y divide-slate-100 dark:divide-[#27272b] pr-1">
                {patches.map((r) => {
                  const stMeta = PATCH_STATUS_META[r.status] || { tone: "neutral" as Tone, label: r.status };
                  const revTxt = r.have_rev ? `#${r.have_rev}${r.head_rev ? "/" + r.head_rev : ""}` : "—";
                  const clTxt = r.p4_action ? `${r.p4_action} · CL ${r.p4_change || "default"}` : "未检出";
                  return (
                    <div key={r.rel} className="py-2.5 flex items-start justify-between gap-3">
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2 flex-wrap">
                          <span className="text-[12.5px] font-semibold text-slate-800 dark:text-[#f3f3f5]">{r.name}</span>
                          <Badge tone={stMeta.tone}>{stMeta.label}</Badge>
                          {r.stale && <Badge tone="blue">落后 {revTxt}</Badge>}
                          {r.in_other_cl && <Badge tone="amber">其他 CL</Badge>}
                        </div>
                        <div className="mt-0.5 text-[11.5px] text-slate-600 dark:text-[#d4d4d8]">{r.detail}</div>
                        <div className="mt-0.5 font-mono text-[11px] text-slate-400 dark:text-[#71717a] truncate" title={r.rel}>
                          {r.rel}
                        </div>
                      </div>
                      <div className="text-right shrink-0 font-mono text-[11px] text-slate-500 dark:text-[#a1a1aa] tabular-nums">
                        <div>{revTxt}</div>
                        <div className="text-slate-400 dark:text-[#71717a]">{clTxt}</div>
                      </div>
                    </div>
                  );
                })}
              </div>
            </>
          ) : detailTab === "templates" ? (
            <>
              <SectionHeader
                icon={<Package className="h-4 w-4" />}
                title="独立模板文件包"
                subtitle="新增资产与 partial 扩展脚本，不与主干受控代码产生冲突"
              />
              <div className="flex-1 min-h-0 overflow-y-auto divide-y divide-slate-100 dark:divide-[#27272b] pr-1">
                {templates.map((t) => {
                  const stMeta = TPL_STATUS_META[t.status] || { tone: "neutral" as Tone, label: t.status };
                  return (
                    <div key={t.rel} className="py-2 flex items-center justify-between gap-3">
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2 flex-wrap">
                          <span className="text-[12.5px] font-medium text-slate-800 dark:text-[#f3f3f5]">{t.label}</span>
                          <Badge tone={stMeta.tone}>{stMeta.label}</Badge>
                          {t.is_bt && <Badge tone="purple">可迭代资产</Badge>}
                        </div>
                        <div className="mt-0.5 font-mono text-[11px] text-slate-400 dark:text-[#71717a] truncate" title={t.rel}>
                          {t.rel}
                        </div>
                      </div>
                      <span className="font-mono text-[11.5px] text-slate-500 dark:text-[#a1a1aa] shrink-0 tabular-nums">
                        {t.size_text}
                      </span>
                    </div>
                  );
                })}
              </div>
            </>
          ) : (
            <div className="flex-1 min-h-0 overflow-y-auto space-y-2.5 pr-1">
              <SectionHeader icon={<BookOpen className="h-4 w-4" />} title="更新 P4 防报错推荐流程" />
              {[
                {
                  step: "1. 日常更新整个 P4 工程前",
                  body: "点「一键还原」撤回 6 个受控文件的本地补丁（自动备份并默认保留你的 bt_skill_test.asset）→ 正常执行整库 p4 sync（零冲突）→ 更新完再点「一键接入当前工程」。",
                },
                {
                  step: "2. 只想追平这 6 个文件最新版本",
                  body: "直接点「同步最新 P4 并重新接入」，工具会自动完成：备份撤销旧补丁 → 同步最新 #head → 锚点预检 → 重新注入 → Unity MCP 自动编译验收。",
                },
                {
                  step: "3. 防止误提交到主干",
                  body: "本工具创建的专属隔离 CL 描述带 [LOCAL·勿提] 标记，提交工具（SubmitTool）会自动拦截并禁止提交或提测，杜绝手滑误提。",
                },
                {
                  step: "4. 迭代行为树后持久化保存",
                  body: "在 Unity 里修改完 bt_skill_test.asset 后，点「工程最新 bt_skill_test 存回模板」即可永久保存到工具台模板库（旧模板会自动按时间戳备份）。",
                },
              ].map((item) => (
                <div
                  key={item.step}
                  className="rounded-xl border border-slate-200/80 bg-slate-50/70 dark:border-[#2e2e33] dark:bg-[#151518] p-3"
                >
                  <div className="text-[12.5px] font-semibold text-slate-800 dark:text-[#f3f3f5]">{item.step}</div>
                  <p className="mt-1 text-[12px] leading-5 text-slate-600 dark:text-[#a1a1aa]">{item.body}</p>
                </div>
              ))}
            </div>
          )}
        </Card>

        {/* Right Persistent Live Log */}
        <Card className="lg:col-span-5 flex flex-col gap-2.5 min-h-0 overflow-hidden">
          <SectionHeader
            icon={<Terminal className="h-4 w-4" />}
            title="实时执行日志"
            right={
              streaming || busy ? (
                <Badge tone="blue" dot>执行中</Badge>
              ) : (
                <Badge tone="neutral">就绪</Badge>
              )
            }
          />
          <LogPanel title="测试行为树输出日志" lines={logs} onClear={() => setLogs([])} fill />
        </Card>
      </div>
    </div>
  );
}
