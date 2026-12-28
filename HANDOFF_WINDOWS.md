# XYY_Win_Helper — Windows Agent 交接文档

> **交接日期**：2026-12-22  
> **仓库地址**：`https://github.com/RyanJC0416/XYY_Win_Helper`（公开仓库，**严禁提交任何内网 IP、内部项目 ID、账号密码或个人路径**）  
> **当前版本**：`v0.2.1`（移植 Mac v2.19.2 的 P4 特殊字符路径修复；Windows CI 回归测试和便携包构建已验证，真实团队 P4 内网联调及人工 GUI 验收仍待补充）

---

## 一、当前架构与已完成状态

### 1. 技术栈（已确认，勿换框架）
- **外壳与后端**：**Tauri 2** (`src-tauri/`)，纯 Rust 编写所有原生客户端（`config.rs` / `python_bridge.rs` / `platform_win.rs` / `clients/{qagm,tapd,exporter,submit,psp,launcher,unity_mcp,updater}.rs`），全部 11 项 Rust 单元测试通过。
- **前端**：**React 18 + TypeScript + Tailwind CSS v3 + Lucide Icons** (`ui/`)，编译产物通过 `--features tauri/custom-protocol` 内嵌进 `XYY_Win_Helper.exe`。
- **Python 后端**：`resources/` 下 7 个脚本（**100% Python 3.9+ 标准库，零第三方 pip 依赖**），已做 Windows 适配（`%APPDATA%\XYY_Win_Helper`、`CREATE_NO_WINDOW`、`os.pathsep`、`os.path.normcase`、UTF-8 stdio、`win-x64/BinCmd.exe`、Windows OpenSSH `ssh.exe` + `.cmd` askpass、`summer_pc.exe` 直启与 `taskkill`）。
- **已明确剔除的模块（不要加回）**：Mac 适配补丁、Watchdog、Mac 本地构建与局域网分发、CrossOver/Wine/D3DMetal、**技能数值调参台 (`SkillDamage`)**。
- **打包交付**：`.github/workflows/build-windows.yml` 在 `windows-latest` 上编译 `XYY_Win_Helper.exe` 并自动下载官方 `python-3.11.9-embed-amd64.zip` 打包为绿色便携 `XYY_Win_Helper_win64.zip`（同事解压即用，免装 Python）。

### 2. 已完成的 UI 与交互修复
- 全部 8 个主页面 + 独立无边框可拖拽 `TAPD 置顶浮窗` (`index.html?widget=tapd`) 已实现并通过 `npm run build` + `cargo test`。
- 自定义 `<Select>` 下拉框与 `<Checkbox>`（替换浏览器丑陋原生控件），`:focus-visible` 焦点清理。
- `LogPanel` 弃用会误滚 `overflow-hidden` 容器的 `scrollIntoView()`，改用 `bodyRef.scrollTop = scrollHeight` + `overflow-clip`。
- `TAPD 置顶浮窗` 定位已改用 `compute_side_widget_position`（[src-tauri/src/lib.rs](src-tauri/src/lib.rs)）：读取主窗口当前显示器与缩放倍率，默认紧贴主窗口右侧 `+12px` 弹出，越界时自动钳制在同一显示器内（绝不跳回主屏）。
- PSP 升级/上传模式文案已改为中文（`不删档更新` / `热更新` / `删档更新` / `自动模式`、`上传并热更配置` / `上传并重启服务` / `仅上传文件`），`删档更新` 与 `暴力重启` 已加二次确认。
- Unity 进程检测已过滤 `Unity Hub` / `AssetImportWorker` / `-batchmode`，并遮蔽 `-accessToken` 等敏感命令行参数。

---

## 二、待办开发清单（按优先级排序）

### P0 — 用户刚明确指出的 3 项必改项

