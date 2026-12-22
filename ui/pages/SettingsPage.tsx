import { useEffect, useState } from "react";
import { Settings, FolderOpen, Save, Search, RefreshCw, Moon, Sun } from "lucide-react";
import { api, type AppConfig, type AppMeta, type ReleaseInfo } from "../api";
import { Badge, Btn, Card, Input, PageHeader, SectionHeader, ToastBanner } from "../components/ui";

export default function SettingsPage({
  meta,
  updateInfo,
  onSaveConfig,
  onCheckUpdate,
}: {
  meta: AppMeta;
  updateInfo: ReleaseInfo | null;
  onSaveConfig: (next: AppConfig) => Promise<void>;
  onCheckUpdate: () => Promise<void>;
}) {
  const [draft, setDraft] = useState<AppConfig>(meta.config);
  const [showPwd, setShowPwd] = useState(false);
  const [toast, setToast] = useState<{ ok: boolean; msg: string } | null>(null);

  useEffect(() => {
    setDraft((d) => (d.dark_mode === meta.config.dark_mode ? d : { ...d, dark_mode: meta.config.dark_mode }));
  }, [meta.config.dark_mode]);

  const save = async () => {
    try {
      await onSaveConfig(draft);
      setToast({ ok: true, msg: `配置已保存至 ${meta.config_path}` });
    } catch (e: any) {
      setToast({ ok: false, msg: String(e) });
    }
  };

  return (
    <div className="space-y-4">
      <PageHeader
        icon={<Settings className="h-5 w-5" />}
        title="设置"
        subtitle={`配置路径：${meta.config_path}`}
        actions={
          <>
            <Btn onClick={() => api.invoke("reveal_path", { path: meta.app_data_dir })}>
              <FolderOpen className="h-3.5 w-3.5" /> 打开配置目录
            </Btn>
            <Btn variant="primary" onClick={save}>
              <Save className="h-3.5 w-3.5" /> 保存全部配置
            </Btn>
          </>
        }
      />

      <ToastBanner toast={toast} onClose={() => setToast(null)} />

      {/* Workspace & Paths */}
      <Card>
        <SectionHeader
          title="工作区与工具路径"
          subtitle={`所有路径仅保存在本机 %APPDATA%\\XYY_Win_Helper\\config.json`}
        />
        <div className="space-y-3 text-[12.5px]">
          <div className="flex items-center gap-2.5">
            <span className="w-36 shrink-0 text-slate-500 dark:text-[#a1a1aa]">Unity 工程目录</span>
            <Input
              className="flex-1 min-w-0 font-mono"
              placeholder={"例如 D:\\WorkSpace\\ProjectXYY\\client\\unity"}
              value={draft.unity_project_path}
              onChange={(e) => setDraft({ ...draft, unity_project_path: e.target.value })}
            />
            <Btn
              className="w-24"
              onClick={async () => {
                const dir = await api.pickFolder("选择 Unity 工程目录 (client\\unity)");
                if (dir) setDraft((d) => ({ ...d, unity_project_path: dir }));
              }}
            >
              浏览...
            </Btn>
          </div>

          <div className="flex items-center gap-2.5">
            <span className="w-36 shrink-0 text-slate-500 dark:text-[#a1a1aa]">Unity.exe 路径</span>
            <Input
              className="flex-1 min-w-0 font-mono"
              placeholder="留空自动探测 Unity Hub"
              value={draft.unity_editor_binary}
              onChange={(e) => setDraft({ ...draft, unity_editor_binary: e.target.value })}
            />
            <Btn
              className="w-24"
              onClick={async () => {
                const found = await api.invoke<string | null>("detect_unity_bin");
                if (found) {
                  setDraft((d) => ({ ...d, unity_editor_binary: found }));
                  setToast({ ok: true, msg: `已探测到: ${found}` });
                } else {
                  setToast({ ok: false, msg: "未自动探测到 Unity.exe，请手动选择" });
                }
              }}
            >
              <Search className="h-3.5 w-3.5" /> 探测
            </Btn>
          </div>

          <div className="flex items-center gap-2.5">
            <span className="w-36 shrink-0 text-slate-500 dark:text-[#a1a1aa]">打包版存储目录</span>
            <Input
              className="flex-1 min-w-0 font-mono"
              placeholder={"留空默认存放在 %LOCALAPPDATA%\\XYY_Win_Helper\\ClientBuilds"}
              value={draft.launcher_storage_root}
              onChange={(e) => setDraft({ ...draft, launcher_storage_root: e.target.value })}
            />
            <Btn
              className="w-24"
              onClick={async () => {
                const dir = await api.pickFolder("选择打包版存储目录");
                if (dir) setDraft((d) => ({ ...d, launcher_storage_root: dir }));
              }}
            >
              浏览...
            </Btn>
          </div>

          <div className="flex items-center gap-2.5">
            <span className="w-36 shrink-0 text-slate-500 dark:text-[#a1a1aa]">Python 路径 (可选)</span>
            <Input
              className="flex-1 min-w-0 font-mono"
              placeholder={"留空优先使用便携包内置 python\\python.exe 或系统 PATH"}
              value={draft.python_binary}
              onChange={(e) => setDraft({ ...draft, python_binary: e.target.value })}
            />
            <Btn
              className="w-24"
              onClick={async () => {
                const f = await api.pickFile("选择 Python 可执行文件", ["exe"]);
                if (f) setDraft((d) => ({ ...d, python_binary: f }));
              }}
            >
              浏览...
            </Btn>
          </div>
        </div>
      </Card>

      {/* Perforce */}
      <Card>
        <SectionHeader title="Perforce 凭据" subtitle="留空自动读取系统 p4 set；填写密码将启用独立 P4TICKETS" />
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-[12.5px]">
          <div>
            <div className="text-slate-500 dark:text-[#a1a1aa] mb-1">P4PORT</div>
            <Input className="w-full font-mono" placeholder="例如 perforce.internal:1666" value={draft.p4_port} onChange={(e) => setDraft({ ...draft, p4_port: e.target.value })} />
          </div>
          <div>
            <div className="text-slate-500 dark:text-[#a1a1aa] mb-1">P4CLIENT</div>
            <Input className="w-full font-mono" placeholder="留空自动读取当前 Workspace" value={draft.p4_client} onChange={(e) => setDraft({ ...draft, p4_client: e.target.value })} />
          </div>
          <div>
            <div className="text-slate-500 dark:text-[#a1a1aa] mb-1">P4USER</div>
            <Input className="w-full font-mono" placeholder="留空自动读取默认 P4 用户名" value={draft.p4_user} onChange={(e) => setDraft({ ...draft, p4_user: e.target.value })} />
          </div>
          <div>
            <div className="text-slate-500 dark:text-[#a1a1aa] mb-1">P4PASSWD</div>
            <div className="flex gap-2">
              <Input
                type={showPwd ? "text" : "password"}
                className="flex-1 font-mono"
                placeholder="选填，用于票据自动续签"
                value={draft.p4_password}
                onChange={(e) => setDraft({ ...draft, p4_password: e.target.value })}
              />
              <Btn onClick={() => setShowPwd((v) => !v)}>{showPwd ? "隐藏" : "显示"}</Btn>
            </div>
          </div>
          <div>
            <div className="text-slate-500 dark:text-[#a1a1aa] mb-1">p4.exe 路径 (可选)</div>
            <Input className="w-full font-mono" placeholder="留空自动探测 Perforce 安装目录" value={draft.p4_binary} onChange={(e) => setDraft({ ...draft, p4_binary: e.target.value })} />
          </div>
          <div>
            <div className="text-slate-500 dark:text-[#a1a1aa] mb-1">默认 Pending CL</div>
            <Input className="w-full font-mono" placeholder="选填，例如 241248" value={draft.default_changelist} onChange={(e) => setDraft({ ...draft, default_changelist: e.target.value })} />
          </div>
        </div>
      </Card>

      {/* Theme & Updates */}
      <Card>
        <SectionHeader title="外观与自动更新" subtitle={`当前版本 v${meta.version}`} />
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex flex-wrap items-center gap-3 text-[12.5px]">
            <Btn
              onClick={() => {
                const next = { ...draft, dark_mode: !draft.dark_mode };
                setDraft(next);
                onSaveConfig(next);
              }}
            >
              {draft.dark_mode ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
              {draft.dark_mode ? "切换浅色主题" : "切换深色主题"}
            </Btn>
            <div className="h-5 w-px bg-slate-200 dark:bg-[#2e2e33]" />
            <span className="text-slate-500 dark:text-[#a1a1aa]">更新仓库</span>
            <Input
              value={draft.github_repo}
              onChange={(e) => setDraft({ ...draft, github_repo: e.target.value })}
              className="w-64 font-mono"
            />
          </div>
          <div className="flex items-center gap-2">
            {updateInfo ? (
              <Badge tone="blue" dot>可更新至 v{updateInfo.version}</Badge>
            ) : (
              <span className="text-[12px] text-slate-400 dark:text-[#71717a]">当前已是最新版本</span>
            )}
            <Btn
              onClick={async () => {
                await onCheckUpdate();
                setToast({ ok: true, msg: "已完成 GitHub Releases 检查" });
              }}
            >
              <RefreshCw className="h-3.5 w-3.5" /> 检查更新
            </Btn>
          </div>
        </div>
      </Card>
    </div>
  );
}
