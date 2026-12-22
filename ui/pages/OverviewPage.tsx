import { useEffect, useState } from "react";
import {
  LayoutDashboard, RefreshCw, Play, Trash2, FolderOpen, Cpu, Wrench, Download, ExternalLink, Square, Skull,
} from "lucide-react";
import { api, type AppMeta, type ReleaseInfo } from "../api";
import { Badge, Btn, Card, PageHeader, SectionHeader, ToastBanner } from "../components/ui";

const MCP_TARGETS = [
  { id: "antigravity", label: "Antigravity" },
  { id: "cursor", label: "Cursor" },
  { id: "codebuddy", label: "CodeBuddy" },
  { id: "codex", label: "Codex" },
  { id: "claude", label: "Claude" },
];

interface UnityProc {
  pid: number;
  command_line: string;
}

interface LingshuTool {
  title: string;
  subtitle: string;
  exe_name: string;
  path: string;
  exists: boolean;
}

export default function OverviewPage({
  meta,
  updateInfo,
  onGoSettings,
  onDownloadUpdate,
}: {
  meta: AppMeta;
  updateInfo: ReleaseInfo | null;
  onGoSettings: () => void;
  onDownloadUpdate: () => void;
}) {
  const [mcp, setMcp] = useState<any>(null);
  const [procs, setProcs] = useState<UnityProc[]>([]);
  const [tools, setTools] = useState<LingshuTool[]>([]);
  const [targets, setTargets] = useState<Record<string, boolean>>({ antigravity: true });
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState<{ ok: boolean; msg: string } | null>(null);

  const refresh = async () => {
    setBusy(true);
    try {
      const [p, t] = await Promise.all([
        api.invoke<UnityProc[]>("list_unity_procs"),
        api.invoke<LingshuTool[]>("list_lingshu_tools"),
      ]);
      setProcs(p);
      setTools(t);
      if (meta.workspace_root) {
        const m = await api.invoke<any>("unity_mcp_status");
        setMcp(m);
      }
    } catch (e: any) {
      setToast({ ok: false, msg: String(e) });
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    refresh();
  }, [meta.workspace_root]);

  const selectedTargets = MCP_TARGETS.filter((t) => targets[t.id]).map((t) => t.id);

  return (
    <div className="space-y-4">
      <PageHeader
        icon={<LayoutDashboard className="h-5 w-5" />}
        title="总览工作台"
        subtitle={`XYY_Win_Helper v${meta.version} · Windows 原生一体化工作台`}
        actions={
          <Btn onClick={refresh} disabled={busy}>
            <RefreshCw className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} /> 刷新状态
          </Btn>
        }
      />

      <ToastBanner toast={toast} onClose={() => setToast(null)} />

      {updateInfo && (
        <Card className="border-blue-200 bg-gradient-to-r from-blue-50/90 to-indigo-50/80 dark:border-blue-500/30 dark:from-blue-500/10 dark:to-indigo-500/10">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2.5">
              <Badge tone="blue" dot>发现新版本 v{updateInfo.version}</Badge>
              <span className="text-[13px] font-medium text-slate-700 dark:text-[#f3f3f5]">
                可下载最新 Windows 便携发行包
              </span>
            </div>
            <div className="flex items-center gap-2">
              <Btn size="sm" onClick={() => api.invoke("open_url", { url: updateInfo.html_url })}>
                <ExternalLink className="h-3.5 w-3.5" /> 查看 Release
              </Btn>
              <Btn size="sm" variant="primary" onClick={onDownloadUpdate}>
                <Download className="h-3.5 w-3.5" /> 下载更新包
              </Btn>
            </div>
          </div>
        </Card>
      )}

      {/* Workspace & Unity Processes */}
      <Card>
        <SectionHeader
          icon={<Cpu className="h-4 w-4" />}
          title="工程与 Unity 进程"
          subtitle="工作区状态、快速拉起与 Temp 缓存清理"
          right={
            meta.workspace_root ? (
              <Btn size="sm" onClick={() => api.invoke("reveal_path", { path: meta.workspace_root })}>
                <FolderOpen className="h-3.5 w-3.5" /> 打开工作区
              </Btn>
            ) : (
              <Btn size="sm" variant="primary" onClick={onGoSettings}>
                前往设置 →
              </Btn>
            )
          }
        />
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3 mb-3">
          <div className="rounded-xl bg-slate-50 dark:bg-[#151518] dark:border dark:border-[#2a2a2e] px-3.5 py-2.5">
            <div className="text-[11px] text-slate-400 dark:text-[#71717a] mb-0.5">当前工作区</div>
            <div className="font-mono text-[12px] text-slate-700 dark:text-[#f3f3f5] truncate">
              {meta.workspace_root || "未配置（请前往左侧「设置」选择 client\\unity 目录）"}
            </div>
          </div>
          <div className="rounded-xl bg-slate-50 dark:bg-[#151518] dark:border dark:border-[#2a2a2e] px-3.5 py-2.5">
            <div className="text-[11px] text-slate-400 dark:text-[#71717a] mb-0.5">Perforce 环境</div>
            <div className="font-mono text-[12px] text-slate-700 dark:text-[#f3f3f5] truncate">
              {meta.config.p4_port || meta.config.p4_client
                ? `${meta.config.p4_port || "-"} · ${meta.config.p4_client || "-"} · ${meta.config.p4_user || "-"}`
                : "跟随系统默认 p4 set 配置"}
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2 mb-3">
          <Btn
            variant="primary"
            onClick={async () => {
              try {
                const msg = await api.invoke<string>("launch_unity");
                setToast({ ok: true, msg });
              } catch (e: any) {
                setToast({ ok: false, msg: String(e) });
              }
            }}
          >
            <Play className="h-3.5 w-3.5" /> 启动 Unity 编辑器
          </Btn>
          <Btn
            onClick={async () => {
              try {
                const msg = await api.invoke<string>("clean_unity_temp_cmd");
                setToast({ ok: true, msg });
              } catch (e: any) {
                setToast({ ok: false, msg: String(e) });
              }
            }}
          >
            <Trash2 className="h-3.5 w-3.5" /> 清理 Unity Temp
          </Btn>
        </div>

        {procs.length > 0 ? (
          <div className="space-y-1.5">
            {procs.map((p) => (
              <div
                key={p.pid}
                className="flex items-center justify-between gap-2.5 rounded-xl border border-slate-200/70 dark:border-[#2e2e33] px-3 py-2 overflow-hidden"
              >
                <div className="flex items-center gap-2 min-w-0 flex-1 overflow-hidden">
                  <Badge tone="green" dot>Unity PID {p.pid}</Badge>
                  <span className="font-mono text-[11.5px] text-slate-500 dark:text-[#a1a1aa] truncate min-w-0 flex-1" title={p.command_line}>
                    {p.command_line}
                  </span>
                </div>
                <Btn
                  size="sm"
                  variant="danger"
                  className="shrink-0"
                  onClick={async () => {
                    try {
                      await api.invoke("kill_unity_proc", { pid: p.pid });
                      setToast({ ok: true, msg: `已终止 Unity PID ${p.pid}` });
                      refresh();
                    } catch (e: any) {
                      setToast({ ok: false, msg: String(e) });
                    }
                  }}
                >
                  <Skull className="h-3.5 w-3.5" /> 强杀
                </Btn>
              </div>
            ))}
          </div>
        ) : (
          <div className="text-[12px] text-slate-400 dark:text-[#71717a]">当前未检测到运行中的 Unity.exe 进程</div>
        )}
      </Card>

      {/* Unity MCP Control */}
      <Card>
        <SectionHeader
          icon={<Cpu className="h-4 w-4" />}
          title="Unity MCP 桥接服务 (tz-unity)"
          subtitle="端口 47123 / 47124 · 一键自愈与多 AI IDE 部署"
          right={
            mcp ? (
              <div className="flex items-center gap-1.5">
                <Badge tone={mcp.server_running ? "green" : "neutral"} dot>
                  {mcp.server_running ? `McpServer 运行中 (PID ${mcp.server_pid ?? "-"})` : "McpServer 未启动"}
                </Badge>
                <Badge tone={mcp.editor_connected ? "green" : "amber"} dot>
                  {mcp.editor_connected ? (mcp.is_compiling ? "Unity 编译中" : "Unity 已连接") : "Unity 未连接"}
                </Badge>
              </div>
            ) : (
              <Badge tone="neutral" dot>{meta.workspace_root ? "未检测" : "待配置工作区"}</Badge>
            )
          }
        />
        <div className="flex flex-wrap items-center gap-4 mb-3 text-[12.5px]">
          <span className="text-slate-500 dark:text-[#a1a1aa] font-medium">部署目标:</span>
          {MCP_TARGETS.map((t) => (
            <label key={t.id} className="inline-flex items-center gap-1.5 cursor-pointer">
              <input
                type="checkbox"
                checked={!!targets[t.id]}
                onChange={(e) => setTargets((prev) => ({ ...prev, [t.id]: e.target.checked }))}
              />
              <span>{t.label}</span>
            </label>
          ))}
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Btn
            variant="primary"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              try {
                const st = await api.invoke<any>("unity_mcp_ensure", { targets: selectedTargets, openUnity: false });
                setMcp(st);
                setToast({ ok: !!st.success, msg: st.message || "Unity MCP 已自愈启动" });
              } catch (e: any) {
                setToast({ ok: false, msg: String(e) });
              } finally {
                setBusy(false);
              }
            }}
          >
            <Play className="h-3.5 w-3.5" /> 一键自愈并启动 MCP
          </Btn>
          <Btn
            disabled={busy || selectedTargets.length === 0}
            onClick={async () => {
              setBusy(true);
              try {
                const msg = await api.invoke<string>("unity_mcp_deploy", { targets: selectedTargets });
                setToast({ ok: true, msg });
              } catch (e: any) {
                setToast({ ok: false, msg: String(e) });
              } finally {
                setBusy(false);
              }
            }}
          >
            部署配置到所选 IDE
          </Btn>
          <Btn
            variant="danger"
            disabled={busy || !mcp?.server_running}
            onClick={async () => {
              setBusy(true);
              try {
                const msg = await api.invoke<string>("unity_mcp_stop");
                setToast({ ok: true, msg });
                refresh();
              } catch (e: any) {
                setToast({ ok: false, msg: String(e) });
              } finally {
                setBusy(false);
              }
            }}
          >
            <Square className="h-3.5 w-3.5" /> 停止 MCP
          </Btn>
        </div>
      </Card>

      {/* Lingshu Native Toolbox */}
      <Card>
        <SectionHeader
          icon={<Wrench className="h-4 w-4" />}
          title="灵枢原生工具箱"
          subtitle="直接启动工作区内置的 Windows 原生 .exe 工具"
        />
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {tools.map((tool) => (
            <div
              key={tool.exe_name}
              className="flex items-center justify-between gap-3 rounded-xl border border-slate-200/80 dark:border-[#2e2e33] bg-slate-50/60 dark:bg-[#161619] p-3.5"
            >
              <div className="min-w-0">
                <div className="flex items-center gap-2">
                  <span className="font-semibold text-[13px]">{tool.title}</span>
                  <Badge tone={tool.exists ? "green" : "neutral"}>{tool.exists ? "就绪" : "未检出"}</Badge>
                </div>
                <p className="text-[11.5px] text-slate-500 dark:text-[#a1a1aa] mt-0.5 truncate">{tool.subtitle}</p>
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                {tool.exists && (
                  <Btn size="sm" onClick={() => api.invoke("reveal_path", { path: tool.path })}>
                    <FolderOpen className="h-3.5 w-3.5" />
                  </Btn>
                )}
                <Btn
                  size="sm"
                  variant="primary"
                  disabled={!tool.exists}
                  onClick={async () => {
                    try {
                      const msg = await api.invoke<string>("launch_lingshu_tool_cmd", { exeName: tool.exe_name });
                      setToast({ ok: true, msg });
                    } catch (e: any) {
                      setToast({ ok: false, msg: String(e) });
                    }
                  }}
                >
                  <Play className="h-3.5 w-3.5" /> 启动
                </Btn>
              </div>
            </div>
          ))}
        </div>
      </Card>
    </div>
  );
}
