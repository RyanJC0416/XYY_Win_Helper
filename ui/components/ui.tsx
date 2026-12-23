import React, { useEffect, useRef } from "react";
import { CheckCircle2, AlertCircle, Trash2, ChevronDown } from "lucide-react";

export type Tone = "neutral" | "blue" | "green" | "amber" | "red" | "purple";

const TONE_MAP: Record<Tone, string> = {
  neutral: "bg-slate-100 text-slate-600 ring-slate-200/80 dark:bg-[#27272b] dark:text-[#d4d4d8] dark:ring-[#3a3a40]",
  blue: "bg-blue-50 text-blue-700 ring-blue-200/80 dark:bg-blue-500/15 dark:text-blue-300 dark:ring-blue-500/30",
  green: "bg-emerald-50 text-emerald-700 ring-emerald-200/80 dark:bg-emerald-500/15 dark:text-emerald-300 dark:ring-emerald-500/30",
  amber: "bg-amber-50 text-amber-700 ring-amber-200/80 dark:bg-amber-500/15 dark:text-amber-300 dark:ring-amber-500/30",
  red: "bg-rose-50 text-rose-700 ring-rose-200/80 dark:bg-rose-500/15 dark:text-rose-300 dark:ring-rose-500/30",
  purple: "bg-violet-50 text-violet-700 ring-violet-200/80 dark:bg-violet-500/15 dark:text-violet-300 dark:ring-violet-500/30",
};

export function Badge({
  children,
  tone = "neutral",
  dot,
  className = "",
}: {
  children: React.ReactNode;
  tone?: Tone;
  dot?: boolean;
  className?: string;
}) {
  return (
    <span
      className={`inline-flex items-center gap-1.5 shrink-0 whitespace-nowrap rounded-full px-2.5 py-0.5 text-[11px] font-medium ring-1 ring-inset ${TONE_MAP[tone]} ${className}`}
    >
      {dot && (
        <span
          className={`h-1.5 w-1.5 rounded-full shrink-0 ${
            tone === "green"
              ? "bg-emerald-500"
              : tone === "red"
                ? "bg-rose-500"
                : tone === "amber"
                  ? "bg-amber-500"
                  : tone === "blue"
                    ? "bg-blue-500"
                    : "bg-slate-400 dark:bg-[#71717a]"
          }`}
        />
      )}
      {children}
    </span>
  );
}

export function Card({
  children,
  className = "",
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={`rounded-2xl border border-slate-200/80 bg-white p-4 shadow-[0_1px_2px_rgba(15,23,42,0.04)] dark:border-[#2e2e33] dark:bg-[#1e1e21] dark:shadow-none ${className}`}
    >
      {children}
    </div>
  );
}

export function SectionHeader({
  icon,
  title,
  subtitle,
  right,
}: {
  icon?: React.ReactNode;
  title: string;
  subtitle?: string;
  right?: React.ReactNode;
}) {
  return (
    <div className="mb-3 flex flex-wrap items-center justify-between gap-2 shrink-0">
      <div className="flex items-center gap-2 min-w-0 flex-1">
        {icon && <span className="text-blue-600 dark:text-blue-400 shrink-0">{icon}</span>}
        <h3 className="text-[13.5px] font-semibold text-slate-800 dark:text-[#f3f3f5] shrink-0 whitespace-nowrap">
          {title}
        </h3>
        {subtitle && (
          <span
            className="text-[11.5px] text-slate-500 dark:text-[#a1a1aa] truncate min-w-0"
            title={subtitle}
          >
            {subtitle}
          </span>
        )}
      </div>
      {right && <div className="flex items-center gap-2 shrink-0 flex-wrap">{right}</div>}
    </div>
  );
}

