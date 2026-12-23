import { useEffect, useMemo, useState } from "react";
import {
  LayoutDashboard, FileSpreadsheet, Send, KanbanSquare, Terminal, Server, Rocket, GitBranch, Settings, Moon, Sun,
} from "lucide-react";
import { api, isTapdDone, isTapdHold, type AppConfig, type AppMeta, type ReleaseInfo, type TapdStatePayload } from "./api";
import appIcon from "./assets/app-icon.svg";
import OverviewPage from "./pages/OverviewPage";
import ExporterPage from "./pages/ExporterPage";
import SubmitPage from "./pages/SubmitPage";
import TapdPage from "./pages/TapdPage";
import QagmPage from "./pages/QagmPage";
import PspPage from "./pages/PspPage";
import LauncherPage from "./pages/LauncherPage";
import SkillTestPage from "./pages/SkillTestPage";
import SettingsPage from "./pages/SettingsPage";

type TabId = "overview" | "exporter" | "submit" | "tapd" | "qagm" | "psp" | "launcher" | "skilltest" | "settings";

export default function App() {
  const [meta, setMeta] = useState<AppMeta | null>(null);
  const [tab, setTab] = useState<TabId>("overview");
  const [visited, setVisited] = useState<Set<TabId>>(() => new Set<TabId>(["overview"]));
  const [updateInfo, setUpdateInfo] = useState<ReleaseInfo | null>(null);
  const [submitRunning, setSubmitRunning] = useState(false);
  const [qagmOnline, setQagmOnline] = useState(false);
  const [pspLocked, setPspLocked] = useState(false);
  const [skillTestOverall, setSkillTestOverall] = useState("");

  const switchTab = (next: TabId) => {
    setTab(next);
    setVisited((prev) => {
      if (prev.has(next)) return prev;
      const copy = new Set(prev);
      copy.add(next);
      return copy;
    });
  };
  const [tapdState, setTapdState] = useState<TapdStatePayload>({
    config: {
      workspace_id: "",
      owner: "",
      only_leaf: true,
      auto_refresh_minutes: 10,
      always_on_top: true,
      opacity: 0.95,
      collapsed: false,
    },
    cache: { updated: "", items: [] },
    authorized: false,
  });

  useEffect(() => {
    api.invoke<AppMeta>("get_app_meta").then((m) => {
      setMeta(m);
      document.documentElement.classList.toggle("dark", !!m.config.dark_mode);
    });
    api.invoke<TapdStatePayload>("tapd_load").then(setTapdState).catch(() => {});
    api.invoke<ReleaseInfo | null>("check_update").then(setUpdateInfo).catch(() => {});

    const unTapd = api.listen("tapd://updated", () => {
      api.invoke<TapdStatePayload>("tapd_load").then(setTapdState).catch(() => {});
    });
    return () => {
      unTapd.then((u) => u());
    };
  }, []);

  // Ctrl+1..9 / Cmd+1..9 navigation shortcuts
  useEffect(() => {
    const order: TabId[] = ["overview", "exporter", "submit", "tapd", "qagm", "psp", "launcher", "skilltest", "settings"];
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key >= "1" && e.key <= "9") {
        e.preventDefault();
        switchTab(order[Number(e.key) - 1]);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const tapdActiveCount = useMemo(
    () =>
      (tapdState.cache.items || []).filter(
        (it) => (!tapdState.config.only_leaf || it.type !== "story" || it.leaf) && !isTapdDone(it.status) && !isTapdHold(it.status),
      ).length,
    [tapdState],
  );

  const saveConfig = async (next: AppConfig) => {
    const updated = await api.invoke<AppMeta>("save_app_config", { cfg: next });
    setMeta(updated);
    document.documentElement.classList.toggle("dark", !!updated.config.dark_mode);
  };

  if (!meta) {
    return (
      <div className="flex h-screen items-center justify-center text-slate-400 dark:text-[#71717a] text-[13px]">
        正在加载 XYY_Win_Helper...
      </div>
    );
  }

  const navMain: { id: TabId; label: string; icon: React.ReactNode; badge?: React.ReactNode }[] = [
    { id: "overview", label: "总览", icon: <LayoutDashboard className="h-4 w-4" /> },
    { id: "exporter", label: "导表工具", icon: <FileSpreadsheet className="h-4 w-4" /> },
    {
      id: "submit",
      label: "提交工具",
      icon: <Send className="h-4 w-4" />,
      badge: submitRunning ? <span className="h-2 w-2 rounded-full bg-blue-400 animate-pulse" title="后台任务执行中" /> : undefined,
    },
    {
      id: "tapd",
      label: "TAPD 看板",
      icon: <KanbanSquare className="h-4 w-4" />,
      badge:
        tapdActiveCount > 0 ? (
          <span className="rounded-full bg-slate-200/90 dark:bg-[#2a2a2f] dark:text-[#f3f3f5] px-1.5 py-0.2 text-[10.5px] font-semibold tabular-nums">
            {tapdActiveCount}
          </span>
        ) : undefined,
    },
    {
      id: "qagm",
      label: "QA 御令台",
      icon: <Terminal className="h-4 w-4" />,
      badge: qagmOnline ? <span className="h-2 w-2 rounded-full bg-emerald-500" /> : undefined,
    },
    {
      id: "psp",
      label: "PSP 版本",
      icon: <Server className="h-4 w-4" />,
      badge: pspLocked ? <span className="h-2 w-2 rounded-full bg-emerald-500" /> : undefined,
    },
    { id: "launcher", label: "打包版客户端", icon: <Rocket className="h-4 w-4" /> },
    {
      id: "skilltest",
      label: "测试行为树",
      icon: <GitBranch className="h-4 w-4" />,
      badge:
        skillTestOverall === "installed" ? (
          <span className="h-2 w-2 rounded-full bg-emerald-500" title="测试行为树已接入" />
        ) : skillTestOverall === "conflict" ? (
          <span className="h-2 w-2 rounded-full bg-rose-500" title="存在锚点冲突" />
        ) : undefined,
    },
  ];

  return (
    <div className="flex h-screen overflow-hidden bg-[#f4f6fa] dark:bg-[#111113]">
      {/* Refined Sidebar */}
      <aside className="flex w-[212px] shrink-0 flex-col border-r border-slate-200/80 bg-white/90 backdrop-blur dark:border-[#2a2a2e] dark:bg-[#18181a]">
        <div className="flex items-center gap-2.5 px-4 pt-4 pb-3">
          <img
            src={appIcon}
            alt="XYY_Win_Helper"
            className="h-9 w-9 shrink-0 rounded-xl shadow-sm"
            draggable={false}
          />
          <div className="min-w-0">
            <div className="text-[13.5px] font-bold tracking-tight text-slate-900 dark:text-[#f3f3f5] truncate">
              XYY_Win_Helper
            </div>
            <div className="text-[11px] text-slate-400 dark:text-[#71717a] font-mono">v{meta.version} · Win64</div>
          </div>
        </div>

        <nav className="flex-1 overflow-y-auto px-2.5 py-2 space-y-0.5">
          <div className="px-2.5 pb-1 text-[10.5px] font-semibold uppercase tracking-wider text-slate-400 dark:text-[#71717a]">
            工作台
          </div>
          {navMain.map((item) => {
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => switchTab(item.id)}
                className={`flex w-full items-center justify-between rounded-xl px-3 py-2 text-[13px] font-medium transition-all ${
                  active
                    ? "bg-blue-600 text-white shadow-sm shadow-blue-600/25"
                    : "text-slate-600 hover:bg-slate-100/90 dark:text-neutral-300 dark:hover:bg-neutral-800/80"
                }`}
              >
                <span className="flex items-center gap-2.5">
                  <span className={active ? "text-white" : "text-slate-400 dark:text-[#71717a]"}>{item.icon}</span>
                  <span>{item.label}</span>
                </span>
                {item.badge}
              </button>
            );
          })}

          <div className="px-2.5 pt-4 pb-1 text-[10.5px] font-semibold uppercase tracking-wider text-slate-400 dark:text-[#71717a]">
            系统
          </div>
          <button
            onClick={() => switchTab("settings")}
            className={`flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-[13px] font-medium transition-all ${
              tab === "settings"
                ? "bg-blue-600 text-white shadow-sm shadow-blue-600/25"
                : "text-slate-600 hover:bg-slate-100/90 dark:text-neutral-300 dark:hover:bg-neutral-800/80"
            }`}
          >
            <Settings className={`h-4 w-4 ${tab === "settings" ? "text-white" : "text-slate-400 dark:text-[#71717a]"}`} />
            <span>设置</span>
          </button>
        </nav>

        <div className="border-t border-slate-200/70 dark:border-[#2a2a2e] px-3 py-2.5 flex items-center justify-between">
          <span className="text-[11px] text-slate-400 dark:text-[#71717a]">Ctrl+1~9 切换</span>
          <button
            onClick={() => saveConfig({ ...meta.config, dark_mode: !meta.config.dark_mode })}
            className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 dark:text-[#a1a1aa] dark:hover:bg-neutral-800"
            title="切换深浅色主题"
          >
            {meta.config.dark_mode ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
          </button>
        </div>
      </aside>

      {/* Main Content Area */}
      <main
        className={`flex-1 min-h-0 p-5 flex flex-col ${
          tab === "exporter" || tab === "submit" || tab === "tapd" || tab === "psp" || tab === "skilltest"
            ? "overflow-y-auto lg:overflow-hidden"
            : "overflow-y-auto"
        }`}
      >
        <div
          className={`mx-auto w-full max-w-[1280px] flex-1 min-h-0 flex flex-col ${
            tab === "exporter" || tab === "submit" || tab === "tapd" || tab === "psp" || tab === "skilltest"
              ? "lg:overflow-hidden"
              : ""
          }`}
        >
          {visited.has("overview") && (
            <div className={tab === "overview" ? "block" : "hidden"}>
              <OverviewPage
                meta={meta}
                updateInfo={updateInfo}
                onGoSettings={() => switchTab("settings")}
                onDownloadUpdate={async () => {
                  if (updateInfo?.download_url) {
                    await api.invoke("download_update", {
                      url: updateInfo.download_url,
                      assetName: updateInfo.asset_name,
                    });
                  }
                }}
              />
            </div>
          )}
          {visited.has("exporter") && (
            <div className={tab === "exporter" ? "flex flex-1 min-h-0 flex-col" : "hidden"}>
              <ExporterPage />
            </div>
          )}
          {visited.has("submit") && (
            <div className={tab === "submit" ? "flex flex-1 min-h-0 flex-col" : "hidden"}>
              <SubmitPage
                tapdItems={tapdState.cache.items}
                tapdWs={tapdState.config.workspace_id}
                tapdOnlyLeaf={tapdState.config.only_leaf}
                onStreamingChange={setSubmitRunning}
              />
            </div>
          )}
          {visited.has("tapd") && (
            <div className={tab === "tapd" ? "flex flex-1 min-h-0 flex-col" : "hidden"}>
              <TapdPage state={tapdState} onStateChange={setTapdState} />
            </div>
          )}
          {visited.has("qagm") && (
            <div className={tab === "qagm" ? "flex flex-1 min-h-0 flex-col" : "hidden"}>
              <QagmPage onConnectedChange={setQagmOnline} />
            </div>
          )}
          {visited.has("psp") && (
            <div className={tab === "psp" ? "flex flex-1 min-h-0 flex-col" : "hidden"}>
              <PspPage workspaceKey={meta.workspace_root} onLockedChange={setPspLocked} />
            </div>
          )}
          {visited.has("launcher") && (
            <div className={tab === "launcher" ? "flex flex-1 min-h-0 flex-col" : "hidden"}>
              <LauncherPage workspaceKey={meta.workspace_root} cfg={meta.config} onSaveConfig={saveConfig} />
            </div>
          )}
          {visited.has("skilltest") && (
            <div className={tab === "skilltest" ? "flex flex-1 min-h-0 flex-col" : "hidden"}>
              <SkillTestPage workspaceKey={meta.workspace_root} onStatusChange={setSkillTestOverall} />
            </div>
          )}
          {visited.has("settings") && (
            <div className={tab === "settings" ? "block" : "hidden"}>
              <SettingsPage
                meta={meta}
                updateInfo={updateInfo}
                onSaveConfig={saveConfig}
                onCheckUpdate={async () => {
                  const r = await api.invoke<ReleaseInfo | null>("check_update");
                  setUpdateInfo(r);
                }}
              />
            </div>
          )}
        </div>
      </main>
    </div>
  );
}