#### 1. 黑夜模式改用纯黑 / 中性深灰配色（去掉深蓝色调）
- **现状问题**：当前 Dark Mode 使用 `#0e1117` / `#12161f` / `#151a23` 以及大量 Tailwind `dark:bg-slate-*` / `dark:border-slate-*`，整体偏深藏青/深蓝，用户反馈不好看，要求直接用**纯黑或中性灰**（类似 Windows 11 深色云母 / macOS Dark Mode 的中性炭灰）。
- **改造建议**：
  - 全局将 `dark:` 下的冷蓝 `slate-*` 体系替换为中性 `neutral-*` / `zinc-*` 或明确炭灰十六进制色板：
    - 页面画布：`#111113`（或 `#121212`）
    - 侧边栏：`#18181a`
    - 卡片背景：`#1e1e21`
    - 卡片/输入边框：`#2e2e33`
    - 日志/代码底色：`#0d0d0f`
    - 主文本：`#f3f3f5`，次文本：`#a1a1aa`，弱文本：`#71717a`
  - 涉及文件：`ui/index.css`、`ui/App.tsx`、`ui/components/ui.tsx`、`ui/pages/*.tsx`。

#### 2. QA 御令台「战斗与环境」补回「伤害倍率」与「移速倍率」
- **现状问题**：迁移到 React 时漏掉了这两个高频调试控件（后端 `CombatState` 已返回 `damageRatio` / `speedRatio`，桥接命令也已支持）。
- **改造要求**（文件：`ui/pages/QagmPage.tsx` → `tab === "combat"`）：
  - 补回 **伤害倍率**（范围 `0.1 ~ 20.0`，默认 `1.0`）：带滑条 + 数字输入框 + 常用快捷档位按钮（如 `0.5x / 1x / 2x / 5x / 10x`），松手/确认发送 `client: set_damage_ratio <value>`。
  - 补回 **移速倍率**（范围 `0.2 ~ 5.0`，默认 `1.0`）：带滑条 + 数字输入框 + 快捷档位按钮（如 `0.5x / 1x / 1.5x / 2x / 3x`），松手/确认发送 `client: set_speed_ratio <value>`。
  - 点击「同步状态」(`/combat_state`) 时自动回填当前 `damageRatio` 与 `speedRatio`。

#### 3. PSP 版本页面重构：彻底拆分「拉服务器版本升级」与「上传本地资产到服务器」
- **现状问题**：当前 `ui/pages/PspPage.tsx` 把「版本升级（拉远端版本列表 + 升级私服）」和「上传本地资产/配置到服务器（合本地地形 + 上传配置/资源）」塞在同一个左侧卡片里，逻辑混淆；用户明确指出**这是两个完全独立的 Feature**。
- **改造要求**（文件：`ui/pages/PspPage.tsx`）：
  - **顶部常驻栏**：私服选择 + 连接并锁定（15s 锁续租状态）+ 刷新状态 + 断开 + 服务启停/暴力重启 + 当前远端版本摘要。
  - **独立区域 / 二级 Tab 拆分**（二选一，推荐清晰的子 Tab 或左右/上下独立卡片区，保持日志区常驻可见）：
    - **Feature A：服务器版本拉取与升级** —— 拉取远端版本列表、本地提交高亮匹配（`★ 匹配本地`）、筛选版本、选择升级模式（不删档/热更新/删档/自动）并执行升级。
    - **Feature B：上传本地资产到服务器** —— 合本地地形（`combine-res`）、选择上传后动作（上传并热更配置 / 上传并重启服务 / 仅上传文件）、可选开关（`--skip-schema-check` / `--force-all`）并执行上传。
    - **Feature C（运维工具区）**：动态命令按钮（`ButtonCfg.xml`）+ 远端 Shell 执行（`exec`）+ 实时输出日志。

---

### P1 — Windows 实机全链路联调与验证

请在 Windows 实机（含 100% / 125% / 150% DPI 与双屏环境）逐项实测并修复发现的任何问题：

1. **窗口与视觉（WebView2）**
   - 核查默认窗口（`1240×800`）、临界双列宽度（`1060×680`）与最小宽度（`960×640`）下各页面零裁切、零溢出（重点检查 `LauncherPage` 右侧 `拉取与启动日志` 与底部 `Player.log` 控制台）。
   - 多显示器 & 混合 DPI 下测试主窗口拖到副屏后点击「开关置顶浮窗」，验证 `TAPD 置顶浮窗` 是否紧贴主窗口右侧且停留在同一副屏上（重点检查 `src-tauri/src/lib.rs` 中 `PhysicalPosition` / `scale_factor` 在 Windows 混合 DPI 下的实际偏移）。