export function Btn({
  children,
  variant = "secondary",
  size = "md",
  className = "",
  ...rest
}: React.ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "primary" | "secondary" | "danger" | "ghost";
  size?: "sm" | "md";
}) {
  const styles = {
    primary:
      "bg-blue-600 text-white hover:bg-blue-700 active:bg-blue-800 shadow-sm shadow-blue-600/20 disabled:bg-slate-200 disabled:text-slate-400 disabled:shadow-none dark:disabled:bg-[#27272b] dark:disabled:text-[#71717a]",
    secondary:
      "bg-white text-slate-700 border border-slate-200/90 hover:bg-slate-50 active:bg-slate-100 dark:bg-[#26262a] dark:text-[#f3f3f5] dark:border-[#36363c] dark:hover:bg-[#303036] dark:active:bg-[#38383f] disabled:opacity-50",
    danger:
      "bg-rose-50 text-rose-600 border border-rose-200/90 hover:bg-rose-100 dark:bg-rose-500/15 dark:text-rose-300 dark:border-rose-500/30 dark:hover:bg-rose-500/25 disabled:opacity-45",
    ghost:
      "text-slate-600 hover:bg-slate-100 dark:text-neutral-300 dark:hover:bg-neutral-800 disabled:opacity-45",
  }[variant];
  const sizes =
    size === "sm"
      ? "h-[30px] px-2.5 text-[12px] rounded-lg"
      : "h-[34px] px-3.5 text-[12.5px] rounded-xl";
  return (
    <button
      {...rest}
      className={`inline-flex items-center justify-center gap-1.5 shrink-0 whitespace-nowrap font-medium transition-all duration-150 cursor-pointer disabled:cursor-not-allowed ${styles} ${sizes} ${className}`}
    >
      {children}
    </button>
  );
}

export function Input({
  className = "",
  ...rest
}: React.InputHTMLAttributes<HTMLInputElement>) {
  return (
    <input
      {...rest}
      className={`h-[34px] rounded-xl border border-slate-200/90 bg-white px-3 text-[12.5px] text-slate-800 placeholder:text-slate-400 focus:border-blue-500 focus:outline-none focus:ring-2 focus:ring-blue-500/15 dark:border-[#2e2e33] dark:bg-[#141416] dark:text-[#f3f3f5] dark:placeholder:text-[#71717a] ${className}`}
    />
  );
}

export function Select({
  className = "",
  children,
  ...rest
}: React.SelectHTMLAttributes<HTMLSelectElement>) {
  return (
    <div className={`relative inline-flex items-center ${className}`}>
      <select
        {...rest}
        className="h-[34px] w-full appearance-none rounded-xl border border-slate-200/90 bg-white pl-3 pr-8 text-[12.5px] text-slate-800 focus:border-blue-500 focus:outline-none focus:ring-2 focus:ring-blue-500/15 dark:border-[#2e2e33] dark:bg-[#141416] dark:text-[#f3f3f5] cursor-pointer disabled:opacity-50"
      >
        {children}
      </select>
      <ChevronDown className="pointer-events-none absolute right-2.5 h-3.5 w-3.5 text-slate-400 dark:text-[#71717a]" />
    </div>
  );
}

export function EmptyState({
  icon,
  title,
  hint,
  action,
}: {
  icon?: React.ReactNode;
  title: string;
  hint?: string;
  action?: React.ReactNode;
}) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-2 py-8 px-4 text-center">
      {icon && (
        <div className="flex h-10 w-10 items-center justify-center rounded-2xl bg-slate-100 text-slate-400 dark:bg-[#26262a] dark:text-[#a1a1aa]">
          {icon}
        </div>
      )}
      <div className="text-[13px] font-medium text-slate-600 dark:text-[#d4d4d8]">{title}</div>
      {hint && <div className="text-[12px] text-slate-400 dark:text-[#71717a] max-w-md text-balance">{hint}</div>}
      {action && <div className="mt-1">{action}</div>}
    </div>
  );
}

export function PageHeader({
  icon,
  title,
  subtitle,
  badges,
  actions,
}: {
  icon: React.ReactNode;
  title: string;
  subtitle?: string;
  badges?: React.ReactNode;
  actions?: React.ReactNode;
}) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-3 shrink-0">
      <div className="flex items-center gap-3 min-w-0">
        <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-gradient-to-br from-blue-500 to-indigo-600 text-white shadow-sm shadow-blue-600/20 shrink-0">
          {icon}
        </div>
        <div className="min-w-0">
          <div className="flex items-center gap-2 flex-wrap">
            <h1 className="text-[17px] font-bold tracking-tight text-slate-900 dark:text-[#f3f3f5] shrink-0">
              {title}
            </h1>
            {badges}
          </div>
          {subtitle && (
            <p className="text-[12px] text-slate-500 dark:text-[#a1a1aa] truncate">{subtitle}</p>
          )}
        </div>
      </div>
      {actions && <div className="flex items-center gap-2 flex-wrap">{actions}</div>}
    </div>
  );
}

