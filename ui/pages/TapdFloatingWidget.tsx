import { useEffect, useState } from "react";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { Pin, RefreshCw, Copy, Check, Play, ChevronUp, ChevronDown, X } from "lucide-react";
import {
  api, copyToClipboard, formatTapdP4Text, isTapdDoing, isTapdDone, isTapdHold, tapdWebUrl,
  type AppMeta, type TapdItem, type TapdStatePayload,
} from "../api";
import { Badge } from "../components/ui";

export default function TapdFloatingWidget() {
  const [state, setState] = useState<TapdStatePayload | null>(null);
  const [collapsed, setCollapsed] = useState(false);
  const [pinned, setPinned] = useState(true);
  const [busy, setBusy] = useState(false);
  const [copiedId, setCopiedId] = useState("");

  const load = async () => {
    const res = await api.invoke<TapdStatePayload>("tapd_load");
    setState(res);
    setCollapsed(res.config.collapsed);
    setPinned(res.config.always_on_top);
  };

  useEffect(() => {
    load();
    api.invoke<AppMeta>("get_app_meta").then((m) => {
      document.documentElement.classList.toggle("dark", !!m.config.dark_mode);
    }).catch(() => {});
    const u = api.listen("tapd://updated", () => load());
    const uTheme = api.listen<boolean>("app://theme", (ev) => {
      document.documentElement.classList.toggle("dark", !!ev.payload);
    });
    return () => {
      u.then((f) => f());
      uTheme.then((f) => f());
    };
  }, []);

  const win = getCurrentWindow();

  const toggleCollapse = async () => {
    const next = !collapsed;
    setCollapsed(next);
    await win.setSize(new LogicalSize(400, next ? 52 : 480));
    if (state) {
      await api.invoke("tapd_save_config", { config: { ...state.config, collapsed: next } });
    }
  };

  const togglePin = async () => {
    const next = !pinned;
    setPinned(next);
    await win.setAlwaysOnTop(next);
    if (state) {
      await api.invoke("tapd_save_config", { config: { ...state.config, always_on_top: next } });
    }
  };

  const activeItems = (state?.cache.items || []).filter(
    (it) => (!state?.config.only_leaf || it.type !== "story" || it.leaf) && !isTapdDone(it.status) && !isTapdHold(it.status),
  );

  return (
    <div className="flex h-screen flex-col bg-white dark:bg-[#18181a] text-slate-800 dark:text-[#f3f3f5] border border-slate-300/80 dark:border-[#2e2e33] overflow-hidden">
      {/* Draggable header */}
      <div
        data-tauri-drag-region
        className="flex items-center justify-between px-3 py-2.5 bg-gradient-to-r from-blue-600 to-indigo-600 text-white cursor-move shrink-0"
      >
        <div className="flex items-center gap-2 pointer-events-none">
          <span className="text-[13px] font-bold">TAPD 待办</span>
          <span className="rounded-full bg-white/20 px-2 py-0.5 text-[11px] font-semibold tabular-nums">
            {activeItems.length}
          </span>
        </div>
        <div className="flex items-center gap-1">
          <button
            onClick={async () => {
              setBusy(true);
              try {
                const next = await api.invoke<TapdStatePayload>("tapd_sync");
                setState(next);
              } finally {
                setBusy(false);
              }
            }}
            className="rounded-lg p-1 hover:bg-white/20"
            title="刷新"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} />
          </button>
          <button
            onClick={togglePin}
            className={`rounded-lg p-1 ${pinned ? "bg-white/25" : "hover:bg-white/20"}`}
            title="置顶"
          >
            <Pin className="h-3.5 w-3.5" />
          </button>
          <button onClick={toggleCollapse} className="rounded-lg p-1 hover:bg-white/20" title="折叠/展开">
            {collapsed ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronUp className="h-3.5 w-3.5" />}
          </button>
          <button onClick={() => win.close()} className="rounded-lg p-1 hover:bg-white/20" title="关闭">
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {!collapsed && (
        <div className="flex-1 overflow-y-auto divide-y divide-slate-100 dark:divide-[#27272b] flex flex-col">
          {activeItems.length === 0 ? (
            <div className="flex flex-1 flex-col items-center justify-center p-6 text-center gap-1.5">
              <div className="text-[13px] font-medium text-slate-500 dark:text-[#d4d4d8]">
                {state?.authorized ? "暂无待办单据" : "尚未授权登录 TAPD"}
              </div>
              <div className="text-[11.5px] text-slate-400 dark:text-[#71717a]">
                {state?.authorized ? "点击右上角刷新同步最新单据" : "请在主窗口「TAPD 看板」中完成授权"}
              </div>
            </div>
          ) : (
            activeItems.map((it: TapdItem) => {
              const doing = isTapdDoing(it.status);
              return (
                <div key={it.id} className="px-3 py-2.5 hover:bg-slate-50 dark:hover:bg-neutral-800/60">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-1.5 min-w-0">
                      <Badge tone={it.type === "bug" ? "red" : it.type === "task" ? "blue" : "purple"}>
                        {it.type === "bug" ? "B" : it.type === "task" ? "T" : "S"}
                      </Badge>
                      <button
                        onClick={() => api.invoke("open_url", { url: tapdWebUrl(state?.config.workspace_id || "", it) })}
                        className="text-left text-[12.5px] font-medium truncate hover:text-blue-600 dark:hover:text-blue-400"
                      >
                        {it.name}
                      </button>
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        onClick={async () => {
                          await copyToClipboard(formatTapdP4Text(it, state?.config.workspace_id || ""));
                          setCopiedId(it.id);
                          setTimeout(() => setCopiedId(""), 1200);
                        }}
                        className="rounded-md border border-slate-200 dark:border-[#36363c] px-1.5 py-0.5 text-[11px] hover:bg-slate-100 dark:hover:bg-[#2a2a2f]"
                      >
                        {copiedId === it.id ? "已复制" : <Copy className="h-3 w-3 inline" />}
                      </button>
                      <button
                        onClick={async () => {
                          await api.invoke("tapd_transition", { item: it });
                          load();
                        }}
                        className={`rounded-md px-1.5 py-0.5 text-[11px] text-white ${
                          doing ? "bg-emerald-600 hover:bg-emerald-700" : "bg-blue-600 hover:bg-blue-700"
                        }`}
                      >
                        {doing ? <Check className="h-3 w-3 inline" /> : <Play className="h-3 w-3 inline" />}
                      </button>
                    </div>
                  </div>
                  {it.due && <div className="mt-0.5 text-[11px] text-slate-400">截止 {it.due}</div>}
                </div>
              );
            })
          )}
        </div>
      )}
    </div>
  );
}
