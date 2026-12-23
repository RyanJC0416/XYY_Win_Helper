import { useEffect, useMemo, useState } from "react";
import {
  Send, RefreshCw, Plus, Square, FolderSearch, DownloadCloud, ClipboardList, CheckCircle, Trash2,
} from "lucide-react";
import {
  api,
  formatShortTapdId,
  formatTapdP4Text,
  isTapdDoing,
  isTapdDone,
  isTapdHold,
  tapdStatusLabel,
  type TapdItem,
} from "../api";
import { Badge, Btn, Card, EmptyState, Input, LogPanel, PageHeader, SectionHeader, Select, ToastBanner } from "../components/ui";

export default function SubmitPage({
  tapdItems,
  tapdWs,
  tapdOnlyLeaf = true,
  onStreamingChange,
}: {
  tapdItems: TapdItem[];
  tapdWs: string;
  tapdOnlyLeaf?: boolean;
  onStreamingChange?: (s: boolean) => void;
}) {
  const [info, setInfo] = useState<any>(null);
  const [cls, setCls] = useState<any[]>([]);
  const [selectedCl, setSelectedCl] = useState("");
  const [detail, setDetail] = useState<any>(null);
  const [descEdit, setDescEdit] = useState("");
  const [newClDesc, setNewClDesc] = useState("");
  const [selectedFiles, setSelectedFiles] = useState<Set<string>>(new Set());
  const [moveTargetCl, setMoveTargetCl] = useState("");
  const [showTapdPicker, setShowTapdPicker] = useState(false);
  const [tapdQuery, setTapdQuery] = useState("");
  const [tapdIncludeDone, setTapdIncludeDone] = useState(false);

  const [subTab, setSubTab] = useState<"cl" | "reconcile" | "sync">("cl");
  const [preset, setPreset] = useState("");
  const [reconcilePrev, setReconcilePrev] = useState<any>(null);
  const [reconcileSel, setReconcileSel] = useState<Set<number>>(new Set());
  const [conflicts, setConflicts] = useState<any[]>([]);
  const [conflictSel, setConflictSel] = useState<Set<string>>(new Set());

  const conflictKey = (c: any): string =>
    String(c?.depotFile || c?.streamPath || c?.clientFile || "").toLowerCase();

  const fmtNow = (): string => {
    const d = new Date();
    const pad = (n: number) => String(n).padStart(2, "0");
    return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
  };

  const [busy, setBusy] = useState(false);
  const [streaming, setStreaming] = useState(false);
  const [canCancel, setCanCancel] = useState(false);
  const [phase, setPhase] = useState("");
  const [queueInfo, setQueueInfo] = useState<{ total: number; position: number } | null>(null);
  const [checks, setChecks] = useState<any[]>([]);
  const [logs, setLogs] = useState<string[]>([]);
  const [logExpanded, setLogExpanded] = useState(false);
  const [toast, setToast] = useState<{ ok: boolean; msg: string } | null>(null);

  const phaseLabel = (raw: string): string => {
    const map: Record<string, string> = {
      matching_rules: "匹配检查规则",
      shelving_snapshot: "搁置并建立快照",
      enqueuing: "正在入队 CheckServer",
      check_queued: "队列排队中",
      check_matching: "多人合提匹配中",
      check_prepare: "准备检查环境",
      check_running: "服务端检查执行中",
      check_waiting_submit: "检查通过·准备提交",
      check_polling: "查询检查状态",
      backing_up: "提交前自动备份",
      verifying_consistency: "一致性守卫复核",
      committing: "正在提交至 Perforce",
      notifying_server: "通知 CheckServer",
      syncing: "同步拉新中",
      dry_run: "拉新预演中",
      force_sync: "处理冲突文件中",
    };
    return map[raw] || raw;
  };

  const selectableConflicts = useMemo(() => conflicts.filter((c) => !c.is_opened), [conflicts]);
  const openedConflicts = useMemo(() => conflicts.filter((c) => !!c.is_opened), [conflicts]);
  const selectedConflicts = useMemo(
    () => selectableConflicts.filter((c) => conflictSel.has(conflictKey(c))),
    [selectableConflicts, conflictSel],
  );
  const skippedConflicts = useMemo(
    () => selectableConflicts.filter((c) => !conflictSel.has(conflictKey(c))),
    [selectableConflicts, conflictSel],
  );
  const allSelectableChecked =
    selectableConflicts.length > 0 && selectedConflicts.length === selectableConflicts.length;

  const toggleConflict = (c: any) => {
    if (c.is_opened || busy || streaming) return;
    const key = conflictKey(c);
    if (!key) return;
    setConflictSel((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  const selectAllConflicts = () => {
    const next = new Set<string>();
    selectableConflicts.forEach((c) => {
      const k = conflictKey(c);
      if (k) next.add(k);
    });
    setConflictSel(next);
  };

  const clearConflictSelection = () => setConflictSel(new Set());

  const handleClearLogs = () => {
    setLogs([]);
    setChecks([]);
    setToast(null);
    if (!streaming) {
      setPhase("");
      setQueueInfo(null);
    }
  };

  useEffect(() => {
    onStreamingChange?.(streaming);
  }, [streaming, onStreamingChange]);

  const pickerTapdItems = useMemo(() => {
    const q = tapdQuery.trim().toLowerCase();
    const list = (tapdItems || []).filter((it) => {
      if (tapdOnlyLeaf && it.type === "story" && !it.leaf) return false;
      if (!tapdIncludeDone && (isTapdDone(it.status) || isTapdHold(it.status))) return false;
      if (q) {
        const sid = formatShortTapdId(it.id, tapdWs).toLowerCase();
        if (
          !it.name.toLowerCase().includes(q) &&
          !sid.includes(q) &&
          !it.id.toLowerCase().includes(q) &&
          !(it.type || "").toLowerCase().includes(q)
        ) {
          return false;
        }
      }
      return true;
    });
    const rank = (it: TapdItem) => {
      if (isTapdDone(it.status)) return 3;
      if (isTapdHold(it.status)) return 2;
      if (isTapdDoing(it.status)) return 0;
      return 1;
    };
    return [...list].sort((a, b) => rank(a) - rank(b));
  }, [tapdItems, tapdWs, tapdOnlyLeaf, tapdQuery, tapdIncludeDone]);

  const isLocalOnlyCl = descEdit.includes("[LOCAL·勿提]") || descEdit.includes("禁止上传");

  const refresh = () => {
    setBusy(true);
    api.invoke("submit_refresh");
  };

  const selectCl = (cl: string) => {
    setSelectedCl(cl);
    setSelectedFiles(new Set());
    setBusy(true);
    api.invoke("submit_cl_detail", { cl });
  };

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | null = null;
    (async () => {
      const fn = await api.listen<any>("submit://event", (ev) => {
        const p = ev.payload;
        if (p.type === "info") {
          setBusy(false);
          if (p.ok) {
            setInfo(p.data);
            setPreset((cur) => cur || p.data.reconcile_presets?.[0]?.name || "");
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "cls") {
          setBusy(false);
          if (p.ok) {
            const list = p.data || [];
            setCls(list);
            setSelectedCl((cur) => {
              const keep = cur && list.some((c: any) => c.cl === cur);
              const target = keep ? cur : list[0]?.cl || "";
              if (target) {
                api.invoke("submit_cl_detail", { cl: target });
              } else {
                setDetail(null);
                setDescEdit("");
              }
              return target;
            });
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "detail") {
          setBusy(false);
          if (p.ok) {
            setDetail(p.data);
            setDescEdit(p.data.description || "");
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "action") {
          setBusy(false);
          if (p.ok) {
            setToast({ ok: !!p.data.success, msg: p.data.message || p.data.error || `${p.label}完成` });
            if (Array.isArray(p.data.logs) && p.data.logs.length > 0) {
              setLogs((prev) => [...prev.slice(-1500), ...p.data.logs]);
            }
            if (Array.isArray(p.data.succeeded) && p.data.succeeded.length > 0) {
              const doneSet = new Set<string>(
                p.data.succeeded.map((s: any) => String(s || "").toLowerCase()).filter(Boolean),
              );
              setConflicts((prev) =>
                prev.filter(
                  (c) =>
                    !doneSet.has(String(c.depotFile || "").toLowerCase()) &&
                    !doneSet.has(String(c.clientFile || "").toLowerCase()) &&
                    !doneSet.has(String(c.streamPath || "").toLowerCase()),
                ),
              );
              setConflictSel((prev) => {
                const next = new Set(prev);
                doneSet.forEach((k) => next.delete(k));
                return next;
              });
            } else if (p.data.success && String(p.label || "").includes("Force Get")) {
              setConflicts([]);
              setConflictSel(new Set());
            }
            refresh();
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "reconcile_preview") {
          setBusy(false);
          if (p.ok) {
            setReconcilePrev(p.data);
            const init = new Set<number>();
            (p.data.items || []).forEach((it: any, idx: number) => {
              if (!it.is_binary_artifact) init.add(idx);
            });
            setReconcileSel(init);
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "log") {
          setLogs((prev) => [...prev.slice(-1500), p.line]);
        } else if (p.type === "phase") {
          setPhase(p.phase || "");
          setCanCancel(!!p.can_cancel);
          if (p.phase !== "check_queued") {
            setQueueInfo(null);
          }
        } else if (p.type === "queue") {
          setQueueInfo({ total: Number(p.total || 0), position: Number(p.position || 0) });
        } else if (p.type === "checks") {
          setChecks([...(p.checks || []), ...(p.submits || [])]);
        } else if (p.type === "sync_conflicts") {
          setConflicts(p.conflicts || []);
          setConflictSel(new Set());
        } else if (p.type === "stream_done") {
          setStreaming(false);
          setBusy(false);
          setCanCancel(false);
          setPhase("");
          setQueueInfo(null);
          if (p.ok) {
            setToast({ ok: !!p.data.success, msg: p.data.message || p.data.error || "执行完成" });
            if (Array.isArray(p.data?.succeeded) && p.data.succeeded.length > 0) {
              const doneSet = new Set<string>(
                p.data.succeeded.map((s: any) => String(s || "").toLowerCase()).filter(Boolean),
              );
              setConflicts((prev) =>
                prev.filter(
                  (c) =>
                    !doneSet.has(String(c.depotFile || "").toLowerCase()) &&
                    !doneSet.has(String(c.clientFile || "").toLowerCase()) &&
                    !doneSet.has(String(c.streamPath || "").toLowerCase()),
                ),
              );
              setConflictSel((prev) => {
                const next = new Set(prev);
                doneSet.forEach((k) => next.delete(k));
                return next;
              });
            }
            refresh();
          } else {
            setToast({ ok: false, msg: p.error });
          }
        }
      });
      if (!alive) {
        fn();
        return;
      }
      unlisten = fn;
      refresh();
    })();
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  return (
    <div className="flex flex-1 flex-col gap-4 min-h-0">
      <PageHeader
        icon={<Send className="h-5 w-5" />}
        title="提交工具 (SubmitTool)"
        subtitle="Perforce CL 管理、Reconcile、Sync 拉新与 CheckServer 提测/提交"
        badges={
          info && (
            <>
              <Badge tone={info.p4_connected ? "green" : "red"} dot>
                {info.p4_connected ? info.p4client : "P4 未连接"}
              </Badge>
              <Badge tone={info.check_server_ok ? "green" : "amber"} dot>
                {info.check_server_ok ? "CheckServer 在线" : "CheckServer 离线"}
              </Badge>
            </>
          )
        }
        actions={
          streaming ? (
            <Btn
              variant="danger"
              onClick={() =>
                api.invoke("submit_cancel", { graceful: canCancel }).catch(() => {
                  setStreaming(false);
                  setBusy(false);
                  setPhase("");
                  setQueueInfo(null);
                })
              }
            >
              <Square className="h-3.5 w-3.5" /> 取消任务
            </Btn>
          ) : (
            <Btn onClick={refresh} disabled={busy}>
              <RefreshCw className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} /> 刷新 CL
            </Btn>
          )
        }
      />

      <ToastBanner toast={toast} onClose={() => setToast(null)} />

      {/* Sub-tabs */}
      <div className="inline-flex shrink-0 rounded-xl bg-slate-200/70 dark:bg-[#18181a] dark:border dark:border-[#2a2a2e] p-1 gap-1 w-fit">
        {[
          { id: "cl", label: "CL 管理与提测/提交" },
          { id: "reconcile", label: "扫描未检出 (Reconcile)" },
          { id: "sync", label: "拉新与冲突处理 (Sync)" },
        ].map((t) => (
          <button
            key={t.id}
            onClick={() => setSubTab(t.id as any)}
            className={`rounded-lg px-3.5 py-1.5 text-[12.5px] font-medium transition-all ${
              subTab === t.id
                ? "bg-white text-slate-900 shadow-sm dark:bg-[#2c2c31] dark:text-[#f3f3f5]"
                : "text-slate-600 hover:text-slate-900 dark:text-[#a1a1aa] dark:hover:text-[#f3f3f5]"
            }`}
          >
            {t.label}
          </button>
        ))}
      </div>

      {subTab === "cl" && (
        <div className="grid grid-cols-1 lg:grid-cols-12 gap-4 flex-1 min-h-0">
          {/* Left: CL List */}
          <Card className="lg:col-span-4 flex flex-col min-h-0 overflow-hidden">
            <SectionHeader title="Pending CL 列表" subtitle={`${cls.length} 个`} />
            <div className="flex gap-1.5 mb-3 shrink-0">
              <Input
                placeholder="新 CL 描述..."
                value={newClDesc}
                onChange={(e) => setNewClDesc(e.target.value)}
                className="flex-1 min-w-0"
              />
              <Btn
                variant="primary"
                disabled={!newClDesc.trim() || busy}
                onClick={() => {
                  const d = newClDesc.trim();
                  setNewClDesc("");
                  setBusy(true);
                  api.invoke("submit_simple_action", { label: "新建 CL", args: ["create-cl", "--desc", d] });
                }}
              >
                <Plus className="h-3.5 w-3.5" /> 新建
              </Btn>
            </div>
            <div className="flex-1 min-h-0 overflow-y-auto space-y-1.5 pr-1 flex flex-col">
              {cls.length === 0 ? (
                <EmptyState
                  icon={<ClipboardList className="h-5 w-5" />}
                  title="暂无 Pending CL"
                  hint="配置 Perforce 连接后点击「刷新 CL」，或在上方输入描述新建一个 CL"
                />
              ) : (
                cls.map((c) => {
                const active = selectedCl === c.cl;
                return (
                  <div
                    key={c.cl}
                    onClick={() => selectCl(c.cl)}
                    className={`shrink-0 rounded-xl border p-2.5 cursor-pointer transition-all ${
                      active
                        ? "border-blue-500/70 bg-blue-50/70 dark:border-blue-500/60 dark:bg-blue-500/15"
                        : "border-slate-200/70 hover:bg-slate-50 dark:border-[#2e2e33] dark:hover:bg-neutral-800/60"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-mono text-[13px] font-bold">CL {c.cl}</span>
                      <div className="flex items-center gap-1">
                        <Badge tone="neutral">{c.opened_count} 文件</Badge>
                        {c.stale_count > 0 && <Badge tone="amber">{c.stale_count} 过期</Badge>}
                        {c.unresolved_count > 0 && <Badge tone="red">{c.unresolved_count} 冲突</Badge>}
                      </div>
                    </div>
                    <p className="mt-1 text-[11.5px] text-slate-500 dark:text-[#a1a1aa] line-clamp-2">
                      {c.description?.trim() || "（无描述）"}
                    </p>
                  </div>
                );
              }))}
            </div>
          </Card>

          {/* Right: CL Detail */}
          <Card className="lg:col-span-8 flex flex-col min-h-0 overflow-hidden">
            {detail ? (
              <>
                <SectionHeader
                  title={`CL ${detail.cl}`}
                  subtitle={`${detail.opened.length} 个检出 · ${detail.shelved.length} 个搁置`}
                  right={
                    <Btn size="sm" onClick={() => setShowTapdPicker((v) => !v)}>
                      <ClipboardList className="h-3.5 w-3.5" /> 从 TAPD 填入描述
                    </Btn>
                  }
                />

                {showTapdPicker && (
                  <div className="mb-2.5 rounded-xl border border-blue-200 bg-blue-50/50 dark:border-blue-500/30 dark:bg-blue-500/10 p-2.5 space-y-2 shrink-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <Input
                        placeholder="搜索当前 TAPD 标题 / 短 ID / 类型..."
                        value={tapdQuery}
                        onChange={(e) => setTapdQuery(e.target.value)}
                        className="flex-1 min-w-[160px] h-[30px] text-[12px]"
                      />
                      <label className="inline-flex items-center gap-1.5 text-[11.5px] text-slate-600 dark:text-[#d4d4d8] cursor-pointer shrink-0">
                        <input
                          type="checkbox"
                          checked={tapdIncludeDone}
                          onChange={(e) => setTapdIncludeDone(e.target.checked)}
                        />
                        <span>包含已完成</span>
                      </label>
                      <span className="text-[11px] text-slate-400 dark:text-[#71717a] tabular-nums shrink-0">
                        {pickerTapdItems.length} 条
                      </span>
                    </div>
                    <div className="max-h-48 overflow-y-auto space-y-1 pr-0.5">
                      {tapdItems.length === 0 ? (
                        <div className="text-[11.5px] text-slate-400 px-2 py-1">TAPD 缓存为空，请先去「TAPD 看板」同步</div>
                      ) : pickerTapdItems.length === 0 ? (
                        <div className="text-[11.5px] text-slate-400 px-2 py-1">
                          没有匹配的{tapdIncludeDone ? "" : "未完成"}单据，可尝试更换关键词或勾选「包含已完成」
                        </div>
                      ) : (
                        pickerTapdItems.map((it) => {
                          const txt = formatTapdP4Text(it, tapdWs);
                          const stLabel = tapdStatusLabel(it.type, it.status);
                          const stTone = isTapdDone(it.status)
                            ? "neutral"
                            : isTapdDoing(it.status)
                              ? "green"
                              : "blue";
                          return (
                            <button
                              key={`${it.type}-${it.id}`}
                              onClick={() => {
                                setDescEdit(txt);
                                setShowTapdPicker(false);
                              }}
                              className="flex w-full items-center gap-1.5 text-left rounded-lg px-2 py-1.5 text-[12px] hover:bg-blue-100/80 dark:hover:bg-blue-500/20"
                              title={txt}
                            >
                              <Badge tone={it.type === "bug" ? "red" : "purple"}>
                                {it.type === "bug" ? "BUG" : it.type === "task" ? "TASK" : "STORY"}
                              </Badge>
                              <Badge tone={stTone}>{stLabel}</Badge>
                              <span className="font-mono text-[11px] text-slate-500 dark:text-[#a1a1aa] shrink-0">
                                {formatShortTapdId(it.id, tapdWs)}
                              </span>
                              <span className="truncate text-slate-800 dark:text-[#f3f3f5]">{it.name}</span>
                            </button>
                          );
                        })
                      )}
                    </div>
                  </div>
                )}

                {isLocalOnlyCl && (
                  <div className="mb-2 rounded-xl border border-rose-200 bg-rose-50/80 dark:border-rose-500/40 dark:bg-rose-500/10 px-3 py-1.5 text-[12px] font-medium text-rose-700 dark:text-rose-300 shrink-0">
                    该 CL 包含 [LOCAL·勿提] / 禁止上传 标记，仅限本机测试使用，已禁止提测与提交。
                  </div>
                )}

                <textarea
                  rows={2}
                  value={descEdit}
                  onChange={(e) => setDescEdit(e.target.value)}
                  className="mb-2.5 w-full shrink-0 rounded-xl border border-slate-200/90 bg-white p-2.5 text-[12.5px] focus:border-blue-500 focus:outline-none dark:border-[#2e2e33] dark:bg-[#141416] dark:text-[#f3f3f5]"
                />

                <div className="flex flex-wrap items-center gap-2 mb-3 shrink-0">
                  {detail.cl !== "default" && (
                    <Btn
                      size="sm"
                      disabled={busy}
                      onClick={() => {
                        setBusy(true);
                        api.invoke("submit_simple_action", {
                          label: "保存描述",
                          args: ["update-desc", "--cl", detail.cl, "--desc", descEdit],
                        });
                      }}
                    >
                      保存描述
                    </Btn>
                  )}
                  <Btn
                    size="sm"
                    variant="primary"
                    disabled={streaming || detail.opened.length === 0 || isLocalOnlyCl}
                    onClick={() => {
                      setStreaming(true);
                      setPhase("matching_rules");
                      setQueueInfo(null);
                      setLogs([]);
                      setChecks([]);
                      api
                        .invoke("submit_stream_op", {
                          args: ["submit", "--cl", detail.cl, "--mode", "test", "--desc", descEdit],
                        })
                        .catch((e) => {
                          setStreaming(false);
                          setPhase("");
                          setToast({ ok: false, msg: String(e) });
                        });
                    }}
                  >
                    <CheckCircle className="h-3.5 w-3.5" /> 提测检查 (Test)
                  </Btn>
                  <Btn
                    size="sm"
                    variant="primary"
                    disabled={streaming || detail.opened.length === 0 || isLocalOnlyCl}
                    onClick={() => {
                      setStreaming(true);
                      setPhase("matching_rules");
                      setQueueInfo(null);
                      setLogs([]);
                      setChecks([]);
                      api
                        .invoke("submit_stream_op", {
                          args: ["submit", "--cl", detail.cl, "--mode", "submit", "--desc", descEdit],
                        })
                        .catch((e) => {
                          setStreaming(false);
                          setPhase("");
                          setToast({ ok: false, msg: String(e) });
                        });
                    }}
                  >
                    <Send className="h-3.5 w-3.5" /> 正式提交 (Submit)
                  </Btn>
                  {detail.cl !== "default" && (
                    <Btn
                      size="sm"
                      disabled={busy}
                      onClick={() => {
                        setBusy(true);
                        api.invoke("submit_simple_action", { label: "Shelve", args: ["shelve", "--cl", detail.cl] });
                      }}
                    >
                      Shelve
                    </Btn>
                  )}
                  <Btn
                    size="sm"
                    disabled={busy}
                    onClick={() => {
                      setBusy(true);
                      api.invoke("submit_simple_action", {
                        label: "还原未修改",
                        args: ["revert-files", "--cl", detail.cl, "--unchanged-only"],
                      });
                    }}
                  >
                    还原未修改
                  </Btn>
                  {detail.cl !== "default" && detail.opened.length === 0 && (
                    <Btn
                      size="sm"
                      variant="danger"
                      disabled={busy}
                      onClick={() => {
                        setBusy(true);
                        api.invoke("submit_simple_action", {
                          label: "删除 CL",
                          args: ["delete-cl", "--cl", detail.cl, "--delete-shelf"],
                        });
                      }}
                    >
                      <Trash2 className="h-3.5 w-3.5" /> 删除空 CL
                    </Btn>
                  )}
                </div>

                {selectedFiles.size > 0 && (
                  <div className="mb-2 shrink-0 flex items-center gap-2 rounded-xl bg-blue-50/70 dark:bg-blue-500/10 px-3 py-1.5 text-[12px]">
                    <span className="font-medium">已选 {selectedFiles.size} 项</span>
                    <Input
                      placeholder="目标 CL 号"
                      value={moveTargetCl}
                      onChange={(e) => setMoveTargetCl(e.target.value)}
                      className="w-24 py-0.5 text-[12px]"
                    />
                    <Btn
                      size="sm"
                      disabled={!moveTargetCl.trim()}
                      onClick={() => {
                        setBusy(true);
                        api.invoke("submit_files_action", {
                          label: "移动文件",
                          args: ["move-files", "--target-cl", moveTargetCl.trim()],
                          payload: Array.from(selectedFiles),
                        });
                      }}
                    >
                      移动
                    </Btn>
                    <Btn
                      size="sm"
                      variant="danger"
                      onClick={() => {
                        setBusy(true);
                        api.invoke("submit_files_action", {
                          label: "Revert 选中",
                          args: ["revert-files", "--cl", detail.cl],
                          payload: Array.from(selectedFiles),
                        });
                      }}
                    >
                      Revert 选中
                    </Btn>
                  </div>
                )}

                <div className="flex-1 min-h-0 overflow-y-auto divide-y divide-slate-100 dark:divide-[#27272b] pr-1">
                  {detail.opened.map((f: any) => {
                    const checked = selectedFiles.has(f.depotFile);
                    return (
                      <label
                        key={f.depotFile}
                        className="flex items-center gap-2 py-1.5 px-1.5 hover:bg-slate-50 dark:hover:bg-neutral-800/50 rounded-lg cursor-pointer text-[12px]"
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => {
                            setSelectedFiles((prev) => {
                              const n = new Set(prev);
                              if (n.has(f.depotFile)) n.delete(f.depotFile);
                              else n.add(f.depotFile);
                              return n;
                            });
                          }}
                        />
                        <Badge tone={f.action === "add" ? "green" : f.action === "delete" ? "red" : "blue"}>
                          {f.action}
                        </Badge>
                        {f.stale && <Badge tone="amber">过期 {f.haveRev}/{f.headRev}</Badge>}
                        {f.unresolved && <Badge tone="red">冲突</Badge>}
                        <span className="font-mono text-[11.5px] truncate text-slate-700 dark:text-neutral-300">
                          {f.streamPath}
                        </span>
                      </label>
                    );
                  })}
                </div>
              </>
            ) : (
              <div className="m-auto text-[13px] text-slate-400 dark:text-[#71717a]">请在左侧选择一个 Pending CL</div>
            )}
          </Card>
        </div>
      )}

      {subTab === "reconcile" && (
        <Card className="flex flex-1 flex-col min-h-0 overflow-hidden">
          <SectionHeader
            icon={<FolderSearch className="h-4 w-4" />}
            title="扫描未检出变更 (Reconcile)"
            subtitle="自动排除 data.bytes 等构建产物"
          />
          <div className="flex flex-wrap items-center gap-2 mb-3 shrink-0">
            <Select value={preset} onChange={(e) => setPreset(e.target.value)} className="min-w-[260px]">
              {(info?.reconcile_presets || []).length === 0 ? (
                <option value="">请先连接 Perforce 加载预设</option>
              ) : (
                (info?.reconcile_presets || []).map((p: any) => (
                  <option key={p.name} value={p.name}>{p.name}</option>
                ))
              )}
            </Select>
            <Btn
              variant="primary"
              disabled={busy || !preset}
              onClick={() => {
                setBusy(true);
                api.invoke("submit_reconcile_preview", { preset });
              }}
            >
              扫描变更
            </Btn>
            {reconcilePrev && (
              <Btn
                disabled={busy || reconcileSel.size === 0}
                onClick={() => {
                  const chosen = reconcilePrev.items.filter((_: any, idx: number) => reconcileSel.has(idx));
                  setBusy(true);
                  api.invoke("submit_files_action", {
                    label: "Reconcile 检入",
                    args: ["reconcile-apply", "--target-cl", "new", "--new-desc", `[Pending CL] ${preset}`],
                    payload: chosen,
                  });
                }}
              >
                检入新 CL ({reconcileSel.size})
              </Btn>
            )}
          </div>
          {reconcilePrev ? (
            <div className="flex-1 min-h-0 overflow-y-auto divide-y divide-slate-100 dark:divide-[#27272b]">
              {reconcilePrev.items.length === 0 ? (
                <EmptyState icon={<CheckCircle className="h-5 w-5 text-emerald-500" />} title="目录很干净，无未检出变更" />
              ) : (
                reconcilePrev.items.map((it: any, idx: number) => (
                  <label key={it.depotFile} className="flex items-center gap-2 py-1.5 text-[12px] cursor-pointer">
                    <input
                      type="checkbox"
                      checked={reconcileSel.has(idx)}
                      onChange={() => {
                        setReconcileSel((prev) => {
                          const n = new Set(prev);
                          if (n.has(idx)) n.delete(idx);
                          else n.add(idx);
                          return n;
                        });
                      }}
                    />
                    <Badge tone="blue">{it.action}</Badge>
                    {it.is_binary_artifact && <Badge tone="amber">构建产物</Badge>}
                    <span className="font-mono text-[11.5px] truncate">{it.streamPath}</span>
                  </label>
                ))
              )}
            </div>
          ) : (
            <EmptyState
              icon={<FolderSearch className="h-5 w-5" />}
              title="选择范围后点击「扫描变更」"
              hint="将自动列出本地修改但尚未 checkout 的文件，并过滤 data.bytes 等二进制产物"
            />
          )}
        </Card>
      )}

      {subTab === "sync" && (
        <Card className="shrink-0 max-h-[58%] flex flex-col overflow-hidden">
          <SectionHeader
            icon={<DownloadCloud className="h-4 w-4" />}
            title="同步拉新 (Sync)"
            subtitle="安全拉新自动跳过冲突与已检出文件，可在下方逐个勾选「覆盖」或保留「不覆盖」"
          />
          <div className="flex flex-wrap items-center gap-2 shrink-0">
            <Select value={preset} onChange={(e) => setPreset(e.target.value)} className="min-w-[220px]">
              {(info?.reconcile_presets || []).map((p: any) => (
                <option key={p.name} value={p.name}>{p.name}</option>
              ))}
            </Select>
            <Btn
              disabled={streaming || busy || !preset}
              onClick={() => {
                setStreaming(true);
                setLogs([]);
                setConflicts([]);
                setConflictSel(new Set());
                setToast(null);
                api.invoke("submit_stream_op", { args: ["sync-paths", "--preset", preset, "--dry-run"] });
              }}
            >
              预演 (sync -n)
            </Btn>
            <Btn
              variant="primary"
              disabled={streaming || busy || !preset}
              onClick={() => {
                setStreaming(true);
                setLogs([]);
                setConflicts([]);
                setConflictSel(new Set());
                setToast(null);
                api.invoke("submit_stream_op", { args: ["sync-paths", "--preset", preset] });
              }}
            >
              安全拉新 (p4 sync)
            </Btn>
            <Btn
              variant="danger"
              disabled={streaming || busy || !preset}
              onClick={() => {
                if (!window.confirm(`高危操作：将对「${preset}」直接执行 p4 sync -f 强制拉新并覆盖本地未检出的修改（不备份），确定继续？`)) {
                  return;
                }
                setStreaming(true);
                setLogs([]);
                setConflicts([]);
                setConflictSel(new Set());
                setToast(null);
                api.invoke("submit_stream_op", { args: ["sync-paths", "--preset", preset, "--force"] });
              }}
            >
              不备份直接强制拉新
            </Btn>
          </div>
          <p className="mt-2 text-[11.5px] text-slate-500 dark:text-[#a1a1aa] shrink-0">
            说明：安全拉新绝不覆盖已检出或本地可写冲突文件；冲突项会列于下方，<b>勾选 = 覆盖 (Force Get)</b>，<b>不勾选 = 跳过不覆盖</b>（保留本地修改），也可将选中项移入新 CL。
          </p>

          {conflicts.length > 0 && (
            <div className="mt-3 flex flex-col min-h-0 flex-1 border-t border-slate-200/70 dark:border-[#2a2a2e] pt-3">
              <div className="flex flex-wrap items-center justify-between gap-2 mb-2 shrink-0">
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="text-[12.5px] font-semibold text-slate-700 dark:text-[#f3f3f5]">
                    冲突/跳过文件 ({conflicts.length})
                  </span>
                  <Badge tone={selectedConflicts.length > 0 ? "red" : "neutral"}>
                    勾选覆盖 {selectedConflicts.length}
                  </Badge>
                  <Badge tone="amber">
                    不覆盖/跳过 {skippedConflicts.length + openedConflicts.length}
                  </Badge>
                  {openedConflicts.length > 0 && (
                    <Badge tone="blue">已检出保护 {openedConflicts.length}</Badge>
                  )}
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                  <Btn
                    size="sm"
                    variant="ghost"
                    disabled={selectableConflicts.length === 0 || busy || streaming}
                    onClick={selectAllConflicts}
                  >
                    全选可覆盖 ({selectableConflicts.length})
                  </Btn>
                  <Btn
                    size="sm"
                    variant="ghost"
                    disabled={selectedConflicts.length === 0 || busy || streaming}
                    onClick={clearConflictSelection}
                  >
                    全不选
                  </Btn>
                  <Btn
                    size="sm"
                    variant="primary"
                    disabled={selectedConflicts.length === 0 || busy || streaming}
                    onClick={() => {
                      setStreaming(true);
                      api.invoke("submit_files_stream_op", {
                        args: ["sync-force-files"],
                        payload: { overwrite: selectedConflicts, skip: skippedConflicts },
                      });
                    }}
                  >
                    备份并覆盖选中 ({selectedConflicts.length})
                  </Btn>
                  <Btn
                    size="sm"
                    variant="danger"
                    disabled={selectedConflicts.length === 0 || busy || streaming}
                    onClick={() => {
                      const skipHint =
                        skippedConflicts.length > 0
                          ? `；未勾选的 ${skippedConflicts.length} 个文件将跳过不覆盖`
                          : "";
                      if (
                        !window.confirm(
                          `高危操作：将不备份直接强制覆盖已勾选的 ${selectedConflicts.length} 个冲突文件${skipHint}，被覆盖文件的本地修改将丢失，确定继续？`,
                        )
                      ) {
                        return;
                      }
                      setStreaming(true);
                      api.invoke("submit_files_stream_op", {
                        args: ["sync-force-files", "--no-backup"],
                        payload: { overwrite: selectedConflicts, skip: skippedConflicts },
                      });
                    }}
                  >
                    不备份覆盖选中 ({selectedConflicts.length})
                  </Btn>
                  <Btn
                    size="sm"
                    disabled={selectedConflicts.length === 0 || busy || streaming}
                    onClick={() => {
                      setBusy(true);
                      api.invoke("submit_files_action", {
                        label: "保留修改并移入新 CL",
                        args: [
                          "reconcile-apply",
                          "--target-cl",
                          "new",
                          "--new-desc",
                          "[冲突保留] 拉新前保留本地修改",
                        ],
                        payload: selectedConflicts.map((c) => ({
                          depotFile: c.depotFile,
                          clientFile: c.clientFile,
                          streamPath: c.streamPath,
                          action: "edit",
                        })),
                      });
                    }}
                  >
                    移入新 CL ({selectedConflicts.length})
                  </Btn>
                  <Btn
                    size="sm"
                    variant="ghost"
                    disabled={busy || streaming}
                    onClick={() => {
                      const ts = fmtNow();
                      const lines = conflicts.map((c) =>
                        c.is_opened
                          ? `[${ts}] [WARN] 【跳过·已检出保护】${c.streamPath} — ${c.reason}`
                          : `[${ts}] [INFO] 【跳过·不覆盖】${c.streamPath}（已选择保留本地版本）`,
                      );
                      lines.push(
                        `[${ts}] [INFO] 已忽略剩余 ${conflicts.length} 个冲突文件并保留本地版本`,
                      );
                      setLogs((prev) => [...prev.slice(-1500), ...lines]);
                      setToast({ ok: true, msg: `已跳过不覆盖 ${conflicts.length} 个文件并清空冲突列表` });
                      setConflicts([]);
                      setConflictSel(new Set());
                    }}
                  >
                    全部不覆盖（跳过并清空）
                  </Btn>
                </div>
              </div>

              <div className="flex-1 min-h-0 max-h-52 overflow-y-auto rounded-xl border border-slate-200/80 dark:border-[#2e2e33]">
                <table className="w-full text-left border-collapse text-[12px]">
                  <thead className="sticky top-0 z-10 bg-slate-50/95 dark:bg-[#18181b] border-b border-slate-200/80 dark:border-[#2e2e33] text-[11px] text-slate-500 dark:text-[#a1a1aa]">
                    <tr>
                      <th className="w-9 px-2.5 py-1.5 text-center">
                        <input
                          type="checkbox"
                          checked={allSelectableChecked}
                          disabled={selectableConflicts.length === 0 || busy || streaming}
                          onChange={(e) => (e.target.checked ? selectAllConflicts() : clearConflictSelection())}
                          title="全选 / 取消全选可覆盖的冲突文件"
                        />
                      </th>
                      <th className="w-40 px-2 py-1.5 font-medium">处理方式</th>
                      <th className="px-2 py-1.5 font-medium">文件路径</th>
                      <th className="w-60 px-2.5 py-1.5 font-medium">跳过原因</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-100 dark:divide-[#26262b]">
                    {conflicts.map((c, idx) => {
                      const key = conflictKey(c);
                      const checked = !c.is_opened && conflictSel.has(key);
                      const clLabel = c.opened_cl === "default" || !c.opened_cl ? "default" : `#${c.opened_cl}`;
                      return (
                        <tr
                          key={key || idx}
                          onClick={() => toggleConflict(c)}
                          className={`transition-colors ${
                            c.is_opened
                              ? "bg-blue-50/35 dark:bg-blue-500/5 opacity-85"
                              : checked
                                ? "bg-rose-50/60 dark:bg-rose-500/10 cursor-pointer"
                                : "hover:bg-slate-50/80 dark:hover:bg-neutral-800/40 cursor-pointer"
                          }`}
                        >
                          <td className="px-2.5 py-1.5 text-center" onClick={(e) => e.stopPropagation()}>
                            <input
                              type="checkbox"
                              checked={checked}
                              disabled={!!c.is_opened || busy || streaming}
                              onChange={() => toggleConflict(c)}
                            />
                          </td>
                          <td className="px-2 py-1.5 whitespace-nowrap">
                            {c.is_opened ? (
                              <Badge tone="blue">已检出 {clLabel}·自动跳过</Badge>
                            ) : checked ? (
                              <Badge tone="red">覆盖 (Force Get)</Badge>
                            ) : (
                              <Badge tone="neutral">不覆盖 (跳过保留)</Badge>
                            )}
                          </td>
                          <td
                            className="px-2 py-1.5 font-mono text-[11.5px] text-slate-800 dark:text-[#f3f3f5] break-all"
                            title={c.clientFile || c.depotFile || c.streamPath}
                          >
                            {c.streamPath}
                          </td>
                          <td className="px-2.5 py-1.5 text-[11.5px] text-amber-700 dark:text-amber-300">
                            {c.reason}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </Card>
      )}

      {(subTab === "sync" || streaming || logs.length > 0 || checks.length > 0) && (
        <Card className={subTab === "sync" ? "flex-1 min-h-[180px] flex flex-col overflow-hidden" : "shrink-0"}>
          <SectionHeader
            title={`执行进度${phase ? ` · ${phaseLabel(phase)}` : streaming ? " · 执行中" : ""}`}
            right={
              <div className="flex flex-wrap items-center gap-1.5">
                {queueInfo && queueInfo.total > 0 && (
                  <Badge tone="amber" dot>
                    {queueInfo.position > 0 ? `排队 第 ${queueInfo.position}/${queueInfo.total} 位` : `队列共 ${queueInfo.total} 项`}
                  </Badge>
                )}
                {checks.map((c, i) => (
                  <Badge
                    key={i}
                    tone={
                      c.status.toUpperCase() === "SUCCESS" || c.status.toUpperCase() === "PASSED"
                        ? "green"
                        : c.status.toUpperCase() === "FAILURE" || c.status.toUpperCase() === "FAILED" || c.status.toUpperCase() === "ERROR" || c.status.toUpperCase() === "ABORTED"
                          ? "red"
                          : "blue"
                    }
                  >
                    {c.check_name}: {c.status}
                  </Badge>
                ))}
                {subTab !== "sync" && (
                  <Btn size="sm" variant="ghost" onClick={() => setLogExpanded((v) => !v)}>
                    {logExpanded ? "收起日志" : "展开日志"}
                  </Btn>
                )}
              </div>
            }
          />
          <LogPanel
            title="SubmitTool 日志"
            lines={logs}
            onClear={handleClearLogs}
            fill={subTab === "sync"}
            heightClass={logExpanded ? "h-80" : "h-48"}
          />
        </Card>
      )}
    </div>
  );
}
