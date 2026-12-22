import { useEffect, useState } from "react";
import {
  Send, RefreshCw, Plus, Square, FolderSearch, DownloadCloud, ClipboardList, CheckCircle, Trash2,
} from "lucide-react";
import { api, formatTapdP4Text, type TapdItem } from "../api";
import { Badge, Btn, Card, EmptyState, Input, LogPanel, PageHeader, SectionHeader, Select, ToastBanner } from "../components/ui";

export default function SubmitPage({ tapdItems, tapdWs }: { tapdItems: TapdItem[]; tapdWs: string }) {
  const [info, setInfo] = useState<any>(null);
  const [cls, setCls] = useState<any[]>([]);
  const [selectedCl, setSelectedCl] = useState("");
  const [detail, setDetail] = useState<any>(null);
  const [descEdit, setDescEdit] = useState("");
  const [newClDesc, setNewClDesc] = useState("");
  const [selectedFiles, setSelectedFiles] = useState<Set<string>>(new Set());
  const [moveTargetCl, setMoveTargetCl] = useState("");
  const [showTapdPicker, setShowTapdPicker] = useState(false);

  const [subTab, setSubTab] = useState<"cl" | "reconcile" | "sync">("cl");
  const [preset, setPreset] = useState("");
  const [reconcilePrev, setReconcilePrev] = useState<any>(null);
  const [reconcileSel, setReconcileSel] = useState<Set<number>>(new Set());
  const [conflicts, setConflicts] = useState<any[]>([]);

  const [busy, setBusy] = useState(false);
  const [streaming, setStreaming] = useState(false);
  const [canCancel, setCanCancel] = useState(false);
  const [phase, setPhase] = useState("");
  const [checks, setChecks] = useState<any[]>([]);
  const [logs, setLogs] = useState<string[]>([]);
  const [toast, setToast] = useState<{ ok: boolean; msg: string } | null>(null);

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
    const unlistenPromise = api.listen<any>("submit://event", (ev) => {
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
          setCls(p.data || []);
          setSelectedCl((cur) => {
            const target = cur || p.data?.[0]?.cl || "";
            if (target) api.invoke("submit_cl_detail", { cl: target });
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
      } else if (p.type === "checks") {
        setChecks([...(p.checks || []), ...(p.submits || [])]);
      } else if (p.type === "sync_conflicts") {
        setConflicts(p.conflicts || []);
      } else if (p.type === "stream_done") {
        setStreaming(false);
        setBusy(false);
        setCanCancel(false);
        if (p.ok) {
          setToast({ ok: !!p.data.success, msg: p.data.message || p.data.error || "执行完成" });
          refresh();
        } else {
          setToast({ ok: false, msg: p.error });
        }
      }
    });
    refresh();
    return () => {
      unlistenPromise.then((u) => u());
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
            <Btn variant="danger" onClick={() => api.invoke("submit_cancel", { graceful: canCancel })}>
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
      <div className="inline-flex rounded-xl bg-slate-200/70 dark:bg-slate-800/80 p-1 gap-1">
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
                ? "bg-white text-slate-900 shadow-sm dark:bg-slate-700 dark:text-white"
                : "text-slate-600 hover:text-slate-900 dark:text-slate-400 dark:hover:text-white"
            }`}
          >
            {t.label}
          </button>
        ))}
      </div>

      {subTab === "cl" && (
        <div className="grid grid-cols-1 lg:grid-cols-12 gap-4 flex-1 min-h-[380px]">
          {/* Left: CL List */}
          <Card className="lg:col-span-4 flex flex-col min-h-0">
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
                    className={`rounded-xl border p-2.5 cursor-pointer transition-all ${
                      active
                        ? "border-blue-500/70 bg-blue-50/70 dark:border-blue-500/60 dark:bg-blue-500/15"
                        : "border-slate-200/70 hover:bg-slate-50 dark:border-slate-800 dark:hover:bg-slate-800/60"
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
                    <p className="mt-1 text-[11.5px] text-slate-500 dark:text-slate-400 line-clamp-2">
                      {c.description?.trim() || "（无描述）"}
                    </p>
                  </div>
                );
              }))}
            </div>
          </Card>

          {/* Right: CL Detail */}
          <Card className="lg:col-span-8 flex flex-col min-h-0">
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
                  <div className="mb-2.5 max-h-32 overflow-y-auto rounded-xl border border-blue-200 bg-blue-50/50 dark:border-blue-500/30 dark:bg-blue-500/10 p-2 space-y-1">
                    {tapdItems.length === 0 ? (
                      <div className="text-[11.5px] text-slate-400 px-2 py-1">TAPD 缓存为空，请先去「TAPD 看板」同步</div>
                    ) : (
                      tapdItems.slice(0, 25).map((it) => {
                        const txt = formatTapdP4Text(it, tapdWs);
                        return (
                          <button
                            key={it.id}
                            onClick={() => {
                              setDescEdit(txt);
                              setShowTapdPicker(false);
                            }}
                            className="block w-full text-left rounded-lg px-2 py-1 text-[12px] hover:bg-blue-100/80 dark:hover:bg-blue-500/20 truncate"
                          >
                            {txt}
                          </button>
                        );
                      })
                    )}
                  </div>
                )}

                <textarea
                  rows={2}
                  value={descEdit}
                  onChange={(e) => setDescEdit(e.target.value)}
                  className="mb-2.5 w-full rounded-xl border border-slate-200/90 bg-white p-2.5 text-[12.5px] focus:border-blue-500 focus:outline-none dark:border-slate-700 dark:bg-slate-900/70"
                />

                <div className="flex flex-wrap items-center gap-2 mb-3">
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
                    disabled={streaming || detail.opened.length === 0}
                    onClick={() => {
                      setStreaming(true);
                      setLogs([]);
                      setChecks([]);
                      api.invoke("submit_stream_op", {
                        args: ["submit", "--cl", detail.cl, "--mode", "test", "--desc", descEdit],
                      });
                    }}
                  >
                    <CheckCircle className="h-3.5 w-3.5" /> 提测检查 (Test)
                  </Btn>
                  <Btn
                    size="sm"
                    variant="primary"
                    disabled={streaming || detail.opened.length === 0}
                    onClick={() => {
                      setStreaming(true);
                      setLogs([]);
                      setChecks([]);
                      api.invoke("submit_stream_op", {
                        args: ["submit", "--cl", detail.cl, "--mode", "submit", "--desc", descEdit],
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
                  <div className="mb-2 flex items-center gap-2 rounded-xl bg-blue-50/70 dark:bg-blue-500/10 px-3 py-1.5 text-[12px]">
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

                <div className="flex-1 overflow-y-auto divide-y divide-slate-100 dark:divide-slate-800/70 pr-1">
                  {detail.opened.map((f: any) => {
                    const checked = selectedFiles.has(f.depotFile);
                    return (
                      <label
                        key={f.depotFile}
                        className="flex items-center gap-2 py-1.5 px-1.5 hover:bg-slate-50 dark:hover:bg-slate-800/40 rounded-lg cursor-pointer text-[12px]"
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
                        <span className="font-mono text-[11.5px] truncate text-slate-700 dark:text-slate-300">
                          {f.streamPath}
                        </span>
                      </label>
                    );
                  })}
                </div>
              </>
            ) : (
              <div className="m-auto text-[13px] text-slate-400">请在左侧选择一个 Pending CL</div>
            )}
          </Card>
        </div>
      )}

      {subTab === "reconcile" && (
        <Card className="flex flex-1 flex-col min-h-0">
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
            <div className="flex-1 min-h-0 overflow-y-auto divide-y divide-slate-100 dark:divide-slate-800">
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
        <Card>
          <SectionHeader
            icon={<DownloadCloud className="h-4 w-4" />}
            title="同步拉新 (Sync)"
            subtitle="按预设流式拉新并自动识别冲突文件"
          />
          <div className="flex flex-wrap items-center gap-2 mb-3">
            <Select value={preset} onChange={(e) => setPreset(e.target.value)}>
              {(info?.reconcile_presets || []).map((p: any) => (
                <option key={p.name} value={p.name}>{p.name}</option>
              ))}
            </Select>
            <Btn
              variant="primary"
              disabled={streaming || !preset}
              onClick={() => {
                setStreaming(true);
                setLogs([]);
                setConflicts([]);
                api.invoke("submit_stream_op", { args: ["sync-paths", "--preset", preset] });
              }}
            >
              开始拉新
            </Btn>
            {conflicts.length > 0 && (
              <Btn
                variant="danger"
                onClick={() => {
                  setBusy(true);
                  api.invoke("submit_files_action", {
                    label: "Force Get",
                    args: ["sync-force-files"],
                    payload: conflicts,
                  });
                }}
              >
                备份并 Force Get ({conflicts.length})
              </Btn>
            )}
          </div>
          {conflicts.length > 0 && (
            <div className="max-h-56 overflow-y-auto space-y-1">
              {conflicts.map((c, idx) => (
                <div key={idx} className="rounded-lg bg-amber-50/70 dark:bg-amber-500/10 px-2.5 py-1.5 text-[12px] text-amber-800 dark:text-amber-300">
                  <span className="font-mono">{c.streamPath}</span> — {c.reason}
                </div>
              ))}
            </div>
          )}
        </Card>
      )}

      {(streaming || logs.length > 0 || checks.length > 0) && (
        <Card>
          <SectionHeader
            title={`执行进度${phase ? ` · ${phase}` : ""}`}
            right={
              checks.length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {checks.map((c, i) => (
                    <Badge
                      key={i}
                      tone={
                        c.status === "SUCCESS" || c.status === "PASSED"
                          ? "green"
                          : c.status === "FAILURE" || c.status === "FAILED"
                            ? "red"
                            : "blue"
                      }
                    >
                      {c.check_name}: {c.status}
                    </Badge>
                  ))}
                </div>
              )
            }
          />
          <LogPanel title="SubmitTool 日志" lines={logs} onClear={() => setLogs([])} heightClass="h-36" />
        </Card>
      )}
    </div>
  );
}