2. **总览 & 设置**
   - 原生目录选择器（`@tauri-apps/plugin-dialog`）选择 `client\unity` 与打包版存储目录；核查 `%APPDATA%\XYY_Win_Helper\config.json` 读写正常。
   - `Unity.exe` 探测、拉起、进程列表展示与强杀、`Temp` 清理。
   - Unity MCP (`xyy_unity_mcp.py`)：`netstat -ano` 端口检测、`dotnet exec McpServer.dll` 无黑框后台拉起、`taskkill` 停止、多 IDE 配置部署。
   - 灵枢原生工具箱直启 `QAGMPanel.exe` / `PSP_CS.exe`。
3. **导表工具 (`Exporter`)**
   - 扫描大表、`win-x64\BinCmd.exe` 识别、单表切页导出小表（零公式校验）、`BinCmd.exe` 运行与 `--watch` 实时监听、无黑框且中文不乱码。
4. **提交工具 (`SubmitTool`)**
   - `p4.exe` 自动探测与孤立 `P4TICKETS` 自动登录、CL 列表/详情、从 TAPD 填入描述、Reconcile、Sync 与冲突 Force Get、提测/提交（**Agent 绝不可替人执行正式 `p4 submit`**，仅测只读/预览/提测链路）。
5. **TAPD 看板 & 置顶浮窗**
   - OAuth 2.0 本地回环授权 (`127.0.0.1:0/callback`)、拉取单据、复制 P4 描述、状态流转、浮窗折叠/置顶/拖拽。
6. **QA 御令台 (`QAGM`)**
   - 自动发现本地运行中的 Unity QAGM Bridge (`127.0.0.1:8790~8799` 或 `%LOCALAPPDATA%\Summer.QAGM\bridge.json`)、混合批量 GM、云端洞府同步、战斗开关与新补回的伤害/移速倍率、NPC/实体/任务/监控。
7. **PSP 版本 (`PSP`)**
   - 验证 Windows 自带 `C:\Windows\System32\OpenSSH\ssh.exe` + 临时 `.cmd` `SSH_ASKPASS`（`SSH_ASKPASS_REQUIRE=force`）是否无黑框、密码含特殊字符时能否正常认证、15s 锁续租与 `tar -xzf -` 流式上传是否稳定。
   - *备选方案*：若部分老旧 Win10 的 `ssh.exe` 版本不支持 `SSH_ASKPASS_REQUIRE=force`，可在 `resources/psp/xyy_psp.py` 兼容或改用 Rust `ssh2` / Python `paramiko`。
8. **打包版客户端 (`Launcher`)**
   - HTTP Range 并发增量拉包、进度条与中止续传、原生直启 `summer_pc.exe`（窗口/分辨率/D3D11/D3D12 参数）、`taskkill` 强杀、`%USERPROFILE%\AppData\LocalLow\...\Player.log` 实时读取与堆栈折叠。

---

## 三、Windows 本地开发与发版命令

```powershell
# 1. 拉取最新代码
git pull origin main

# 2. 安装前端依赖并构建静态资源
npm install
npm run build

# 3. 运行 Rust 单元测试
cd src-tauri
cargo test

# 4. 本地编译并启动内嵌前端版（无需单独开 Vite）
cargo run --features tauri/custom-protocol

# 5. 检查全部 7 个 Python 后端语法
cd ..
python -X utf8 -m py_compile `
  resources/p4_helper.py `
  resources/exporter/xyy_exporter.py `
  resources/exporter/mcp_server.py `
  resources/submit/xyy_submit.py `
  resources/psp/xyy_psp.py `
  resources/launcher/xyy_launcher.py `
  resources/unity_mcp/xyy_unity_mcp.py
```

### 发版规范（重要）
- **未经用户明确说「发版 / 发布」，不要打 `v*` tag 或创建 GitHub Release**。
- 全部 P0 修改 + Windows 实机联调通过并获得用户确认后，统一更新 `package.json`、`package-lock.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src-tauri/tauri.conf.json` 版本号；推送 `main` 并打对应 `vX.Y.Z` tag，或以 `release(vX.Y.Z): …` 为标题提交到 `main`。由 `.github/workflows/build-windows.yml` 在 Windows 测试和打包成功后自动发布 `XYY_Win_Helper_win64.zip`。
- **发版前必做脱敏扫描**：确认仓库内零个人路径、零内网 IP、零真实 TAPD 项目 ID、零 Token/密码。
