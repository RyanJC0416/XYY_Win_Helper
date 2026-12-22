import { useEffect, useMemo, useState } from "react";
import {
  FileSpreadsheet, RefreshCw, Play, Square, Eye, Zap, ChevronRight, ChevronDown,
} from "lucide-react";
import { api } from "../api";
import { Badge, Btn, Card, EmptyState, Input, LogPanel, PageHeader, SectionHeader, ToastBanner } from "../components/ui";

export default function ExporterPage() {
  const [scan, setScan] = useState<any>(null);
  const [scanning, setScanning] = useState(false);
  const [running, setRunning] = useState(false);
  const [search, setSearch] = useState("");
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [selected, setSelected] = useState<Record<string, string[]>>({});
  const [checkoutCl, setCheckoutCl] = useState("auto");
  const [clDesc, setClDesc] = useState("[config] 导表更新");
  const [skipBintools, setSkipBintools] = useState(false);
  const [ignoreStale, setIgnoreStale] = useState(false);
  const [watchState, setWatchState] = useState<string>("stopped");
  const [diags, setDiags] = useState<any[]>([]);
  const [logs, setLogs] = useState<string[]>([]);
  const [toast, setToast] = useState<{ ok: boolean; msg: string } | null>(null);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | null = null;
    (async () => {
      const fn = await api.listen<any>("exporter://event", (ev) => {
        const p = ev.payload;
        if (p.type === "scan") {
          setScanning(false);
          if (p.ok) {
            setScan(p.data);
            const initExp: Record<string, boolean> = {};
            for (const wb of p.data.workbooks || []) {
              if (wb.checked_out) initExp[wb.path] = true;
            }
            setExpanded((prev) => ({ ...initExp, ...prev }));
          } else {
            setToast({ ok: false, msg: p.error });
          }
        } else if (p.type === "log") {
          setLogs((prev) => [...prev.slice(-1500), p.line]);
        } else if (p.type === "watch_state") {
          setWatchState(p.state);
        } else if (p.type === "watch_diags") {
          setDiags(p.diags || []);
        } else if (p.type === "pipeline_done" || p.type === "bintools_done") {
          setRunning(false);
          if (p.ok) {
            const d = p.data;
            const nextDiags: any[] = [];
            for (const f of d.fatal_errors || []) nextDiags.push({ category: "致命错误", table_name: "BinTools", detail: f, is_error: true });
            const bt = d.bintools || d;
            for (const e of bt.check_error_details || []) nextDiags.push({ category: "校验错误", table_name: "表检查", detail: e, is_error: true });
            for (const w of bt.warnings || []) nextDiags.push({ category: "警告", table_name: "表检查", detail: w, is_error: false });
            setDiags(nextDiags);
            setToast({
              ok: !!d.success,
              msg: d.success ? `导表成功（耗时 ${(d.elapsed ?? 0).toFixed(1)}s）` : `导表失败，共 ${nextDiags.filter((x) => x.is_error).length} 条错误`,
            });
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
      setScanning(true);
      api.invoke("exporter_scan");
    })();
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  const selectedSheetCount = useMemo(
    () => Object.values(selected).reduce((acc, arr) => acc + arr.length, 0),
    [selected],
  );

  const filteredWorkbooks = useMemo(() => {
    const q = search.trim().toLowerCase();
    return (scan?.workbooks || []).filter((wb: any) => {
      if (!q) return true;
      return (
        wb.name.toLowerCase().includes(q) ||
        (wb.sheets || []).some(
          (sh: any) => sh.sheet_name.toLowerCase().includes(q) || sh.table_name.toLowerCase().includes(q),
        )
      );
    });
  }, [scan, search]);

  const toggleSheet = (wbPath: string, sheetName: string) => {
    setSelected((prev) => {
      const cur = new Set(prev[wbPath] || []);
      if (cur.has(sheetName)) cur.delete(sheetName);
      else cur.add(sheetName);
      const next = { ...prev };
      if (cur.size === 0) delete next[wbPath];
      else next[wbPath] = Array.from(cur);
      return next;
    });
  };

  const bincmdExe = scan?.env?.bincmd_exe || "";

  return (
    <div className="flex flex-1 flex-col gap-4 min-h-0">
      <PageHeader
        icon={<FileSpreadsheet className="h-5 w-5" />}
        title="导表工具"
        subtitle="大表无公式拆小表 + Windows 原生 win-x64/BinCmd.exe 校验与实时监听"
        badges={
          scan && (
            <Badge tone={scan.bincmd_ready ? "green" : "red"} dot>
              {scan.bincmd_ready ? "BinCmd.exe 就绪" : "BinCmd 未就绪"}
            </Badge>
          )
        }
        actions={
          running ? (
            <Btn variant="danger" onClick={() => api.invoke("exporter_cancel")}>
              <Square className="h-3.5 w-3.5" /> 中止导表
            </Btn>
          ) : (
            <>
              <Btn disabled={scanning} onClick={() => { setScanning(true); api.invoke("exporter_scan"); }}>
                <RefreshCw className={`h-3.5 w-3.5 ${scanning ? "animate-spin" : ""}`} /> {scanning ? "扫描中..." : "扫描工作区"}
              </Btn>
              <Btn disabled={scanning} onClick={() => { setRunning(true); setLogs([]); api.invoke("exporter_run_bintools", { serverMode: false }); }}>
                <Zap className="h-3.5 w-3.5" /> 仅运行 BinCmd
              </Btn>
              <Btn
                variant="primary"
                disabled={selectedSheetCount === 0 || scanning}
                onClick={() => {
                  setRunning(true);
                  setLogs([]);
                  api.invoke("exporter_run_pipeline", {
                    tables: selected,
                    skipBintools,
                    checkoutCl: checkoutCl.trim() && checkoutCl !== "none" ? checkoutCl.trim() : null,
                    clDesc,
                    ignoreStale,
                  });
                }}
              >
                <Play className="h-3.5 w-3.5" /> 执行导表 ({selectedSheetCount} 页)
              </Btn>
            </>
          )
        }
      />

      <ToastBanner toast={toast} onClose={() => setToast(null)} />

      {/* Watch & Options Bar */}
      <Card className="shrink-0">
        <div className="flex flex-wrap items-center gap-3 text-[12.5px]">
          <div className="flex items-center gap-2">
            <Eye className="h-4 w-4 text-blue-600" />
            <span className="font-semibold">监听导表 (--watch)</span>
            <Badge
              tone={watchState === "watching" ? "green" : watchState === "building" ? "blue" : watchState === "starting" ? "amber" : "neutral"}
              dot
            >
              {watchState === "watching" ? "监听中" : watchState === "building" ? "构建中" : watchState === "starting" ? "启动中" : "未启动"}
            </Badge>
            {watchState === "stopped" ? (
              <Btn
                size="sm"
                disabled={!bincmdExe}
                onClick={async () => {
                  try {
                    await api.invoke("exporter_watch_start", { bincmdExe });
                  } catch (e: any) {
                    setToast({ ok: false, msg: String(e) });
                  }
                }}
              >
                开启监听
              </Btn>
            ) : (
              <>
                <Btn size="sm" onClick={() => api.invoke("exporter_watch_trigger")}>立即触发</Btn>
                <Btn size="sm" variant="danger" onClick={() => api.invoke("exporter_watch_stop")}>停止</Btn>
              </>
            )}
          </div>
          <div className="h-4 w-px bg-slate-200 dark:bg-[#2e2e33]" />
          <div className="flex items-center gap-1.5">
            <span className="text-slate-500 dark:text-[#a1a1aa]">目标 CL:</span>
            <Input value={checkoutCl} onChange={(e) => setCheckoutCl(e.target.value)} className="w-24 py-1 text-[12px]" />
          </div>
          <div className="flex items-center gap-1.5">
            <span className="text-slate-500 dark:text-[#a1a1aa]">CL 描述:</span>
            <Input value={clDesc} onChange={(e) => setClDesc(e.target.value)} className="w-44 py-1 text-[12px]" />
          </div>
          <label className="inline-flex items-center gap-1.5 cursor-pointer">
            <input type="checkbox" checked={skipBintools} onChange={(e) => setSkipBintools(e.target.checked)} />
            <span>仅拆小表</span>
          </label>
          <label className="inline-flex items-center gap-1.5 cursor-pointer">
            <input type="checkbox" checked={ignoreStale} onChange={(e) => setIgnoreStale(e.target.checked)} />
            <span>忽略过期</span>
          </label>
        </div>
      </Card>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 flex-1 min-h-[240px]">
        {/* Workbook Tree */}
        <Card className="flex flex-col min-h-0 overflow-hidden">
          <SectionHeader
            title="大表与切页选择"
            subtitle={`共 ${filteredWorkbooks.length} 份大表`}
            right={
              selectedSheetCount > 0 && (
                <Btn size="sm" variant="ghost" onClick={() => setSelected({})}>清空选中</Btn>
              )
            }
          />
          <Input
            placeholder="搜索大表名 / Sheet / Res 表名..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            className="mb-3 w-full shrink-0"
          />
          <div className="flex-1 min-h-0 overflow-y-auto space-y-1.5 pr-1 flex flex-col">
            {filteredWorkbooks.length === 0 ? (
              <EmptyState
                icon={<FileSpreadsheet className="h-5 w-5" />}
                title={scanning ? "正在扫描工作区大表..." : "暂无可导出的大表"}
                hint="请先在「设置」中配置工作区路径，或点击右上角「扫描工作区」重新检测"
              />
            ) : (
              filteredWorkbooks.map((wb: any) => {
              const isOpen = !!expanded[wb.path];
              const selCount = (selected[wb.path] || []).length;
              return (
                <div key={wb.path} className="shrink-0 rounded-xl border border-slate-200/70 dark:border-[#2e2e33] overflow-hidden">
                  <div
                    onClick={() => setExpanded((p) => ({ ...p, [wb.path]: !isOpen }))}
                    className="flex items-center justify-between gap-2 px-3 py-2 bg-slate-50/70 dark:bg-[#161619] cursor-pointer hover:bg-slate-100/80 dark:hover:bg-[#242429]"
                  >
                    <div className="flex items-center gap-1.5 min-w-0">
                      {isOpen ? <ChevronDown className="h-3.5 w-3.5 shrink-0 text-slate-400 dark:text-[#71717a]" /> : <ChevronRight className="h-3.5 w-3.5 shrink-0 text-slate-400 dark:text-[#71717a]" />}
                      <span className="text-[12.5px] font-medium truncate">{wb.name}</span>
                      {wb.checked_out_cl && <Badge tone="blue">CL {wb.checked_out_cl}</Badge>}
                    </div>
                    <Badge tone={selCount > 0 ? "blue" : "neutral"}>
                      {selCount}/{wb.sheets.length}
                    </Badge>
                  </div>
                  {isOpen && (
                    <div className="p-2.5 space-y-1 bg-white dark:bg-[#1e1e21]">
                      <div className="flex items-center gap-2 pb-1.5 mb-1 border-b border-slate-100 dark:border-[#2a2a2e]">
                        <Btn
                          size="sm"
                          variant="ghost"
                          onClick={() => setSelected((p) => ({ ...p, [wb.path]: wb.sheets.map((s: any) => s.sheet_name) }))}
                        >
                          全选本表
                        </Btn>
                        <Btn
                          size="sm"
                          variant="ghost"
                          onClick={() => setSelected((p) => { const n = { ...p }; delete n[wb.path]; return n; })}
                        >
                          取消本表
                        </Btn>
                      </div>
                      {wb.sheets.map((sh: any) => {
                        const checked = (selected[wb.path] || []).includes(sh.sheet_name);
                        return (
                          <label
                            key={sh.sheet_name}
                            className="flex items-center justify-between gap-2 rounded-lg px-2 py-1 hover:bg-slate-50 dark:hover:bg-neutral-800/60 cursor-pointer text-[12px]"
                          >
                            <span className="flex items-center gap-2 min-w-0">
                              <input
                                type="checkbox"
                                checked={checked}
                                onChange={() => toggleSheet(wb.path, sh.sheet_name)}
                              />
                              <span className="truncate font-medium">{sh.sheet_name}</span>
                            </span>
                            <span className="font-mono text-[11px] text-slate-400 dark:text-[#71717a] shrink-0">{sh.table_name}</span>
                          </label>
                        );
                      })}
                    </div>
                  )}
                </div>
              );
            }))}
          </div>
        </Card>

        {/* Diagnostics & Live Log */}
        <Card className="flex flex-col min-h-0 gap-3 overflow-hidden">
          <SectionHeader title="结构化校验诊断" subtitle={`${diags.length} 条`} />
          {diags.length > 0 ? (
            <div className="max-h-40 overflow-y-auto space-y-1.5 pr-1 shrink-0">
              {diags.map((d, idx) => (
                <div
                  key={idx}
                  className={`rounded-lg px-2.5 py-1.5 text-[12px] border ${
                    d.is_error
                      ? "bg-rose-50/70 border-rose-200 text-rose-700 dark:bg-rose-500/10 dark:border-rose-500/30 dark:text-rose-300"
                      : "bg-amber-50/70 border-amber-200 text-amber-700 dark:bg-amber-500/10 dark:border-amber-500/30 dark:text-amber-300"
                  }`}
                >
                  <span className="font-semibold">[{d.category}] {d.table_name}</span> → {d.detail}
                </div>
              ))}
            </div>
          ) : (
            <div className="rounded-xl bg-slate-50 dark:bg-[#151518] dark:border dark:border-[#2a2a2e] px-3 py-2.5 text-[12px] text-slate-400 dark:text-[#71717a] shrink-0">
              暂无报错或警告，导表完成后会在此聚合展示
            </div>
          )}
          <LogPanel title="导表执行日志" lines={logs} onClear={() => setLogs([])} fill />
        </Card>
      </div>
    </div>
  );
}
