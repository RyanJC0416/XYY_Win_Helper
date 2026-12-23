import { useEffect, useMemo, useRef, useState } from "react";
import {
  Rocket, RefreshCw, Play, Download, Square, Wrench, Skull, Trash2, FolderOpen, TerminalSquare,
} from "lucide-react";
import { api, type AppConfig } from "../api";
import { Badge, Btn, Card, EmptyState, Input, LogPanel, PageHeader, SectionHeader, Select, ToastBanner } from "../components/ui";

export default function LauncherPage({
  workspaceKey,
  cfg,
  onSaveConfig,
}: {
  workspaceKey?: string;
  cfg: AppConfig;
  onSaveConfig: (next: AppConfig) => void;
}) {
  const [status, setStatus] = useState<any>(null);
  const [branches, setBranches] = useState<any[]>([]);
  const [revisions, setRevisions] = useState<any[]>([]);
  const [branch, setBranch] = useState(cfg.launcher_branch || "trunk");
  const [selectedRev, setSelectedRev] = useState("");
  const [typeFilter, setTypeFilter] = useState("all");
  const [search, setSearch] = useState("");

  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<any>(null);
  const [logs, setLogs] = useState<string[]>([]);
  const [toast, setToast] = useState<{ ok: boolean; msg: string } | null>(null);

  // Live Player.log Console
  const [logPath, setLogPath] = useState("");
  const [entries, setEntries] = useState<any[]>([]);
  const [autoTail, setAutoTail] = useState(true);
  const [showInfo, setShowInfo] = useState(false);
  const [showWarn, setShowWarn] = useState(true);
  const [showErr, setShowErr] = useState(true);
  const [consoleSearch, setConsoleSearch] = useState("");

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | null = null;
    (async () => {
      const fn = await api.listen<any>("launcher://event", (ev) => {
        const p = ev.payload;
        if (p.type === "status") {
          if (p.ok) {
            setStatus(p.data);
            if (!p.data?.config_exists) {
              setToast({
                ok: false,
                msg: "未找到工作区 launcher.conf，请先在「设置」中配置 Unity 工程路径 (client\\unity)",
              });
            }
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "branches") {
          if (p.ok) setBranches(p.data || []);
          else if (p.error) setToast({ ok: false, msg: p.error });
        } else if (p.type === "revisions") {
          if (p.ok) {
            setRevisions(p.data.items || []);
            setSelectedRev((cur) => cur || p.data.latest_revision || p.data.items?.[0]?.revision || "");
          } else if (p.error) {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "player_log" && p.ok) {
          setLogPath(p.path || "");
          setEntries(p.entries || []);
        } else if (p.type === "log") {
          setLogs((prev) => [...prev.slice(-1000), p.line]);
        } else if (p.type === "progress") {
          setProgress(p.data);
        } else if (p.type === "simple_done" || p.type === "stream_done") {
          setBusy(false);
          setProgress(null);
          setToast({ ok: !!p.ok, msg: p.ok ? p.message : p.error });
          api.invoke("launcher_refresh", { branch });
        }
      });
      if (!alive) {
        fn();
        return;
      }
      unlisten = fn;
      api.invoke("launcher_refresh", { branch });
    })();
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  // Reload launcher catalog when workspace changes in Settings
  const prevWsRef = useRef(workspaceKey);
  useEffect(() => {
    if (prevWsRef.current !== workspaceKey) {
      prevWsRef.current = workspaceKey;
      api.invoke("launcher_refresh", { branch });
    }
  }, [workspaceKey]);

  // Auto tail Player.log every 3s when game running
  useEffect(() => {
    if (!autoTail || !status?.running) return;
    const t = setInterval(() => api.invoke("launcher_player_log", { tail: 250 }), 3000);
    return () => clearInterval(t);
  }, [autoTail, status?.running]);

  const filteredRevs = useMemo(() => {
    const q = search.trim().toLowerCase();
    return revisions.filter((it) => {
      const bt = (it.build_type || "").toLowerCase();
      if (typeFilter === "release" && bt !== "release") return false;
      if (typeFilter === "dev" && bt !== "dev" && bt !== "development") return false;
      if (q && !it.revision.toLowerCase().includes(q) && !(it.message || "").toLowerCase().includes(q) && !(it.changelist || "").includes(q)) {
        return false;
      }
      return true;
    });
  }, [revisions, typeFilter, search]);

  const filteredConsole = useMemo(() => {
    const q = consoleSearch.trim().toLowerCase();
    return entries.filter((e) => {
      if (e.level === "info" && !showInfo) return false;
      if (e.level === "warn" && !showWarn) return false;
      if (e.level === "error" && !showErr) return false;
      if (q && !e.message.toLowerCase().includes(q) && !(e.detail || "").toLowerCase().includes(q)) return false;
      return true;
    });
  }, [entries, showInfo, showWarn, showErr, consoleSearch]);

  const localRev = status?.local?.revision || "";

  return (
    <div className="flex flex-1 flex-col gap-4 min-h-0">
      <PageHeader
        icon={<Rocket className="h-5 w-5" />}
        title="打包版客户端"
        subtitle="HTTP Range 并发增量直写拉包 + Windows 原生 summer_pc.exe 直启 + 实时 Player.log 控制台"
        badges={
          status && (
            <>
              <Badge tone={status.local?.exec_exists ? "green" : "neutral"} dot>
                {status.local?.exec_exists ? `本地 ${localRev || "已安装"}` : "未安装"}
              </Badge>
              {status.running && <Badge tone="blue" dot>运行中</Badge>}
            </>
          )
        }
        actions={
          busy ? (
            <Btn variant="danger" onClick={() => api.invoke("launcher_cancel")}>
              <Square className="h-3.5 w-3.5" /> 中止
            </Btn>
          ) : (
            <>
              <Btn onClick={() => api.invoke("launcher_refresh", { branch })}>
                <RefreshCw className="h-3.5 w-3.5" /> 刷新
              </Btn>
              <Btn
                onClick={() => {
                  setBusy(true);
                  setLogs([]);
                  api.invoke("launcher_sync", { branch, revision: selectedRev, fix: false });
                }}
              >
                <Download className="h-3.5 w-3.5" /> 拉取 / 更新
              </Btn>
              <Btn
                variant="primary"
                disabled={!status?.local?.exec_exists}
                onClick={() => {
                  setBusy(true);
                  api.invoke("launcher_launch", { branch });
                }}
              >
                <Play className="h-3.5 w-3.5" /> 启动跑测
              </Btn>
            </>
          )
        }
      />

      <ToastBanner toast={toast} onClose={() => setToast(null)} />

      {progress && (
        <Card className="border-blue-200 dark:border-blue-500/30">
          <div className="flex items-center justify-between text-[12px] mb-1.5 tabular-nums">
            <span className="font-semibold text-blue-700 dark:text-blue-300">
              {progress.stage || "下载并落盘"} · {((progress.fraction || 0) * 100).toFixed(1)}%
            </span>
            <span className="text-slate-500 dark:text-[#a1a1aa]">
              {progress.done_files}/{progress.total_files} {progress.item_unit} · {(progress.speed_mb_s || 0).toFixed(1)} MB/s · 约剩 {progress.eta_sec}s
            </span>
          </div>
          <div className="h-2.5 w-full rounded-full bg-slate-200 dark:bg-[#27272b] overflow-hidden">
            <div
              className="h-full rounded-full bg-gradient-to-r from-blue-500 to-indigo-500 transition-all duration-200"
              style={{ width: `${Math.min(100, Math.max(0, (progress.fraction || 0) * 100))}%` }}
            />
          </div>
          {progress.current_file && (
            <div className="mt-1 font-mono text-[11px] text-slate-400 dark:text-[#71717a] truncate">{progress.current_file}</div>
          )}
        </Card>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-4 shrink-0 items-stretch">
        {/* Left: Revision List */}
        <Card className="lg:col-span-7 flex flex-col min-h-[340px]">
          <SectionHeader title="版本列表" subtitle={`共 ${filteredRevs.length} 个版本`} />
          <div className="flex flex-wrap items-center gap-2 mb-2.5 shrink-0">
            <Select
              value={branch}
              onChange={(e) => {
                const nextBr = e.target.value;
                setBranch(nextBr);
                setSelectedRev("");
                onSaveConfig({ ...cfg, launcher_branch: nextBr });
                api.invoke("launcher_refresh", { branch: nextBr });
              }}
              className="min-w-[120px]"
            >
              {branches.length === 0 ? (
                <option value={branch}>{branch}</option>
              ) : (
                branches.map((b) => <option key={b.path} value={b.path}>{b.name}</option>)
              )}
            </Select>
            <div className="inline-flex h-[34px] items-center rounded-xl bg-slate-100 dark:bg-[#141416] dark:border dark:border-[#2a2a2e] p-1 text-[12px]">
              {[["all", "全部"], ["release", "Release"], ["dev", "Dev"]].map(([k, l]) => (
                <button
                  key={k}
                  onClick={() => setTypeFilter(k)}
                  className={`rounded-lg px-2.5 py-1 font-medium ${
                    typeFilter === k ? "bg-white text-slate-900 shadow-sm dark:bg-[#2c2c31] dark:text-[#f3f3f5]" : "text-slate-500 dark:text-[#a1a1aa]"
                  }`}
                >
                  {l}
                </button>
              ))}
            </div>
            <Input placeholder="筛选版本/CL..." value={search} onChange={(e) => setSearch(e.target.value)} className="flex-1 min-w-[120px]" />
          </div>

          <div className="flex-1 min-h-0 max-h-[340px] overflow-y-auto divide-y divide-slate-100 dark:divide-[#27272b] pr-1 flex flex-col">
            {filteredRevs.length === 0 ? (
              <EmptyState
                icon={<Rocket className="h-5 w-5" />}
                title="暂无可拉取的版本"
                hint="请先在「设置」中配置工作区路径以读取 launcher.conf 分发源"
              />
            ) : (
              filteredRevs.map((it) => {
              const isLocal = localRev && localRev === it.revision;
              const active = selectedRev === it.revision;
              return (
                <div
                  key={it.revision}
                  onClick={() => setSelectedRev(it.revision)}
                  className={`flex items-center justify-between gap-2 px-2.5 py-2 rounded-lg cursor-pointer text-[12px] ${
                    active ? "bg-blue-50/80 dark:bg-blue-500/15" : "hover:bg-slate-50 dark:hover:bg-neutral-800/50"
                  }`}
                >
                  <div className="flex items-center gap-2 min-w-0">
                    <input type="radio" checked={active} onChange={() => setSelectedRev(it.revision)} />
                    <span className="font-mono font-bold shrink-0">{it.revision}</span>
                    {it.build_type && (
                      <Badge tone={it.build_type.toLowerCase() === "release" ? "green" : "blue"}>
                        {it.build_type.toLowerCase() === "development" ? "Dev" : it.build_type}
                      </Badge>
                    )}
                    {it.changelist && <span className="font-mono text-[11px] text-slate-400 dark:text-[#71717a] shrink-0">CL{it.changelist}</span>}
                    <span className="truncate text-slate-500 dark:text-[#a1a1aa]">{it.message}</span>
                  </div>
                  <div className="flex items-center gap-2 shrink-0">
                    {isLocal && <Badge tone="purple">当前本地</Badge>}
                    <span className="font-mono text-[11px] text-slate-400 dark:text-[#71717a] tabular-nums">{it.date}</span>
                  </div>
                </div>
              );
            }))}
          </div>
        </Card>

        {/* Right: Windows Native Launch Config */}
        <Card className="lg:col-span-5 flex flex-col justify-between gap-3">
          <div className="space-y-2 shrink-0">
            <SectionHeader title="Windows 原生启动参数" subtitle="直启 summer_pc.exe" />
            <div className="grid grid-cols-3 items-center gap-2 text-[12.5px]">
              <span className="text-slate-500 dark:text-[#a1a1aa]">分辨率</span>
              <Select
                value={cfg.launcher_window_mode}
                onChange={(e) => onSaveConfig({ ...cfg, launcher_window_mode: e.target.value })}
                className="col-span-2 w-full"
              >
                <option value="900p">1600×900 窗口 (推荐)</option>
                <option value="720p">1280×720 窗口</option>
                <option value="1080p">1920×1080 窗口</option>
                <option value="fullscreen">全屏</option>
                <option value="native">默认分辨率</option>
              </Select>

              <span className="text-slate-500 dark:text-[#a1a1aa]">图形 API</span>
              <Select
                value={cfg.launcher_unity_gfx}
                onChange={(e) => onSaveConfig({ ...cfg, launcher_unity_gfx: e.target.value })}
                className="col-span-2 w-full"
              >
                <option value="auto">默认 (Auto)</option>
                <option value="d3d11">Direct3D 11</option>
                <option value="d3d12">Direct3D 12</option>
              </Select>

              <span className="text-slate-500 dark:text-[#a1a1aa]">附加参数</span>
              <Input
                value={cfg.launcher_extra_args}
                onChange={(e) => onSaveConfig({ ...cfg, launcher_extra_args: e.target.value })}
                placeholder="可选 Unity CLI 参数"
                className="col-span-2"
              />
            </div>

            <label className="flex items-center gap-2 text-[12px] cursor-pointer pt-0.5">
              <input
                type="checkbox"
                checked={cfg.launcher_auto_clean_others}
                onChange={(e) => onSaveConfig({ ...cfg, launcher_auto_clean_others: e.target.checked })}
              />
              <span>拉取新版后自动清理其他旧分支旧包（省约 20 GB/份）</span>
            </label>

            <div className="flex flex-wrap gap-1.5 pt-0.5">
              <Btn size="sm" disabled={busy} onClick={() => { setBusy(true); api.invoke("launcher_sync", { branch, revision: selectedRev, fix: true }); }}>
                <Wrench className="h-3.5 w-3.5" /> 校验修复
              </Btn>
              <Btn size="sm" variant="danger" onClick={() => { setBusy(true); api.invoke("launcher_kill"); }}>
                <Skull className="h-3.5 w-3.5" /> 强杀游戏
              </Btn>
              <Btn size="sm" variant="danger" onClick={() => { setBusy(true); api.invoke("launcher_purge", { branch }); }}>
                <Trash2 className="h-3.5 w-3.5" /> 删除包体
              </Btn>
              {status?.local?.repo_dir && (
                <Btn size="sm" onClick={() => api.invoke("reveal_path", { path: status.local.repo_dir })}>
                  <FolderOpen className="h-3.5 w-3.5" /> 目录
                </Btn>
              )}
            </div>
          </div>

          <LogPanel title="拉取与启动日志" lines={logs} onClear={() => setLogs([])} heightClass="h-24" />
        </Card>
      </div>

      {/* Live Player.log Console */}
      <Card className="flex flex-1 flex-col min-h-[210px]">
        <SectionHeader
          icon={<TerminalSquare className="h-4 w-4" />}
          title="客户端实时控制台 (Player.log)"
          subtitle={logPath || "%USERPROFILE%\\AppData\\LocalLow\\...\\Player.log"}
          right={
            <div className="flex flex-wrap items-center gap-2.5 text-[12px]">
              <Input
                placeholder="过滤日志..."
                value={consoleSearch}
                onChange={(e) => setConsoleSearch(e.target.value)}
                className="w-36 h-[30px] text-[11.5px]"
              />
              <label className="inline-flex items-center gap-1.5 cursor-pointer">
                <input type="checkbox" checked={showErr} onChange={(e) => setShowErr(e.target.checked)} />
                <span className="text-rose-500 font-medium">Error</span>
              </label>
              <label className="inline-flex items-center gap-1.5 cursor-pointer">
                <input type="checkbox" checked={showWarn} onChange={(e) => setShowWarn(e.target.checked)} />
                <span className="text-amber-500 font-medium">Warn</span>
              </label>
              <label className="inline-flex items-center gap-1.5 cursor-pointer">
                <input type="checkbox" checked={showInfo} onChange={(e) => setShowInfo(e.target.checked)} />
                <span>Info</span>
              </label>
              <label className="inline-flex items-center gap-1.5 cursor-pointer">
                <input type="checkbox" checked={autoTail} onChange={(e) => setAutoTail(e.target.checked)} />
                <span>自动刷新</span>
              </label>
              <Btn size="sm" onClick={() => api.invoke("launcher_player_log", { tail: 250 })}>
                <RefreshCw className="h-3 w-3" /> 读取
              </Btn>
            </div>
          }
        />
        <div className="flex-1 min-h-[120px] overflow-y-auto rounded-xl border border-slate-200/80 bg-slate-50/90 dark:border-[#2e2e33] dark:bg-[#0d0d0f] p-2.5 font-mono text-[11.5px] space-y-1 select-text">
          {filteredConsole.length === 0 ? (
            <div className="text-slate-400 dark:text-[#71717a]">（暂无匹配的 Player.log 记录）</div>
          ) : (
            filteredConsole.map((e, i) => {
              const col =
                e.level === "error"
                  ? "text-rose-600 dark:text-rose-400"
                  : e.level === "warn"
                    ? "text-amber-600 dark:text-amber-400"
                    : "text-slate-600 dark:text-neutral-300";
              return e.detail ? (
                <details key={i} className={col}>
                  <summary className="cursor-pointer break-all">{e.message}</summary>
                  <pre className="mt-1 pl-4 text-[11px] text-slate-400 dark:text-[#71717a] whitespace-pre-wrap">{e.detail}</pre>
                </details>
              ) : (
                <div key={i} className={`break-all ${col}`}>{e.message}</div>
              );
            })
          )}
        </div>
      </Card>
    </div>
  );
}
