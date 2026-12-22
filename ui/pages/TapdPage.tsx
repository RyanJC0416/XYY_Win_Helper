import { useMemo, useState } from "react";
import {
  KanbanSquare, RefreshCw, KeyRound, PictureInPicture2, Copy, ExternalLink, Play, Check,
} from "lucide-react";
import {
  api, copyToClipboard, formatShortTapdId, formatTapdP4Text, isTapdDoing, isTapdDone, isTapdHold,
  tapdStatusLabel, tapdWebUrl, type TapdItem, type TapdStatePayload,
} from "../api";
import { Badge, Btn, Card, EmptyState, Input, PageHeader, ToastBanner } from "../components/ui";

type FilterKey = "active" | "story" | "task" | "bug" | "overdue" | "all";

export default function TapdPage({
  state,
  onStateChange,
}: {
  state: TapdStatePayload;
  onStateChange: (next: TapdStatePayload) => void;
}) {
  const [filter, setFilter] = useState<FilterKey>("active");
  const [search, setSearch] = useState("");
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState<{ ok: boolean; msg: string } | null>(null);

  const today = new Date().toISOString().slice(0, 10);

  const items = useMemo(() => {
    const q = search.trim().toLowerCase();
    return (state.cache.items || [])
      .filter((it) => {
        if (state.config.only_leaf && it.type === "story" && !it.leaf) return false;
        if (q && !it.name.toLowerCase().includes(q) && !it.id.toLowerCase().includes(q) && !it.owner.toLowerCase().includes(q)) {
          return false;
        }
        const active = !isTapdDone(it.status) && !isTapdHold(it.status);
        if (filter === "active") return active;
        if (filter === "story") return active && it.type === "story";
        if (filter === "task") return active && it.type === "task";
        if (filter === "bug") return active && it.type === "bug";
        if (filter === "overdue") return active && !!it.due && it.due < today;
        return true;
      })
      .sort((a, b) => {
        const aAct = !isTapdDone(a.status) && !isTapdHold(a.status) ? 0 : 1;
        const bAct = !isTapdDone(b.status) && !isTapdHold(b.status) ? 0 : 1;
        if (aAct !== bAct) return aAct - bAct;
        const da = a.due || "9999-99-99";
        const db = b.due || "9999-99-99";
        if (da !== db) return da.localeCompare(db);
        return b.id.localeCompare(a.id);
      });
  }, [state, filter, search, today]);

  const updateConfig = async (patch: Partial<TapdStatePayload["config"]>) => {
    const nextCfg = { ...state.config, ...patch };
    onStateChange({ ...state, config: nextCfg });
    await api.invoke("tapd_save_config", { config: nextCfg });
  };

  const handleSync = async () => {
    setBusy(true);
    try {
      const next = await api.invoke<TapdStatePayload>("tapd_sync");
      onStateChange(next);
      setToast({ ok: true, msg: `同步完成，共 ${next.cache.items.length} 条单据` });
    } catch (e: any) {
      setToast({ ok: false, msg: String(e) });
    } finally {
      setBusy(false);
    }
  };

  const handleAuth = async () => {
    setBusy(true);
    setToast({ ok: true, msg: "已在浏览器打开 TAPD 授权页，请完成登录..." });
    try {
      const next = await api.invoke<TapdStatePayload>("tapd_authorize");
      onStateChange(next);
      setToast({ ok: true, msg: `授权并同步完成，共 ${next.cache.items.length} 条` });
    } catch (e: any) {
      setToast({ ok: false, msg: String(e) });
    } finally {
      setBusy(false);
    }
  };

  const handleTransition = async (item: TapdItem) => {
    setBusy(true);
    try {
      const newSt = await api.invoke<string>("tapd_transition", { item });
      const nextItems = state.cache.items.map((x) => (x.id === item.id ? { ...x, status: newSt } : x));
      onStateChange({ ...state, cache: { ...state.cache, items: nextItems } });
      setToast({ ok: true, msg: `已更新「${item.name}」状态` });
    } catch (e: any) {
      setToast({ ok: false, msg: String(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-1 flex-col gap-4 min-h-0">
      <PageHeader
        icon={<KanbanSquare className="h-5 w-5" />}
        title="TAPD 看板"
        subtitle={state.cache.updated ? `上次同步：${state.cache.updated}` : "OAuth 2.0 授权 + MCP 实时单据 + 独立桌面置顶浮窗"}
        actions={
          <>
            <Btn onClick={() => api.invoke("tapd_toggle_widget")}>
              <PictureInPicture2 className="h-3.5 w-3.5" /> 开关置顶浮窗
            </Btn>
            <Btn variant={state.authorized ? "secondary" : "primary"} onClick={handleAuth} disabled={busy}>
              <KeyRound className="h-3.5 w-3.5" /> {state.authorized ? "重新授权" : "授权登录 TAPD"}
            </Btn>
            {state.authorized && (
              <Btn variant="primary" onClick={handleSync} disabled={busy}>
                <RefreshCw className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} /> 同步单据
              </Btn>
            )}
          </>
        }
      />

      <ToastBanner toast={toast} onClose={() => setToast(null)} />

      <Card>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex flex-wrap items-center gap-2 text-[12.5px]">
            <span className="text-slate-500">项目 ID</span>
            <Input
              placeholder="留空自动识别"
              value={state.config.workspace_id}
              onChange={(e) => updateConfig({ workspace_id: e.target.value })}
              className="w-28 py-1"
            />
            <span className="text-slate-500">处理人</span>
            <Input
              placeholder="留空自动识别"
              value={state.config.owner}
              onChange={(e) => updateConfig({ owner: e.target.value })}
              className="w-32 py-1"
            />
            <label className="inline-flex items-center gap-1.5 cursor-pointer ml-1">
              <input
                type="checkbox"
                checked={state.config.only_leaf}
                onChange={(e) => updateConfig({ only_leaf: e.target.checked })}
              />
              <span>仅叶子需求</span>
            </label>
          </div>
          <Input
            placeholder="搜索标题 / ID / 处理人..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            className="w-56 py-1"
          />
        </div>

        <div className="mt-3 flex flex-wrap gap-1.5">
          {[
            { id: "active", label: "进行中" },
            { id: "story", label: "需求" },
            { id: "task", label: "任务" },
            { id: "bug", label: "缺陷" },
            { id: "overdue", label: "已逾期" },
            { id: "all", label: "全部" },
          ].map((f) => (
            <button
              key={f.id}
              onClick={() => setFilter(f.id as FilterKey)}
              className={`rounded-full px-3 py-1 text-[12px] font-medium transition-all ${
                filter === f.id
                  ? "bg-blue-600 text-white shadow-sm"
                  : "bg-slate-100 text-slate-600 hover:bg-slate-200/80 dark:bg-slate-800 dark:text-slate-300"
              }`}
            >
              {f.label}
            </button>
          ))}
        </div>
      </Card>

      <Card className="p-0 overflow-hidden flex-1 flex flex-col min-h-[260px]">
        <div className="flex-1 overflow-y-auto divide-y divide-slate-100 dark:divide-slate-800/80 flex flex-col">
          {items.length === 0 ? (
            <EmptyState
              icon={<KanbanSquare className="h-5 w-5" />}
              title={state.authorized ? "当前筛选下暂无工作项" : "尚未连接 TAPD 账号"}
              hint={
                state.authorized
                  ? "可切换上方筛选条件或点击「同步单据」拉取最新状态"
                  : "授权登录后自动同步你的需求、任务与缺陷，并支持一键复制 P4 提交描述"
              }
              action={
                !state.authorized ? (
                  <Btn variant="primary" onClick={handleAuth} disabled={busy}>
                    <KeyRound className="h-3.5 w-3.5" /> 立即授权登录 TAPD
                  </Btn>
                ) : undefined
              }
            />
          ) : (
            items.map((item) => {
              const overdue = !isTapdDone(item.status) && !!item.due && item.due < today;
              const doing = isTapdDoing(item.status);
              return (
                <div
                  key={item.id}
                  className="flex items-center justify-between gap-3 px-4 py-3 hover:bg-slate-50/80 dark:hover:bg-slate-800/40 transition-colors"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <Badge tone={item.type === "bug" ? "red" : item.type === "task" ? "blue" : "purple"}>
                        {item.type.toUpperCase()}
                      </Badge>
                      <button
                        onClick={() => api.invoke("open_url", { url: tapdWebUrl(state.config.workspace_id, item) })}
                        className="text-left text-[13px] font-semibold text-slate-800 hover:text-blue-600 dark:text-slate-100 dark:hover:text-blue-400 truncate"
                      >
                        {item.name}
                      </button>
                      <ExternalLink className="h-3 w-3 text-slate-300 shrink-0" />
                    </div>
                    <div className="mt-1 flex items-center gap-2.5 text-[11.5px] text-slate-400">
                      <span className="font-mono">#{formatShortTapdId(item.id, state.config.workspace_id)}</span>
                      <Badge tone={doing ? "green" : "neutral"}>{tapdStatusLabel(item.type, item.status)}</Badge>
                      {item.due && (
                        <span className={overdue ? "font-semibold text-rose-500" : ""}>
                          截止 {item.due}{overdue ? " (已逾期)" : ""}
                        </span>
                      )}
                      {item.owner && <span>{item.owner}</span>}
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5 shrink-0">
                    <Btn
                      size="sm"
                      onClick={async () => {
                        await copyToClipboard(formatTapdP4Text(item, state.config.workspace_id));
                        setToast({ ok: true, msg: "已复制 P4 提交描述" });
                      }}
                    >
                      <Copy className="h-3.5 w-3.5" /> P4
                    </Btn>
                    {!isTapdDone(item.status) && (
                      <Btn
                        size="sm"
                        variant={doing ? "primary" : "secondary"}
                        disabled={busy}
                        onClick={() => handleTransition(item)}
                      >
                        {doing ? <Check className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5" />}
                        {doing ? "完成" : "开始"}
                      </Btn>
                    )}
                  </div>
                </div>
              );
            })
          )}
        </div>
      </Card>
    </div>
  );
}