export function ToastBanner({ toast, onClose }: { toast: { ok: boolean; msg: string } | null; onClose?: () => void }) {
  if (!toast) return null;
  return (
    <div
      onClick={onClose}
      className={`flex items-center gap-2 rounded-xl border px-3.5 py-2 text-[12.5px] font-medium cursor-pointer transition-all shrink-0 ${
        toast.ok
          ? "border-emerald-200 bg-emerald-50 text-emerald-800 dark:border-emerald-500/30 dark:bg-emerald-500/10 dark:text-emerald-300"
          : "border-rose-200 bg-rose-50 text-rose-800 dark:border-rose-500/30 dark:bg-rose-500/10 dark:text-rose-300"
      }`}
    >
      {toast.ok ? <CheckCircle2 className="h-4 w-4 shrink-0" /> : <AlertCircle className="h-4 w-4 shrink-0" />}
      <span className="break-all">{toast.msg}</span>
    </div>
  );
}

export function LogPanel({
  title = "实时日志",
  lines,
  onClear,
  heightClass = "h-36",
  fill = false,
}: {
  title?: string;
  lines: string[];
  onClear?: () => void;
  heightClass?: string;
  fill?: boolean;
}) {
  const bodyRef = useRef<HTMLDivElement>(null);
  const pendingScrollRef = useRef(false);

  useEffect(() => {
    const el = bodyRef.current;
    if (!el || lines.length === 0) return;
    if (el.clientHeight > 0) {
      el.scrollTop = el.scrollHeight;
      pendingScrollRef.current = false;
    } else {
      pendingScrollRef.current = true;
    }
  }, [lines.length]);

  useEffect(() => {
    const el = bodyRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const obs = new ResizeObserver(() => {
      if (pendingScrollRef.current && el.clientHeight > 0) {
        el.scrollTop = el.scrollHeight;
        pendingScrollRef.current = false;
      }
    });
    obs.observe(el);
    return () => obs.disconnect();
  }, []);

  return (
    <div
      className={`rounded-xl border border-slate-200/80 bg-slate-50/90 dark:border-[#2e2e33] dark:bg-[#0d0d0f] overflow-clip flex flex-col ${
        fill ? "flex-1 min-h-[120px]" : "shrink-0"
      }`}
    >
      <div className="flex items-center justify-between border-b border-slate-200/70 dark:border-[#26262b] px-3 py-1.5 shrink-0">
        <span className="text-[11.5px] font-medium text-slate-500 dark:text-[#a1a1aa]">
          {title} ({lines.length})
        </span>
        {onClear && (
          <button
            type="button"
            onClick={onClear}
            className="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] text-slate-500 hover:bg-slate-200/70 hover:text-slate-800 dark:text-[#a1a1aa] dark:hover:bg-neutral-800 dark:hover:text-[#f3f3f5] cursor-pointer transition-colors"
            title="清空当前日志"
          >
            <Trash2 className="h-3 w-3" /> 清空
          </button>
        )}
      </div>
      <div
        ref={bodyRef}
        className={`${fill ? "flex-1 min-h-0" : heightClass} overflow-y-auto p-2.5 font-mono text-[11.5px] leading-5 select-text`}
      >
        {lines.length === 0 ? (
          <div className="text-slate-400 dark:text-[#71717a]">（暂无日志输出）</div>
        ) : (
          lines.map((line, i) => {
            const cls =
              line.includes("[FAIL]") || line.includes("[ERROR]") || line.includes("[BLOCK]")
                ? "text-rose-600 dark:text-rose-400"
                : line.includes("[WARN]")
                  ? "text-amber-600 dark:text-amber-400"
                  : line.includes("[OK]")
                    ? "text-emerald-600 dark:text-emerald-400"
                    : "text-slate-700 dark:text-neutral-300";
            return (
              <div key={i} className={`whitespace-pre-wrap break-all ${cls}`}>
                {line}
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
