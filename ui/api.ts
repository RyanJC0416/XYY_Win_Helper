import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open as dialogOpen } from "@tauri-apps/plugin-dialog";

export interface AppConfig {
  unity_project_path: string;
  unity_editor_binary: string;
  p4_binary: string;
  p4_port: string;
  p4_client: string;
  p4_user: string;
  p4_password: string;
  default_changelist: string;
  launcher_storage_root: string;
  launcher_branch: string;
  launcher_auto_clean_others: boolean;
  launcher_unity_gfx: string;
  launcher_window_mode: string;
  launcher_extra_args: string;
  dark_mode: boolean;
  github_repo: string;
  github_token: string;
  python_binary: string;
}

export interface AppMeta {
  version: string;
  config_path: string;
  app_data_dir: string;
  workspace_root: string;
  unity_project_dir: string;
  config: AppConfig;
}

export interface ReleaseInfo {
  version: string;
  html_url: string;
  download_url?: string | null;
  asset_name: string;
}

export interface TapdItem {
  id: string;
  type: "story" | "task" | "bug" | string;
  name: string;
  status: string;
  owner: string;
  due: string;
  begin: string;
  priority: string;
  leaf: boolean;
}

export interface TapdConfig {
  workspace_id: string;
  owner: string;
  only_leaf: boolean;
  auto_refresh_minutes: number;
  always_on_top: boolean;
  opacity: number;
  collapsed: boolean;
}

export interface TapdStatePayload {
  config: TapdConfig;
  cache: { updated: string; items: TapdItem[] };
  authorized: boolean;
}

export const api = {
  invoke,
  listen,
  async pickFolder(title = "选择目录"): Promise<string | null> {
    const res = await dialogOpen({ directory: true, multiple: false, title });
    return typeof res === "string" ? res : null;
  },
  async pickFile(title = "选择文件", extensions?: string[]): Promise<string | null> {
    const res = await dialogOpen({
      directory: false,
      multiple: false,
      title,
      filters: extensions ? [{ name: "Files", extensions }] : undefined,
    });
    return typeof res === "string" ? res : null;
  },
};

export type { UnlistenFn };

export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

export function formatShortTapdId(id: string, ws: string): string {
  const cleanWs = (ws || "").trim();
  if (cleanWs && id.length > cleanWs.length + 2 && id.startsWith(`11${cleanWs}`)) {
    return id.slice(2 + cleanWs.length).replace(/^0+/, "") || "0";
  }
  return id.length > 7 ? id.slice(-7) : id;
}

export function formatTapdP4Text(item: TapdItem, ws: string): string {
  const sid = formatShortTapdId(item.id, ws);
  const tag = item.type === "bug" ? "BUG" : "STORY";
  const etype = item.type === "bug" ? "bug" : "story";
  return `[${tag} ${sid}] ${item.name} entry_type:${etype} entry_id:${item.id}`;
}

export function tapdWebUrl(ws: string, item: TapdItem): string {
  const w = (ws || "").trim();
  if (item.type === "bug") return `https://www.tapd.cn/${w}/bugtrace/bugs/view/${item.id}`;
  if (item.type === "task") return `https://www.tapd.cn/${w}/prong/tasks/view/${item.id}`;
  return `https://www.tapd.cn/${w}/prong/stories/view/${item.id}`;
}

const DONE_SET = new Set(["resolved", "rejected", "closed", "status_42", "status_51", "done", "status_9", "verified"]);
const HOLD_SET = new Set(["status_22", "workflow_suspended", "status_10", "Hold", "postponed"]);
const DOING_SET = new Set([
  "developing", "status_45", "status_52", "status_53", "status_5",
  "in_progress", "progressing", "status_54", "status_43", "status_38", "status_40", "reopening",
]);

export const isTapdDone = (st: string) => DONE_SET.has(st);
export const isTapdHold = (st: string) => HOLD_SET.has(st);
export const isTapdDoing = (st: string) => DOING_SET.has(st);

export function tapdStatusLabel(type: string, st: string): string {
  if (type === "bug") {
    const map: Record<string, string> = {
      new: "新", in_progress: "处理中", resolved: "已解决", verified: "已验证",
      closed: "已关闭", rejected: "已拒绝", postponed: "延期", reopening: "重开",
    };
    return map[st] ?? "处理中";
  }
  if (isTapdDone(st)) return "已完成";
  if (isTapdHold(st)) return "挂起";
  if (isTapdDoing(st)) return "进行中";
  return "待处理";
}
