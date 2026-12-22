import { useEffect, useState } from "react";
import { Server, RefreshCw, Lock, Unlock, Play, Square, RotateCw, UploadCloud, Terminal } from "lucide-react";
import { api } from "../api";
import { Badge, Btn, Card, EmptyState, Input, LogPanel, PageHeader, SectionHeader, Select, ToastBanner } from "../components/ui";

export default function PspPage({ onLockedChange }: { onLockedChange?: (l: boolean) => void }) {
  const [config, setConfig] = useState<any>(null);
  const [server, setServer] = useState("");
  const [status, setStatus] = useState<any>(null);
  const [versions, setVersions] = useState<any[]>([]);
  const [versionFilter, setVersionFilter] = useState("");
  const [selectedVer, setSelectedVer] = useState("");
  const [upgradeMode, setUpgradeMode] = useState("keep");
  const [uploadMode, setUploadMode] = useState("reload");
  const [localCommit, setLocalCommit] = useState("");
  const [cmdPara, setCmdPara] = useState("");
  const [execScript, setExecScript] = useState("");
  const [busy, setBusy] = useState(false);
  const [logs, setLogs] = useState<string[]>([]);
  const [toast, setToast] = useState<{ ok: boolean; msg: string } | null>(null);

  useEffect(() => {
    const u = api.listen<any>("psp://event", (ev) => {
      const p = ev.payload;
      if (p.type === "config") {
        setBusy(false);
        if (p.ok) {
          setConfig(p.data);
          setServer((cur) => cur || p.data.last_server || p.data.servers?.[0]?.name || "");
          if (p.data.local_content_commit) setLocalCommit(p.data.local_content_commit);
        } else {
          setToast({ ok: false, msg: p.error });
        }
      } else if (p.type === "versions") {
        setBusy(false);
        if (p.ok) {
          setVersions(p.data.items || []);
          if (p.data.local_content_commit) setLocalCommit(p.data.local_content_commit);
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
    setBusy(true);
    api.invoke("psp_config");
    return () => {
      u.then((f) => f());
    };
  }, []);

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

  return (
    <div className="flex flex-1 flex-col gap-4 min-h-0">
      <PageHeader
        icon={<Server className="h-5 w-5" />}
        title="PSP 服务器版本"
        subtitle="Windows 原生 OpenSSH 无黑框私服运维 · 15 秒锁续租、版本升级与资源上传"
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
              {status.locked && <Badge tone="green">已上锁 (自动续租)</Badge>}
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

      {/* Connection & Service Bar */}
      <Card>
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[12.5px] font-medium text-slate-500">目标私服:</span>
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
          <div className="h-4 w-px bg-slate-200 dark:bg-slate-700 mx-1" />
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
        {status?.version_summary && (
          <div className="mt-2.5 rounded-xl bg-slate-50 dark:bg-slate-900/60 px-3 py-1.5 font-mono text-[11.5px] text-slate-500">
            远端版本: {status.version_summary}
          </div>
        )}
      </Card>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 flex-1 min-h-[380px]">
        <Card className="flex flex-col gap-3 min-h-0">
          <SectionHeader title="版本升级与资源上传" subtitle={localCommit ? `本地提交 ${localCommit}` : ""} />
          <div className="flex flex-wrap items-center gap-2 shrink-0">
            <Btn disabled={busy || !server} onClick={() => { setBusy(true); api.invoke("psp_versions", { server }); }}>
              拉取版本列表
            </Btn>
            <Select value={upgradeMode} onChange={(e) => setUpgradeMode(e.target.value)}>
              <option value="keep">不删档更新（保留存档）</option>
              <option value="hot">热更新（热停热启）</option>
              <option value="wipe">删档更新（清空存档）</option>
              <option value="auto">自动模式（按策略）</option>
            </Select>
            <Btn
              variant={upgradeMode === "wipe" ? "danger" : "primary"}
              disabled={busy || !server || !selectedVer}
              onClick={() => {
                if (upgradeMode === "wipe" && !window.confirm(`高危操作：将清空 ${server} 数据库与全部角色存档并更新至 ${selectedVer}，确定继续？`)) {
                  return;
                }
                runStream(["upgrade", "--server", server, "--mode", upgradeMode, "--version", selectedVer]);
              }}
            >
              {upgradeMode === "wipe" ? "删档升级" : "执行升级"}
            </Btn>
          </div>

          <Input placeholder="筛选版本号..." value={versionFilter} onChange={(e) => setVersionFilter(e.target.value)} className="w-full shrink-0" />
          <div className="flex-1 min-h-[140px] overflow-y-auto rounded-xl border border-slate-200/70 dark:border-slate-800 divide-y divide-slate-100 dark:divide-slate-800/70 flex flex-col">
            {versions.length === 0 ? (
              <EmptyState icon={<Server className="h-5 w-5" />} title="暂无远端版本列表" hint="连接私服后点击「拉取版本列表」即可自动匹配本地提交" />
            ) : (
              versions
                .filter((v) => !versionFilter.trim() || v.name.toLowerCase().includes(versionFilter.toLowerCase()))
                .map((v) => {
                  const matched = localCommit && v.name.includes(`_${localCommit}_`);
                  return (
                    <button
                      key={v.name}
                      onClick={() => setSelectedVer(v.name)}
                      className={`flex w-full items-center justify-between px-3 py-1.5 text-left font-mono text-[12px] ${
                        selectedVer === v.name
                          ? "bg-blue-50 text-blue-700 font-semibold dark:bg-blue-500/20 dark:text-blue-300"
                          : "hover:bg-slate-50 dark:hover:bg-slate-800/50"
                      }`}
                    >
                      <span className="truncate">{v.name}</span>
                      {matched && <Badge tone="green">匹配本地</Badge>}
                    </button>
                  );
                })
            )}
          </div>

          <div className="pt-2 border-t border-slate-100 dark:border-slate-800 flex flex-wrap items-center gap-2 shrink-0">
            <Select value={uploadMode} onChange={(e) => setUploadMode(e.target.value)}>
              <option value="reload">上传并热更配置</option>
              <option value="restart">上传并重启服务</option>
              <option value="only">仅上传文件（不重启）</option>
            </Select>
            <Btn variant="primary" disabled={busy || !server} onClick={() => runStream(["upload", "--server", server, "--mode", uploadMode])}>
              <UploadCloud className="h-3.5 w-3.5" /> 上传配置/资源
            </Btn>
            <Btn disabled={busy || !config?.psp_dir_exists} onClick={() => runStream(["combine-res"])}>合本地地形</Btn>
          </div>

          {config?.buttons?.length > 0 && (
            <div className="pt-2 border-t border-slate-100 dark:border-slate-800 space-y-2">
              <div className="flex items-center gap-2">
                <span className="text-[11.5px] text-slate-400">动态命令参数:</span>
                <Input value={cmdPara} onChange={(e) => setCmdPara(e.target.value)} className="w-40 py-0.5 text-[12px]" />
              </div>
              <div className="flex flex-wrap gap-1.5">
                {config.buttons.map((b: any, i: number) => (
                  <Btn
                    key={i}
                    size="sm"
                    disabled={busy || !server}
                    onClick={() => {
                      const args = ["cmd-run", "--server", server, "--name", b.command];
                      if (b.needs_para && cmdPara.trim()) args.push("--para", cmdPara.trim());
                      runStream(args);
                    }}
                  >
                    {b.text}
                  </Btn>
                ))}
              </div>
            </div>
          )}
        </Card>

        <Card className="flex flex-col gap-3 min-h-0">
          <SectionHeader icon={<Terminal className="h-4 w-4" />} title="远端 Shell 执行与实时日志" />
          <div className="flex gap-2 shrink-0">
            <Input
              placeholder="输入远端 Shell 命令..."
              value={execScript}
              onChange={(e) => setExecScript(e.target.value)}
              className="flex-1 font-mono"
            />
            <Btn
              variant="primary"
              disabled={busy || !server || !execScript.trim()}
              onClick={() => runStream(["exec", "--server", server, "--script", execScript.trim()], false)}
            >
              执行
            </Btn>
          </div>
          <LogPanel title="PSP 输出日志" lines={logs} onClear={() => setLogs([])} fill />
        </Card>
      </div>
    </div>
  );
}
