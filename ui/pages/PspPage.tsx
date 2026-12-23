import { useEffect, useMemo, useRef, useState } from "react";
import {
  Server, RefreshCw, Lock, Unlock, Play, Square, RotateCw, UploadCloud, DownloadCloud, Terminal, Layers, Wrench, Star,
} from "lucide-react";
import { api } from "../api";
import { Badge, Btn, Card, EmptyState, Input, LogPanel, PageHeader, SectionHeader, Select, ToastBanner } from "../components/ui";

type PspFeatureTab = "upgrade" | "upload" | "ops";

const UPLOAD_MODES: { value: string; title: string; desc: string }[] = [
  { value: "reload", title: "上传并热更配置", desc: "增量传文件并热重载配置，不停服（推荐）" },
  { value: "restart", title: "上传并重启服务", desc: "增量传文件后完整重启目标私服进程" },
  { value: "only", title: "仅上传文件", desc: "只同步变更文件到服务器，不热更不重启" },
];

export default function PspPage({
  workspaceKey,
  onLockedChange,
}: {
  workspaceKey?: string;
  onLockedChange?: (l: boolean) => void;
}) {
  const [config, setConfig] = useState<any>(null);
  const [server, setServer] = useState("");
  const [status, setStatus] = useState<any>(null);
  const [featureTab, setFeatureTab] = useState<PspFeatureTab>("upgrade");

  // Feature A: Server Version Pull & Upgrade
  const [versions, setVersions] = useState<any[]>([]);
  const [versionFilter, setVersionFilter] = useState("");
  const [onlyMatched, setOnlyMatched] = useState(false);
  const [selectedVer, setSelectedVer] = useState("");
  const [upgradeMode, setUpgradeMode] = useState("keep");
  const [localCommit, setLocalCommit] = useState("");

  // Feature B: Upload Local Assets to Server
  const [uploadMode, setUploadMode] = useState("reload");
  const [skipSchemaCheck, setSkipSchemaCheck] = useState(false);
  const [forceAll, setForceAll] = useState(false);
  const [skipCombine, setSkipCombine] = useState(false);

  // Feature C: Ops Tools & Remote Shell
  const [cmdPara, setCmdPara] = useState("");
  const [execScript, setExecScript] = useState("");

  const [busy, setBusy] = useState(false);
  const [logs, setLogs] = useState<string[]>([]);
  const [toast, setToast] = useState<{ ok: boolean; msg: string } | null>(null);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | null = null;
    (async () => {
      const fn = await api.listen<any>("psp://event", (ev) => {
        const p = ev.payload;
        if (p.type === "config") {
          setBusy(false);
          if (p.ok) {
            setConfig(p.data);
            setServer((cur) => cur || p.data.last_server || p.data.servers?.[0]?.name || "");
            if (p.data.local_content_commit) setLocalCommit(p.data.local_content_commit);
            if (!p.data.psp_dir_exists || (p.data.servers || []).length === 0) {
              setToast({
                ok: false,
                msg: "未找到工作区 PSP 配置 (Server.xml)，请先在「设置」中配置 Unity 工程路径 (client\\unity)",
              });
            }
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "versions") {
          setBusy(false);
          if (p.ok) {
            const items = p.data.items || [];
            const commit = p.data.local_content_commit || "";
            setVersions(items);
            if (commit) setLocalCommit(commit);
            setSelectedVer((cur) => {
              if (cur && items.some((v: any) => v.name === cur)) return cur;
              if (commit) {
                const matched = items.find((v: any) => v.name.includes(`_${commit}_`));
                if (matched) return matched.name;
              }
              return items[0]?.name || "";
            });
            setToast({ ok: true, msg: `已拉取 ${items.length} 个远端版本` });
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "lock_renew") {
          if (p.ok) {
            setStatus((s: any) => (s ? { ...s, locked: p.data.locked, lock_owner: p.data.lock_owner } : s));
            onLockedChange?.(!!p.data.locked);
          }
        } else if (p.type === "status") {
          setStatus(p.data);
          onLockedChange?.(!!(p.data?.connected && p.data?.locked));
        } else if (p.type === "log") {
          setLogs((prev) => [...prev.slice(-1500), p.line]);
        } else if (p.type === "done") {
          setBusy(false);
          setToast({ ok: !!p.ok, msg: p.ok ? p.message : p.error });
        }
      });
      if (!alive) {
        fn();
        return;
      }
      unlisten = fn;
      setBusy(true);
      api.invoke("psp_config");
    })();
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  // Reload PSP config when workspace changes in Settings
  const prevWsRef = useRef(workspaceKey);
  useEffect(() => {
    if (prevWsRef.current !== workspaceKey) {
      prevWsRef.current = workspaceKey;
      setBusy(true);
      api.invoke("psp_config");
    }
  }, [workspaceKey]);

  // 15s lock heartbeat
  useEffect(() => {
    if (!status?.connected || !status?.locked || !server) return;
    const t = setInterval(() => api.invoke("psp_lock_renew", { server }), 15000);
    return () => clearInterval(t);
  }, [status?.connected, status?.locked, server]);

  const runStream = (args: string[], clearLog = true) => {
    setBusy(true);
    if (clearLog) setLogs([]);
    api.invoke("psp_stream", { args });
  };

  const filteredVersions = useMemo(() => {
    const q = versionFilter.trim().toLowerCase();
    return versions.filter((v) => {
      if (onlyMatched && localCommit && !v.name.includes(`_${localCommit}_`)) return false;
      if (q && !v.name.toLowerCase().includes(q) && !(v.category || "").toLowerCase().includes(q)) return false;
      return true;
    });
  }, [versions, versionFilter, onlyMatched, localCommit]);

  const matchedCount = useMemo(
    () => (localCommit ? versions.filter((v) => v.name.includes(`_${localCommit}_`)).length : 0),
    [versions, localCommit],
  );

  const buildUploadArgs = () => {
    const args = ["upload", "--server", server, "--mode", uploadMode];
    if (skipCombine) args.push("--skip-combine");
    if (skipSchemaCheck) args.push("--skip-schema-check");
    if (forceAll) args.push("--force-all");
    return args;
  };

  const uploadBtnLabel =
    uploadMode === "restart" ? "上传并重启服务" : uploadMode === "only" ? "仅上传文件" : "上传并热更配置";

  return (
    <div className="flex flex-1 flex-col gap-4 min-h-0">
      <PageHeader
        icon={<Server className="h-5 w-5" />}
        title="PSP 服务器版本"
        subtitle="Windows 原生 OpenSSH 无黑框私服运维 · 15 秒锁续租、服务器版本升级与本地资产上传"
        badges={
          status && (
            <>
              <Badge tone={status.service_state === "running" ? "green" : status.service_state === "partial" ? "amber" : "neutral"} dot>
                {!status.connected
                  ? "未连接"
                  : status.service_state === "running"
                    ? "服务运行中"
                    : status.service_state === "partial"
                      ? "部分进程停止"
                      : status.service_state === "stopped"
                        ? "服务已停止"
                        : "状态未知"}
              </Badge>
              {status.locked && <Badge tone="green">已上锁 (15s 自动续租)</Badge>}
            </>
          )
        }
        actions={
          busy ? (
            <Btn variant="danger" onClick={() => api.invoke("psp_cancel")}>
              <Square className="h-3.5 w-3.5" /> 中止
            </Btn>
          ) : (
            <Btn onClick={() => { setBusy(true); api.invoke("psp_config"); }}>
              <RefreshCw className="h-3.5 w-3.5" /> 加载配置
            </Btn>
          )
        }
      />

      <ToastBanner toast={toast} onClose={() => setToast(null)} />

      {/* Persistent Top Connection & Service Control Bar */}
      <Card className="shrink-0">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[12.5px] font-medium text-slate-500 dark:text-[#a1a1aa]">目标私服:</span>
          <Select value={server} onChange={(e) => setServer(e.target.value)} className="min-w-[190px]">
            {(config?.servers || []).length === 0 ? (
              <option value="">请先点击「加载配置」</option>
            ) : (
              (config?.servers || []).map((s: any) => (
                <option key={s.name} value={s.name}>{s.name}</option>
              ))
            )}
          </Select>
          <Btn variant="primary" disabled={busy || !server} onClick={() => runStream(["status", "--server", server, "--lock"])}>
            <Lock className="h-3.5 w-3.5" /> 连接并锁定
          </Btn>
          <Btn disabled={busy || !server} onClick={() => runStream(["status", "--server", server], false)}>刷新状态</Btn>
          <Btn
            disabled={!server}
            onClick={() => {
              api.invoke("psp_disconnect", { server });
              setStatus(null);
              onLockedChange?.(false);
            }}
          >
            <Unlock className="h-3.5 w-3.5" /> 断开
          </Btn>
          <div className="h-4 w-px bg-slate-200 dark:bg-[#2e2e33] mx-1" />
          <Btn size="sm" disabled={busy || !server} onClick={() => runStream(["service", "--server", server, "--action", "start"])}>
            <Play className="h-3.5 w-3.5" /> 启服
          </Btn>
          <Btn size="sm" disabled={busy || !server} onClick={() => runStream(["service", "--server", server, "--action", "stop"])}>
            <Square className="h-3.5 w-3.5" /> 停服
          </Btn>
          <Btn
            size="sm"
            variant="danger"
            disabled={busy || !server}
            onClick={() => {
              if (window.confirm(`确定要暴力重启 ${server} 吗？未落盘数据可能丢失。`)) {
                runStream(["service", "--server", server, "--action", "force-restart"]);
              }
            }}
          >
            <RotateCw className="h-3.5 w-3.5" /> 暴力重启
          </Btn>
        </div>

        {(status?.version_summary || status?.lock_owner || localCommit) && (
          <div className="mt-2.5 flex flex-wrap items-center gap-x-4 gap-y-1 rounded-xl bg-slate-50 dark:bg-[#151518] dark:border dark:border-[#2a2a2e] px-3 py-1.5 font-mono text-[11.5px] text-slate-600 dark:text-[#a1a1aa]">
            {status?.version_summary && (
              <span className="truncate">
                <span className="text-slate-400 dark:text-[#71717a] mr-1">远端版本:</span>
                {status.version_summary}
              </span>
            )}
            {status?.lock_owner && (
              <span>
                <span className="text-slate-400 dark:text-[#71717a] mr-1">持锁人:</span>
                {status.lock_owner}
              </span>
            )}
            {localCommit && (
              <span>
                <span className="text-slate-400 dark:text-[#71717a] mr-1">本地提交:</span>
                {localCommit}
              </span>
            )}
          </div>
        )}
      </Card>

      {/* Independent Feature Sub-tabs */}
      <div className="flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="inline-flex flex-wrap rounded-xl bg-slate-200/70 dark:bg-[#18181a] dark:border dark:border-[#2a2a2e] p-1 gap-1">
          {[
            { id: "upgrade" as const, label: "服务器版本升级", icon: <DownloadCloud className="h-3.5 w-3.5" /> },
            { id: "upload" as const, label: "上传本地资产", icon: <UploadCloud className="h-3.5 w-3.5" /> },
            { id: "ops" as const, label: "运维工具与 Shell", icon: <Wrench className="h-3.5 w-3.5" /> },
          ].map((t) => (
            <button
              key={t.id}
              onClick={() => setFeatureTab(t.id)}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-[12.5px] font-medium transition-all ${
                featureTab === t.id
                  ? "bg-white text-slate-900 shadow-sm dark:bg-[#2c2c31] dark:text-[#f3f3f5]"
                  : "text-slate-600 hover:text-slate-900 dark:text-[#a1a1aa] dark:hover:text-[#f3f3f5]"
              }`}
            >
              {t.icon} {t.label}
            </button>
          ))}
        </div>
        <span className="text-[11.5px] text-slate-400 dark:text-[#71717a]">
          {featureTab === "upgrade"
            ? "拉取远端构建包并升级目标私服版本"
            : featureTab === "upload"
              ? "合并本地地形并增量推送本地配置/资源到私服"
              : "执行 ButtonCfg.xml 快捷运维命令或自定义远端 Shell"}
        </span>
      </div>

      {/* Main Split Workspace: Focused Feature Panel (Left) + Persistent Live Log (Right) */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-3.5 flex-1 min-h-0">
        {/* Feature A: Server Version Pull & Upgrade */}
        {featureTab === "upgrade" && (
          <Card className="lg:col-span-7 flex flex-col gap-2.5 min-h-0 overflow-hidden">
            <SectionHeader
              icon={<DownloadCloud className="h-4 w-4" />}
              title="服务器版本拉取与升级"
              subtitle={localCommit ? `本地提交 ${localCommit}${matchedCount > 0 ? ` · ${matchedCount} 个匹配` : ""}` : `共 ${versions.length} 个远端版本`}
              right={
                <Btn size="sm" disabled={busy || !server} onClick={() => { setBusy(true); api.invoke("psp_versions", { server }); }}>
                  <RefreshCw className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} /> 拉取版本列表
                </Btn>
              }
            />

            <div className="flex flex-wrap items-center gap-2 shrink-0">
              <Input
                placeholder="筛选版本号 / 分类..."
                value={versionFilter}
                onChange={(e) => setVersionFilter(e.target.value)}
                className="flex-1 min-w-[160px]"
              />
              {localCommit && (
                <button
                  type="button"
                  onClick={() => setOnlyMatched((v) => !v)}
                  className={`inline-flex items-center gap-1.5 h-[34px] rounded-xl px-3 text-[12px] font-medium border transition-colors shrink-0 ${
                    onlyMatched
                      ? "border-emerald-500/70 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                      : "border-slate-200/90 bg-white text-slate-600 hover:bg-slate-50 dark:border-[#2e2e33] dark:bg-[#141416] dark:text-[#d4d4d8] dark:hover:bg-[#242428]"
                  }`}
                >
                  <Star className={`h-3.5 w-3.5 ${onlyMatched ? "fill-current" : ""}`} />
                  <span>仅看匹配本地{matchedCount > 0 ? ` (${matchedCount})` : ""}</span>
                </button>
              )}
            </div>

            <div className="flex-1 min-h-0 overflow-y-auto rounded-xl border border-slate-200/70 dark:border-[#2e2e33] divide-y divide-slate-100 dark:divide-[#27272b] flex flex-col">
              {filteredVersions.length === 0 ? (
                <EmptyState
                  icon={<Server className="h-5 w-5" />}
                  title={versions.length === 0 ? "暂无远端版本列表" : "无匹配的版本号"}
                  hint={versions.length === 0 ? "连接私服后点击右上角「拉取版本列表」，将自动高亮匹配本地提交的版本" : "尝试清空筛选词或关闭「仅看匹配本地」"}
                />
              ) : (
                filteredVersions.map((v) => {
                  const matched = !!(localCommit && v.name.includes(`_${localCommit}_`));
                  const selected = selectedVer === v.name;
                  return (
                    <button
                      key={v.name}
                      onClick={() => setSelectedVer(v.name)}
                      className={`flex w-full shrink-0 items-center justify-between gap-2 px-3 py-2 text-left font-mono text-[12px] transition-colors ${
                        selected
                          ? "bg-blue-50 text-blue-700 font-semibold dark:bg-blue-500/20 dark:text-blue-300"
                          : matched
                            ? "bg-emerald-50/50 hover:bg-emerald-50 dark:bg-emerald-500/5 dark:hover:bg-emerald-500/10"
                            : "hover:bg-slate-50 dark:hover:bg-neutral-800/60"
                      }`}
                    >
                      <span className="flex items-center gap-2 min-w-0">
                        <input type="radio" checked={selected} onChange={() => setSelectedVer(v.name)} />
                        <span className="truncate">{v.name}</span>
                      </span>
                      <span className="flex items-center gap-1.5 shrink-0">
                        {v.category && <Badge tone="neutral">{v.category}</Badge>}
                        {matched && (
                          <Badge tone="green">
                            <Star className="h-2.5 w-2.5 fill-current" /> 匹配本地
                          </Badge>
                        )}
                      </span>
                    </button>
                  );
                })
              )}
            </div>

            <div className="pt-2.5 border-t border-slate-100 dark:border-[#2a2a2e] space-y-2 shrink-0">
              {selectedVer && (
                <div className="text-[11.5px] text-slate-500 dark:text-[#a1a1aa] truncate">
                  目标版本: <span className="font-mono font-semibold text-slate-800 dark:text-[#f3f3f5]">{selectedVer}</span>
                </div>
              )}
              <div className="flex flex-wrap items-center gap-2">
                <Select value={upgradeMode} onChange={(e) => setUpgradeMode(e.target.value)} className="flex-1 min-w-[200px]">
                  <option value="keep">不删档更新（保留存档）</option>
                  <option value="hot">热更新（热停热启）</option>
                  <option value="wipe">删档更新（清空存档）</option>
                  <option value="auto">自动模式（删档升级并自动传资源）</option>
                </Select>
                <Btn
                  variant={upgradeMode === "wipe" ? "danger" : "primary"}
                  disabled={busy || !server || !selectedVer}
                  onClick={() => {
                    if (
                      (upgradeMode === "wipe" || upgradeMode === "auto") &&
                      !window.confirm(`高危操作：将清空 ${server} 数据库与全部角色存档并更新至 ${selectedVer}，确定继续？`)
                    ) {
                      return;
                    }
                    runStream(["upgrade", "--server", server, "--mode", upgradeMode, "--version", selectedVer]);
                  }}
                >
                  <DownloadCloud className="h-3.5 w-3.5" />
                  {upgradeMode === "wipe" ? "删档升级" : "执行升级"}
                </Btn>
              </div>
            </div>
          </Card>
        )}

        {/* Feature B: Upload Local Assets to Server */}
        {featureTab === "upload" && (
          <Card className="lg:col-span-7 flex flex-col gap-3 min-h-0 overflow-y-auto">
            <SectionHeader
              icon={<UploadCloud className="h-4 w-4" />}
              title="上传本地资产到服务器"
              subtitle={
                config
                  ? `ResPathCfg 规则 ${config.res_paths_count ?? 0} 条${config.cur_version ? ` · cur_version ${config.cur_version}` : ""}`
                  : "增量比对远端 MD5 并流式推送本地配置与资源"
              }
            />

            {/* Step 1: Local Terrain Combine */}
            <div className="rounded-xl border border-slate-200/80 bg-slate-50/60 dark:border-[#2e2e33] dark:bg-[#151518] p-3 space-y-2">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-[12.5px] font-semibold text-slate-800 dark:text-[#f3f3f5]">
                  <Layers className="h-4 w-4 text-blue-500" />
                  <span>1. 本地地形合并 (combine-res)</span>
                </div>
                <Badge tone={config?.psp_dir_exists ? "green" : "neutral"}>
                  {config?.psp_dir_exists ? "PSP 目录就绪" : "未检测到 PSP 目录"}
                </Badge>
              </div>
              <p className="text-[11.5px] text-slate-500 dark:text-[#a1a1aa]">
                将本地 <code className="font-mono">split/</code> 地形切片合并为服务端所需 XML；执行上传时默认会自动检测并合并，也可在此单独提前执行。
              </p>
              <div className="flex flex-wrap items-center gap-2">
                <Btn size="sm" disabled={busy || !config?.psp_dir_exists} onClick={() => runStream(["combine-res"])}>
                  <Layers className="h-3.5 w-3.5" /> 合本地地形
                </Btn>
                <Btn size="sm" disabled={busy || !config?.psp_dir_exists} onClick={() => runStream(["combine-res", "--force"])}>
                  强制全量重合
                </Btn>
              </div>
            </div>

            {/* Step 2: Upload Action & Options */}
            <div className="rounded-xl border border-slate-200/80 bg-slate-50/60 dark:border-[#2e2e33] dark:bg-[#151518] p-3 space-y-2.5">
              <div className="flex items-center gap-2 text-[12.5px] font-semibold text-slate-800 dark:text-[#f3f3f5]">
                <UploadCloud className="h-4 w-4 text-emerald-500" />
                <span>2. 推送本地配置与资源到私服</span>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
                {UPLOAD_MODES.map((m) => {
                  const active = uploadMode === m.value;
                  return (
                    <button
                      key={m.value}
                      type="button"
                      onClick={() => setUploadMode(m.value)}
                      className={`text-left rounded-xl border p-2.5 transition-all ${
                        active
                          ? "border-blue-500/70 bg-blue-50/70 dark:border-blue-500/60 dark:bg-blue-500/15"
                          : "border-slate-200/80 bg-white hover:bg-slate-50 dark:border-[#2e2e33] dark:bg-[#1e1e21] dark:hover:bg-[#26262a]"
                      }`}
                    >
                      <div className="flex items-center gap-1.5 text-[12.5px] font-semibold text-slate-800 dark:text-[#f3f3f5]">
                        <input type="radio" checked={active} onChange={() => setUploadMode(m.value)} />
                        <span>{m.title}</span>
                      </div>
                      <div className="mt-1 pl-5 text-[11px] text-slate-500 dark:text-[#a1a1aa] leading-4">{m.desc}</div>
                    </button>
                  );
                })}
              </div>

              <div className="pt-2 border-t border-slate-200/70 dark:border-[#2a2a2e] space-y-2">
                <div className="text-[11.5px] font-medium text-slate-500 dark:text-[#a1a1aa]">高级上传选项</div>
                <div className="flex flex-wrap gap-x-5 gap-y-2 text-[12px]">
                  <label className="inline-flex items-center gap-1.5 cursor-pointer">
                    <input type="checkbox" checked={skipSchemaCheck} onChange={(e) => setSkipSchemaCheck(e.target.checked)} />
                    <span>跳过结构校验 <span className="font-mono text-[11px] text-slate-400 dark:text-[#71717a]">(--skip-schema-check)</span></span>
                  </label>
                  <label className="inline-flex items-center gap-1.5 cursor-pointer">
                    <input type="checkbox" checked={forceAll} onChange={(e) => setForceAll(e.target.checked)} />
                    <span>全量强制上传 <span className="font-mono text-[11px] text-slate-400 dark:text-[#71717a]">(--force-all)</span></span>
                  </label>
                  <label className="inline-flex items-center gap-1.5 cursor-pointer">
                    <input type="checkbox" checked={skipCombine} onChange={(e) => setSkipCombine(e.target.checked)} />
                    <span>跳过自动合地形 <span className="font-mono text-[11px] text-slate-400 dark:text-[#71717a]">(--skip-combine)</span></span>
                  </label>
                </div>
              </div>

              <div className="pt-1 flex flex-wrap items-center justify-between gap-2">
                <span className="text-[11.5px] text-slate-500 dark:text-[#a1a1aa]">
                  目标私服：<span className="font-mono font-semibold text-slate-800 dark:text-[#f3f3f5]">{server || "未选择"}</span>
                </span>
                <Btn variant="primary" disabled={busy || !server} onClick={() => runStream(buildUploadArgs())}>
                  <UploadCloud className="h-3.5 w-3.5" /> {uploadBtnLabel}
                </Btn>
              </div>
            </div>
          </Card>
        )}

        {/* Feature C: Ops Tools & Remote Shell */}
        {featureTab === "ops" && (
          <Card className="lg:col-span-7 flex flex-col gap-3 min-h-0 overflow-y-auto">
            <div>
              <SectionHeader
                icon={<Wrench className="h-4 w-4" />}
                title="动态运维命令按钮 (ButtonCfg.xml)"
                subtitle={`已加载 ${config?.buttons?.length ?? 0} 个预设按钮`}
              />
              {config?.buttons?.length > 0 ? (
                <div className="space-y-2">
                  <div className="flex items-center gap-2">
                    <span className="text-[12px] text-slate-500 dark:text-[#a1a1aa] shrink-0">动态命令参数:</span>
                    <Input
                      value={cmdPara}
                      onChange={(e) => setCmdPara(e.target.value)}
                      placeholder="需参命令（如角色名/版本号/日志名）留空则按默认"
                      className="flex-1 text-[12px]"
                    />
                  </div>
                  <div className="flex flex-wrap gap-1.5 max-h-[156px] overflow-y-auto pr-1">
                    {config.buttons.map((b: any, i: number) => (
                      <Btn
                        key={i}
                        size="sm"
                        disabled={busy || !server}
                        title={b.needs_para ? `命令 ${b.command}（需要参数）` : `命令 ${b.command}`}
                        onClick={() => {
                          const args = ["cmd-run", "--server", server, "--name", b.command];
                          if (b.needs_para && cmdPara.trim()) args.push("--para", cmdPara.trim());
                          runStream(args);
                        }}
                      >
                        {b.text}
                        {b.needs_para && <span className="text-[10px] text-blue-500 dark:text-blue-400">·参</span>}
                      </Btn>
                    ))}
                  </div>
                </div>
              ) : (
                <div className="rounded-xl border border-slate-200/70 dark:border-[#2e2e33] bg-slate-50/50 dark:bg-[#151518] px-3 py-4 text-center text-[12px] text-slate-400 dark:text-[#71717a]">
                  未从工作区加载到 ButtonCfg.xml 动态命令按钮（请先在「设置」中配置工作区）
                </div>
              )}
            </div>

            <div className="pt-3 border-t border-slate-100 dark:border-[#2a2a2e] flex flex-col gap-2.5 flex-1 min-h-0">
              <SectionHeader
                icon={<Terminal className="h-4 w-4" />}
                title="远端 Shell 执行 (exec)"
                subtitle="默认在私服 <ssh_home>/home 目录下顺序执行，支持多行命令"
              />
              <textarea
                rows={3}
                placeholder={"输入远端 Shell 命令（支持多行，Ctrl+Enter 执行）...\n例如: ls -la"}
                value={execScript}
                onChange={(e) => setExecScript(e.target.value)}
                onKeyDown={(e) => {
                  if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && !busy && server && execScript.trim()) {
                    e.preventDefault();
                    runStream(["exec", "--server", server, "--script", execScript.trim()], false);
                  }
                }}
                className="w-full resize-none rounded-xl border border-slate-200/90 bg-white p-3 font-mono text-[12px] focus:border-blue-500 focus:outline-none dark:border-[#2e2e33] dark:bg-[#141416] dark:text-[#f3f3f5] dark:placeholder:text-[#71717a]"
              />
              <div className="flex items-center justify-between gap-2">
                <span className="text-[11.5px] text-slate-400 dark:text-[#71717a]">输出实时追加至右侧日志面板</span>
                <div className="flex items-center gap-2">
                  <Btn size="sm" onClick={() => setExecScript("")} disabled={!execScript}>清空</Btn>
                  <Btn
                    variant="primary"
                    disabled={busy || !server || !execScript.trim()}
                    onClick={() => runStream(["exec", "--server", server, "--script", execScript.trim()], false)}
                  >
                    <Terminal className="h-3.5 w-3.5" /> 执行 Shell
                  </Btn>
                </div>
              </div>
            </div>
          </Card>
        )}

        {/* Persistent Live Output Log (Always Visible Across All 3 Features) */}
        <Card className="lg:col-span-5 flex flex-col gap-2.5 min-h-0 overflow-hidden">
          <SectionHeader
            icon={<Terminal className="h-4 w-4" />}
            title="实时输出日志"
            right={
              busy ? (
                <Badge tone="blue" dot>执行中</Badge>
              ) : (
                <Badge tone="neutral">就绪</Badge>
              )
            }
          />
          <LogPanel title="PSP 输出日志" lines={logs} onClear={() => setLogs([])} fill />
        </Card>
      </div>
    </div>
  );
}
